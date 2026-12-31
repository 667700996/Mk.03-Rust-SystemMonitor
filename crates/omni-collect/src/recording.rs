//! The `.omni` session format.
//!
//! A recording is a header followed by a stream of self-delimiting,
//! checksummed frames:
//!
//! ```text
//! ┌──────────┬─────┬──────────────────────────┬──────────────────────────────┐
//! │ magic(8) │ ver │ len │ header │ crc32(4)  │ len │ frame │ crc32(4) │ ...  │
//! └──────────┴─────┴──────────────────────────┴──────────────────────────────┘
//!   "OMNI\x89REC"     varint                    varint          little-endian
//! ```
//!
//! **Version 2**, which is what omni writes, codes a frame by how much it
//! surprises a model that has learnt the machine from the frames before it
//! (see [`learned`](crate::learned)). Every [`KEY_EVERY`] frames a *key* frame
//! starts the model afresh: it can be read without anything before it, it says
//! in the clear when it was taken, and it begins with a mark that can be found.
//! So a reader can [`seek`](RecordingReader::seek) to any moment by hopping over
//! lengths, and damage costs what lies before the next key and nothing more.
//!
//! **Version 1** is still read, to the bit. Its frames are stateful deltas in
//! varints ([`Encoder`], [`Decoder`]):
//!
//! * every scalar counter is stored as a zig-zag varint of its change;
//! * per-core CPU is stored as the change of a 0.01 %-resolution integer;
//! * strings (process names, mount points, sensor labels) are interned into a
//!   table that grows in-band — a name is spelled out once per recording and
//!   referenced by a one-byte id afterwards;
//! * processes are PID-sorted, so PIDs are tiny gaps; a process already seen
//!   in the previous frame costs a tag byte plus two deltas (CPU and RSS),
//!   typically **4 bytes** instead of ~50.
//!
//! Because the model is quantised at the source, decoding is *exactly*
//! lossless — `decode(encode(s)) == s`, bit for bit, which the property tests
//! check on arbitrary snapshots.
//!
//! The magic's `0x89` byte (borrowed from PNG) detects 7-bit-stripping
//! transports; per-frame CRC-32 detects corruption; and since frames are
//! flushed whole, a recording cut short by a crash is recovered up to its
//! last intact frame.

use crate::learned::Learner;
use crate::model::{
    CpuSample, DiskSample, HostInfo, MemorySample, NetworkSample, ProcState, ProcessSample, SensorSample, Snapshot,
};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use omni_core::codec::{self, DecodeError, Reader, crc32, put_ivarint, put_str, put_uvarint};
use omni_core::entropy::{BitReader, BitWriter};
use omni_core::fmt::{Bytes, Uptime};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

/// File signature.
pub const MAGIC: [u8; 8] = *b"OMNI\x89REC";
/// The format version that is written. Version 1 is read as well.
pub const VERSION: u8 = 2;
/// The first format: varint deltas.
const DELTAS: u8 = 1;
/// A key frame comes at least this often: every ten minutes at a sample a second.
pub const KEY_EVERY: u64 = 600;
/// What a key frame begins with. No other frame begins with a zero: lengths are stored plus one.
const KEY_MARK: [u8; 5] = *b"\0\x89KEY";

const TAG_KNOWN: u8 = 0b1000;
const TAG_STATE_MASK: u8 = 0b0111;

/// Previous-frame state of one process, keyed by PID.
#[derive(Clone, Copy, Debug)]
struct Prev {
    start_time: u64,
    parent: Option<u32>,
    name: u32,
    cpu: u32,
    memory: u64,
}

#[inline]
fn q100(v: f32) -> u32 {
    (v * 100.0).round() as u32
}

#[inline]
fn dq100(n: u64) -> f32 {
    n as f32 / 100.0
}

/// `base + d`, which must land in `u32` — corrupt deltas must not overflow.
fn checked_u32(base: i64, d: i64, what: &'static str) -> Result<u32, DecodeError> {
    base.checked_add(d).and_then(|v| u32::try_from(v).ok()).ok_or(DecodeError::Invalid(what))
}

#[inline]
fn delta(cur: u64, prev: u64) -> i64 {
    cur.wrapping_sub(prev) as i64
}

#[inline]
fn undelta(prev: u64, d: i64) -> u64 {
    prev.wrapping_add(d as u64)
}

/// Mutable context shared, in mirror image, by encoder and decoder.
#[derive(Debug, Default)]
struct Context {
    ts: u64,
    uptime: u64,
    cores: Vec<u32>,
    mem_used: u64,
    swap_used: u64,
    rx_total: u64,
    tx_total: u64,
    procs: HashMap<u32, Prev>,
}

// ───────────────────────────────────── encoding ─────────────────────────────

/// Incremental frame encoder.
#[derive(Debug, Default)]
pub struct Encoder {
    ctx: Context,
    strings: HashMap<Arc<str>, u32>,
    next_procs: HashMap<u32, Prev>,
}

impl Encoder {
    /// A fresh encoder (the first frame it produces is self-contained).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn string(&mut self, out: &mut Vec<u8>, s: &Arc<str>) -> u32 {
        if let Some(&id) = self.strings.get(s) {
            put_uvarint(out, u64::from(id));
            return id;
        }
        let id = self.strings.len() as u32;
        put_uvarint(out, u64::from(id));
        put_str(out, s);
        self.strings.insert(Arc::clone(s), id);
        id
    }

    /// Appends the encoding of `s` to `out`.
    pub fn encode(&mut self, s: &Snapshot, out: &mut Vec<u8>) {
        put_ivarint(out, delta(s.timestamp_ms, self.ctx.ts));
        put_ivarint(out, delta(s.uptime, self.ctx.uptime));
        put_uvarint(out, u64::from(s.collect_us));
        self.ctx.ts = s.timestamp_ms;
        self.ctx.uptime = s.uptime;

        // CPU
        let same_shape = s.cpu.per_core.len() == self.ctx.cores.len();
        put_uvarint(out, s.cpu.per_core.len() as u64);
        for (i, &v) in s.cpu.per_core.iter().enumerate() {
            let q = q100(v);
            let base = if same_shape { self.ctx.cores[i] } else { 0 };
            put_ivarint(out, i64::from(q) - i64::from(base));
        }
        self.ctx.cores.clear();
        self.ctx.cores.extend(s.cpu.per_core.iter().map(|&v| q100(v)));
        put_uvarint(out, u64::from(q100(s.cpu.total)));
        for l in s.cpu.load {
            put_uvarint(out, u64::from(q100(l)));
        }

        // Memory & network
        put_ivarint(out, delta(s.memory.used, self.ctx.mem_used));
        put_uvarint(out, s.memory.total);
        put_ivarint(out, delta(s.memory.swap_used, self.ctx.swap_used));
        put_uvarint(out, s.memory.swap_total);
        self.ctx.mem_used = s.memory.used;
        self.ctx.swap_used = s.memory.swap_used;
        put_uvarint(out, s.network.rx_rate);
        put_uvarint(out, s.network.tx_rate);
        put_ivarint(out, delta(s.network.rx_total, self.ctx.rx_total));
        put_ivarint(out, delta(s.network.tx_total, self.ctx.tx_total));
        self.ctx.rx_total = s.network.rx_total;
        self.ctx.tx_total = s.network.tx_total;

        // Disks & sensors
        put_uvarint(out, s.disks.len() as u64);
        for d in &s.disks {
            self.string(out, &d.name);
            self.string(out, &d.mount);
            put_uvarint(out, d.used);
            put_uvarint(out, d.total);
        }
        put_uvarint(out, s.sensors.len() as u64);
        for t in &s.sensors {
            self.string(out, &t.label);
            put_ivarint(out, i64::from((t.celsius * 10.0).round() as i32));
        }

        // Processes
        put_uvarint(out, s.processes.len() as u64);
        let mut prev_pid = 0u32;
        self.next_procs.clear();
        for p in &s.processes {
            put_ivarint(out, i64::from(p.pid) - i64::from(prev_pid));
            prev_pid = p.pid;
            let cpu = q100(p.cpu);
            let known = self.ctx.procs.get(&p.pid).copied().filter(|prev| {
                prev.start_time == p.start_time
                    && prev.parent == p.parent
                    && self.strings.get(&p.name).is_some_and(|&id| id == prev.name)
            });
            let state = p.state as u8 & TAG_STATE_MASK;
            let name = if let Some(prev) = known {
                out.push(TAG_KNOWN | state);
                put_ivarint(out, i64::from(cpu) - i64::from(prev.cpu));
                put_ivarint(out, delta(p.memory, prev.memory));
                prev.name
            } else {
                out.push(state);
                put_uvarint(out, p.parent.map_or(0, |pp| u64::from(pp) + 1));
                let name = self.string(out, &p.name);
                put_uvarint(out, p.start_time);
                put_uvarint(out, u64::from(cpu));
                put_uvarint(out, p.memory);
                name
            };
            self.next_procs
                .insert(p.pid, Prev { start_time: p.start_time, parent: p.parent, name, cpu, memory: p.memory });
        }
        std::mem::swap(&mut self.ctx.procs, &mut self.next_procs);
    }
}

// ───────────────────────────────────── decoding ─────────────────────────────

/// Incremental frame decoder; the mirror image of [`Encoder`].
#[derive(Debug, Default)]
pub struct Decoder {
    ctx: Context,
    strings: Vec<Arc<str>>,
    next_procs: HashMap<u32, Prev>,
}

impl Decoder {
    /// A fresh decoder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn string(&mut self, r: &mut Reader<'_>) -> Result<(u32, Arc<str>), DecodeError> {
        let id = r.u32()?;
        match (id as usize).cmp(&self.strings.len()) {
            std::cmp::Ordering::Less => Ok((id, Arc::clone(&self.strings[id as usize]))),
            std::cmp::Ordering::Equal => {
                let s: Arc<str> = Arc::from(r.str()?);
                self.strings.push(Arc::clone(&s));
                Ok((id, s))
            }
            std::cmp::Ordering::Greater => Err(DecodeError::Invalid("string id out of range")),
        }
    }

    /// Decodes one frame payload.
    pub fn decode(&mut self, payload: &[u8]) -> Result<Snapshot, DecodeError> {
        let r = &mut Reader::new(payload);
        let timestamp_ms = undelta(self.ctx.ts, r.ivarint()?);
        let uptime = undelta(self.ctx.uptime, r.ivarint()?);
        let collect_us = r.u32()?;
        self.ctx.ts = timestamp_ms;
        self.ctx.uptime = uptime;

        let cores = r.len(1)?;
        if cores != self.ctx.cores.len() {
            // A different core count restarts the deltas from zero.
            self.ctx.cores = vec![0; cores];
        }
        for q in &mut self.ctx.cores {
            *q = checked_u32(i64::from(*q), r.ivarint()?, "cpu")?;
        }
        let per_core = self.ctx.cores.iter().map(|&q| dq100(u64::from(q))).collect();
        let total = dq100(r.uvarint()?);
        let load = [dq100(r.uvarint()?), dq100(r.uvarint()?), dq100(r.uvarint()?)];

        let mem_used = undelta(self.ctx.mem_used, r.ivarint()?);
        let mem_total = r.uvarint()?;
        let swap_used = undelta(self.ctx.swap_used, r.ivarint()?);
        let swap_total = r.uvarint()?;
        self.ctx.mem_used = mem_used;
        self.ctx.swap_used = swap_used;
        let rx_rate = r.uvarint()?;
        let tx_rate = r.uvarint()?;
        let rx_total = undelta(self.ctx.rx_total, r.ivarint()?);
        let tx_total = undelta(self.ctx.tx_total, r.ivarint()?);
        self.ctx.rx_total = rx_total;
        self.ctx.tx_total = tx_total;

        let n = r.len(4)?;
        let mut disks = Vec::with_capacity(n);
        for _ in 0..n {
            let (_, name) = self.string(r)?;
            let (_, mount) = self.string(r)?;
            disks.push(DiskSample { name, mount, used: r.uvarint()?, total: r.uvarint()? });
        }
        let n = r.len(2)?;
        let mut sensors = Vec::with_capacity(n);
        for _ in 0..n {
            let (_, label) = self.string(r)?;
            let tenths = i32::try_from(r.ivarint()?).map_err(|_| DecodeError::Invalid("temperature"))?;
            sensors.push(SensorSample { label, celsius: tenths as f32 / 10.0 });
        }

        let n = r.len(3)?;
        let mut processes = Vec::with_capacity(n);
        let mut pid = 0i64;
        self.next_procs.clear();
        for _ in 0..n {
            pid = pid.checked_add(r.ivarint()?).ok_or(DecodeError::Invalid("pid"))?;
            let pid = u32::try_from(pid).map_err(|_| DecodeError::Invalid("pid"))?;
            let tag = r.u8()?;
            let state = ProcState::from_u8(tag & TAG_STATE_MASK).ok_or(DecodeError::Invalid("process state"))?;
            let prev = if tag & TAG_KNOWN != 0 {
                let prev = *self.ctx.procs.get(&pid).ok_or(DecodeError::Invalid("delta for unknown process"))?;
                let cpu = checked_u32(i64::from(prev.cpu), r.ivarint()?, "cpu")?;
                Prev { cpu, memory: undelta(prev.memory, r.ivarint()?), ..prev }
            } else {
                let parent = match r.uvarint()? {
                    0 => None,
                    p => Some(u32::try_from(p - 1).map_err(|_| DecodeError::Invalid("parent"))?),
                };
                let (name, _) = self.string(r)?;
                let start_time = r.uvarint()?;
                let cpu = r.u32()?;
                Prev { start_time, parent, name, cpu, memory: r.uvarint()? }
            };
            let name = self.strings.get(prev.name as usize).cloned().ok_or(DecodeError::Invalid("name id"))?;
            processes.push(ProcessSample {
                pid,
                parent: prev.parent,
                name,
                cpu: dq100(u64::from(prev.cpu)),
                memory: prev.memory,
                start_time: prev.start_time,
                state,
            });
            self.next_procs.insert(pid, prev);
        }
        std::mem::swap(&mut self.ctx.procs, &mut self.next_procs);

        if !r.is_empty() {
            return Err(DecodeError::Invalid("trailing bytes in frame"));
        }
        Ok(Snapshot {
            timestamp_ms,
            uptime,
            cpu: CpuSample { per_core, total, load },
            memory: MemorySample { used: mem_used, total: mem_total, swap_used, swap_total },
            network: NetworkSample { rx_rate, tx_rate, rx_total, tx_total },
            disks,
            sensors,
            processes,
            collect_us,
        })
    }
}

// ───────────────────────────────────── framing ──────────────────────────────

fn encode_host(h: &HostInfo, out: &mut Vec<u8>) {
    put_str(out, &h.hostname);
    put_str(out, &h.os);
    put_str(out, &h.kernel);
    put_str(out, &h.cpu_brand);
    put_uvarint(out, u64::from(h.logical_cores));
    put_uvarint(out, h.physical_cores.map_or(0, |n| u64::from(n) + 1));
    put_uvarint(out, h.total_memory);
    put_uvarint(out, h.observer_pid.map_or(0, |n| u64::from(n) + 1));
}

fn decode_host(payload: &[u8]) -> Result<HostInfo, DecodeError> {
    let r = &mut Reader::new(payload);
    let opt = |v: u64| -> Result<Option<u32>, DecodeError> {
        Ok(if v == 0 { None } else { Some(u32::try_from(v - 1).map_err(|_| DecodeError::Invalid("host"))?) })
    };
    let host = HostInfo {
        hostname: r.str()?.to_owned(),
        os: r.str()?.to_owned(),
        kernel: r.str()?.to_owned(),
        cpu_brand: r.str()?.to_owned(),
        logical_cores: r.u32()?,
        physical_cores: opt(r.uvarint()?)?,
        total_memory: r.uvarint()?,
        observer_pid: opt(r.uvarint()?)?,
    };
    Ok(host)
}

/// Appends `len ‖ payload ‖ crc32(payload)`.
fn put_frame(out: &mut Vec<u8>, payload: &[u8]) {
    put_uvarint(out, payload.len() as u64);
    out.extend_from_slice(payload);
    out.extend_from_slice(&crc32(payload).to_le_bytes());
}

/// Splits the next checksummed frame off `r`.
fn take_frame<'a>(r: &mut Reader<'a>) -> Result<&'a [u8], FrameError> {
    let len = usize::try_from(r.uvarint()?).map_err(|_| DecodeError::Invalid("frame length"))?;
    let payload = r.bytes(len)?;
    let crc = r.bytes(4)?;
    if crc32(payload).to_le_bytes() != crc {
        return Err(FrameError::Checksum);
    }
    Ok(payload)
}

/// Why a frame could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// The bytes were malformed or truncated.
    Decode(DecodeError),
    /// The frame's CRC-32 did not match its contents.
    Checksum,
}

impl From<DecodeError> for FrameError {
    fn from(e: DecodeError) -> Self {
        Self::Decode(e)
    }
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(e) => e.fmt(f),
            Self::Checksum => f.write_str("checksum mismatch"),
        }
    }
}

impl std::error::Error for FrameError {}

/// How a file of either version writes its frames.
enum Codec {
    /// Version 1.
    Deltas(Box<Encoder>),
    /// Version 2.
    Learned(Box<Learner>),
}

/// Appends a frame of version 2: `len + 1 ‖ payload ‖ crc32`, or for a key
/// `mark ‖ time (8) ‖ len + 1 ‖ payload ‖ crc32`, with the time under the checksum too.
fn put_learned(out: &mut Vec<u8>, key: Option<u64>, payload: &[u8]) {
    let mut covered = Vec::new();
    if let Some(ts) = key {
        out.extend_from_slice(&KEY_MARK);
        covered.extend_from_slice(&ts.to_le_bytes());
        out.extend_from_slice(&covered);
    }
    put_uvarint(out, payload.len() as u64 + 1);
    out.extend_from_slice(payload);
    covered.extend_from_slice(payload);
    out.extend_from_slice(&crc32(&covered).to_le_bytes());
}

/// One frame of version 2 as it lies in the file.
struct Lying<'a> {
    /// The time of a key frame.
    key: Option<u64>,
    payload: &'a [u8],
    crc: [u8; 4],
}

impl<'a> Lying<'a> {
    /// Splits the next frame off `r` without looking inside.
    fn take(r: &mut Reader<'a>) -> Result<Self, DecodeError> {
        let mut lead = r.uvarint()?;
        let mut key = None;
        if lead == 0 {
            if r.bytes(4)? != &KEY_MARK[1..] {
                return Err(DecodeError::Invalid("frame length"));
            }
            key = Some(u64::from_le_bytes(r.bytes(8)?.try_into().map_err(|_| DecodeError::UnexpectedEof)?));
            lead = r.uvarint()?;
        }
        let len = lead.checked_sub(1).and_then(|n| usize::try_from(n).ok());
        let payload = r.bytes(len.ok_or(DecodeError::Invalid("frame length"))?)?;
        let crc = r.bytes(4)?.try_into().map_err(|_| DecodeError::UnexpectedEof)?;
        Ok(Self { key, payload, crc })
    }

    fn intact(&self) -> bool {
        match self.key {
            None => crc32(self.payload).to_le_bytes() == self.crc,
            Some(ts) => crc32(&[&ts.to_le_bytes(), self.payload].concat()).to_le_bytes() == self.crc,
        }
    }
}

/// What is wrong with a frame that is all there and yet not long enough for what it says it holds. That is not what a
/// file looks like which was cut short.
fn too_short(e: DecodeError) -> DecodeError {
    if e == DecodeError::UnexpectedEof { DecodeError::Invalid("frame shorter than its contents") } else { e }
}

/// Reads a frame of version 2 back.
fn revive(learner: &mut Learner, frame: &Lying<'_>) -> Result<Snapshot, FrameError> {
    if !frame.intact() {
        return Err(FrameError::Checksum);
    }
    if frame.key.is_some() {
        learner.forget();
    }
    let mut bits = BitReader::new(frame.payload);
    let snapshot = learner.read(&mut bits).map_err(too_short)?;
    if bits.is_empty() { Ok(snapshot) } else { Err(DecodeError::Invalid("trailing bytes in frame").into()) }
}

/// Streams snapshots into a `.omni` file.
pub struct RecordingWriter<W: Write> {
    inner: W,
    codec: Codec,
    payload: Vec<u8>,
    frame: Vec<u8>,
    bytes_written: u64,
    frames: u64,
}

impl<W: Write> RecordingWriter<W> {
    /// Writes the file header.
    pub fn new(inner: W, host: &HostInfo) -> io::Result<Self> {
        Self::begin(inner, host, Codec::Learned(Box::default()))
    }

    /// Begins a file of version 1, for programs that read nothing newer.
    pub fn first_version(inner: W, host: &HostInfo) -> io::Result<Self> {
        Self::begin(inner, host, Codec::Deltas(Box::default()))
    }

    fn begin(mut inner: W, host: &HostInfo, codec: Codec) -> io::Result<Self> {
        let mut head = Vec::with_capacity(128);
        head.extend_from_slice(&MAGIC);
        head.push(match codec {
            Codec::Deltas(_) => DELTAS,
            Codec::Learned(_) => VERSION,
        });
        let mut payload = Vec::new();
        encode_host(host, &mut payload);
        put_frame(&mut head, &payload);
        inner.write_all(&head)?;
        inner.flush()?;
        Ok(Self {
            inner,
            codec,
            payload: Vec::with_capacity(4096),
            frame: Vec::with_capacity(4096),
            bytes_written: head.len() as u64,
            frames: 0,
        })
    }

    /// Encodes and writes one frame as a single `write_all`, then flushes,
    /// so a crash can only ever lose the frame in flight.
    pub fn write(&mut self, snapshot: &Snapshot) -> io::Result<usize> {
        self.payload.clear();
        self.frame.clear();
        match &mut self.codec {
            Codec::Deltas(encoder) => {
                encoder.encode(snapshot, &mut self.payload);
                put_frame(&mut self.frame, &self.payload);
            }
            Codec::Learned(learner) => {
                let key = self.frames % KEY_EVERY == 0;
                if key {
                    learner.forget();
                }
                let mut bits = BitWriter::new(&mut self.payload);
                let written = learner.write(&mut bits, snapshot);
                bits.finish();
                written.map_err(|e| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("too much for a recording: {e}"))
                })?;
                put_learned(&mut self.frame, key.then_some(snapshot.timestamp_ms), &self.payload);
            }
        }
        self.inner.write_all(&self.frame)?;
        self.inner.flush()?;
        self.bytes_written += self.frame.len() as u64;
        self.frames += 1;
        Ok(self.frame.len())
    }

    /// Total bytes written, header included.
    pub fn bytes_written(&self) -> u64 {
        self.bytes_written
    }

    /// Frames written.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Unwraps the underlying writer.
    pub fn into_inner(self) -> W {
        self.inner
    }
}

/// How a recording ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tail {
    /// Every byte was a valid frame.
    Clean,
    /// The final frame was cut short (e.g. the recorder was killed), or its
    /// length is damaged and reaches past the end, which looks the same;
    /// every frame before it was recovered.
    Truncated,
    /// A frame failed its checksum or did not decode; reading stopped there.
    Corrupt(FrameError),
}

/// What could not be read of a recording that has been read to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damage {
    /// Places that were stepped over, and the time without a snapshot there, in milliseconds, if that is known.
    pub holes: (usize, Option<u64>),
    /// Bytes after the last snapshot.
    pub unread: u64,
}

impl fmt::Display for Damage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (places, gap) = self.holes;
        if places > 0 {
            let s = if places == 1 { "" } else { "s" };
            write!(f, "damaged in {places} place{s}")?;
            if let Some(gap) = gap {
                write!(f, ", {} without a sample", Uptime(gap / 1000))?;
            }
        }
        if self.unread > 0 {
            let and = if places > 0 { "; " } else { "" };
            write!(f, "{and}the last {} could not be read", Bytes(self.unread))?;
        }
        Ok(())
    }
}

/// A stretch of a recording that could not be read, between two that could.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hole {
    /// Snapshots read before it.
    pub after: u64,
    /// Time of the last snapshot before it, if there was one, and of the first after it.
    pub between: (Option<u64>, u64),
}

/// A key frame: a place where reading can begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// When it was taken, in milliseconds since the Unix epoch.
    pub timestamp_ms: u64,
    /// Frames before it.
    pub frame: u64,
    pos: usize,
}

/// A lazily decoding reader over an in-memory recording.
pub struct RecordingReader {
    bytes: Arc<[u8]>,
    pos: usize,
    host: HostInfo,
    /// Where the frames begin.
    start: usize,
    decoder: Decoding,
    tail: Option<Tail>,
    read: u64,
    last_ts: Option<u64>,
    holes: Vec<Hole>,
    /// Where the last snapshot ended.
    end: usize,
    /// How many bytes may still be looked through for a key after damage: a file made to be nothing but damage
    /// must not cost more than a few passes over it.
    patience: usize,
    /// Those that read ahead, if they were asked to.
    ahead: Option<Ahead>,
}

/// The reading side of a [`Codec`].
enum Decoding {
    Deltas(Decoder),
    Learned(Box<Learner>),
}

/// Why a recording could not be opened at all.
#[derive(Debug)]
pub enum OpenError {
    /// The file does not start with [`MAGIC`].
    NotARecording,
    /// The file uses a format version this build does not understand.
    UnsupportedVersion(u8),
    /// The header frame is damaged.
    Header(FrameError),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotARecording => f.write_str("not an omni recording (bad magic)"),
            Self::UnsupportedVersion(v) => {
                write!(f, "unsupported recording version {v} (this build reads up to {VERSION})")
            }
            Self::Header(e) => write!(f, "damaged header: {e}"),
        }
    }
}

impl std::error::Error for OpenError {}

impl RecordingReader {
    /// Validates the header of `bytes`.
    pub fn new(bytes: Vec<u8>) -> Result<Self, OpenError> {
        if bytes.len() < MAGIC.len() + 1 || bytes[..MAGIC.len()] != MAGIC {
            return Err(OpenError::NotARecording);
        }
        let version = bytes[MAGIC.len()];
        let decoder = match version {
            DELTAS => Decoding::Deltas(Decoder::new()),
            VERSION => Decoding::Learned(Box::default()),
            other => return Err(OpenError::UnsupportedVersion(other)),
        };
        let mut r = Reader::new(&bytes[MAGIC.len() + 1..]);
        let payload = take_frame(&mut r).map_err(OpenError::Header)?;
        let host = decode_host(payload).map_err(|e| OpenError::Header(e.into()))?;
        let pos = MAGIC.len() + 1 + r.position();
        let patience = bytes.len().saturating_mul(8);
        Ok(Self {
            bytes: bytes.into(),
            pos,
            host,
            start: pos,
            decoder,
            tail: None,
            read: 0,
            last_ts: None,
            holes: Vec::new(),
            end: pos,
            patience,
            ahead: None,
        })
    }

    /// The recorded machine.
    pub fn host(&self) -> &HostInfo {
        &self.host
    }

    /// How the stream ended, once iteration has finished.
    pub fn tail(&self) -> Option<Tail> {
        self.tail
    }

    /// What was damaged on the way here, and stepped over.
    pub fn holes(&self) -> &[Hole] {
        &self.holes
    }

    /// What could not be read so far; `None` if that is nothing.
    pub fn damage(&self) -> Option<Damage> {
        let gap = |h: &Hole| h.between.0.map_or(0, |before| h.between.1.saturating_sub(before));
        let unread =
            if matches!(self.tail, Some(Tail::Clean) | None) { 0 } else { (self.bytes.len() - self.end) as u64 };
        let damage = Damage { holes: (self.holes.len(), Some(self.holes.iter().map(gap).sum())), unread };
        (damage.holes.0 > 0 || unread > 0).then_some(damage)
    }

    /// What will turn out to be unreadable, by the checksums alone: nothing is decoded, so this is quick.
    pub fn foresee(&self) -> Option<Damage> {
        let (mut pos, mut places, mut patience) = (self.start, 0, self.patience());
        while pos < self.bytes.len() {
            let mut r = Reader::new(&self.bytes[pos..]);
            let intact = match self.decoder {
                Decoding::Deltas(_) => take_frame(&mut r).is_ok(),
                Decoding::Learned(_) => Lying::take(&mut r).is_ok_and(|frame| frame.intact()),
            };
            if intact {
                pos += r.position();
                continue;
            }
            let learned = matches!(self.decoder, Decoding::Learned(_));
            match learned.then(|| self.next_key(pos + 1, &mut patience)).flatten() {
                Some(next) => (pos, places) = (next, places + 1),
                None => break,
            }
        }
        let damage = Damage { holes: (places, None), unread: (self.bytes.len() - pos) as u64 };
        (places > 0 || damage.unread > 0).then_some(damage)
    }

    /// The format version of the file.
    pub fn version(&self) -> u8 {
        self.bytes[MAGIC.len()]
    }

    /// Every place where reading can begin, found by hopping from frame to frame without decoding.
    ///
    /// A file of version 1 has none: it can only be read from its beginning.
    pub fn keys(&self) -> Vec<Key> {
        let (mut keys, mut patience) = (Vec::new(), self.patience());
        if matches!(self.decoder, Decoding::Deltas(_)) {
            return keys;
        }
        let (mut pos, mut frame) = (self.start, 0);
        while pos < self.bytes.len() {
            let mut r = Reader::new(&self.bytes[pos..]);
            match Lying::take(&mut r) {
                Ok(lying) if lying.key.is_none() || lying.intact() => {
                    keys.extend(lying.key.map(|timestamp_ms| Key { timestamp_ms, frame, pos }));
                    pos += r.position();
                    frame += 1;
                }
                // A damaged length says nothing about where the next frame is, and a damaged key nothing about when.
                _ => match self.next_key(pos + 1, &mut patience) {
                    Some(next) => pos = next,
                    None => break,
                },
            }
        }
        keys
    }

    fn patience(&self) -> usize {
        self.bytes.len().saturating_mul(8)
    }

    /// Continues reading at `key`, or at the beginning.
    pub fn seek(&mut self, key: Option<Key>) {
        self.pos = key.map_or(self.start, |key| key.pos);
        if let Decoding::Deltas(decoder) = &mut self.decoder {
            // Without keys there is only the beginning.
            *decoder = Decoder::new();
            self.pos = self.start;
        }
        self.tail = None;
        self.last_ts = None;
        self.read = 0;
        self.end = self.pos;
        self.patience = self.patience();
        self.holes.clear();
        self.ahead = None;
    }

    /// Lets other threads read ahead from here on. What is read is the same, only sooner.
    ///
    /// Every key begins anew, so what lies between two of them can be read without the rest. A file of version 1 has
    /// no keys, and a short one is read before anybody has begun.
    #[must_use]
    pub fn in_a_hurry(self) -> Self {
        self.with_room_for(PROGRAMS_AHEAD)
    }

    fn with_room_for(mut self, programs: Budget) -> Self {
        if self.ahead.is_some() {
            return self;
        }
        let hands = std::thread::available_parallelism().map_or(1, usize::from).min(MOST_HANDS);
        let keys = self.keys();
        let ends = keys.iter().skip(1).map(|key| key.pos).chain([self.bytes.len()]);
        let stretches = keys.iter().zip(ends).map(|(key, end)| (key.pos, end));
        let stretches: VecDeque<Stretch> = stretches.filter(|(begin, _)| *begin >= self.pos).collect();
        if hands > 1 && stretches.len() > 2 {
            self.ahead = Some(Ahead::new(&self.bytes, stretches, hands, programs));
        }
        self
    }

    /// The next snapshot, if somebody has read ahead to it.
    fn read_ahead(&mut self) -> Option<Snapshot> {
        let (end, snapshot) = self.ahead.as_mut()?.next(self.pos)?;
        (self.pos, self.end) = (end, end);
        self.read += 1;
        self.last_ts = Some(snapshot.timestamp_ms);
        Some(snapshot)
    }

    /// Whether what was read last lies at or behind `key`.
    pub(crate) fn is_past(&self, key: &Key) -> bool {
        self.pos > key.pos
    }

    /// The first intact key frame at or after `from`.
    fn next_key(&self, mut from: usize, patience: &mut usize) -> Option<usize> {
        loop {
            let rest = self.bytes.get(from..)?;
            from += rest.windows(KEY_MARK.len()).position(|w| w == KEY_MARK)?;
            if let Ok(key) = Lying::take(&mut Reader::new(&self.bytes[from..])) {
                *patience = patience.checked_sub(key.payload.len())?;
                if key.intact() {
                    return Some(from);
                }
            }
            from += 1;
        }
    }

    /// Decodes the next frame; `None` at the end (see [`tail`](Self::tail)).
    ///
    /// Damage in a file of version 2 is stepped over (see [`holes`](Self::holes)).
    pub fn next_frame(&mut self) -> Option<Snapshot> {
        if self.tail.is_some() {
            return None;
        }
        if let Some(snapshot) = self.read_ahead() {
            return Some(snapshot);
        }
        let mut damaged = None;
        loop {
            if self.pos == self.bytes.len() {
                self.tail = Some(Tail::Clean);
                return None;
            }
            let mut r = Reader::new(&self.bytes[self.pos..]);
            let result = match &mut self.decoder {
                Decoding::Deltas(decoder) => {
                    take_frame(&mut r).and_then(|payload| decoder.decode(payload).map_err(|e| too_short(e).into()))
                }
                Decoding::Learned(learner) => {
                    Lying::take(&mut r).map_err(FrameError::from).and_then(|frame| revive(learner, &frame))
                }
            };
            match result {
                Ok(snapshot) => {
                    self.pos += r.position();
                    self.end = self.pos;
                    if damaged.is_some() {
                        self.holes.push(Hole { after: self.read, between: (self.last_ts, snapshot.timestamp_ms) });
                    }
                    self.read += 1;
                    self.last_ts = Some(snapshot.timestamp_ms);
                    return Some(snapshot);
                }
                Err(e) => {
                    let first = *damaged.get_or_insert(e);
                    let next = match self.decoder {
                        Decoding::Deltas(_) => None,
                        Decoding::Learned(_) => {
                            let mut patience = self.patience;
                            let next = self.next_key(self.pos + 1, &mut patience);
                            self.patience = patience;
                            next
                        }
                    };
                    let Some(next) = next else {
                        self.tail = Some(match first {
                            FrameError::Decode(DecodeError::UnexpectedEof) => Tail::Truncated,
                            e => Tail::Corrupt(e),
                        });
                        return None;
                    };
                    self.pos = next;
                }
            }
        }
    }
}

/// Most threads that read ahead.
const MOST_HANDS: usize = 8;
/// Programs in all snapshots that are read but not wanted yet: what is aimed at, and what is never exceeded. At 56
/// bytes each that is some hundred megabytes. Whatever else is in a snapshot counts for as many as would take its room.
const PROGRAMS_AHEAD: Budget = (2_000_000, 3_000_000);
type Budget = (usize, usize);

/// Where a stretch from one key to the next begins and ends.
type Stretch = (usize, usize);
/// So many programs are kept until this is dropped, whoever does that.
struct Room {
    taken: usize,
    all: Arc<AtomicUsize>,
    /// The most that all may take.
    limit: usize,
}

impl Room {
    /// Makes room for one more. Returns whether there is any.
    fn take(&mut self, s: &Snapshot) -> bool {
        let names: usize = s.processes.iter().map(|p| p.name.len() / 56).sum();
        let more = 8 + s.cpu.per_core.len() / 14 + s.disks.len() + s.sensors.len() + s.processes.len() + names;
        self.taken += more;
        self.all.fetch_add(more, Ordering::Relaxed) + more <= self.limit
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.all.fetch_sub(self.taken, Ordering::Relaxed);
    }
}

/// What became of a stretch.
enum Read {
    /// Its snapshots, each with the place where it ends, and the room they take.
    Whole(Vec<(usize, Snapshot)>, Room),
    /// Something is wrong with it.
    Damaged,
    /// There is no room for it as long as the others are there.
    Crowded,
    /// There is no room for it at all.
    TooMuch,
}

/// A stretch that somebody has been asked for.
struct Asked {
    stretch: Stretch,
    answer: Receiver<Read>,
    /// Whoever reads it stops when this is gone.
    _wanted: Arc<()>,
}

/// What a reader is told: the stretch, where to answer, and whether that is still wanted.
type Request = (Stretch, Sender<Read>, Weak<()>);

/// Reads whole stretches between keys, several at a time.
///
/// It only ever answers for a stretch that is flawless from end to end. Everything else is left to the one that asks,
/// so that what is said about damage is found out in one place.
struct Ahead {
    /// Stretches nobody has been asked for yet.
    left: VecDeque<Stretch>,
    /// Those that have been, in order, and where the answer comes in.
    asked: VecDeque<Asked>,
    /// The rest of the one that is being used.
    now: std::vec::IntoIter<(usize, Snapshot)>,
    ask: Sender<Request>,
    hands: usize,
    /// What may be on its way at a time.
    aim: usize,
    /// What `now` takes, and what everything takes that is read and not used up.
    held: (Option<Room>, Arc<AtomicUsize>),
    /// How many stretches may be on their way. The first one goes alone: it tells how large they are.
    most: usize,
}

impl Ahead {
    fn new(bytes: &Arc<[u8]>, left: VecDeque<Stretch>, hands: usize, budget: Budget) -> Self {
        let (ask, asked) = unbounded::<Request>();
        let held = Arc::new(AtomicUsize::new(0));
        for _ in 0..hands.min(left.len()) {
            let (bytes, asked, held) = (Arc::clone(bytes), asked.clone(), Arc::clone(&held));
            // They end when nobody can ask any more. If there cannot be one, there is still the one who asks.
            let _ = std::thread::Builder::new().name("omni-reader".into()).spawn(move || {
                let mut learner = Box::<Learner>::default();
                for ((begin, end), answer, wanted) in asked {
                    let room = Room { taken: 0, all: Arc::clone(&held), limit: budget.1 };
                    if let Some(read) = read_stretch(&mut learner, &bytes[..end], begin, room, &wanted) {
                        let _ = answer.send(read);
                    }
                }
            });
        }
        Self {
            left,
            asked: VecDeque::new(),
            now: Vec::new().into_iter(),
            ask,
            hands,
            aim: budget.0,
            held: (None, held),
            most: 1,
        }
    }

    /// The snapshot that begins at `pos`, and where it ends.
    fn next(&mut self, pos: usize) -> Option<(usize, Snapshot)> {
        if let Some(next) = self.now.next() {
            return Some(next);
        }
        self.held.0 = None;
        // Whoever asks has read on from something that was damaged.
        while self.asked.front().is_some_and(|asked| asked.stretch.0 < pos) {
            self.asked.pop_front();
        }
        while self.left.front().is_some_and(|(begin, _)| *begin < pos) {
            self.left.pop_front();
        }
        loop {
            while self.asked.len() < self.most {
                let Some(stretch) = self.left.pop_front() else { break };
                let asked = self.request(stretch)?;
                self.asked.push_back(asked);
            }
            if self.asked.front()?.stretch.0 != pos {
                return None;
            }
            // It stays wanted for as long as somebody waits for it.
            let Asked { stretch, answer, _wanted } = self.asked.pop_front()?;
            match answer.recv().ok()? {
                Read::Whole(read, room) => {
                    self.most = (self.aim / room.taken.max(1)).clamp(1, self.hands + 1);
                    self.held.0 = Some(room);
                    self.now = read.into_iter();
                    return self.now.next();
                }
                Read::Crowded if self.most > 1 => {
                    // They have become larger. The others will be told the same soon, if they were not already: all are
                    // let go, and only half as many are asked for again.
                    self.most /= 2;
                    while let Some(last) = self.asked.pop_back() {
                        self.left.push_front(last.stretch);
                    }
                    self.left.push_front(stretch);
                    // They notice at their next frame.
                    while self.held.1.load(Ordering::Relaxed) > 0 {
                        std::thread::sleep(Duration::from_micros(200));
                    }
                }
                // One frame at a time takes no room.
                Read::Damaged | Read::Crowded => return None,
                Read::TooMuch => {
                    self.left.clear();
                    self.asked.clear();
                    return None;
                }
            }
        }
    }

    fn request(&self, stretch: Stretch) -> Option<Asked> {
        let ((tell, answer), wanted) = (bounded(1), Arc::new(()));
        self.ask.send((stretch, tell, Arc::downgrade(&wanted))).ok()?;
        Some(Asked { stretch, answer, _wanted: wanted })
    }
}

/// All snapshots from `begin` to the end of `bytes`, if nothing at all is wrong with them and there is room.
/// `None` if nobody wants to know any more.
fn read_stretch(learner: &mut Learner, bytes: &[u8], begin: usize, mut room: Room, wanted: &Weak<()>) -> Option<Read> {
    let (mut pos, mut read) = (begin, Vec::with_capacity(KEY_EVERY as usize));
    while pos < bytes.len() {
        if wanted.strong_count() == 0 {
            return None;
        }
        let mut r = Reader::new(&bytes[pos..]);
        let frame = Lying::take(&mut r).map_err(FrameError::from);
        let Ok(snapshot) = frame.and_then(|frame| revive(learner, &frame)) else { return Some(Read::Damaged) };
        if !room.take(&snapshot) {
            return Some(if room.taken > room.limit { Read::TooMuch } else { Read::Crowded });
        }
        pos += r.position();
        read.push((pos, snapshot));
    }
    Some(Read::Whole(read, room))
}

impl Iterator for RecordingReader {
    type Item = Snapshot;

    fn next(&mut self) -> Option<Snapshot> {
        self.next_frame()
    }
}

/// Most bytes a frame of an [`Incoming`] recording may have. A machine with ten thousand programs needs under one.
const MOST_INCOMING: usize = 16 << 20;

/// Reads a recording while it is still being written, from a pipe.
///
/// Damage cannot be stepped over here: whoever writes it is there, and can begin again.
pub struct Incoming<R> {
    inner: R,
    /// What has come and is not used up.
    buf: Vec<u8>,
    learner: Box<Learner>,
    host: HostInfo,
    bytes: u64,
}

/// Why there is no more to be had from an [`Incoming`] recording.
#[derive(Debug)]
pub enum IncomingError {
    /// It ended, between two frames if there was nothing left of one.
    End,
    /// It could not be read.
    Io(io::Error),
    /// It is not a recording, begins with a damaged header, or is of a version that is not sent.
    Header(OpenError),
    /// What came instead of a recording, up to the end of its first line.
    Words(String),
    /// A frame was damaged.
    Frame(FrameError),
}

impl fmt::Display for IncomingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::End => f.write_str("it ended"),
            Self::Io(e) => e.fmt(f),
            Self::Header(e) => e.fmt(f),
            Self::Words(words) if words.is_empty() => f.write_str("it sent something that is no recording"),
            Self::Words(words) => write!(f, "said \"{words}\" instead of sending a recording"),
            Self::Frame(e) => write!(f, "sent a damaged frame: {e}"),
        }
    }
}

impl std::error::Error for IncomingError {}

/// The first line of `bytes` as something that can be shown: no control characters, and not too long.
pub(crate) fn first_line(bytes: &[u8]) -> String {
    let line = bytes.split(|b| *b == b'\n').map(<[u8]>::trim_ascii).find(|line| !line.is_empty()).unwrap_or_default();
    String::from_utf8_lossy(line).chars().filter(|c| !c.is_control()).take(160).collect()
}

impl<R: io::Read> Incoming<R> {
    /// Waits for the header.
    pub fn open(inner: R) -> Result<Self, IncomingError> {
        let mut this = Self { inner, buf: Vec::new(), learner: Box::default(), host: HostInfo::default(), bytes: 0 };
        let start = MAGIC.len() + 1;
        while this.buf.len() < start {
            let more = this.fill();
            // The first wrong letter says enough, but the whole line says why.
            let known = this.buf.len().min(MAGIC.len());
            if this.buf[..known] != MAGIC[..known] {
                while !this.buf.trim_ascii_start().contains(&b'\n') && this.buf.len() < 4096 && this.fill().is_ok() {}
                return Err(IncomingError::Words(first_line(&this.buf)));
            }
            more?;
        }
        if this.buf[MAGIC.len()] != VERSION {
            return Err(IncomingError::Header(OpenError::UnsupportedVersion(this.buf[MAGIC.len()])));
        }
        this.used(start);
        let damaged = |e| IncomingError::Header(OpenError::Header(e));
        loop {
            let mut r = Reader::new(&this.buf);
            match take_frame(&mut r).and_then(|payload| Ok(decode_host(payload)?)) {
                Ok(host) => {
                    let end = r.position();
                    this.host = host;
                    this.used(end);
                    return Ok(this);
                }
                Err(FrameError::Decode(DecodeError::UnexpectedEof)) => this.fill()?,
                Err(e) => return Err(damaged(e)),
            }
        }
    }

    /// Whose recording it is.
    pub const fn host(&self) -> &HostInfo {
        &self.host
    }

    /// Bytes used so far, the header included.
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Waits for the next snapshot.
    pub fn next_frame(&mut self) -> Result<Snapshot, IncomingError> {
        loop {
            let mut r = Reader::new(&self.buf);
            match Lying::take(&mut r) {
                Ok(frame) => {
                    let snapshot = revive(&mut self.learner, &frame).map_err(IncomingError::Frame)?;
                    let end = r.position();
                    self.used(end);
                    return Ok(snapshot);
                }
                Err(DecodeError::UnexpectedEof) => self.fill()?,
                Err(e) => return Err(IncomingError::Frame(e.into())),
            }
        }
    }

    fn used(&mut self, count: usize) {
        self.buf.drain(..count);
        self.bytes += count as u64;
    }

    /// Waits for more bytes.
    fn fill(&mut self) -> Result<(), IncomingError> {
        if self.buf.len() > MOST_INCOMING {
            return Err(IncomingError::Frame(DecodeError::Invalid("frame length").into()));
        }
        let mut chunk = [0; 16 << 10];
        loop {
            match self.inner.read(&mut chunk) {
                Ok(0) => return Err(IncomingError::End),
                Ok(n) => {
                    self.buf.extend_from_slice(&chunk[..n]);
                    return Ok(());
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(IncomingError::Io(e)),
            }
        }
    }
}

/// Encodes a whole session in memory (handy for tests and tooling).
///
/// # Panics
///
/// Never in practice: writing into a `Vec` cannot fail.
pub fn encode_all(host: &HostInfo, snapshots: &[Snapshot]) -> Vec<u8> {
    write_all(RecordingWriter::new(Vec::new(), host), snapshots)
}

/// Encodes a whole session as version 1 did.
///
/// # Panics
///
/// Never in practice: writing into a `Vec` cannot fail.
pub fn encode_first_version(host: &HostInfo, snapshots: &[Snapshot]) -> Vec<u8> {
    write_all(RecordingWriter::first_version(Vec::new(), host), snapshots)
}

fn write_all(writer: io::Result<RecordingWriter<Vec<u8>>>, snapshots: &[Snapshot]) -> Vec<u8> {
    let mut w = writer.expect("writing to a Vec cannot fail");
    for s in snapshots {
        w.write(s).expect("writing to a Vec cannot fail");
    }
    w.into_inner()
}

/// Bytes a single varint-encoded value would take (re-exported for size reports).
pub use codec::uvarint_len;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{quantize_load, quantize_pct};
    use crate::source::Source;
    use crate::synthetic::SyntheticSource;
    use proptest::prelude::*;

    /// Hands out so many bytes at a time.
    struct Dribble<'a>(&'a [u8], usize);

    impl io::Read for Dribble<'_> {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            let n = self.1.min(self.0.len()).min(out.len());
            out[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    #[test]
    fn a_recording_can_be_read_while_it_comes_in_whatever_pieces() {
        let (host, frames) = demo(40);
        let bytes = encode_all(&host, &frames);
        for piece in [1, 7, 1 << 20] {
            let mut incoming = Incoming::open(Dribble(&bytes, piece)).unwrap();
            assert_eq!(incoming.host(), &host);
            for frame in &frames {
                assert_eq!(&incoming.next_frame().unwrap(), frame);
            }
            assert_eq!(incoming.bytes(), bytes.len() as u64);
            assert!(matches!(incoming.next_frame(), Err(IncomingError::End)));
        }
    }

    #[test]
    fn what_is_not_a_recording_is_told_by_its_first_line() {
        let said = |bytes: &[u8]| Incoming::open(Dribble(bytes, 3)).err().unwrap().to_string();
        assert_eq!(said(b"\nzsh: command not found:\x1b[31m omni\nmore"), {
            "said \"zsh: command not found:[31m omni\" instead of sending a recording"
        });
        assert_eq!(said(b"OM"), "it ended");
        let old = [&MAGIC[..], &[DELTAS]].concat();
        assert!(said(&old).contains("version 1"), "nobody sends the old one");
        // A length beyond all measure is refused, not waited for.
        let (host, frames) = demo(1);
        let mut bytes = encode_all(&host, &[]);
        put_uvarint(&mut bytes, u64::MAX >> 8);
        let mut endless = Incoming::open(io::Read::chain(&bytes[..], io::repeat(7))).unwrap();
        assert!(matches!(endless.next_frame(), Err(IncomingError::Frame(_))));
        // So is a frame with one wrong bit.
        let mut bytes = encode_all(&host, &frames);
        *bytes.last_mut().unwrap() ^= 1;
        let mut damaged = Incoming::open(&bytes[..]).unwrap();
        assert!(matches!(damaged.next_frame(), Err(IncomingError::Frame(FrameError::Checksum))));
    }

    fn demo(n: usize) -> (HostInfo, Vec<Snapshot>) {
        let mut s = SyntheticSource::new(11);
        let frames = (0..n).map(|_| s.sample().unwrap()).collect();
        (s.host().clone(), frames)
    }

    type Encode = fn(&HostInfo, &[Snapshot]) -> Vec<u8>;
    /// Both versions: what holds for one has to hold for the other.
    const EITHER: [Encode; 2] = [encode_first_version, encode_all];

    #[test]
    fn roundtrip_is_bit_exact() {
        let (host, frames) = demo(300);
        for (encode, version) in EITHER.into_iter().zip([1, 2]) {
            let mut reader = RecordingReader::new(encode(&host, &frames)).unwrap();
            assert_eq!((reader.host(), reader.version()), (&host, version));
            let decoded: Vec<_> = reader.by_ref().collect();
            assert_eq!(reader.tail(), Some(Tail::Clean));
            assert_eq!(decoded.len(), frames.len());
            for (a, b) in decoded.iter().zip(&frames) {
                assert_eq!(a, b);
            }
        }
    }

    /// The bytes of version 1 are fixed: recordings of it are out there.
    #[test]
    fn the_first_version_is_what_it_was() {
        let (host, frames) = demo(60);
        let bytes = encode_first_version(&host, &frames);
        assert_eq!((bytes.len(), crc32(&bytes)), (22642, 566_375_564));
    }

    /// So are those of version 2: the model on both sides has to be the same, on every machine and in every build.
    #[test]
    fn the_second_version_is_what_it_was() {
        let (host, frames) = demo(60);
        let bytes = encode_all(&host, &frames);
        assert_eq!((bytes.len(), crc32(&bytes)), (6055, 1_654_822_599));
    }

    #[test]
    fn what_is_learnt_takes_a_quarter_of_the_deltas() {
        let (host, frames) = demo(1_300);
        let [deltas, learned] = EITHER.map(|encode| encode(&host, &frames).len());
        assert!(learned * 4 < deltas, "{learned} against {deltas} bytes");
    }

    #[test]
    fn wherever_it_is_cut_every_whole_frame_comes_back() {
        let (host, frames) = demo(12);
        for encode in EITHER {
            let bytes = encode(&host, &frames);
            let ends: Vec<usize> = (0..=frames.len()).map(|n| encode(&host, &frames[..n]).len()).collect();
            for cut in ends[0]..bytes.len() {
                let mut reader = RecordingReader::new(bytes[..cut].to_vec()).unwrap();
                let whole = ends.iter().filter(|&&end| end <= cut).count() - 1;
                let decoded: Vec<_> = reader.by_ref().collect();
                assert_eq!(decoded, frames[..whole], "cut at {cut}");
                let tail = if ends.contains(&cut) { Tail::Clean } else { Tail::Truncated };
                assert_eq!(reader.tail(), Some(tail), "cut at {cut}");
            }
        }
    }

    #[test]
    fn damage_costs_no_more_than_what_is_left_until_the_next_key() {
        let (host, frames) = demo(1_500);
        let bytes = encode_all(&host, &frames);
        let keys = RecordingReader::new(bytes.clone()).unwrap().keys();
        assert_eq!(keys.iter().map(|k| k.frame).collect::<Vec<_>>(), [0, 600, 1200]);
        assert!(keys.iter().all(|k| k.timestamp_ms == frames[k.frame as usize].timestamp_ms));
        // A frame before the second key: its contents, and its length, which hides where the next one starts.
        for (at, xor) in [(keys[1].pos - 40, 0x40), (keys[1].pos - 40, 0xFF), (keys[0].pos + 900, 0x01)] {
            let mut damaged = bytes.clone();
            damaged[at] ^= xor;
            let mut reader = RecordingReader::new(damaged).unwrap();
            let decoded: Vec<_> = reader.by_ref().collect();
            let [hole] = *reader.holes() else { panic!("{:?}", reader.holes()) };
            assert_eq!(reader.tail(), Some(Tail::Clean));
            let before = hole.after as usize;
            assert!(before < 600 && decoded[..before] == frames[..before] && decoded[before..] == frames[600..]);
            let last = before.checked_sub(1).map(|i| frames[i].timestamp_ms);
            assert_eq!(hole.between, (last, frames[600].timestamp_ms));
        }
        // The key itself: what follows cannot be read without it.
        let mut damaged = bytes.clone();
        damaged[keys[1].pos + 30] ^= 1;
        let mut reader = RecordingReader::new(damaged).unwrap();
        assert!(reader.by_ref().eq(frames[..600].iter().chain(&frames[1200..]).cloned()));
        assert_eq!(reader.holes().len(), 1);
        // Everything after the last key, missing.
        let mut reader = RecordingReader::new(bytes[..keys[2].pos + 20].to_vec()).unwrap();
        assert_eq!((reader.by_ref().count(), reader.tail()), (1200, Some(Tail::Truncated)));
    }

    /// All that can be said about a recording that was read to its end.
    fn account(mut reader: RecordingReader) -> (Vec<Snapshot>, Option<Tail>, Vec<Hole>, Option<Damage>) {
        let frames = reader.by_ref().collect();
        (frames, reader.tail(), reader.holes().to_vec(), reader.damage())
    }

    #[test]
    fn whoever_is_in_a_hurry_reads_the_same_whole_or_damaged() {
        let (host, frames) = demo(3_100);
        let bytes = encode_all(&host, &frames);
        let keys = RecordingReader::new(bytes.clone()).unwrap().keys();
        let mut files = vec![bytes.clone(), bytes[..keys[5].pos].to_vec(), bytes[..keys[4].pos + 900].to_vec()];
        // Everywhere a bit can be wrong: in a frame, in a length, in the time of a key, in its mark.
        for at in
            [keys[0].pos + 6, keys[1].pos + 2_000, keys[2].pos - 40, keys[2].pos, keys[3].pos + 7, bytes.len() - 9]
        {
            for xor in [0x01, 0x80, 0xFF] {
                let mut damaged = bytes.clone();
                damaged[at] ^= xor;
                files.push(damaged);
            }
        }
        // Two places at once, and a piece that is missing.
        let mut twice = files[8].clone();
        twice[keys[4].pos + 300] ^= 4;
        files.push(twice);
        files.push([&bytes[..keys[1].pos + 50], &bytes[keys[2].pos - 70..]].concat());
        files.push(encode_first_version(&host, &frames[..700]));
        for (i, file) in files.into_iter().enumerate() {
            let reader = || RecordingReader::new(file.clone()).unwrap();
            assert!(account(reader()) == account(reader().in_a_hurry()), "file {i}");
        }
        // A key that is intact and yet holds nothing, somewhere and at the end.
        for at in [keys[3].pos, bytes.len()] {
            let mut forged = bytes[..at].to_vec();
            put_learned(&mut forged, Some(5), &[]);
            forged.extend_from_slice(&bytes[at..]);
            let reader = || RecordingReader::new(forged.clone()).unwrap();
            let told = account(reader());
            assert!(told.0.len() == frames.len() && told.3.is_some());
            assert!(told == account(reader().in_a_hurry()));
        }
        // After something that is damaged, others go on reading ahead.
        let mut damaged = bytes.clone();
        damaged[keys[1].pos + 2_000] ^= 1;
        let mut reader = RecordingReader::new(damaged).unwrap().in_a_hurry();
        while reader.next_frame().is_some_and(|s| s.timestamp_ms < keys[3].timestamp_ms) {}
        assert!(reader.ahead.as_ref().is_some_and(|ahead| ahead.now.len() == 599));
        // To say it twice changes nothing.
        let mut reader = RecordingReader::new(bytes.clone()).unwrap().in_a_hurry();
        assert!(reader.by_ref().take(100).eq(frames[..100].iter().cloned()));
        assert!(reader.in_a_hurry().eq(frames[100..].iter().cloned()));
        // From the middle on, and after changing one's mind.
        let mut reader = RecordingReader::new(bytes).unwrap();
        reader.seek(Some(keys[1]));
        let mut reader = reader.in_a_hurry();
        assert!(reader.ahead.is_some() && reader.by_ref().take(700).eq(frames[600..1_300].iter().cloned()));
        reader.seek(Some(keys[4]));
        assert!(reader.eq(frames[2_400..].iter().cloned()));
    }

    #[test]
    fn reading_ahead_never_takes_more_room_than_it_may() {
        // First a small machine, then one that is so large that not even one stretch of it would fit.
        let (host, frames) = demo(2);
        let mut large = frames[1].clone();
        let one = large.processes[0].clone();
        large.processes = (0..600).map(|pid| ProcessSample { pid, ..one.clone() }).collect();
        let mut w = RecordingWriter::new(Vec::new(), &host).unwrap();
        for i in 0..1_900 {
            w.write(if i < 600 { &frames[0] } else { &large }).unwrap();
        }
        let mut reader = RecordingReader::new(w.into_inner()).unwrap().with_room_for((200_000, 300_000));
        let held = Arc::clone(&reader.ahead.as_ref().unwrap().held.1);
        let (mut most, mut count) = (0, 0);
        // Nobody keeps room for what is not there, and nobody tries again in vain.
        let given_up = |reader: &RecordingReader| {
            let ahead = reader.ahead.as_ref().unwrap();
            ahead.left.is_empty() && ahead.asked.is_empty()
        };
        while let Some(s) = reader.next_frame() {
            assert!(count <= 1_200 || given_up(&reader));
            assert_eq!(s.processes.len(), if count < 600 { frames[0].processes.len() } else { 600 });
            most = most.max(held.load(Ordering::Relaxed));
            count += 1;
        }
        // Everybody may be a sample beyond it when they notice.
        assert!(count == 1_900 && most <= 300_000 + MOST_HANDS * 1_000, "{count} {most}");
        assert_eq!(reader.tail(), Some(Tail::Clean));
        // Whoever was still at it notices, too.
        let patience = std::time::Instant::now();
        while held.load(Ordering::Relaxed) > 0 && patience.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(held.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_machine_that_grows_is_still_read_ahead_only_by_fewer() {
        let (host, frames) = demo(1);
        let mut large = frames[0].clone();
        let one = large.processes[0].clone();
        large.processes = (0..110).map(|pid| ProcessSample { pid, ..one.clone() }).collect();
        // What is no program takes room as well.
        let mut wide = frames[0].clone();
        wide.cpu.per_core = vec![1.0; 1_120];
        for large in [large, wide] {
            let mut w = RecordingWriter::new(Vec::new(), &host).unwrap();
            for i in 0..5_400 {
                w.write(if i < 600 { &frames[0] } else { &large }).unwrap();
            }
            let mut reader = RecordingReader::new(w.into_inner()).unwrap().with_room_for((200_000, 300_000));
            let held = Arc::clone(&reader.ahead.as_ref().unwrap().held.1);
            let (mut count, mut ahead) = (0, 0);
            while let Some(s) = reader.next_frame() {
                assert!(s == if count < 600 { frames[0].clone() } else { large.clone() });
                assert!(held.load(Ordering::Relaxed) <= 300_000 + MOST_HANDS * 200);
                let there = reader.ahead.as_ref().unwrap();
                ahead += usize::from(there.now.len() > 0);
                if count == 5_000 {
                    assert!(there.held.0.as_ref().unwrap().taken > 60_000, "six hundred of them");
                }
                count += 1;
            }
            assert!(count == 5_400 && ahead > 4_000, "{ahead} of {count} were there before they were wanted");
        }
    }

    #[test]
    fn a_damaged_key_is_not_trusted_and_what_is_lost_is_told() {
        let (host, frames) = demo(1_500);
        let mut bytes = encode_all(&host, &frames);
        let keys = RecordingReader::new(bytes.clone()).unwrap().keys();
        bytes[keys[1].pos + KEY_MARK.len() + 5] ^= 0xFF;
        let mut reader = RecordingReader::new(bytes.clone()).unwrap();
        assert_eq!(
            reader.keys().iter().map(|k| k.timestamp_ms).collect::<Vec<_>>(),
            [keys[0].timestamp_ms, keys[2].timestamp_ms]
        );
        assert_eq!(reader.foresee().unwrap().to_string(), "damaged in 1 place");
        reader.by_ref().for_each(drop);
        assert_eq!(reader.damage().unwrap().to_string(), "damaged in 1 place, 10m 01s without a sample");
        // A damaged length after the last key hides the rest, however much that is.
        let end = encode_all(&host, &frames[..1_300]).len();
        bytes[end] |= 0x80;
        let mut reader = RecordingReader::new(bytes.clone()).unwrap();
        reader.by_ref().for_each(drop);
        let damage = reader.damage().unwrap();
        assert_eq!(damage.unread, (bytes.len() - end) as u64);
        assert_eq!(reader.foresee().unwrap(), Damage { holes: (1, None), ..damage });
        // The first version ends where it is damaged.
        let mut bytes = encode_first_version(&host, &frames[..20]);
        let end = encode_first_version(&host, &frames[..12]).len();
        bytes[end + 9] ^= 1;
        let mut reader = RecordingReader::new(bytes.clone()).unwrap();
        assert_eq!(
            (reader.foresee(), reader.by_ref().count()),
            (Some(Damage { holes: (0, None), unread: (bytes.len() - end) as u64 }), 12)
        );
        assert_eq!(reader.damage().unwrap().unread, (bytes.len() - end) as u64);
        assert!(RecordingReader::new(encode_all(&host, &frames[..3])).unwrap().foresee().is_none());
    }

    #[test]
    fn a_whole_frame_that_is_too_short_is_not_taken_for_the_end() {
        let (host, frames) = demo(3);
        let short = Some(Tail::Corrupt(DecodeError::Invalid("frame shorter than its contents").into()));
        let first = encode_first_version(&host, &frames);
        let mut bytes = encode_first_version(&host, &frames[..2]);
        let payload = take_frame(&mut Reader::new(&first[bytes.len()..])).unwrap();
        // Somebody took care to get the checksum right.
        put_frame(&mut bytes, &payload[..payload.len() - 1]);
        let mut reader = RecordingReader::new(bytes).unwrap();
        assert_eq!((reader.by_ref().count(), reader.tail()), (2, short));
        let (all, before) = (encode_all(&host, &frames), encode_all(&host, &frames[..2]));
        let whole = Lying::take(&mut Reader::new(&all[before.len()..])).unwrap().payload;
        for cut in 0..whole.len() - 1 {
            let mut bytes = before.clone();
            put_learned(&mut bytes, None, &whole[..cut]);
            let mut reader = RecordingReader::new(bytes).unwrap();
            let count = reader.by_ref().count();
            assert!(
                count == 2 && matches!(reader.tail(), Some(Tail::Corrupt(_))),
                "{cut}: {count} {:?}",
                reader.tail()
            );
        }
    }

    #[test]
    fn a_number_that_comes_back_belongs_to_somebody_else() {
        let (host, frames) = demo(4);
        let changes: [fn(&mut ProcessSample); 3] =
            [|p| p.start_time += 9, |p| p.parent = Some(4_242), |p| p.name = "another".into()];
        for change in changes {
            let mut frames = frames.clone();
            // All else stays as it was.
            let mut other = frames[1].processes[3].clone();
            change(&mut other);
            frames[2].processes[3] = other.clone();
            frames[3].processes[3] = other;
            for encode in EITHER {
                assert!(RecordingReader::new(encode(&host, &frames)).unwrap().eq(frames.iter().cloned()));
            }
        }
    }

    #[test]
    fn a_header_with_a_wrong_bit_is_not_believed() {
        let (host, frames) = demo(1);
        for encode in EITHER {
            let (bytes, head) = (encode(&host, &frames), encode(&host, &[]).len());
            for at in 0..head {
                let mut damaged = bytes.clone();
                damaged[at] ^= 0x10;
                assert!(RecordingReader::new(damaged).is_err(), "byte {at} of {head}");
            }
        }
    }

    #[test]
    fn a_file_of_nothing_but_false_keys_is_soon_given_up() {
        let mut bytes = encode_all(&HostInfo::default(), &[]);
        let marks = 100_000;
        for i in 1..=marks {
            // Each claims to reach to the end of the file, which would have to be summed up every time.
            let length = (marks - i) * 17;
            bytes.extend_from_slice(&KEY_MARK);
            bytes.extend_from_slice(&[0; 8]);
            bytes.extend_from_slice(&[length as u8 | 0x80, (length >> 7) as u8 | 0x80, (length >> 14) as u8 | 0x80, 0]);
        }
        bytes.extend_from_slice(&[0; 4]);
        let started = std::time::Instant::now();
        let mut reader = RecordingReader::new(bytes).unwrap();
        assert!(reader.keys().is_empty() && reader.foresee().is_some() && reader.next_frame().is_none());
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }

    #[test]
    fn what_no_reader_would_take_is_not_written() {
        let (host, frames) = demo(2);
        let mut w = RecordingWriter::new(Vec::new(), &host).unwrap();
        w.write(&frames[0]).unwrap();
        let mut long = frames[1].clone();
        long.processes[3].name = "x".repeat(300_000).into();
        assert_eq!(w.write(&long).unwrap_err().kind(), io::ErrorKind::InvalidData);
        let one = frames[1].processes[0].clone();
        let mut many = frames[1].clone();
        many.processes = (0..300_000).map(|pid| ProcessSample { pid, ..one.clone() }).collect();
        let mut w = RecordingWriter::new(Vec::new(), &host).unwrap();
        assert!(w.write(&many).is_err());
        many.processes.truncate(200_000);
        let mut w = RecordingWriter::new(Vec::new(), &host).unwrap();
        w.write(&many).unwrap();
        assert!(RecordingReader::new(w.into_inner()).unwrap().next_frame() == Some(many));
    }

    #[test]
    fn reading_can_begin_at_any_key() {
        let (host, frames) = demo(1_300);
        let mut reader = RecordingReader::new(encode_all(&host, &frames)).unwrap();
        for key in reader.keys().into_iter().rev() {
            reader.seek(Some(key));
            assert!(reader.by_ref().take(3).eq(frames[key.frame as usize..][..3].iter().cloned()));
        }
        reader.seek(None);
        assert_eq!(reader.count(), 1_300);
        // The first version has only its beginning.
        let mut reader = RecordingReader::new(encode_first_version(&host, &frames[..20])).unwrap();
        assert!(reader.keys().is_empty());
        reader.next_frame();
        reader.seek(None);
        assert!(reader.eq(frames[..20].iter().cloned()));
    }

    #[test]
    fn delta_frames_are_small() {
        let (host, frames) = demo(200);
        let bytes = encode_all(&host, &frames);
        let per_frame = bytes.len() / frames.len();
        // ~45 processes, 12 cores, 3 disks, 3 sensors per frame.
        assert!(per_frame < 400, "{per_frame} bytes/frame");
    }

    #[test]
    fn truncated_recording_recovers_intact_frames() {
        let (host, frames) = demo(50);
        let bytes = encode_all(&host, &frames);
        let cut = bytes.len() - 7;
        let mut reader = RecordingReader::new(bytes[..cut].to_vec()).unwrap();
        let n = reader.by_ref().count();
        assert_eq!(n, 49);
        assert_eq!(reader.tail(), Some(Tail::Truncated));
    }

    #[test]
    fn corruption_is_detected() {
        let (host, frames) = demo(20);
        for encode in EITHER {
            let mut bytes = encode(&host, &frames);
            let at = bytes.len() / 2;
            bytes[at] ^= 0x40;
            let mut reader = RecordingReader::new(bytes).unwrap();
            let n = reader.by_ref().count();
            assert!(n < 20);
            assert_eq!(reader.tail(), Some(Tail::Corrupt(FrameError::Checksum)));
        }
    }

    #[test]
    fn rejects_foreign_files() {
        assert!(matches!(RecordingReader::new(b"PK\x03\x04 zip".to_vec()), Err(OpenError::NotARecording)));
        let mut v = MAGIC.to_vec();
        v.push(99);
        assert!(matches!(RecordingReader::new(v), Err(OpenError::UnsupportedVersion(99))));
    }

    fn arb_process() -> impl Strategy<Value = ProcessSample> {
        (
            // Few enough that a number comes back with another program behind it.
            prop_oneof![0u32..8, any::<u32>()],
            proptest::option::of(any::<u32>()),
            "[a-z]{1,6}",
            0u32..400_000,
            any::<u64>(),
            prop_oneof![0u64..3, any::<u64>()],
            0u8..=5,
        )
            .prop_map(|(pid, parent, name, cpu, memory, start_time, state)| ProcessSample {
                pid,
                parent,
                name: name.into(),
                cpu: cpu as f32 / 100.0,
                memory,
                start_time,
                state: ProcState::from_u8(state).unwrap(),
            })
    }

    fn arb_snapshot() -> impl Strategy<Value = Snapshot> {
        (
            any::<u64>(),
            any::<u64>(),
            proptest::collection::vec(0u32..10_001, 0..6),
            proptest::array::uniform3(0u32..100_000),
            proptest::array::uniform4(any::<u64>()),
            proptest::array::uniform4(any::<u64>()),
            proptest::collection::vec(("[a-c]{1,2}", -2_000i32..2_000), 0..3),
            proptest::collection::vec(arb_process(), 0..12),
            any::<u32>(),
        )
            .prop_map(|(ts, up, cores, load, mem, net, sensors, mut processes, collect_us)| {
                processes.sort_by_key(|p| p.pid);
                processes.dedup_by_key(|p| p.pid);
                Snapshot {
                    timestamp_ms: ts,
                    uptime: up,
                    cpu: CpuSample {
                        total: cores.iter().copied().max().unwrap_or(0) as f32 / 100.0,
                        per_core: cores.iter().map(|&q| q as f32 / 100.0).collect(),
                        load: load.map(|q| q as f32 / 100.0),
                    },
                    memory: MemorySample { used: mem[0], total: mem[1], swap_used: mem[2], swap_total: mem[3] },
                    network: NetworkSample { rx_rate: net[0], tx_rate: net[1], rx_total: net[2], tx_total: net[3] },
                    disks: vec![DiskSample { name: "d".into(), mount: "/".into(), used: mem[0], total: mem[1] }],
                    sensors: sensors
                        .into_iter()
                        .map(|(l, t)| SensorSample { label: l.into(), celsius: t as f32 / 10.0 })
                        .collect(),
                    processes,
                    collect_us,
                }
            })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        /// Arbitrary (quantised) sessions survive encode → decode unchanged,
        /// including processes that churn, rename and change parents between frames.
        #[test]
        fn arbitrary_sessions_roundtrip(frames in proptest::collection::vec(arb_snapshot(), 1..8)) {
            let host = HostInfo { hostname: "h".into(), logical_cores: 4, ..HostInfo::default() };
            for encode in EITHER {
                let decoded: Vec<_> = RecordingReader::new(encode(&host, &frames)).unwrap().collect();
                prop_assert_eq!(&decoded, &frames);
            }
        }

        /// However many cores there are: every value a source can give comes back, bit by bit.
        #[test]
        fn very_large_values_come_back_too(values in proptest::collection::vec(0f32..2e6, 1..40)) {
            let mut snapshot = demo(1).1.remove(0);
            snapshot.cpu.load = [values[0]; 3].map(|v| quantize_load(v.into()));
            snapshot.cpu.per_core = values.iter().map(|&v| quantize_pct(v * 5.0)).collect();
            snapshot.cpu.total = quantize_pct(values[0] * 5.0);
            snapshot.processes[0].cpu = quantize_pct(values[0]);
            let bytes = encode_all(&HostInfo::default(), std::slice::from_ref(&snapshot));
            prop_assert_eq!(RecordingReader::new(bytes).unwrap().next_frame(), Some(snapshot));
        }

        /// No byte string makes the decoder panic.
        #[test]
        fn garbage_never_panics(tail in proptest::collection::vec(any::<u8>(), 0..256)) {
            let (host, frames) = demo(2);
            for encode in EITHER {
                let mut bytes = encode(&host, &frames);
                bytes.truncate(40);
                bytes.extend(&tail);
                if let Ok(reader) = RecordingReader::new(bytes) {
                    let _ = reader.count();
                }
            }
        }

        /// Nor does one whose checksum somebody took care to get right.
        #[test]
        fn a_forged_frame_never_panics(payload in proptest::collection::vec(any::<u8>(), 0..400), after in 0usize..3) {
            let (host, frames) = demo(after);
            let mut bytes = encode_all(&host, &frames);
            put_learned(&mut bytes, (after == 0).then_some(1), &payload);
            let mut reader = RecordingReader::new(bytes).unwrap();
            prop_assert!(reader.by_ref().count() <= after + 1);
        }
    }
}
