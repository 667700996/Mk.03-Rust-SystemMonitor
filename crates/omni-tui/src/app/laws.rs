//! Laws the user has laid down, and how the machine keeps them.
//!
//! [`omni_core::law`] knows sentences and numbers but no machine. Here every name in a law is
//! tied to a reading of the [`Snapshot`], and every verdict is filed under the sequence number of
//! its sample, so that a law can be laid over the past the moment it is written, and
//! travels in time with everything else.

use super::history::{DOTS, History};
use super::without::{Gone, Program};
use omni_collect::model::MemorySample;
use omni_collect::{ProcessSample, Snapshot};
use omni_core::fmt::Bytes;
use omni_core::law::{Blank, Fit, Formula, Judgement, Law, Monitor, Operator, Scale, Term, Unit, Verdict, Witness};
use omni_core::pyramid::Merge;
use omni_core::{Pyramid, Ring};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::Arc;

/// Breaks that are remembered per law while it is watched live. A report remembers them all.
const MOST_BREAKS: usize = 256;
/// Most work a look at the open verdicts may be, in verdicts times parts of the law: some 20 ms. A law about the
/// next hours may have more of them; its breaks are then told when they are due.
const MOST_WORK: usize = 50_000;

/// The names that stand for the whole machine.
const MACHINE: [&str; 9] = ["cpu", "core", "mem", "swap", "rx", "tx", "temp", "load", "procs"];

/// What a program's name can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Facet {
    Cpu,
    Memory,
    Count,
}

/// A name in a law, tied to what it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Reading {
    Cpu,
    Core,
    Memory,
    Swap,
    Received,
    Sent,
    Temperature,
    Load,
    Processes,
    /// Every process of this name, or whose name begins like this.
    Program {
        name: String,
        begins: bool,
        facet: Facet,
    },
}

impl Reading {
    pub(super) fn of(name: &str) -> Self {
        match name {
            "cpu" => Self::Cpu,
            "core" => Self::Core,
            "mem" => Self::Memory,
            "swap" => Self::Swap,
            "rx" => Self::Received,
            "tx" => Self::Sent,
            "temp" => Self::Temperature,
            "load" => Self::Load,
            "procs" => Self::Processes,
            program => {
                let (program, facet) = [(".mem", Facet::Memory), (".count", Facet::Count), (".cpu", Facet::Cpu)]
                    .into_iter()
                    .find_map(|(suffix, facet)| Some((program.strip_suffix(suffix)?, facet)))
                    .unwrap_or((program, Facet::Cpu));
                let prefix = program.strip_suffix('*');
                Self::Program { name: prefix.unwrap_or(program).to_owned(), begins: prefix.is_some(), facet }
            }
        }
    }

    /// The value in `s`, and whether there was anything to read.
    pub(super) fn read(&self, s: &Snapshot) -> (f64, bool) {
        let whole = |v: f64| (v, true);
        match self {
            Self::Cpu => whole(f64::from(s.cpu.total)),
            Self::Core => whole(s.cpu.per_core.iter().copied().reduce(f32::max).map_or(f64::NAN, f64::from)),
            Self::Memory => whole(s.memory.used_pct()),
            Self::Swap => whole(s.memory.swap_pct()),
            Self::Received => whole(s.network.rx_rate as f64),
            Self::Sent => whole(s.network.tx_rate as f64),
            Self::Temperature => whole(s.max_temperature().map_or(f64::NAN, f64::from)),
            Self::Load => whole(f64::from(s.cpu.load[0])),
            Self::Processes => whole(s.processes.len() as f64),
            Self::Program { .. } => self.programs(s.processes.iter()),
        }
    }

    /// Whether it is about programs called `other`.
    pub(super) fn names(&self, other: &str) -> bool {
        match self {
            Self::Program { name, begins, .. } => other == name || *begins && other.starts_with(name.as_str()),
            _ => false,
        }
    }

    /// The value of a program's reading if there are these `processes`, and whether it is one of them.
    fn programs<'a>(&self, processes: impl Iterator<Item = &'a ProcessSample>) -> (f64, bool) {
        processes.filter(|p| self.names(&p.name)).fold((0.0, false), |(sum, _), p| {
            let value = match self {
                Self::Program { facet: Facet::Memory, .. } => p.memory as f64,
                Self::Program { facet: Facet::Count, .. } => 1.0,
                _ => f64::from(p.cpu),
            };
            (sum + value, true)
        })
    }

    /// Between which two values it lay in `s` if `gone` is taken away.
    fn between(&self, s: &Snapshot, gone: &Gone) -> [f64; 2] {
        match self {
            Self::Cpu => gone.total(s),
            Self::Core => gone.busiest(s),
            Self::Memory => gone.memory(s).map(|used| MemorySample { used, ..s.memory }.used_pct()),
            // Traffic ends with the program, but swap, heat and the load average outlast it.
            Self::Received | Self::Sent => gone.traffic(self.read(s).0),
            Self::Swap | Self::Temperature | Self::Load => gone.lasting(self.read(s).0),
            Self::Processes => [(s.processes.len() - gone.count()) as f64; 2],
            Self::Program { facet, .. } => {
                let (left, some) = self.programs(s.processes.iter().filter(|p| !gone.has(p.pid)));
                if *facet == Facet::Cpu && some { gone.others(left, |other| self.names(other)) } else { [left; 2] }
            }
        }
    }

    /// What it counts.
    pub(super) const fn kind(&self) -> Kind {
        match self {
            Self::Cpu | Self::Core | Self::Memory | Self::Swap | Self::Program { facet: Facet::Cpu, .. } => {
                Kind::Percent
            }
            Self::Received | Self::Sent => Kind::Rate,
            Self::Program { facet: Facet::Memory, .. } => Kind::Bytes,
            Self::Temperature => Kind::Degrees,
            Self::Load | Self::Processes | Self::Program { facet: Facet::Count, .. } => Kind::Count,
        }
    }

    const fn in_bytes(&self) -> bool {
        matches!(self.kind(), Kind::Rate | Kind::Bytes)
    }
}

/// What a side of a comparison counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// A plain number, or something computed: it can be held against anything.
    Any,
    Percent,
    Bytes,
    Rate,
    Degrees,
    Count,
}

impl Kind {
    const fn words(self) -> &'static str {
        match self {
            Self::Any => "a number",
            Self::Percent => "a percentage",
            Self::Bytes => "an amount of memory",
            Self::Rate => "bytes per second",
            Self::Degrees => "a temperature in °C",
            Self::Count => "a count",
        }
    }

    fn of(term: &Term, readings: &[Reading]) -> Result<Self, (Self, Self)> {
        Ok(match term {
            Term::Number(n) => match n.unit {
                Unit::One => Self::Any,
                Unit::Percent => Self::Percent,
                Unit::Bytes(_) => Self::Bytes,
                Unit::BytesPerSecond(_) => Self::Rate,
            },
            Term::Signal(i) => readings[*i].kind(),
            Term::Window(_, inner, _) => Self::of(inner, readings)?,
            Term::Binary(a, Operator::Plus | Operator::Minus, b) => Self::both(a, b, readings)?,
            Term::Binary(a, _, b) => {
                Self::of(a, readings)?;
                Self::of(b, readings)?;
                Self::Any
            }
        })
    }

    /// The kind that two terms share, or the two that do not go together.
    fn both(a: &Term, b: &Term, readings: &[Reading]) -> Result<Self, (Self, Self)> {
        let constant = |t: &Term| matches!(t, Term::Number(_));
        match (Self::of(a, readings)?, Self::of(b, readings)?) {
            (x, y) if x == y => Ok(x),
            (Self::Any, x) | (x, Self::Any) => Ok(x),
            // "rx < 10MB" can only mean one thing.
            (Self::Rate, Self::Bytes) if constant(b) => Ok(Self::Rate),
            (Self::Bytes, Self::Rate) if constant(a) => Ok(Self::Rate),
            other => Err(other),
        }
    }

    fn check(formula: &Formula, readings: &[Reading]) -> Result<(), (Self, Self)> {
        match formula {
            Formula::Compare(a, _, b) => Self::both(a, b, readings).map(|_| ()),
            Formula::Not(a) | Formula::Timed(a, ..) => Self::check(a, readings),
            Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => {
                Self::check(a, readings)?;
                Self::check(b, readings)
            }
        }
    }
}

/// Reads a law about this machine: its readings must be held against their own kind.
pub fn read(text: &str) -> Result<Law, String> {
    let law = Law::parse(text).map_err(|e| e.to_string())?;
    if let Some(place) = law.places().iter().flatten().next() {
        return Err(format!("@{place}: machines can be named where several are shown, see --machine"));
    }
    check(law)
}

fn check(law: Law) -> Result<Law, String> {
    let readings: Vec<Reading> = law.signals().iter().map(|s| Reading::of(s)).collect();
    match Kind::check(law.formula(), &readings) {
        Ok(()) => Ok(law),
        Err((a, b)) => Err(format!("this holds {} against {}", a.words(), b.words())),
    }
}

/// Reads a law about one or several of the machines called `names`, and says whose every one of its readings is.
/// None of them say so if it is a law for each of the machines.
pub fn read_among(text: &str, names: &[Arc<str>]) -> Result<(Law, Vec<usize>), String> {
    let law = Law::parse(text).map_err(|e| e.to_string())?;
    if law.places().iter().all(Option::is_none) {
        return check(law).map(|law| (law, Vec::new()));
    }
    let whose = law.places().iter().enumerate().map(|(i, place)| {
        let Some(place) = place else {
            let (signal, name) = (as_written(&law, i), names.first().map_or("name", |n| &**n));
            return Err(format!("whose {signal}? say {signal}@{name}"));
        };
        let known = names.iter().position(|name| **name == **place);
        known.ok_or_else(|| format!("there is no machine called {place}: there are {}", names.join(", ")))
    });
    let whose = whose.collect::<Result<Vec<usize>, String>>()?;
    Ok((check(law)?, whose))
}

/// Reading `i` of `law`, as a law names it: in quotes if it needs them, and with its machine.
pub(super) fn as_written(law: &Law, i: usize) -> String {
    let name = &law.signals()[i];
    let plain = Law::parse(&format!("{name} < 1")).is_ok_and(|law| law.signals() == [name.as_str()]);
    let name = if plain { name.clone() } else { format!("\"{name}\"") };
    law.places()[i].as_ref().map_or(name.clone(), |place| format!("{name}@{place}"))
}

/// Accepts a law of this machine without a `?`.
pub fn law_text(text: &str) -> Result<String, String> {
    read(text).map(|_| text.to_owned())
}

/// Whether `law` was broken in `samples`, or could not be saved any more at their end.
#[must_use]
pub fn is_broken<'a>(law: &Law, samples: impl Iterator<Item = &'a Snapshot>) -> bool {
    let readings: Vec<Reading> = law.signals().iter().map(|s| Reading::of(s)).collect();
    let (mut monitor, mut judged) = (law.monitor(), Vec::new());
    for s in samples {
        let values: Vec<f64> = readings.iter().map(|r| r.read(s).0).collect();
        monitor.push(s.timestamp_ms, &values, &mut judged);
    }
    judged.iter().any(|j| !j.verdict.holds) || monitor.pending().iter().any(|(best, _)| !best.verdict.holds)
}

/// Accepts what can become a law of this machine: one that is complete, or one with a `?`.
pub fn statement(text: &str) -> Result<String, String> {
    match Blank::parse(text) {
        Ok(_) => Ok(text.to_owned()),
        Err(e) if text.contains('?') => Err(e.to_string()),
        // Whether there is such a machine is not known yet.
        Err(_) => match Law::parse(text) {
            Ok(law) if law.places().iter().any(Option::is_some) => check(law).map(|_| text.to_owned()),
            _ => read(text).map(|_| text.to_owned()),
        },
    }
}

/// How a law asks for the CPU of the program called `name`, or for its `memory`, if it can: in quotes unless it reads
/// as itself, and by its full name if the short one means something else.
#[must_use]
pub fn name_in_law(name: &str, memory: bool) -> Option<String> {
    // One law is one line of text.
    if name.contains(char::is_control) {
        return None;
    }
    let facet = if memory { Facet::Memory } else { Facet::Cpu };
    let reads = |text: &str| Reading::of(text) == Reading::Program { name: name.to_owned(), begins: false, facet };
    let full = if reads(name) { name.to_owned() } else { format!("{name}.{}", if memory { "mem" } else { "cpu" }) };
    let plain = Law::parse(&format!("{full} < 1")).is_ok_and(|law| *law.signals() == [full.as_str()]);
    let text = if plain { full.clone() } else { format!("\"{full}\"") };
    (reads(&full) && Law::parse(&format!("{text} < 1")).is_ok_and(|law| *law.signals() == [full.as_str()]))
        .then_some(text)
}

/// Fills in the `?` of a law with the tightest value that `past` has kept. The error says why there is none.
pub fn fill<'a>(text: &str, past: impl Iterator<Item = &'a Snapshot>) -> Result<Law, String> {
    let blank = Blank::parse(text).map_err(|e| e.to_string())?;
    let readings: Vec<Reading> = blank.signals().iter().map(|s| Reading::of(s)).collect();
    let words = |(a, b): (Kind, Kind)| format!("this holds {} against {}", a.words(), b.words());
    let scale = match blank.beside().map(|term| Kind::of(term, &readings)).transpose().map_err(words)? {
        None => Scale::Time,
        Some(Kind::Bytes) => Scale::Bytes,
        Some(Kind::Rate) => Scale::Rate,
        Some(_) => Scale::Plain,
    };
    // The rest of the law can be wrong about its readings, too.
    read(blank.fill(&scale.write(0)).map_err(|e| e.to_string())?.text())?;
    let (mut times, mut values) = (Vec::new(), Vec::new());
    for s in past {
        times.push(s.timestamp_ms);
        values.extend(readings.iter().map(|r| r.read(s).0));
    }
    let (mut judged, mut tested) = (Vec::new(), false);
    let fit = blank.tightest(scale, |law| {
        let mut monitor = law.monitor();
        for (i, time) in times.iter().enumerate() {
            judged.clear();
            monitor.push(*time, &values[i * readings.len()..][..readings.len()], &mut judged);
            tested |= judged.iter().any(|j| j.tested);
            if judged.iter().any(|j| !j.verdict.holds) {
                return false;
            }
        }
        // One that is still open speaks against the law only if it is lost already.
        monitor.pending().iter().all(|(best, _)| best.verdict.holds)
    });
    match fit {
        Fit::Found(law) => Ok(law),
        Fit::Always if tested => Err("whatever stands there, this was kept".to_owned()),
        Fit::Always => Err("nothing seen so far puts this to the test".to_owned()),
        Fit::Never => Err("whatever stands there, this was broken".to_owned()),
    }
}

/// How a law stands at one sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    /// It held, by this much.
    Kept(f64),
    /// It said nothing about this moment: its condition was not met.
    Idle,
    /// It is not decided yet.
    Open,
    /// It did not hold, by this much.
    Broken(f64),
}

impl Merge for Standing {
    fn merge(&mut self, newer: &Self) {
        *self = self.graver(*newer);
    }
}

impl Standing {
    /// The one that calls for more attention; of two that held, the one with less to spare.
    #[must_use]
    pub fn graver(self, other: Self) -> Self {
        let grave = |s: &Self| match s {
            Self::Idle => 0,
            Self::Kept(_) => 1,
            Self::Open => 2,
            Self::Broken(_) => 3,
        };
        match (self, other) {
            (Self::Kept(a), Self::Kept(b)) => Self::Kept(a.min(b)),
            _ if grave(&other) > grave(&self) => other,
            _ => self,
        }
    }

    fn of(j: &Judgement) -> Self {
        match (j.verdict.holds, j.tested) {
            (true, true) => Self::Kept(j.verdict.margin),
            (true, false) => Self::Idle,
            (false, _) => Self::Broken(-j.verdict.margin),
        }
    }
}

/// An unbroken run of samples at which a law did not hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Break {
    /// Sequence number of its first sample.
    pub seq: u64,
    /// Time of its first sample.
    pub time: u64,
    /// How many samples it lasted.
    pub samples: u64,
    /// The worst verdict in it.
    pub worst: Verdict,
    /// Whether omni caused it by keeping a program paused.
    pub paused: bool,
}

/// One law and its record.
#[derive(Clone, Debug)]
pub struct Watched {
    law: Law,
    /// Its name for life, whatever becomes of those before it.
    number: usize,
    readings: Vec<Reading>,
    /// Which machine each of them is taken from, if there are several; empty if there is one.
    places: Vec<usize>,
    /// Which readings have ever found something.
    found: Vec<bool>,
    monitor: Monitor,
    /// Sequence number of the monitor's first sample.
    base: u64,
    /// One entry per retained sample.
    lane: Ring<Standing>,
    /// The oldest ones, no longer retained, but some not decided yet.
    late: VecDeque<Standing>,
    /// What became of those before them, by sequence number; `None` before the first.
    deep: Pyramid<Option<Standing>>,
    /// Every sample the monitor still holds: its time, and whether it is accounted for in the figures below. A
    /// verdict can be certain before its time is up, and before those of older samples are.
    known: VecDeque<(u64, bool)>,
    /// Number of the first of them, counted from the monitor's first.
    held: u64,
    tested: u64,
    broken: u64,
    breaks: VecDeque<Break>,
    /// How many of them are kept.
    memory: usize,
    /// How many breaks there were in all, and how many of them omni caused by pausing a program.
    break_count: u64,
    paused_count: u64,
    /// The first samples of those that came to light since the last look.
    news: Vec<u64>,
    /// The narrowest escape among the samples where the law was tested and held.
    closest: Option<Verdict>,
    /// The first sample that is still open, and how many are.
    waiting_since: Option<u64>,
    undecided: u64,
    /// Samples until the open ones are looked at again.
    rest: usize,
    /// Working memory.
    values: Vec<f64>,
    judged: Vec<Judgement>,
}

impl Watched {
    fn new(law: Law, base: u64, capacity: usize) -> Self {
        let readings: Vec<Reading> = law.signals().iter().map(|s| Reading::of(s)).collect();
        Self {
            found: vec![false; readings.len()],
            readings,
            places: Vec::new(),
            monitor: law.monitor(),
            law,
            number: 1,
            base,
            lane: Ring::with_capacity(capacity),
            late: VecDeque::new(),
            deep: Pyramid::joining(DOTS, base, &None),
            known: VecDeque::new(),
            held: 0,
            tested: 0,
            broken: 0,
            breaks: VecDeque::new(),
            memory: MOST_BREAKS,
            break_count: 0,
            paused_count: 0,
            news: Vec::new(),
            closest: None,
            waiting_since: None,
            undecided: 0,
            rest: 0,
            values: Vec::new(),
            judged: Vec::new(),
        }
    }

    /// A law about several machines: `places` says from which one each reading is.
    fn among(law: Law, places: Vec<usize>, base: u64, capacity: usize) -> Self {
        Self { places, ..Self::new(law, base, capacity) }
    }

    /// Takes in one sample. [`settle`](Self::settle) has to follow the last one.
    fn take(&mut self, s: &Snapshot) {
        self.read(|_, reading| reading.read(s));
        self.judge(s.timestamp_ms);
    }

    /// Takes in what several machines have answered in one round, begun at `time`. Who has not answered was not
    /// measured, and that breaks no law and proves none.
    fn take_round(&mut self, time: u64, shots: &[Option<Arc<Snapshot>>]) {
        let places = std::mem::take(&mut self.places);
        self.read(|i, reading| shots[places[i]].as_ref().map_or((f64::NAN, false), |s| reading.read(s)));
        self.places = places;
        self.judge(time);
    }

    fn read(&mut self, read: impl Fn(usize, &Reading) -> (f64, bool)) {
        self.values.clear();
        for (i, (reading, found)) in self.readings.iter().zip(&mut self.found).enumerate() {
            let (value, any) = read(i, reading);
            *found |= any && value.is_finite();
            self.values.push(value);
        }
    }

    fn judge(&mut self, time: u64) {
        let mut judged = std::mem::take(&mut self.judged);
        self.monitor.push(time, &self.values, &mut judged);
        self.late.extend(self.lane.push(Standing::Open));
        self.known.push_back((time, false));
        for j in judged.drain(..) {
            self.file(&j);
            self.escape(&j);
            self.held += 1;
            if self.known.pop_front().is_some_and(|(_, known)| known) {
                self.deepen(&j);
            } else {
                self.account(&j);
            }
        }
        self.judged = judged;
        // What is decided and out of sight is remembered in ever coarser terms.
        while self.lane.first_seq() - (self.late.len() as u64) < self.held {
            let Some(gone) = self.late.pop_front() else { break };
            self.deep.push(Some(gone));
        }
    }

    /// Remembers the narrowest escape.
    fn escape(&mut self, j: &Judgement) {
        if j.tested && j.verdict.holds && self.closest.is_none_or(|c| j.verdict.margin < c.margin) {
            self.closest = Some(j.verdict);
        }
    }

    /// Looks at the open verdicts when it is time to. A look costs as much as there are open ones, so the more
    /// there are, the longer it rests: what may take an hour to decide is told a few seconds late.
    fn glance(&mut self) {
        let work = self.known.len() * self.monitor.parts();
        if work > MOST_WORK {
            self.waiting_since = self.known.iter().find(|(_, known)| !known).map(|(time, _)| *time);
        } else if self.rest > 0 {
            self.rest -= 1;
            // What was waited for at the last look may be over.
            let oldest = self.known.front().map(|(time, _)| *time);
            self.waiting_since = self.waiting_since.max(oldest).filter(|_| self.waiting_since.is_some());
        } else {
            self.settle();
            self.rest = work / 1_000;
        }
    }

    /// Settles every open verdict that no future can change.
    fn settle(&mut self) {
        (self.waiting_since, self.undecided) = (None, 0);
        for (i, (best, worst)) in self.monitor.pending().into_iter().enumerate() {
            if let Some(j) = Judgement::certain(&best, &worst) {
                self.file(&j);
                if std::mem::replace(&mut self.known[i].1, true) {
                    self.deepen(&j);
                } else {
                    self.account(&j);
                }
            } else if !best.tested && !worst.tested {
                self.file(&best);
            } else {
                self.waiting_since.get_or_insert(best.time);
                self.undecided += 1;
            }
        }
    }

    fn file(&mut self, j: &Judgement) {
        let first_late = self.lane.first_seq() - self.late.len() as u64;
        let slot = match j.index.checked_sub(self.lane.first_seq()) {
            Some(_) => self.lane.get_seq_mut(j.index),
            None => j.index.checked_sub(first_late).and_then(|i| self.late.get_mut(i as usize)),
        };
        if let Some(slot) = slot {
            *slot = Standing::of(j);
        }
    }

    /// Takes in what became of a verdict that is counted already: a break may be worse than it was at first.
    fn deepen(&mut self, j: &Judgement) {
        let seq = self.base + j.index;
        let next = self.breaks.partition_point(|b| b.seq <= seq);
        if let Some(b) = next.checked_sub(1).and_then(|i| self.breaks.get_mut(i)) {
            if !j.verdict.holds && seq < b.seq + b.samples && j.verdict.margin < b.worst.margin {
                b.worst = j.verdict;
            }
        }
    }

    /// Counts one verdict. They come in any order, so a break can grow at both ends, and two can meet.
    fn account(&mut self, j: &Judgement) {
        self.tested += u64::from(j.tested);
        if j.verdict.holds {
            return;
        }
        self.broken += 1;
        let seq = self.base + j.index;
        let worse = |a: Verdict, b: Verdict| if b.margin < a.margin { b } else { a };
        let next = self.breaks.partition_point(|b| b.seq <= seq);
        let joins_last = next > 0 && self.breaks[next - 1].seq + self.breaks[next - 1].samples == seq;
        let joins_next = self.breaks.get(next).is_some_and(|b| b.seq == seq + 1);
        let new = Break { seq, time: j.time, samples: 1, worst: j.verdict, paused: false };
        match (joins_last, joins_next) {
            (false, false) => {
                self.break_count += 1;
                self.news.push(seq);
                self.breaks.insert(next, new);
                if self.breaks.len() > self.memory {
                    self.breaks.pop_front();
                }
            }
            (true, false) => {
                let last = &mut self.breaks[next - 1];
                last.samples += 1;
                last.worst = worse(last.worst, j.verdict);
            }
            (false, true) => {
                let b = &mut self.breaks[next];
                *b = Break { samples: b.samples + 1, worst: worse(b.worst, j.verdict), paused: b.paused, ..new };
            }
            (true, true) => {
                self.break_count -= 1;
                let gone = self.breaks.remove(next).unwrap_or(new);
                let last = &mut self.breaks[next - 1];
                last.samples += 1 + gone.samples;
                self.paused_count -= u64::from(last.paused && gone.paused);
                last.paused |= gone.paused;
                last.worst = worse(worse(last.worst, j.verdict), gone.worst);
            }
        }
    }

    /// The law.
    #[must_use]
    pub const fn law(&self) -> &Law {
        &self.law
    }

    /// How it stands at sample `seq`, if that is retained.
    #[must_use]
    pub fn at(&self, seq: u64) -> Option<Standing> {
        self.lane.get_seq(seq.checked_sub(self.base)?).copied()
    }

    /// How it stood at worst during the `2^zoom` samples of dot `index` that come before `end`.
    #[must_use]
    pub fn dot(&self, zoom: u32, index: u64, end: u64) -> Option<Standing> {
        let samples = index << zoom..((index + 1) << zoom).min(end);
        let one_by_one = self.deep.total_pushed()..self.base + self.lane.total_pushed();
        let near = samples.start.max(one_by_one.start)..samples.end.min(one_by_one.end);
        let mut worst = near.filter_map(|seq| self.single(seq)).reduce(Standing::graver);
        if samples.start < one_by_one.start {
            worst.merge(&self.deep.until(zoom, index, end, |_| None).flatten());
        }
        worst
    }

    /// The standing at `seq`, if it is not merged with others yet.
    fn single(&self, seq: u64) -> Option<Standing> {
        let late = || self.late.get(usize::try_from(seq.checked_sub(self.deep.total_pushed())?).ok()?).copied();
        self.at(seq).or_else(late)
    }

    /// How it stood at sample `seq`, as far as that is still known: from a stretch in which it held throughout, by
    /// the least margin there was.
    #[must_use]
    pub fn standing(&self, seq: u64) -> Option<Standing> {
        let broken = || self.break_at(seq).map(|b| Standing::Broken(b.worst.margin.abs()));
        let around = || self.dot(0, seq, u64::MAX).filter(|s| !matches!(s, Standing::Broken(_)));
        self.single(seq).or_else(broken).or_else(around)
    }

    /// The first sample it was asked about: it knows nothing of those before.
    #[must_use]
    pub const fn since(&self) -> u64 {
        self.base
    }

    /// Samples it was tested at so far, and those of them at which it did not hold.
    #[must_use]
    pub const fn score(&self) -> (u64, u64) {
        (self.tested, self.broken)
    }

    /// Its number, which it keeps for life.
    #[must_use]
    pub const fn number(&self) -> usize {
        self.number
    }

    /// Whether `b` says that the processors worked too hard, or got too hot.
    #[must_use]
    pub fn blames_load(&self, b: &Break) -> bool {
        let Some(witness) = b.worst.witness.as_ref().filter(|_| !b.worst.holds) else { return false };
        let clause = self.law.clause(witness);
        // The side that was too large.
        let side = if clause.relation.starts_with('<') { &clause.left } else { &clause.right };
        if !clause.relation.starts_with(['<', '>']) {
            return false;
        }
        let mut words = side.split(|c: char| !(c.is_alphanumeric() || "._-".contains(c)));
        let load = |r: &Reading| matches!(r, Reading::Cpu | Reading::Core | Reading::Load | Reading::Temperature);
        let names = self.law.signals().iter().zip(&self.readings).filter(|(_, r)| load(r));
        let names: Vec<&str> = names.map(|(name, _)| name.as_str()).collect();
        words.any(|word| names.contains(&word))
    }

    /// The samples that a break is about: its first and, if the law looks elsewhere from there, the one that decided.
    #[must_use]
    pub fn samples_behind(&self, b: &Break) -> [u64; 2] {
        let decided = b.worst.witness.as_ref().map_or(b.seq, |w| self.base + w.index);
        // Whatever comes later than the law can see from the first one only made it worse.
        let sight = (self.monitor.due(b.time) - b.time).div_ceil(self.monitor.pace().unwrap_or(1_000).max(1));
        [b.seq, if decided <= b.seq + sight { decided } else { b.seq }]
    }

    /// How often it was broken: runs of samples, not samples.
    #[must_use]
    pub const fn times_broken(&self) -> u64 {
        self.break_count
    }

    /// How many of those are omni's own doing, because it kept a program paused.
    #[must_use]
    pub const fn times_paused(&self) -> u64 {
        self.paused_count
    }

    /// The most recent breaks, oldest first.
    #[must_use]
    pub const fn breaks(&self) -> &VecDeque<Break> {
        &self.breaks
    }

    /// The verdict that came closest to a break without being one.
    #[must_use]
    pub const fn closest(&self) -> Option<&Verdict> {
        self.closest.as_ref()
    }

    /// When the longest-waiting verdict is certain at the latest, in the samples' time.
    #[must_use]
    pub fn due(&self) -> Option<u64> {
        self.waiting_since.map(|t| self.monitor.due(t))
    }

    /// What the user should know about the names and spans in it, given what has been read so far.
    #[must_use]
    pub fn remarks(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, _) in self.found.iter().enumerate().filter(|(_, found)| !**found) {
            let (bare, name) = (&self.law.signals()[i], as_written(&self.law, i));
            let meant = MACHINE.iter().find(|m| m.eq_ignore_ascii_case(program(bare)));
            out.push(match meant {
                Some(m) if *m == bare => format!("{name} was never measured"),
                Some(m) => {
                    format!("no process was ever called \"{}\"; the machine's own reading is {m}", program(bare))
                }
                None => format!("no process was ever called \"{}\"", program(bare)),
            });
        }
        if let (Some(span), Some(pace)) = (self.law.shortest_span(), self.monitor.pace()) {
            if span < pace {
                let (span, pace) = (span as f64 / 1e3, pace as f64 / 1e3);
                out.push(format!("samples are {pace:.1}s apart, so a span of {span}s holds only one"));
            }
        }
        out
    }

    /// The break that sample `seq` belongs to.
    #[must_use]
    pub fn break_at(&self, seq: u64) -> Option<&Break> {
        let next = self.breaks.partition_point(|b| b.seq <= seq);
        self.breaks.get(next.checked_sub(1)?).filter(|b| seq < b.seq + b.samples)
    }

    /// "cpu was 61.2, not < 50"
    #[must_use]
    pub fn explain(&self, verdict: &Verdict) -> String {
        let Some(w) = &verdict.witness else { return "nothing was measured".to_owned() };
        let clause = self.law.clause(w);
        let not = if verdict.holds { "" } else { "not " };
        let left = self.value(w, w.left);
        // A limit that moves is worth its value, too.
        let limit = if clause.right.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
            clause.right.clone()
        } else {
            format!("{} ({})", clause.right, self.value(w, w.right))
        };
        format!("{} was {left}, {not}{} {limit}", clause.left, clause.relation)
    }

    /// Writes a value the way its reading is written elsewhere: bytes with a unit.
    fn value(&self, w: &Witness, v: f64) -> String {
        let clause = self.law.clause(w);
        let about_bytes = self.law.signals().iter().zip(&self.readings).any(|(name, reading)| {
            reading.in_bytes() && (clause.left.contains(name.as_str()) || clause.right.contains(name.as_str()))
        });
        if about_bytes && v >= 1024.0 { Bytes(v as u64).to_string() } else { format!("{}", (v * 10.0).round() / 10.0) }
    }
}

/// How often a law was broken, and how often it would have been without a program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// Samples looked at.
    pub samples: u64,
    /// Those at which it was broken.
    pub was: u64,
    /// Those at which it would still have been, for certain.
    pub least: u64,
    /// Those at which it may have been.
    pub most: u64,
    /// Those of which only the time to come will tell.
    pub open: u64,
    /// Whether it ever came to a test.
    pub tested: bool,
}

/// What becomes of a law without a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It would still be broken, for certain.
    Broken,
    /// Nobody can tell, not even later.
    Unclear,
    /// The time to come will tell.
    Undecided,
    /// It would have been kept, for certain, but it never came to a test.
    Untested,
    /// It would have been kept, for certain.
    Kept,
}

impl Outcome {
    /// What `answer` comes to; none means that the law needs exact readings.
    #[must_use]
    pub const fn of(answer: Option<Answer>) -> Self {
        match answer {
            Some(Answer { least: 1.., .. }) => Self::Broken,
            None | Some(Answer { most: 1.., .. }) => Self::Unclear,
            Some(Answer { open: 1.., .. }) => Self::Undecided,
            Some(Answer { tested: false, .. }) => Self::Untested,
            Some(_) => Self::Kept,
        }
    }

    /// In a word.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Broken => "BROKEN",
            Self::Unclear => "unclear",
            Self::Undecided => "undecided",
            Self::Untested => "untested",
            Self::Kept => "kept",
        }
    }
}

/// A law on a machine that lacks a program ([`super::without`]).
#[derive(Clone, Debug)]
pub struct Alibi {
    readings: Vec<Reading>,
    truth: Monitor,
    /// Those who say where it surely held, and where it may have held.
    judges: Option<[Monitor; 2]>,
    /// What was decided, without and with those verdicts that wait but are certain.
    decided: Answer,
    now: Answer,
    /// Samples until the waiting ones are looked at again.
    rest: usize,
}

impl Alibi {
    /// No samples yet.
    #[must_use]
    pub fn new(law: &Law) -> Self {
        Self {
            readings: law.signals().iter().map(|s| Reading::of(s)).collect(),
            truth: law.monitor(),
            judges: law.between(),
            decided: Answer::default(),
            now: Answer::default(),
            rest: 0,
        }
    }

    /// Takes in one sample, and what is gone from it.
    pub fn take(&mut self, s: &Snapshot, gone: &Gone) {
        let Some([surely, maybe]) = &mut self.judges else { return };
        let was: Vec<f64> = self.readings.iter().map(|r| r.read(s).0).collect();
        let ends: Vec<f64> = self.readings.iter().flat_map(|r| r.between(s, gone)).collect();
        self.decided.samples += 1;
        let (mut out, mut tested) = (Vec::new(), false);
        for (judge, values, broken) in [
            (&mut self.truth, &was, &mut self.decided.was),
            (surely, &ends, &mut self.decided.most),
            (maybe, &ends, &mut self.decided.least),
        ] {
            judge.push(s.timestamp_ms, values, &mut out);
            for judged in out.drain(..) {
                *broken += u64::from(!judged.verdict.holds);
                tested |= judged.tested;
            }
        }
        self.decided.tested |= tested;
        self.now.samples = self.decided.samples;
    }

    /// Looks at the waiting verdicts again, unless that was done a moment ago and there are many.
    pub fn glance(&mut self) {
        match self.rest.checked_sub(1) {
            Some(rest) => self.rest = rest,
            None => self.settle(),
        }
    }

    /// Counts the verdicts that wait for their time but cannot change any more.
    pub fn settle(&mut self) {
        let Some([surely, maybe]) = &self.judges else { return };
        // Broken for certain, open, and whether there was a test.
        let look = |judge: &Monitor| {
            let mut sum = (0, 0, false);
            for (best, worst) in judge.pending() {
                match Judgement::certain(&best, &worst) {
                    Some(judged) => {
                        sum.0 += u64::from(!judged.verdict.holds);
                        sum.2 |= judged.tested;
                    }
                    // An end that was not tested by now will not be: the law holds there.
                    None if !best.tested && !worst.tested => {}
                    None => sum.1 += 1,
                }
            }
            sum
        };
        let ((was, open, _), (most, waiting, a), (least, _, b)) = (look(&self.truth), look(surely), look(maybe));
        let done = self.decided;
        self.now = Answer {
            samples: done.samples,
            was: done.was + was,
            least: done.least + least,
            most: done.most + most,
            open: waiting,
            tested: done.tested || a || b,
        };
        self.rest = open as usize * self.truth.parts() / 300;
    }

    /// What is known so far; nothing if the law can only be judged on exact readings.
    #[must_use]
    pub fn answer(&self) -> Option<Answer> {
        self.judges.as_ref().map(|_| self.now)
    }
}

/// Every law in force.
#[derive(Clone, Debug, Default)]
pub struct Laws {
    list: Vec<Watched>,
    /// The number that was given last.
    last: usize,
}

impl Laws {
    /// Lays down a law, from the oldest retained sample on. Up to 9, for which there is a key, no number is given
    /// twice; then the lowest one that is free.
    pub fn add(&mut self, law: Law, history: &History) {
        self.enact(watch(law, history));
    }

    /// Lays down a law that has seen the past already.
    pub fn enact(&mut self, watched: Watched) {
        self.last += 1;
        let free = |n: &usize| self.get(*n).is_none();
        let number = if self.last <= 9 { self.last } else { (1..=self.last).find(free).unwrap_or(self.last) };
        self.list.push(Watched { number, ..watched });
    }

    /// Takes in one sample, and returns what it brought to light: the place of a law in the list, and one of its breaks.
    pub fn observe(&mut self, s: &Snapshot) -> Vec<(usize, Break)> {
        self.observe_with(|watched| watched.take(s))
    }

    /// Takes in what several machines have answered in a round that was begun at `time`.
    pub fn observe_round(&mut self, time: u64, shots: &[Option<Arc<Snapshot>>]) -> Vec<(usize, Break)> {
        self.observe_with(|watched| watched.take_round(time, shots))
    }

    fn observe_with(&mut self, take: impl Fn(&mut Watched)) -> Vec<(usize, Break)> {
        let mut broken = Vec::new();
        for (i, watched) in self.list.iter_mut().enumerate() {
            watched.news.clear();
            take(watched);
            watched.glance();
            let mut found: Vec<Break> = watched.news.iter().filter_map(|&seq| watched.break_at(seq)).copied().collect();
            // Two that met since are one.
            found.dedup_by_key(|b| b.seq);
            broken.extend(found.into_iter().map(|b| (i, b)));
        }
        broken
    }

    /// Marks those breaks of law `i` as omni's own doing that `held` says were seen during a pause, and that
    /// `which` picks. Returns whether there were any.
    pub fn excuse(&mut self, i: usize, which: impl Fn(&Break) -> bool, held: impl Fn(u64) -> bool) -> bool {
        let Some(watched) = self.list.get_mut(i) else { return false };
        let behind = |b: &Break| which(b) && !b.paused && watched.samples_behind(b).into_iter().any(&held);
        let found: Vec<usize> = (0..watched.breaks.len()).filter(|&n| behind(&watched.breaks[n])).collect();
        watched.paused_count += found.len() as u64;
        found.iter().for_each(|&n| watched.breaks[n].paused = true);
        !found.is_empty()
    }

    /// Repeals law `number`.
    pub fn remove(&mut self, number: usize) -> Option<Watched> {
        let i = self.list.iter().position(|w| w.number == number)?;
        Some(self.list.remove(i))
    }

    /// Law `number`, if it is in force.
    #[must_use]
    pub fn get(&self, number: usize) -> Option<&Watched> {
        self.list.iter().find(|w| w.number == number)
    }

    /// Every law, in the order they were laid down.
    #[must_use]
    pub fn list(&self) -> &[Watched] {
        &self.list
    }
}

/// Judges every retained sample.
#[must_use]
pub fn watch(law: Law, history: &History) -> Watched {
    let mut watched = Watched::new(law, history.first_seq(), history.capacity());
    let seqs = history.first_seq()..history.latest_seq().map_or(0, |s| s + 1);
    for s in seqs.filter_map(|seq| history.snapshot(seq)) {
        watched.take(s);
    }
    watched.settle();
    watched
}

/// What several machines have answered in one round, and when it began.
pub type Round = (u64, Vec<Option<Arc<Snapshot>>>);

/// Judges every `round` that is retained, the first of which is number `base`, by a law from [`read_among`].
#[must_use]
pub fn watch_among(
    law: Law,
    places: Vec<usize>,
    base: u64,
    capacity: usize,
    rounds: impl Iterator<Item = Round>,
) -> Watched {
    let mut watched = Watched::among(law, places, base, capacity);
    for (time, shots) in rounds {
        watched.take_round(time, &shots);
    }
    watched.settle();
    watched
}

/// Judges a whole recording, one sample after the other. Only the list of breaks grows with it.
#[derive(Debug)]
pub struct Trial {
    list: Vec<Watched>,
    samples: u64,
    first_ms: u64,
    last_ms: u64,
    /// Where the clock was set back, and by how much.
    back: Vec<(u64, u64)>,
    /// A program to do without, and what becomes of every law then.
    without: Option<(Program, Vec<Alibi>)>,
}

impl Trial {
    /// No samples yet.
    #[must_use]
    pub fn new(laws: Vec<Law>) -> Self {
        let list = laws.into_iter().map(|law| Watched { memory: usize::MAX, ..Watched::new(law, 0, 1) }).collect();
        Self { list, samples: 0, first_ms: 0, last_ms: 0, back: Vec::new(), without: None }
    }

    /// Also asks what would have become of the laws without `program`.
    #[must_use]
    pub fn without(self, program: Option<Program>) -> Self {
        let alibis = || self.list.iter().map(|w| Alibi::new(&w.law)).collect();
        Self { without: program.map(|program| (program, alibis())), ..self }
    }

    /// Takes in one sample.
    pub fn take(&mut self, s: &Snapshot) {
        if self.samples == 0 {
            self.first_ms = s.timestamp_ms;
        } else if s.timestamp_ms < self.last_ms {
            self.back.push((self.samples, self.last_ms - s.timestamp_ms));
        }
        self.last_ms = s.timestamp_ms;
        self.samples += 1;
        self.list.iter_mut().for_each(|w| w.take(s));
        if let Some((program, alibis)) = &mut self.without {
            let gone = program.gone(self.samples, s);
            alibis.iter_mut().for_each(|a| a.take(s, &gone));
        }
    }

    /// Samples taken in so far.
    #[must_use]
    pub const fn samples(&self) -> u64 {
        self.samples
    }

    /// Closes the case with a report.
    #[must_use]
    pub fn close(mut self) -> Report {
        use omni_core::fmt::Uptime;
        let mut out = String::new();
        // By the samples' clock, which only ever went on.
        let elapsed = |seq: u64, ms: u64| {
            let lost: u64 = self.back.iter().take_while(|(at, _)| *at <= seq).map(|(_, by)| by).sum();
            Uptime((ms + lost).saturating_sub(self.first_ms) / 1_000).to_string()
        };
        let _ = writeln!(out, "{} samples over {}\n", self.samples, elapsed(self.samples, self.last_ms));
        let mut broken = 0;
        for (n, w) in self.list.iter_mut().enumerate() {
            w.settle();
            // Of those that were settled just now this is the least they had to spare.
            for (best, worst) in w.monitor.pending() {
                Judgement::certain(&best, &worst).iter().for_each(|j| w.escape(j));
            }
            let (tested, failed) = w.score();
            let open = w.undecided;
            let word = match (failed, tested, open) {
                (1.., ..) => "BROKEN",
                (_, 0, 0) => "untested",
                (_, 0, _) => "undecided",
                _ => "kept",
            };
            broken += usize::from(failed > 0);
            let _ = writeln!(out, "  {}  {word:<9}  {}", n + 1, w.law.text());
            if failed > 0 {
                let share = (tested - failed) as f64 / tested as f64 * 100.0;
                let _ = writeln!(
                    out,
                    "     held at {} of {tested} tested samples ({share:.1}%), broken {} time{}",
                    tested - failed,
                    w.break_count,
                    if w.break_count == 1 { "" } else { "s" }
                );
                // The worst ones say the most.
                let mut worst: Vec<&Break> = w.breaks.iter().collect();
                worst.sort_by(|a, b| a.worst.margin.total_cmp(&b.worst.margin));
                for b in worst.iter().take(5) {
                    let at = format!("+{}", elapsed(b.seq, b.time));
                    let _ = writeln!(
                        out,
                        "       {at:<9} {:>4} sample{}  {}",
                        b.samples,
                        if b.samples == 1 { " " } else { "s" },
                        w.explain(&b.worst)
                    );
                }
                if let Some(more) = w.break_count.checked_sub(5).filter(|&n| n > 0) {
                    let _ = writeln!(out, "       and {more} more, less severe");
                }
            } else if let Some(c) = w.closest() {
                let spare = c.margin * 100.0;
                let _ =
                    writeln!(out, "     at all {tested} tested samples, with {spare:.1}% to spare: {}", w.explain(c));
            } else if tested == 0 && open == 0 {
                out.push_str("     there was never anything to test, so this proves nothing\n");
            }
            if open > 0 {
                let samples = if open == 1 { "1 sample is".to_owned() } else { format!("{open} samples are") };
                let _ = writeln!(out, "     {samples} undecided: the recording ends before the verdict is due");
            }
            for remark in w.remarks() {
                let _ = writeln!(out, "     note: {remark}");
            }
        }
        let _ = writeln!(out, "\n{broken} of {} laws broken", self.list.len());
        match self.without {
            Some((program, alibis)) => {
                let laws: Vec<&Law> = self.list.iter().map(|w| &w.law).collect();
                acquit(&program, alibis, &laws, out)
            }
            None => Report { broken, unclear: 0, text: out },
        }
    }
}

/// What a trial comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// How many laws were broken; if a program was thought away, how many still are for certain.
    pub broken: usize,
    /// Of how many nobody can tell without that program.
    pub unclear: usize,
    /// All of it in words.
    pub text: String,
}

/// Adds to a report what becomes of the laws without `program`.
fn acquit(program: &Program, alibis: Vec<Alibi>, laws: &[&Law], mut text: String) -> Report {
    let name = &program.name;
    let _ = writeln!(text, "\nwithout {name} and everything below it\n");
    let (mut broken, mut unclear) = (0, 0);
    for (n, (mut alibi, law)) in (1..).zip(alibis.into_iter().zip(laws)) {
        alibi.settle();
        let answer = alibi.answer();
        let outcome = Outcome::of(answer);
        let word = outcome.word();
        broken += usize::from(outcome == Outcome::Broken);
        unclear += usize::from(outcome == Outcome::Unclear);
        let _ = writeln!(text, "  {n}  {word:<9}  {}", law.text());
        let _ = match answer {
            Some(a) => {
                let open = if a.open > 0 { format!(", {} still open", a.open) } else { String::new() };
                writeln!(text, "     broken at {a} of {} samples instead of {}{open}", a.samples, a.was)
            }
            None => writeln!(text, "     it multiplies readings or divides by one, so it needs their exact values"),
        };
    }
    if !program.ran() {
        unclear = unclear.max(1);
        let _ = writeln!(text, "     note: no process was ever called \"{name}\"");
    }
    let _ = write!(text, "\n{broken} of {} laws broken without {name}", laws.len());
    let rest = if unclear > 0 { format!(", {unclear} unclear") } else { String::new() };
    let _ = writeln!(text, "{rest}");
    Report { broken, unclear, text }
}

/// The samples at which the law would have been broken: "0", "7" or "3 to 9".
impl std::fmt::Display for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.least == self.most { write!(f, "{}", self.least) } else { write!(f, "{} to {}", self.least, self.most) }
    }
}

/// The program a name in a law stands for.
#[must_use]
pub fn program(name: &str) -> &str {
    [".mem", ".count", ".cpu"].iter().find_map(|suffix| name.strip_suffix(suffix)).unwrap_or(name)
}

/// Reads one law per line; empty lines and those that begin with `#` are left out.
pub fn parse_file<T>(text: &str, read: impl Fn(&str) -> Result<T, String>) -> anyhow::Result<Vec<T>> {
    text.lines()
        .zip(1..)
        .filter(|(line, _)| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(|(line, n)| read(line).map_err(|e| anyhow::anyhow!("line {n}: {e}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_a_reading_is_can_be_said_where_there_are_several_machines() {
        let names: Vec<Arc<str>> = ["web-1", "10.0.0.7"].map(Into::into).into();
        let read = |text: &str| read_among(text, &names).map(|(law, whose)| (law.signals().to_vec(), whose));
        let said = ["cpu", "rustc.mem", "rust-analyzer"].map(str::to_owned);
        let law = "cpu@web-1 > 80->rustc.mem@10.0.0.7 < 2GiB and rust-analyzer@web-1 < 100";
        assert_eq!(read(law), Ok((said.into(), vec![0, 1, 0])));
        assert_eq!(read("cpu@web-1 > cpu@10.0.0.7").unwrap().1, [0, 1], "one reading of two machines is two");
        assert_eq!(read("\"Web Content\"@web-1 < 9"), Ok((vec!["Web Content".to_owned()], vec![0])));
        // What is said to be missing can be written as it is said.
        let missing = read("\"Web Content\" < 50 -> cpu@web-1 < 5").unwrap_err();
        assert!(missing.ends_with("say \"Web Content\"@web-1"), "{missing}");
        assert!(read("cpu@web-1->cpu < 1").unwrap_err().contains("character"));
        // For one machine alone an @ in quotes is a letter like any other, as it always was.
        for text in ["cpu < 90", "\"getty@tty1\" < 5", "\"cpu@web-1\" < 5"] {
            assert_eq!(read(text).unwrap().1, [0usize; 0], "{text}");
            assert!(super::read(text).is_ok() && statement(text).is_ok());
        }
        assert!(super::read("cpu@web-1 < 5").unwrap_err().contains("--machine"));
        assert!(statement("cpu@anyone < 5").is_ok(), "that is found out later");
        assert!(read("cpu@ < 5").is_err());
        assert!(read("cpu@web-2 < 5").unwrap_err().contains("no machine called web-2: there are web-1, 10.0.0.7"));
        assert!(read("cpu@web-1 < 5 and \"getty@tty1\" < 5").unwrap_err().contains("whose \"getty@tty1\"?"));
        assert!(read("cpu @web-1 < 5").is_err());
    }

    use omni_collect::{Source, SyntheticSource};
    use std::sync::Arc;

    fn law(text: &str) -> Law {
        read(text).unwrap()
    }

    fn demo(n: usize) -> Vec<Snapshot> {
        let mut source = SyntheticSource::new(42);
        (0..n).map(|_| source.sample().unwrap()).collect()
    }

    /// Every reading, spelled out against the snapshot it comes from.
    #[test]
    fn every_name_reads_what_it_says() {
        let samples = demo(110);
        // Sample 109 lies in a compile storm.
        let s = &samples[109];
        let read = |name: &str| Reading::of(name).read(s);
        assert_eq!(read("cpu"), (f64::from(s.cpu.total), true));
        assert_eq!(read("core").0, s.cpu.per_core.iter().copied().map(f64::from).fold(0.0, f64::max));
        assert_eq!((read("mem").0, read("swap").0), (s.memory.used_pct(), s.memory.swap_pct()));
        assert_eq!((read("rx").0, read("tx").0), (s.network.rx_rate as f64, s.network.tx_rate as f64));
        assert_eq!(read("temp").0, f64::from(s.max_temperature().unwrap()));
        assert_eq!((read("load").0, read("procs").0), (f64::from(s.cpu.load[0]), s.processes.len() as f64));
        let sum = |begins: &str, f: &dyn Fn(&omni_collect::ProcessSample) -> f64| -> f64 {
            s.processes.iter().filter(|p| p.name.starts_with(begins)).map(f).sum()
        };
        assert!(read("rustc.count").0 > 1.0);
        assert_eq!(read("rustc.count").0, sum("rustc", &|_| 1.0));
        assert_eq!(read("rustc"), read("rustc.cpu"));
        assert_eq!(read("rustc").0, sum("rustc", &|p| f64::from(p.cpu)));
        assert_eq!(read("slack*.mem").0, sum("slack", &|p| p.memory as f64));
        assert!(read("slack*.mem").0 > read("slack.mem").0, "slack has a renderer of another name");
        assert_eq!(read("nobody"), (0.0, false));
        assert!(MACHINE.iter().all(|name| !matches!(Reading::of(name), Reading::Program { .. })));
    }

    #[test]
    fn a_law_laid_down_late_judges_the_past_as_if_it_had_been_there() {
        let samples = demo(500);
        for text in [
            "cpu > 80 -> cpu < 50 within 20s",
            "temp < 80 for 5s",
            "rustc < 100 for next 1m",
            "mem < 90",
            "cpu < 90 for next 10s -> mem < 90",
            "(cpu > 80 -> cpu < 1 within 1m) and temp < 60",
        ] {
            let mut history = History::new(200);
            let mut early = Laws::default();
            for s in samples.iter().take(120) {
                history.push(Arc::new(s.clone()));
                early.observe(s);
            }
            early.add(law(text), &history);
            let mut late = Laws::default();
            for s in &samples[120..180] {
                history.push(Arc::new(s.clone()));
                early.observe(s);
            }
            late.add(law(text), &history);
            let (early, late) = (&early.list()[0], &late.list()[0]);
            assert_eq!(early.score(), late.score(), "{text}");
            assert_eq!(early.breaks(), late.breaks(), "{text}");
            assert!((0..180).all(|seq| early.at(seq).is_some() && early.at(seq) == late.at(seq)), "{text}");
        }
    }

    #[test]
    fn one_break_is_told_once_and_as_soon_as_it_is_certain() {
        let mut laws = Laws::default();
        laws.add(law("cpu < 50 for next 10s"), &History::new(100));
        let mut told = Vec::new();
        for (i, mut s) in demo(60).into_iter().enumerate() {
            // Two bursts of three samples.
            s.cpu.total = if (20..23).contains(&i) || (40..43).contains(&i) { 90.0 } else { 10.0 };
            told.extend(laws.observe(&s).iter().map(|(_, b)| (i, b.seq)));
        }
        // The first sample that sees a burst coming stands ten before it, and is judged when it is there.
        assert_eq!(told, [(20, 10), (40, 30)]);
        let watched = &laws.list()[0];
        assert_eq!(watched.breaks().iter().map(|b| (b.seq, b.samples)).collect::<Vec<_>>(), [(10, 13), (30, 13)]);
        assert_eq!(watched.at(9), Some(Standing::Kept(0.8)));
        assert!(matches!(watched.at(22), Some(Standing::Broken(by)) if (by - 4.0 / 9.0).abs() < 1e-6));
        // Of the last eleven samples ten seconds have not passed.
        assert_eq!((watched.at(49), watched.at(50)), (Some(Standing::Open), Some(Standing::Open)));
        assert_eq!(watched.at(48), Some(Standing::Kept(0.8)));
        assert_eq!(watched.due(), Some(demo(60)[49].timestamp_ms + 10_000));
        assert_eq!(watched.score(), (49, 26));
        assert_eq!(watched.explain(&watched.breaks()[0].worst), "cpu was 90, not < 50");
    }

    #[test]
    fn an_open_verdict_hides_no_break_behind_it() {
        let samples = demo(500);
        let mut trial = Trial::new(vec![law("temp < 60"), law("(cpu > 80 -> cpu < 1 within 2h) and temp < 60")]);
        let mut laws = Laws::default();
        laws.add(law("(cpu > 80 -> cpu < 1 within 2h) and temp < 60"), &History::new(600));
        let mut told = 0;
        for s in &samples {
            trial.take(s);
            told += laws.observe(s).len();
        }
        let Report { broken, text: report, .. } = trial.close();
        assert_eq!(broken, 2, "{report}");
        let watched = &laws.list()[0];
        assert!(told > 3 && watched.times_broken() == told as u64);
        let hot = samples.iter().filter(|s| s.max_temperature().unwrap() >= 60.0).count();
        assert_eq!(watched.score().1, hot as u64);
        assert_eq!(watched.breaks().iter().map(|b| b.samples).sum::<u64>(), hot as u64);
    }

    #[test]
    fn news_is_about_the_break_that_is_new() {
        let mut laws = Laws::default();
        laws.add(law("(cpu > 80 -> cpu < 50 within 20s) and temp < 60"), &History::new(100));
        let mut told = Vec::new();
        for (i, mut s) in demo(30).into_iter().enumerate() {
            s.cpu.total = if i == 2 { 95.0 } else { 60.0 };
            let celsius = if i == 8 { 77.0 } else { 40.0 };
            s.sensors.iter_mut().for_each(|sensor| sensor.celsius = celsius);
            told.extend(laws.observe(&s).into_iter().map(|(n, b)| (i, laws.list()[n].explain(&b.worst))));
        }
        let expected = [(8, "temp was 77, not < 60".to_owned()), (23, "cpu was 60, not < 50".to_owned())];
        assert_eq!(told, expected);
    }

    #[test]
    fn a_break_that_gets_worse_says_so() {
        let mut laws = Laws::default();
        laws.add(law("cpu > 80 -> temp < 60 for next 10s"), &History::new(100));
        let mut trial = Trial::new(vec![law("cpu > 80 -> temp < 60 for next 10s")]);
        for (i, mut s) in demo(20).into_iter().enumerate() {
            s.cpu.total = if i == 2 { 95.0 } else { 10.0 };
            let celsius = [61.0, 90.0].get(i.wrapping_sub(4)).copied().unwrap_or(40.0);
            s.sensors.iter_mut().for_each(|sensor| sensor.celsius = celsius);
            laws.observe(&s);
            trial.take(&s);
            if i >= 5 {
                let watched = &laws.list()[0];
                assert_eq!(watched.explain(&watched.breaks()[0].worst), "temp was 90, not < 60", "at {i}");
            }
        }
        assert!(trial.close().text.contains("temp was 90, not < 60"));
    }

    #[test]
    fn a_law_too_long_to_look_ahead_is_still_kept_track_of() {
        // Three parts and 20,000 open samples are more than one look may cost.
        let mut laws = Laws::default();
        laws.add(law("cpu > 80 -> cpu < 1 within 6h"), &History::new(16));
        let mut s = demo(1).remove(0);
        s.cpu.total = 95.0;
        let start = s.timestamp_ms;
        let hours = 6 * 3_600;
        for i in 0..hours + 100 {
            s.timestamp_ms = start + i * 1_000;
            laws.observe(&s);
            let watched = &laws.list()[0];
            let first = i.saturating_sub(hours);
            assert_eq!(watched.due(), Some(start + (first + hours) * 1_000), "at {i}");
            assert_eq!(watched.times_broken(), u64::from(i > hours));
        }
    }

    #[test]
    fn a_report_keeps_time_when_the_clock_does_not() {
        let mut trial = Trial::new(vec![law("cpu < 50"), law("cpu < 100 within 1h")]);
        for (i, mut s) in demo(200).into_iter().enumerate() {
            s.cpu.total = if i == 150 { 90.0 } else { 10.0 };
            s.timestamp_ms -= if i >= 100 { 3_600_000 } else { 0 };
            trial.take(&s);
        }
        let report = trial.close().text;
        assert!(report.contains("200 samples over 3m 18s") && report.contains("+2m 29s"), "{report}");
        assert!(report.contains("at all 200 tested samples, with 90.0% to spare"), "{report}");
    }

    #[test]
    fn breaks_meet_whatever_order_they_come_to_light_in() {
        let samples = demo(9);
        let mut order: Vec<u64> = vec![0, 1, 3, 4, 5, 7, 8];
        let mut rng = omni_core::Pcg32::new(7, 7);
        for _ in 0..200 {
            for i in (1..order.len()).rev() {
                order.swap(i, rng.below(i as u32 + 1) as usize);
            }
            let mut watched = Watched::new(law("cpu < 50"), 100, 9);
            for &i in &order {
                let verdict = Verdict { holds: false, margin: -(i as f64), witness: None };
                watched.account(&Judgement {
                    index: i,
                    time: samples[i as usize].timestamp_ms,
                    verdict,
                    tested: true,
                    sure: true,
                });
            }
            let breaks: Vec<_> = watched.breaks().iter().map(|b| (b.seq, b.samples, b.worst.margin)).collect();
            assert_eq!(breaks, [(100, 2, -1.0), (103, 3, -5.0), (107, 2, -8.0)], "{order:?}");
            assert!(watched.times_broken() == 3 && watched.breaks()[1].time == samples[3].timestamp_ms);
        }
    }

    #[test]
    fn a_report_ranks_every_break_there_was() {
        let mut trial = Trial::new(vec![law("cpu < 50")]);
        for (i, mut s) in demo(700).into_iter().enumerate() {
            // The worst of 350 breaks is the first.
            s.cpu.total = if i % 2 == 0 { 99.0 - i as f32 / 100.0 } else { 10.0 };
            trial.take(&s);
        }
        let report = trial.close().text;
        assert!(report.contains("broken 350 times") && report.contains("cpu was 99,"), "{report}");
        assert!(report.contains("and 345 more, less severe"));
    }

    #[test]
    fn apples_are_not_held_against_pears() {
        for (text, wrong) in [
            ("mem < 8GiB", "a percentage against an amount of memory"),
            ("rx < 80%", "bytes per second against a percentage"),
            ("rustc.mem < 80%", "an amount of memory against a percentage"),
            ("cpu > 5 -> not avg(rustc.mem, 5s) > 3MB/s for 3s", "an amount of memory against bytes per second"),
            ("cpu + temp < 90", "a percentage against a temperature in °C"),
        ] {
            let error = read(text).unwrap_err();
            assert!(error.contains(wrong), "{text}: {error}");
        }
        for text in ["rx < 30MB", "rx < 30MB/s", "rustc.mem < node.mem + 1GiB", "rx / tx > 3", "mem < 80", "temp < 80"]
        {
            assert!(read(text).is_ok(), "{text}");
        }
        let mut trial = Trial::new(vec![law("CPU < 10"), law("temp < 80"), law("cpu > 80 -> cpu < 50 within 500ms")]);
        for mut s in demo(110) {
            s.sensors.clear();
            trial.take(&s);
        }
        let report = trial.close().text;
        assert!(report.contains("the machine's own reading is cpu"), "{report}");
        assert!(report.contains("2  untested") && report.contains("temp was never measured"), "{report}");
        assert!(report.contains("samples are 1.0s apart, so a span of 0.5s holds only one"), "{report}");
    }

    #[test]
    fn a_break_is_as_bad_as_its_worst_sample_and_a_law_as_safe_as_its_closest() {
        let mut laws = Laws::default();
        laws.add(law("cpu < 50"), &History::new(100));
        let load = [10.0, 45.0, 20.0, 80.0, 95.0, 85.0, 10.0];
        for (mut s, cpu) in demo(load.len()).into_iter().zip(load) {
            s.cpu.total = cpu;
            laws.observe(&s);
        }
        let watched = &laws.list()[0];
        assert_eq!(watched.explain(&watched.breaks()[0].worst), "cpu was 95, not < 50");
        assert_eq!(watched.explain(watched.closest().unwrap()), "cpu was 45, < 50");
    }

    #[test]
    fn a_trial_reports_what_was_broken_and_what_was_never_tested() {
        let texts = [
            "temp < 60",
            "mem < 85",
            "swap > 90 -> nobody.mem > 1GiB",
            "cpu > 80 -> cpu < 50 within 1m",
            "rx < 30MB/s",
        ];
        let mut trial = Trial::new(texts.map(law).to_vec());
        let samples = demo(115);
        samples.iter().for_each(|s| trial.take(s));
        let Report { broken, text: report, .. } = trial.close();
        assert_eq!(broken, 2, "{report}");
        let line = |n: usize| report.lines().find(|l| l.starts_with(&format!("  {n}  "))).unwrap().to_owned();
        assert!(line(1).contains("BROKEN") && line(2).contains("kept") && line(3).contains("untested"), "{report}");
        assert!(report.contains("proves nothing") && report.contains("no process was ever called \"nobody\""));
        assert!(report.contains("samples are undecided: the recording ends"), "{report}");
        assert!(report.contains("rx was 66.1 MiB, not < 30MB/s"), "bytes are shown as bytes: {report}");
        // The figures are the recording's own.
        let hot = samples.iter().filter(|s| s.max_temperature().unwrap() >= 60.0).count();
        assert!(hot > 0 && report.contains(&format!("held at {} of 115 tested samples", 115 - hot)), "{report}");
    }

    #[test]
    fn a_file_of_laws() {
        let laws = parse_file("# the build machine\n\ncpu < 90\n  mem < 85 for 1m\n", super::read).unwrap();
        assert_eq!(laws.iter().map(Law::text).collect::<Vec<_>>(), ["cpu < 90", "mem < 85 for 1m"]);
        let error = parse_file("cpu < 90\ncpu <\n", super::read).unwrap_err().to_string();
        assert!(error.starts_with("line 2: the law stops short"), "{error}");
    }

    #[test]
    fn without_a_program_a_law_is_not_kept_before_its_time() {
        let shot = |i: u64, pct: f32| Snapshot {
            timestamp_ms: i * 1_000,
            cpu: omni_collect::model::CpuSample { per_core: vec![pct], total: pct, load: [0.0; 3] },
            ..Snapshot::default()
        };
        let outcome = |text: &str| {
            let mut trial = Trial::new(vec![law(text)]).without(Some(Program::new("nobody".into(), None)));
            (0..10).for_each(|i| trial.take(&shot(i, 90.0)));
            trial.close()
        };
        let report = outcome("load < 1 -> load > 5 within 1h");
        assert!(
            report.text.matches("undecided  load < 1").count() == 2 && report.text.contains(", 10 still open"),
            "{}",
            report.text
        );
        assert_eq!(report.broken, 0);
        // What was never asked for is not waited for either, however long its time.
        for text in ["load > 1 -> load > 5", "load > 1 -> load > 5 within 1h"] {
            let report = outcome(text);
            assert!(report.text.matches("untested").count() == 2, "{}", report.text);
        }
        assert_eq!(outcome("load > 1").broken, 1);
        assert!(
            outcome("load < 1").text.contains("  1  kept       load < 1\n     broken at 0 of 10 samples instead of 0")
        );
    }
}
