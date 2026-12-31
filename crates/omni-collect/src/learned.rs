//! The learnt frame codec of `.omni` version 2.
//!
//! A [`Learner`] is a model of the machine being recorded. It walks over a snapshot field by field, and
//! for every field it has an opinion about what comes next, drawn from what that field, that process and
//! that program did before. An arithmetic coder ([`omni_core::entropy`]) turns the opinions into bits: what
//! was expected costs next to nothing, what surprises is spelled out.
//!
//! Reading and writing are **one function**. `Learner::walk` passes each field through a
//! [`Port`]; a writer's port gives the field back, a reader's port returns the one that was written. The
//! two directions cannot drift apart, because there is only one.
//!
//! With a port that only weighs, the same walk answers a different question: how many bits of news was
//! this moment? That is the *surprise* omni draws under its CPU chart.

use crate::model::{
    CpuSample, DiskSample, MemorySample, NetworkSample, ProcState, ProcessSample, SensorSample, Snapshot,
};
use omni_core::codec::DecodeError;
use omni_core::entropy::{CONTEXTS, Port, Predictor, Scale};
use std::collections::HashMap;
use std::sync::Arc;

/// Memories of the predictor, as a power of two.
const SLOTS: u32 = 18;
/// More of anything than this in one snapshot (processes, or letters in a name) is damage, not data.
const MOST: u64 = 1 << 18;
/// Snapshots until a model knows the machine well enough for its surprise to mean something.
const SCHOOLING: u64 = 60;
/// More names than this, and a model that only weighs starts anew: it lives as long as the program.
const NAMES: usize = 1 << 16;

/// Which weights a decision uses: those of a number, its digits, its low digits, and its sign.
#[derive(Clone, Copy)]
enum Kind {
    Time,
    Uptime,
    Collect,
    Count,
    Core,
    Total,
    Load,
    Memory,
    Net,
    Rate,
    Disk,
    Sensor,
    Alive,
    Grain,
    Still,
    ParentSame,
    CpuSame,
    Cpu,
    MemSame,
    MemBy,
    StateSame,
    State,
    Pid,
    Parent,
    Name,
    Start,
    NewCpu,
    NewMemory,
    Text,
}

impl Kind {
    const ALL: usize = 4 * (Self::Text as usize + 1);

    const fn at(self) -> usize {
        4 * self as usize
    }
}

/// What a machine is made of, apart from its programs.
const PARTS: [&str; 6] = ["the cores", "the load", "memory", "the network", "the disks", "the sensors"];

/// How much news a moment brought.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    /// In all, in bits: what a recording of this moment needs, after all the moments before it.
    pub bits: f32,
    /// How many of them were more than each program and each part of the machine usually brings when it does
    /// something.
    pub more: f32,
    /// Who brought more than they usually do, most first, but no more than three.
    pub from: Vec<Bringer>,
    /// Whether the model knew enough to be surprised.
    pub schooled: bool,
}

/// A program or a part of the machine that did what it usually does not.
#[derive(Clone, Debug, PartialEq)]
pub struct Bringer {
    /// The program, or the part.
    pub name: Arc<str>,
    /// How many bits more than usual.
    pub more: f32,
    /// Whether there never was a program of this name.
    pub new: bool,
}

/// Who cost what, and what they cost as a rule.
#[derive(Debug, Default)]
struct Bill {
    /// By part, then by string.
    now: Vec<f32>,
    /// While they were at it: whoever does the same once an hour has a habit, too.
    usual: Vec<f32>,
}

impl Bill {
    fn charge(&mut self, who: usize, from: u64, to: u64) {
        if to > from {
            if self.now.len() <= who {
                self.now.resize(who + 1, 0.0);
            }
            self.now[who] += (to - from) as f32 / 256.0;
        }
    }
}

/// One process, in whole numbers, with what is remembered about it.
#[derive(Clone, Copy, Debug, Default)]
struct Proc {
    pid: u32,
    /// Plus one; zero is none.
    parent: u64,
    name: u32,
    start: u64,
    cpu: u32,
    memory: u64,
    state: u8,
    /// Its CPU before the last change, and for how many samples it has not changed.
    before: u32,
    still: u8,
    /// The last change of its memory, and for how many samples there was none.
    by: i64,
    settled: u8,
}

/// A snapshot in whole numbers.
#[derive(Clone, Debug, Default)]
struct Cells {
    ts: u64,
    uptime: u64,
    collect: u64,
    cores: Vec<u32>,
    total: u32,
    load: [u32; 3],
    memory: [u64; 4],
    rates: [u64; 2],
    totals: [u64; 2],
    disks: Vec<[u64; 4]>,
    sensors: Vec<(u32, i32)>,
    procs: Vec<Proc>,
    /// How far the clock moved to get here, and how the last changes went.
    step: i64,
    grew: [i64; 2],
    /// Trailing zeros that the memory of every process ends in: it comes in pages.
    grain: u32,
}

/// Hashes what a decision may depend on; `salt` keeps the contexts apart.
#[inline]
fn hash(salt: u32, a: u64, b: u64) -> u32 {
    let x = (a.wrapping_add(1)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (b.wrapping_add(u64::from(salt) << 48)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    ((x ^ x >> 29).wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 32) as u32
}

/// The six contexts of a decision, from pairs of what it may depend on.
#[inline]
fn contexts(kind: Kind, on: [(u64, u64); CONTEXTS]) -> [u32; CONTEXTS] {
    std::array::from_fn(|i| hash((kind as u32) << 3 | i as u32, on[i].0, on[i].1))
}

/// A number's length and its first digits: near enough to compare by.
#[inline]
fn rough(v: u64) -> u64 {
    let length = u64::from(64 - v.leading_zeros());
    if length <= 3 { v } else { length << 2 | (v >> (length - 3) & 3) }
}

fn length(v: u64) -> u64 {
    u64::from(64 - v.leading_zeros())
}

fn delta(now: u64, before: u64) -> i64 {
    now.wrapping_sub(before) as i64
}

fn hundredths(v: f32) -> u32 {
    (f64::from(v) * 100.0).round() as u32
}

/// The learnt model of a machine.
#[derive(Debug)]
pub struct Learner {
    predictor: Predictor,
    last: Cells,
    next: Cells,
    strings: Vec<Arc<str>>,
    ids: HashMap<Arc<str>, u32>,
    /// How many of the strings the other side knows.
    told: usize,
    newest: Proc,
    bill: Bill,
    /// Snapshots since it began.
    lessons: u64,
}

impl Default for Learner {
    fn default() -> Self {
        Self {
            predictor: Predictor::new(SLOTS, Kind::ALL),
            last: Cells::default(),
            next: Cells::default(),
            strings: Vec::new(),
            ids: HashMap::new(),
            told: 0,
            newest: Proc::default(),
            bill: Bill::default(),
            lessons: 0,
        }
    }
}

impl Learner {
    /// Forgets everything, so that the next snapshot can be read without those before it.
    pub fn forget(&mut self) {
        self.predictor.forget();
        self.last = Cells::default();
        self.strings.clear();
        self.ids.clear();
        self.told = 0;
        self.newest = Proc::default();
        self.bill = Bill::default();
        self.lessons = 0;
    }

    /// Learns from `s` and says how much of it was news.
    ///
    /// When it was taken and how long that took is not counted: that is omni's doing, not the machine's.
    pub fn weigh(&mut self, s: &Snapshot) -> News {
        if self.strings.len() > NAMES {
            self.forget();
        }
        self.bill.now.clear();
        let known = self.strings.len();
        if self.write(&mut Scale::default(), s).is_err() {
            self.forget();
            return News::default();
        }
        let Bill { now, usual } = &mut self.bill;
        usual.resize(now.len().max(usual.len()), 0.0);
        let bits = now.iter().sum();
        let (mut from, mut sum) = (Vec::new(), 0.0);
        // A few bits either way are the noise of everything.
        for (who, (&cost, usual)) in now.iter().zip(usual).enumerate().filter(|(_, (cost, _))| **cost >= 8.0) {
            let more = cost - *usual;
            *usual = if *usual == 0.0 { cost } else { *usual + more * 0.1 };
            if more >= 16.0 {
                from.push((who, more));
                sum += more;
            }
        }
        from.sort_by(|a, b| b.1.total_cmp(&a.1));
        from.truncate(3);
        let bringer = |(who, more): (usize, f32)| match who.checked_sub(PARTS.len()) {
            None => Bringer { name: PARTS[who].into(), more, new: false },
            Some(id) => Bringer { name: Arc::clone(&self.strings[id]), more, new: id >= known },
        };
        let from = from.into_iter().map(bringer).collect();
        News { bits, more: sum, from, schooled: self.lessons > SCHOOLING }
    }

    fn id(&mut self, name: &Arc<str>) -> u32 {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }
        let id = self.strings.len() as u32;
        self.strings.push(Arc::clone(name));
        self.ids.insert(Arc::clone(name), id);
        id
    }

    /// Passes `s` through `port` and learns from it.
    ///
    /// # Errors
    ///
    /// If there are more than a quarter of a million processes, or a name has as many letters: a reader would take
    /// that for damage. Nothing more can be written after that, until the model is made to [`forget`](Self::forget).
    pub fn write(&mut self, port: &mut impl Port, s: &Snapshot) -> Result<(), DecodeError> {
        let mut next = std::mem::take(&mut self.next);
        next.ts = s.timestamp_ms;
        next.uptime = s.uptime;
        next.collect = u64::from(s.collect_us);
        next.cores.clear();
        next.cores.extend(s.cpu.per_core.iter().map(|&v| hundredths(v)));
        next.total = hundredths(s.cpu.total);
        next.load = s.cpu.load.map(hundredths);
        next.memory = [s.memory.used, s.memory.swap_used, s.memory.total, s.memory.swap_total];
        next.rates = [s.network.rx_rate, s.network.tx_rate];
        next.totals = [s.network.rx_total, s.network.tx_total];
        next.disks.clear();
        for d in &s.disks {
            let cells = [u64::from(self.id(&d.name)), u64::from(self.id(&d.mount)), d.used, d.total];
            next.disks.push(cells);
        }
        next.sensors.clear();
        for t in &s.sensors {
            let id = self.id(&t.label);
            next.sensors.push((id, (t.celsius * 10.0).round() as i32));
        }
        next.procs.clear();
        for p in &s.processes {
            let name = self.id(&p.name);
            next.procs.push(Proc {
                pid: p.pid,
                parent: p.parent.map_or(0, |pp| u64::from(pp) + 1),
                name,
                start: p.start_time,
                cpu: hundredths(p.cpu),
                memory: p.memory,
                state: p.state as u8,
                ..Proc::default()
            });
        }
        self.walk(port, &mut next)?;
        self.next = std::mem::replace(&mut self.last, next);
        self.lessons += 1;
        Ok(())
    }

    /// Brings the next snapshot back from `port`.
    pub fn read(&mut self, port: &mut impl Port) -> Result<Snapshot, DecodeError> {
        let mut next = Cells::default();
        self.walk(port, &mut next)?;
        let name = |id: u64| self.strings.get(id as usize).cloned().ok_or(DecodeError::Invalid("name"));
        // The nearest there is, also where a single has no room for hundredths any more.
        let share = |q: u32| (f64::from(q) / 100.0) as f32;
        let snapshot = Snapshot {
            timestamp_ms: next.ts,
            uptime: next.uptime,
            cpu: CpuSample {
                per_core: next.cores.iter().map(|&q| share(q)).collect(),
                total: share(next.total),
                load: next.load.map(share),
            },
            memory: MemorySample {
                used: next.memory[0],
                swap_used: next.memory[1],
                total: next.memory[2],
                swap_total: next.memory[3],
            },
            network: NetworkSample {
                rx_rate: next.rates[0],
                tx_rate: next.rates[1],
                rx_total: next.totals[0],
                tx_total: next.totals[1],
            },
            disks: next
                .disks
                .iter()
                .map(|d| Ok(DiskSample { name: name(d[0])?, mount: name(d[1])?, used: d[2], total: d[3] }))
                .collect::<Result<_, DecodeError>>()?,
            sensors: next
                .sensors
                .iter()
                .map(|&(id, tenths)| Ok(SensorSample { label: name(u64::from(id))?, celsius: tenths as f32 / 10.0 }))
                .collect::<Result<_, DecodeError>>()?,
            processes: next
                .procs
                .iter()
                .map(|p| {
                    Ok(ProcessSample {
                        pid: p.pid,
                        parent: match p.parent {
                            0 => None,
                            plus_one => Some(u32::try_from(plus_one - 1).map_err(|_| DecodeError::Invalid("parent"))?),
                        },
                        name: name(u64::from(p.name))?,
                        cpu: share(p.cpu),
                        memory: p.memory,
                        start_time: p.start,
                        state: ProcState::from_u8(p.state).ok_or(DecodeError::Invalid("process state"))?,
                    })
                })
                .collect::<Result<_, DecodeError>>()?,
            collect_us: u32::try_from(next.collect).map_err(|_| DecodeError::Invalid("collection time"))?,
        };
        self.last = next;
        Ok(snapshot)
    }

    // ───────────────────────────────── one field at a time ─────────────────────────────────

    fn number(&mut self, port: &mut impl Port, kind: Kind, v: u64, on: [(u64, u64); CONTEXTS]) -> u64 {
        self.predictor.number(port, v, kind.at(), &contexts(kind, on))
    }

    fn small(
        &mut self,
        port: &mut impl Port,
        kind: Kind,
        v: u32,
        on: [(u64, u64); CONTEXTS],
    ) -> Result<u32, DecodeError> {
        u32::try_from(self.number(port, kind, u64::from(v), on)).map_err(|_| DecodeError::Invalid("value exceeds u32"))
    }

    fn signed(&mut self, port: &mut impl Port, kind: Kind, v: i64, on: [(u64, u64); CONTEXTS]) -> i64 {
        let contexts = contexts(kind, on);
        let size = self.predictor.number(port, v.unsigned_abs(), kind.at(), &contexts);
        if size == 0 {
            return 0;
        }
        let less = self.predictor.code(port, v < 0, kind.at() + 3, &contexts, 1 << 20 | length(size) as u32);
        if less { (size as i64).wrapping_neg() } else { size as i64 }
    }

    fn flag(&mut self, port: &mut impl Port, kind: Kind, v: bool, on: [(u64, u64); CONTEXTS]) -> bool {
        self.predictor.code(port, v, kind.at(), &contexts(kind, on), 0)
    }

    fn count(&mut self, port: &mut impl Port, what: u64, now: usize, before: usize) -> Result<usize, DecodeError> {
        let same = (what, before as u64);
        let n = self.number(port, Kind::Count, now as u64, [same, (what, 1 << 40), same, same, same, same]);
        if n > MOST { Err(DecodeError::Invalid("count")) } else { Ok(n as usize) }
    }

    /// A string by its number; the first time, it is spelled out.
    fn name(&mut self, port: &mut impl Port, id: u32, on: [(u64, u64); CONTEXTS]) -> Result<u32, DecodeError> {
        let id = self.small(port, Kind::Name, (self.told as u32).wrapping_sub(id), on)?;
        let id = (self.told as u32).checked_sub(id).ok_or(DecodeError::Invalid("string"))?;
        if id as usize == self.told {
            let given = self.strings.get(self.told).cloned();
            let given = given.as_deref().map_or(&[][..], str::as_bytes);
            let mut text = Vec::with_capacity(given.len());
            let mut past = 0u64;
            loop {
                // A byte more than one means an end, so the end is a letter like any other.
                let letter = given.get(text.len()).copied();
                let place = text.len().min(20) as u64;
                let on = [
                    (past & 0xFF, 1),
                    (past & 0xFFFF, 2),
                    (past & 0xFF_FFFF, 3),
                    (past & 0xFFFF_FFFF, 4),
                    (past & 0xFF_FFFF_FFFF, 5),
                    (place, 6),
                ];
                let contexts = contexts(Kind::Text, on);
                if self.predictor.code(port, letter.is_none(), Kind::Text.at(), &contexts, 0) {
                    break;
                }
                let letter = letter.unwrap_or(0);
                let mut node = 1u32;
                for i in (0..8).rev() {
                    node = node << 1
                        | u32::from(self.predictor.code(
                            port,
                            letter >> i & 1 == 1,
                            Kind::Text.at() + 1,
                            &contexts,
                            node,
                        ));
                }
                text.push(node as u8);
                past = (past << 8) | (u64::from(node & 255) + 1);
                if text.len() as u64 > MOST || port.broken() {
                    return Err(DecodeError::UnexpectedEof);
                }
            }
            if self.strings.len() == self.told {
                let text: Arc<str> = std::str::from_utf8(&text).map_err(|_| DecodeError::InvalidUtf8)?.into();
                self.ids.insert(Arc::clone(&text), id);
                self.strings.push(text);
            }
            self.told += 1;
        }
        Ok(id)
    }

    // ───────────────────────────────────── the walk ─────────────────────────────────────────

    /// Passes every field of `next` through `port`; a reader finds them filled in afterwards.
    fn walk(&mut self, port: &mut impl Port, next: &mut Cells) -> Result<(), DecodeError> {
        let last = std::mem::take(&mut self.last);
        let done = self.machine(port, next, &last).and_then(|()| self.processes(port, next, &last));
        self.last = last;
        done
    }

    #[allow(clippy::too_many_lines)] // one field after another
    fn machine(&mut self, port: &mut impl Port, next: &mut Cells, last: &Cells) -> Result<(), DecodeError> {
        let none = (0, 0);

        // The clock keeps its pace.
        let step = delta(next.ts, last.ts);
        let pace = step.wrapping_sub(last.step);
        let on = [none, (rough(last.step.unsigned_abs()), 1), none, none, none, none];
        next.step = last.step.wrapping_add(self.signed(port, Kind::Time, pace, on));
        next.ts = last.ts.wrapping_add(next.step as u64);
        // Uptime counts whole seconds: whether this step completes one depends on where in the second we are.
        let due = (next.step as u64).wrapping_add(last.ts % 1000) / 1000;
        let odd = delta(next.uptime, last.uptime.wrapping_add(due));
        next.uptime =
            last.uptime.wrapping_add(due).wrapping_add(self.signed(port, Kind::Uptime, odd, [none; 6]) as u64);
        let on = [none, (rough(last.collect), 1), (length(last.collect), 2), none, none, none];
        next.collect = self.number(port, Kind::Collect, next.collect, on);
        let mut at = port.spent();
        let mut charge =
            |this: &mut Self, part: usize, now: u64| this.bill.charge(part, std::mem::replace(&mut at, now), now);

        // Cores: each like itself a moment ago, and like its neighbour now.
        let n = self.count(port, 0, next.cores.len(), last.cores.len())?;
        next.cores.resize(n, 0);
        let (mut left, mut sum) = (0u64, 0u64);
        for i in 0..n {
            let was = u64::from(last.cores.get(i).copied().unwrap_or(0));
            let average = u64::from(last.total);
            let on = [
                (rough(was), rough(left)),
                (rough(was), 1 << 32),
                (length(was), i as u64),
                (length(left), length(was)),
                (i as u64, 1 << 33),
                (rough(average), length(left)),
            ];
            next.cores[i] = self.small(port, Kind::Core, next.cores[i], on)?;
            left = u64::from(next.cores[i]);
            sum += left;
            if port.broken() {
                return Err(DecodeError::UnexpectedEof);
            }
        }
        // Their mean is the total, give or take a rounding.
        let mean = (sum + n as u64 / 2).checked_div(n as u64).unwrap_or(0);
        let off = self.signed(port, Kind::Total, i64::from(next.total) - mean as i64, [none; 6]);
        next.total = whole(mean as i64, off, "cpu")?;
        charge(self, 0, port.spent());
        let mut moved = 0;
        for i in 0..3 {
            let on = [(i as u64, moved), (i as u64, 9), (moved, 10), none, none, none];
            let by = self.signed(port, Kind::Load, i64::from(next.load[i]) - i64::from(last.load[i]), on);
            next.load[i] = whole(i64::from(last.load[i]), by, "load")?;
            moved = moved * 2 + 1 + u64::from(by != 0);
        }

        charge(self, 1, port.spent());
        for i in 0..4 {
            let was = last.memory[i];
            let by = if i < 2 { last.grew[i] } else { 0 };
            let on = [
                (i as u64, 0),
                (i as u64, 1 + length(by.unsigned_abs())),
                (i as u64, 100 + u64::from(by < 0)),
                (i as u64, by as u64),
                (i as u64, 200 + length(sum)),
                none,
            ];
            let by = self.signed(port, Kind::Memory, delta(next.memory[i], was), on);
            next.memory[i] = was.wrapping_add(by as u64);
            if i < 2 {
                next.grew[i] = by;
            }
        }
        charge(self, 2, port.spent());
        for i in 0..2 {
            let rate = last.rates[i];
            let on = [
                (i as u64, rough(rate)),
                (i as u64, 1 << 20),
                (i as u64, 1 << 21 | length(rate)),
                (length(next.totals[0].wrapping_sub(last.totals[0])) * i as u64, 1 << 22 | i as u64),
                none,
                none,
            ];
            let by = self.signed(port, Kind::Net, delta(next.totals[i], last.totals[i]), on);
            next.totals[i] = last.totals[i].wrapping_add(by as u64);
            // What came in, over the time it took, is the rate.
            let guess = (u128::from(by.unsigned_abs()) * 1000 / u128::from(next.step.unsigned_abs().max(1))) as u64;
            let size = length(guess);
            let on = [(i as u64, size), (0, size), (i as u64, 1 << 20), none, none, none];
            next.rates[i] = guess.wrapping_add(self.signed(port, Kind::Rate, delta(next.rates[i], guess), on) as u64);
        }

        charge(self, 3, port.spent());
        let n = self.count(port, 1, next.disks.len(), last.disks.len())?;
        next.disks.resize(n, [0; 4]);
        for i in 0..n {
            let was = last.disks.get(i).copied().unwrap_or_default();
            #[allow(clippy::needless_range_loop)] // two arrays side by side
            for k in 0..2 {
                let on = [(was[k], k as u64 + 20), (i as u64, k as u64 + 30), none, none, none, none];
                let same = self.flag(port, Kind::Alive, next.disks[i][k] == was[k] && last.disks.len() > i, on);
                next.disks[i][k] =
                    if same { was[k] } else { u64::from(self.name(port, next.disks[i][k] as u32, on)?) };
            }
            #[allow(clippy::needless_range_loop)]
            for k in 2..4 {
                let on = [(i as u64, k as u64), (k as u64, 100), none, none, none, none];
                let by = self.signed(port, Kind::Disk, delta(next.disks[i][k], was[k]), on);
                next.disks[i][k] = was[k].wrapping_add(by as u64);
            }
            if port.broken() {
                return Err(DecodeError::UnexpectedEof);
            }
        }
        charge(self, 4, port.spent());
        let n = self.count(port, 2, next.sensors.len(), last.sensors.len())?;
        next.sensors.resize(n, (0, 0));
        let mut moved = 0;
        for i in 0..n {
            let was = last.sensors.get(i).copied().unwrap_or_default();
            let on = [(u64::from(was.0), 40), (i as u64, 41), none, none, none, none];
            let same = self.flag(port, Kind::Alive, next.sensors[i].0 == was.0 && last.sensors.len() > i, on);
            next.sensors[i].0 = if same { was.0 } else { self.name(port, next.sensors[i].0, on)? };
            let on = [(i as u64, moved), (i as u64, 50), (moved, 51), none, none, none];
            let by = self.signed(port, Kind::Sensor, i64::from(next.sensors[i].1) - i64::from(was.1), on);
            next.sensors[i].1 =
                i32::try_from(i64::from(was.1).saturating_add(by)).map_err(|_| DecodeError::Invalid("temperature"))?;
            moved = length(by.unsigned_abs()) * 2 + u64::from(by < 0);
            if port.broken() {
                return Err(DecodeError::UnexpectedEof);
            }
        }
        charge(self, 5, port.spent());
        Ok(())
    }

    fn processes(&mut self, port: &mut impl Port, next: &mut Cells, last: &Cells) -> Result<(), DecodeError> {
        let grain = next.procs.iter().map(|p| p.memory.trailing_zeros()).min().unwrap_or(0).min(20);
        let grain = self.small(port, Kind::Grain, grain, [(u64::from(last.grain), 0); CONTEXTS])?;
        next.grain = grain.min(63);
        let grain = next.grain.min(last.grain);
        // Who is still there, and who is new? (A reader has nobody yet, and is told.)
        let mut given = std::mem::take(&mut next.procs).into_iter().peekable();
        let mut fresh = Vec::new();
        let mut trail = Trail::default();
        let mut out = Vec::with_capacity(last.procs.len() + 8);
        for was in &last.procs {
            while let Some(p) = given.next_if(|p| p.pid < was.pid) {
                fresh.push(p);
            }
            let now = given.next_if(|p| p.pid == was.pid && p.start == was.start && p.name == was.name);
            let on = [
                (1, u64::from(was.name)),
                (2, u64::from(trail.gone)),
                (3, length(was.start)),
                (4, u64::from(was.still.min(3))),
                (5, 0),
                (6, u64::from(was.pid)),
            ];
            let at = port.spent();
            let here = self.flag(port, Kind::Alive, now.is_some(), on);
            trail.gone = trail.gone << 1 & 7 | u8::from(!here);
            if here {
                out.push(self.survivor(port, was, now.unwrap_or(*was), grain, &mut trail)?);
            }
            self.bill.charge(PARTS.len() + was.name as usize, at, port.spent());
            if port.broken() {
                return Err(DecodeError::UnexpectedEof);
            }
        }
        fresh.extend(given);
        let n = self.count(port, 3, fresh.len(), 0)?;
        if (out.len() + n) as u64 > MOST {
            return Err(DecodeError::Invalid("count"));
        }
        let first = last.procs.is_empty();
        for i in 0..n {
            let at = port.spent();
            let p = self.newcomer(port, fresh.get(i).copied().unwrap_or_default(), next.ts, next.grain, first)?;
            self.bill.charge(PARTS.len() + p.name as usize, at, port.spent());
            out.push(p);
            if port.broken() {
                return Err(DecodeError::UnexpectedEof);
            }
        }
        if n > 0 {
            out.sort_by_key(|p| p.pid);
        }
        next.procs = out;
        Ok(())
    }

    fn survivor(
        &mut self,
        port: &mut impl Port,
        was: &Proc,
        now: Proc,
        grain: u32,
        trail: &mut Trail,
    ) -> Result<Proc, DecodeError> {
        let (pid, name) = (u64::from(was.pid), u64::from(was.name));
        let (cpu, before, still) = (u64::from(was.cpu), u64::from(was.before), u64::from(was.still));
        let quiet = u64::from(cpu == 0);
        let mut p =
            Proc { still: was.still.saturating_add(1).min(20), settled: was.settled.saturating_add(1).min(15), ..*was };

        // Most programs sleep through most samples.
        let same = |p: &Proc| (p.cpu, p.memory, p.state, p.parent);
        let nothing = same(&now) == same(was);
        let on = [
            (still << 1 | quiet, u64::from(trail.cpu & 3)),
            (name, still.min(4) << 4 | u64::from(was.settled)),
            (pid, 1 << 40),
            (u64::from(trail.cpu), quiet),
            (length(cpu) << 8 | length(before), still.min(3)),
            (pid, 1 << 41 | still.min(7)),
        ];
        if self.flag(port, Kind::Still, nothing, on) {
            trail.cpu <<= 1;
            trail.memory <<= 1;
            return Ok(p);
        }
        // An orphan gets another parent, and orphans of one family get the same.
        let on = [(name, 0), (u64::from(trail.orphaned), 1), (was.parent, 2), (0, 3), (0, 4), (0, 5)];
        let same = self.flag(port, Kind::ParentSame, now.parent == was.parent, on);
        trail.orphaned = trail.orphaned << 1 & 7 | u8::from(!same);
        if !same {
            p.parent = self.number(port, Kind::Parent, now.parent, on);
        }
        let on = [
            (still << 1 | quiet, u64::from(trail.cpu & 3)),
            (name, still.min(4)),
            (pid, 1 << 40),
            (u64::from(trail.cpu), quiet),
            (length(cpu) << 8 | length(before), still.min(3)),
            (pid, 1 << 41 | still.min(7)),
        ];
        let same = self.flag(port, Kind::CpuSame, now.cpu == was.cpu, on);
        trail.cpu = trail.cpu << 1 | u8::from(!same);
        if !same {
            let on = [
                (rough(cpu), 1 << 20),
                (rough(cpu), rough(before)),
                (name, 1 << 21),
                (pid, 1 << 22),
                (name, length(cpu)),
                (0, 1 << 23),
            ];
            p.cpu = self.small(port, Kind::Cpu, now.cpu, on)?;
            p.before = was.cpu;
            p.still = 0;
        }

        let busy = length(u64::from(p.cpu));
        let settled = u64::from(was.settled);
        let on = [
            (busy, settled << 1 | u64::from(same)),
            (name, u64::from(busy > 0)),
            (pid, 1 << 40 | u64::from(same)),
            (u64::from(trail.memory & 7), settled.min(3) << 1 | u64::from(busy > 0)),
            (length(was.by.unsigned_abs()), settled),
            (pid, busy),
        ];
        let same = self.flag(port, Kind::MemSame, now.memory == was.memory, on);
        trail.memory = trail.memory << 1 | u8::from(!same);
        if !same {
            let (by, sign) = (length(was.by.unsigned_abs()), u64::from(was.by < 0));
            let on = [
                (by, sign),
                (name, 1 << 20),
                (pid, 1 << 21),
                (busy, 1 << 22 | sign),
                (0, 1 << 23),
                (was.by as u64, 1 << 24),
            ];
            p.by = self.signed(port, Kind::MemBy, delta(now.memory, was.memory) >> grain, on).wrapping_shl(grain);
            p.memory = was.memory.wrapping_add(p.by as u64);
            p.settled = 0;
        }

        let state = u64::from(was.state);
        let on = [
            (state, busy),
            (state, name << 8 | 1),
            (state, pid << 8 | 2),
            (state, 1 << 41),
            (state, 1 << 42 | u64::from(trail.state)),
            (state, 1 << 43 | busy.min(1)),
        ];
        if !self.flag(port, Kind::StateSame, now.state == was.state, on) {
            let state = self.small(port, Kind::State, u32::from(now.state), on)?;
            p.state = state.try_into().map_err(|_| DecodeError::Invalid("process state"))?;
        }
        trail.state = p.state;
        Ok(p)
    }

    fn newcomer(
        &mut self,
        port: &mut impl Port,
        p: Proc,
        ts: u64,
        grain: u32,
        first: bool,
    ) -> Result<Proc, DecodeError> {
        let near = self.newest;
        let (first, parent) = (u64::from(first), near.parent);
        let on = [(first, 0), (first, 1), (first, 2), (first, 3), (first, 4), (first, 5)];
        let pid = self.signed(port, Kind::Pid, i64::from(p.pid) - i64::from(near.pid), on);
        let pid = whole(i64::from(near.pid), pid, "pid")?;
        let on = [(first, 0), (parent, 1), (u64::from(near.name), 2), (first, 3), (parent, 4), (first, 5)];
        let from = self.number(port, Kind::Parent, p.parent, on);
        let on = [(first, 0), (from, 1), (u64::from(near.name), 2), (first, 3), (from, 4), (first, 5)];
        let name = self.name(port, p.name, on)?;
        let known = u64::from(name);
        let base = if first == 1 { near.start } else { ts / 1000 };
        let on = [(first, 0), (known, 1), (first, 2), (first, 3), (first, 4), (first, 5)];
        let start = base.wrapping_add(self.signed(port, Kind::Start, delta(p.start, base), on) as u64);
        let on = [(first, 0), (known, 1), (known, 2), (first, 3), (from, 4), (first, 5)];
        let cpu = self.small(port, Kind::NewCpu, p.cpu, on)?;
        let memory = self.number(port, Kind::NewMemory, p.memory >> grain, on).wrapping_shl(grain);
        let on = [(length(u64::from(cpu)), 0), (known, 1), (0, 2), (0, 3), (0, 4), (0, 5)];
        let state = self.small(port, Kind::State, u32::from(p.state), on)?;
        let state = state.try_into().map_err(|_| DecodeError::Invalid("process state"))?;
        self.newest = Proc { pid, parent: from, name, start, cpu, memory, state, ..Proc::default() };
        Ok(self.newest)
    }
}

/// What the processes before this one, in the same snapshot, did.
#[derive(Default)]
struct Trail {
    gone: u8,
    orphaned: u8,
    cpu: u8,
    memory: u8,
    state: u8,
}

fn whole(base: i64, by: i64, what: &'static str) -> Result<u32, DecodeError> {
    base.checked_add(by).and_then(|v| u32::try_from(v).ok()).ok_or(DecodeError::Invalid(what))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Source, SyntheticSource};
    use omni_core::entropy::{BitReader, BitWriter};

    fn program(pid: u32, name: &str, memory: u64) -> ProcessSample {
        ProcessSample {
            pid,
            parent: Some(1),
            name: name.into(),
            cpu: 0.0,
            memory,
            start_time: 9,
            state: ProcState::Sleeping,
        }
    }

    #[test]
    fn pages_may_grow_and_shrink() {
        let (mut there, mut back) = (Learner::default(), Learner::default());
        for memory in [4_097, 8_192, 1 << 20, (1 << 20) + 1, 0, 0, u64::MAX, 1 << 40, 12_288, 1 << 63] {
            let processes = vec![program(3, "a", memory), program(4, "b", memory / 2), program(5, "c", 1 << 14)];
            let s = Snapshot { processes, ..Snapshot::default() };
            let mut bytes = Vec::new();
            let mut writer = BitWriter::new(&mut bytes);
            there.write(&mut writer, &s).unwrap();
            writer.finish();
            assert_eq!(back.read(&mut BitReader::new(&bytes)), Ok(s));
        }
    }

    #[test]
    fn no_hundredth_is_lost_on_the_way() {
        assert!((0..=13_107_200).step_by(7).all(|q| hundredths(q as f32 / 100.0) == q), "up to 131,072 %");
    }

    #[test]
    fn what_it_weighs_is_what_a_recording_takes() {
        let mut source = SyntheticSource::new(5);
        let (mut scale, mut writer) = (Learner::default(), Learner::default());
        let (mut weighed, mut written) = (0.0, 0);
        for i in 0..400 {
            let s = source.sample().unwrap();
            let mut bytes = Vec::new();
            let mut port = BitWriter::new(&mut bytes);
            writer.write(&mut port, &s).unwrap();
            port.finish();
            let news = scale.weigh(&s);
            assert_eq!(news.schooled, i >= SCHOOLING, "{i}");
            weighed += news.bits / 8.0;
            written += bytes.len();
        }
        // The clock and how long it took to look are left out, and a frame ends with a whole byte.
        let share = weighed / written as f32;
        assert!((0.9..1.0).contains(&share), "{share}");
    }

    #[test]
    fn names_without_end_do_not_fill_the_memory() {
        let mut learner = Learner::default();
        let mut schooled = 0;
        for i in 0..200u32 {
            let processes = (0..1_000).map(|n| program(n + 1, &format!("{i} {n}"), 4_096)).collect();
            schooled += u32::from(learner.weigh(&Snapshot { processes, ..Snapshot::default() }).schooled);
            assert!(learner.strings.len() <= NAMES + 1_000);
        }
        assert!(schooled < 100, "it goes back to school: {schooled}");
    }
}
