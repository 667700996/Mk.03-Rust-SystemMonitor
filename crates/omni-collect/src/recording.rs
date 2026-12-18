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
//! Frames are **stateful deltas** against the previous frame, which is where
//! the compression comes from:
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

use crate::model::{
    CpuSample, DiskSample, HostInfo, MemorySample, NetworkSample, ProcState, ProcessSample, SensorSample, Snapshot,
};
use omni_core::codec::{self, DecodeError, Reader, crc32, put_ivarint, put_str, put_uvarint};
use std::collections::HashMap;
use std::fmt;
use std::io::{self, Write};
use std::sync::Arc;

/// File signature.
pub const MAGIC: [u8; 8] = *b"OMNI\x89REC";
/// Current format version.
pub const VERSION: u8 = 1;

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
            self.next_procs.insert(
                p.pid,
                Prev { start_time: p.start_time, parent: p.parent, name, cpu, memory: p.memory },
            );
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
        let same_shape = cores == self.ctx.cores.len();
        let mut per_core = Vec::with_capacity(cores);
        for i in 0..cores {
            let base = if same_shape { i64::from(self.ctx.cores[i]) } else { 0 };
            let q = checked_u32(base, r.ivarint()?, "cpu")?;
            per_core.push(q);
        }
        self.ctx.cores = per_core;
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

/// Streams snapshots into a `.omni` file.
pub struct RecordingWriter<W: Write> {
    inner: W,
    encoder: Encoder,
    payload: Vec<u8>,
    frame: Vec<u8>,
    bytes_written: u64,
    frames: u64,
}

impl<W: Write> RecordingWriter<W> {
    /// Writes the file header.
    pub fn new(mut inner: W, host: &HostInfo) -> io::Result<Self> {
        let mut head = Vec::with_capacity(128);
        head.extend_from_slice(&MAGIC);
        head.push(VERSION);
        let mut payload = Vec::new();
        encode_host(host, &mut payload);
        put_frame(&mut head, &payload);
        inner.write_all(&head)?;
        inner.flush()?;
        Ok(Self {
            inner,
            encoder: Encoder::new(),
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
        self.encoder.encode(snapshot, &mut self.payload);
        self.frame.clear();
        put_frame(&mut self.frame, &self.payload);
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
    /// The final frame was cut short (e.g. the recorder was killed); every
    /// frame before it was recovered.
    Truncated,
    /// A frame failed its checksum or did not decode; reading stopped there.
    Corrupt(FrameError),
}

/// A lazily decoding reader over an in-memory recording.
pub struct RecordingReader {
    bytes: Vec<u8>,
    pos: usize,
    host: HostInfo,
    decoder: Decoder,
    tail: Option<Tail>,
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
            Self::UnsupportedVersion(v) => write!(f, "unsupported recording version {v} (this build reads {VERSION})"),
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
        if version != VERSION {
            return Err(OpenError::UnsupportedVersion(version));
        }
        let mut r = Reader::new(&bytes[MAGIC.len() + 1..]);
        let payload = take_frame(&mut r).map_err(OpenError::Header)?;
        let host = decode_host(payload).map_err(|e| OpenError::Header(e.into()))?;
        let pos = MAGIC.len() + 1 + r.position();
        Ok(Self { bytes, pos, host, decoder: Decoder::new(), tail: None })
    }

    /// The recorded machine.
    pub fn host(&self) -> &HostInfo {
        &self.host
    }

    /// How the stream ended, once iteration has finished.
    pub fn tail(&self) -> Option<Tail> {
        self.tail
    }

    /// Decodes the next frame; `None` at the end (see [`tail`](Self::tail)).
    pub fn next_frame(&mut self) -> Option<Snapshot> {
        if self.tail.is_some() {
            return None;
        }
        if self.pos == self.bytes.len() {
            self.tail = Some(Tail::Clean);
            return None;
        }
        let mut r = Reader::new(&self.bytes[self.pos..]);
        let result = take_frame(&mut r).and_then(|payload| self.decoder.decode(payload).map_err(FrameError::from));
        match result {
            Ok(snapshot) => {
                self.pos += r.position();
                Some(snapshot)
            }
            Err(FrameError::Decode(DecodeError::UnexpectedEof)) => {
                self.tail = Some(Tail::Truncated);
                None
            }
            Err(e) => {
                self.tail = Some(Tail::Corrupt(e));
                None
            }
        }
    }
}

impl Iterator for RecordingReader {
    type Item = Snapshot;

    fn next(&mut self) -> Option<Snapshot> {
        self.next_frame()
    }
}

/// Encodes a whole session in memory (handy for tests and tooling).
///
/// # Panics
///
/// Never in practice: writing into a `Vec` cannot fail.
pub fn encode_all(host: &HostInfo, snapshots: &[Snapshot]) -> Vec<u8> {
    let mut w = RecordingWriter::new(Vec::new(), host).expect("writing to a Vec cannot fail");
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
    use crate::source::Source;
    use crate::synthetic::SyntheticSource;
    use proptest::prelude::*;

    fn demo(n: usize) -> (HostInfo, Vec<Snapshot>) {
        let mut s = SyntheticSource::new(11);
        let frames = (0..n).map(|_| s.sample().unwrap()).collect();
        (s.host().clone(), frames)
    }

    #[test]
    fn roundtrip_is_bit_exact() {
        let (host, frames) = demo(300);
        let bytes = encode_all(&host, &frames);
        let mut reader = RecordingReader::new(bytes).unwrap();
        assert_eq!(reader.host(), &host);
        let decoded: Vec<_> = reader.by_ref().collect();
        assert_eq!(reader.tail(), Some(Tail::Clean));
        assert_eq!(decoded.len(), frames.len());
        for (a, b) in decoded.iter().zip(&frames) {
            assert_eq!(a, b);
        }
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
        let mut bytes = encode_all(&host, &frames);
        let at = bytes.len() / 2;
        bytes[at] ^= 0x40;
        let mut reader = RecordingReader::new(bytes).unwrap();
        let n = reader.by_ref().count();
        assert!(n < 20);
        assert_eq!(reader.tail(), Some(Tail::Corrupt(FrameError::Checksum)));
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
            any::<u32>(),
            proptest::option::of(any::<u32>()),
            "[a-z]{1,6}",
            0u32..400_000,
            any::<u64>(),
            any::<u64>(),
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
            let bytes = encode_all(&host, &frames);
            let decoded: Vec<_> = RecordingReader::new(bytes).unwrap().collect();
            prop_assert_eq!(decoded, frames);
        }

        /// No byte string makes the decoder panic.
        #[test]
        fn garbage_never_panics(tail in proptest::collection::vec(any::<u8>(), 0..256)) {
            let (host, frames) = demo(2);
            let mut bytes = encode_all(&host, &frames);
            bytes.truncate(40);
            bytes.extend(tail);
            if let Ok(reader) = RecordingReader::new(bytes) {
                let _ = reader.count();
            }
        }
    }
}
