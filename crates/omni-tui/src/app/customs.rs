//! Unwritten laws: what the machine has always kept, though nobody told it to.
//!
//! A [`Ledger`] keeps the past as short columns of numbers. [`Ledger::mine`] cuts that past in two and lets the
//! first half propose: which programs go to work and stop again, how long that takes, who is behind a busy CPU, whose
//! work brings another's along. Each proposal is a sentence with a limit in it. The second half then says how much
//! room such limits need ([`room`]), and only then are they drawn, around all of the past.

use super::atlas::Column;
use super::chapters::length;
use super::laws::{Reading, name_in_law, read};
use omni_collect::Snapshot;
use omni_core::fmt::{Bytes, Rate};
use omni_core::law::{Law, Scale};
use omni_core::mine::{discoveries, longest, luck, room, runs, split, waits};
use omni_maths::real::{exp, ln};
use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::sync::Arc;

/// Programs that are remembered as the ones that start another.
const PARENTS: usize = 4;
/// Samples a live ledger remembers: two hours at one a second.
const REMEMBERED: usize = 7_200;
/// Programs that use less than this, in percent of a core, count as idle.
const IDLE: f64 = 2.0;
/// Programs that are looked at: those that worked the most.
const PROGRAMS: usize = 24;
/// Fewest occasions a proposal rests on, and how many samples there must be at all.
const OCCASIONS: usize = 5;
const SAMPLES: usize = 120;
/// How much of the variance the two groups must explain for something to be on or off. A plain ramp has 0.75.
const TWOFOLD: f64 = 0.8;
/// The usual value is at least this share of the limit, or the limit says little.
const SHARP: f64 = 0.4;
/// How far beyond the usual the second half may have gone, if the extreme of the first is 1.
const CHANGED: f64 = 2.0;
/// The room is such that so large a share of the laws that are left would have stood.
const STAND: f64 = 0.9;
/// Bearable share of flukes among the pairs of programs that are said to work together.
const FLUKES: f64 = 0.1;
/// Slack for one thing to follow another at once, in samples: the list of processes is not read at every sample.
const AT_ONCE: u32 = 2;
/// What never stops, like memory, has its occasions in pieces of time: so many in all of the past.
const PIECES: usize = 12;
/// Fewest samples between two times that something comes back.
const ABSENT: usize = 5;
/// Occasions that are remembered with a law, to be drawn.
const DRAWN: usize = 24;

/// Which kind of thing a law says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Work of this kind is over by then.
    Over,
    /// When this is at work, so is that.
    Together,
    /// It comes back at the latest after so long.
    Returns,
    /// It never uses more than that.
    Most,
    /// It never holds more memory than that.
    Holds,
}

impl Kind {
    /// Most laws of this kind that are shown.
    const fn quota(self) -> usize {
        match self {
            Self::Over | Self::Together => 5,
            Self::Returns | Self::Holds => 3,
            Self::Most => 6,
        }
    }
}

/// A law that was found.
#[derive(Clone, Debug)]
pub struct Custom {
    /// The law, ready to be laid down.
    pub law: Law,
    /// What it says.
    pub kind: Kind,
    /// On how many occasions it was put to the test.
    pub times: usize,
    /// How far the occasions went towards the limit, from 0 to 1, the oldest first.
    pub nearness: Vec<f32>,
    /// The usual value and the most extreme one, in words.
    pub usual: String,
    /// See `usual`.
    pub extreme: String,
    /// The extreme is the highest value, not the lowest.
    pub up: bool,
}

/// Everything a past gave away.
#[derive(Clone, Debug, Default)]
pub struct Customs {
    /// The laws, in the order they are shown and numbered, from 1 on.
    pub list: Vec<Custom>,
    /// How many were written from the first half of the past, and how many of those stood in the second.
    pub written: usize,
    /// See `written`.
    pub stood: usize,
    /// How many were not far off, and so were not thrown away.
    pub kept: usize,
    /// How much room they were given because of that: 1 is none beyond the extreme.
    pub room: f64,
    /// How many of all those that were written would have stood with it.
    pub fit: usize,
    /// Pairs of programs that were compared.
    pub pairs: usize,
    /// Samples they rest on, and the milliseconds from the first to the last.
    pub samples: usize,
    /// See `samples`.
    pub span_ms: u64,
}

/// One program's past.
#[derive(Clone, Debug, Default)]
pub(super) struct Track {
    /// Where it was not idle, and what it used.
    pub(super) cpu: VecDeque<(u64, f32)>,
    /// The first and the last sample of every time that it was there.
    pub(super) there: VecDeque<(u64, u64)>,
    /// The most memory it held in every sixty-four samples, by their number.
    memory: VecDeque<(u64, f64)>,
    /// The programs that started one of its processes while it worked: the first few that were seen.
    pub(super) parents: Vec<Arc<str>>,
    /// What was summed up over its processes in the sample at hand.
    now: (f64, f64),
}

/// The past in columns.
#[derive(Clone, Debug)]
pub struct Ledger {
    own: Option<u32>,
    cores: usize,
    most: usize,
    /// Number of the first sample that is remembered.
    first: u64,
    times: VecDeque<u64>,
    machine: [VecDeque<f64>; MACHINE.len()],
    programs: HashMap<Arc<str>, Track>,
}

/// The readings of the machine that are remembered, by their names in a law.
const MACHINE: [&str; 6] = ["cpu", "rx", "tx", "mem", "swap", "temp"];
const CPU: usize = 0;

impl Ledger {
    /// An empty one. `own` is the process to leave out: omni itself.
    #[must_use]
    pub fn new(own: Option<u32>) -> Self {
        Self {
            own,
            cores: 1,
            most: REMEMBERED,
            first: 0,
            times: VecDeque::new(),
            machine: Default::default(),
            programs: HashMap::new(),
        }
    }

    /// The same, but it never forgets.
    #[must_use]
    pub fn whole(self) -> Self {
        Self { most: usize::MAX, ..self }
    }

    /// Samples taken in so far, forgotten or not.
    #[must_use]
    pub fn seen(&self) -> u64 {
        self.first + self.times.len() as u64
    }

    /// Samples remembered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.times.len()
    }

    /// Whether nothing is remembered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    /// Takes in one sample.
    pub fn observe(&mut self, s: &Snapshot) {
        let seq = self.first + self.times.len() as u64;
        self.times.push_back(s.timestamp_ms);
        self.cores = s.cpu.per_core.len().max(1);
        for (column, name) in self.machine.iter_mut().zip(MACHINE) {
            column.push_back(Reading::of(name).read(s).0);
        }
        for p in s.processes.iter().filter(|p| Some(p.pid) != self.own) {
            let (cpu, memory) = (f64::from(p.cpu), p.memory as f64);
            if let Some(track) = self.programs.get_mut(&p.name) {
                track.now = (track.now.0 + cpu, track.now.1 + memory);
            } else {
                self.programs.insert(p.name.clone(), Track { now: (cpu, memory), ..Track::default() });
            }
            // Who starts whom is asked of those that do something, or it would take longer than all the rest.
            if cpu >= IDLE {
                let parent = p.parent.and_then(|pid| s.process(pid)).filter(|parent| parent.name != p.name);
                let track = self.programs.get_mut(&p.name).filter(|t| t.parents.len() < PARENTS);
                if let Some((track, parent)) = track.zip(parent).filter(|(t, p)| !t.parents.contains(&p.name)) {
                    track.parents.push(parent.name.clone());
                }
            }
        }
        for track in self.programs.values_mut() {
            let (cpu, memory) = std::mem::take(&mut track.now);
            if memory > 0.0 {
                match track.there.back_mut() {
                    Some((_, last)) if *last + 1 >= seq => *last = seq,
                    _ => track.there.push_back((seq, seq)),
                }
            }
            if cpu >= IDLE {
                track.cpu.push_back((seq, cpu as f32));
            }
            match track.memory.back_mut() {
                Some((piece, most)) if *piece == seq / 64 => *most = most.max(memory),
                _ if memory > 0.0 => track.memory.push_back((seq / 64, memory)),
                _ => {}
            }
            // Nearly all of them never do anything. In case one begins to, the highs that nothing later has surpassed
            // are enough to know the most it ever held.
            while track.cpu.is_empty() && track.memory.len() > 1 {
                let [before, last] = [2, 1].map(|back| track.memory[track.memory.len() - back]);
                if before.1 > last.1 {
                    break;
                }
                track.memory.pop_back();
                track.memory.pop_back();
                track.memory.push_back(last);
            }
        }
        if self.times.len() > self.most {
            self.first += 1;
            self.times.pop_front();
            self.machine.iter_mut().for_each(|column| _ = column.pop_front());
            // Whoever has done nothing since is forgotten, but nobody is asked at every sample.
            if self.first % 256 == 0 {
                self.programs.retain(|_, track| {
                    let old = track.cpu.partition_point(|(seq, _)| *seq < self.first);
                    track.cpu.drain(..old);
                    let old = track.memory.partition_point(|(piece, _)| *piece < self.first / 64);
                    track.memory.drain(..old);
                    let old = track.there.partition_point(|(_, last)| *last < self.first);
                    track.there.drain(..old);
                    !track.cpu.is_empty() || !track.memory.is_empty()
                });
            }
        }
    }

    /// The milliseconds from the first sample that is remembered to the last, and those from one to the next as a rule:
    /// sleep is no rule, and time goes on when a clock is set back.
    #[must_use]
    pub fn span_and_step_ms(&self) -> (u64, u64) {
        let steps = self.times.iter().zip(self.times.iter().skip(1)).map(|(a, b)| b.saturating_sub(*a));
        let mut steps: Vec<u64> = steps.collect();
        let span = steps.iter().fold(0, |sum: u64, step| sum.saturating_add(*step));
        let middle = steps.len() / 2;
        (span, if steps.is_empty() { 0 } else { *steps.select_nth_unstable(middle).1 })
    }

    /// The `most` programs that worked the most, in pieces of so many samples, and how many worked at all. The last
    /// piece ends with the last sample; what does not fill one at the beginning is left out.
    #[must_use]
    pub fn columns(&self, most: usize, piece: usize) -> (Vec<Column>, usize) {
        let count = self.times.len() / piece.max(1);
        let start = self.first + (self.times.len() - count * piece) as u64;
        let work = |track: &Track| {
            let samples = track.cpu.iter().filter(|(seq, _)| *seq >= start);
            samples.fold((0.0, 0u32), |(sum, times), (_, cpu)| (sum + f64::from(*cpu), times + 1))
        };
        // There may be thousands that worked once: only those that are taken get a column.
        let programs = self.programs.iter().map(|(name, track)| (work(track), name, track));
        let mut programs: Vec<_> = programs.filter(|((_, times), ..)| *times > 0).collect();
        programs.sort_by(|a, b| b.0.0.total_cmp(&a.0.0).then_with(|| a.1.cmp(b.1)));
        let all = programs.len();
        let columns = programs.into_iter().take(most).map(|((sum, times), name, track)| {
            let (mut values, mut high) = (vec![0.0; count], 0.0f64);
            for &(seq, cpu) in track.cpu.iter().filter(|(seq, _)| *seq >= start) {
                let cpu = f64::from(cpu);
                values[(seq - start) as usize / piece] += cpu / piece as f64;
                high = high.max(cpu);
            }
            let (name, parents) = (Arc::clone(name), track.parents.clone());
            Column { name, parents, values, high, usual: sum / f64::from(times) }
        });
        (columns.collect(), all)
    }

    /// When the samples that are remembered were taken, in milliseconds, and the number of the first.
    pub(super) fn times(&self) -> (&VecDeque<u64>, u64) {
        (&self.times, self.first)
    }

    /// The number of the sample that is closest to so many seconds after the first one that is remembered. Beyond the last
    /// one the samples to come are counted at the pace of those that were.
    pub(super) fn sample_at(&self, secs: f64) -> Option<u64> {
        let (first, last) = (*self.times.front()?, *self.times.back()?);
        let at = first as f64 + secs * 1_000.0;
        if at > last as f64 {
            let pace = (last - first) as f64 / (self.times.len() - 1).max(1) as f64;
            let ahead = if pace > 0.0 { ((at - last as f64) / pace).round() } else { 0.0 };
            return Some(self.first + (self.times.len() - 1) as u64 + ahead as u64);
        }
        let next = self.times.partition_point(|time| (*time as f64) < at);
        let near = |i: &usize| (self.times[*i] as f64 - at).abs();
        let best = [next.saturating_sub(1), next].into_iter().min_by(|a, b| near(a).total_cmp(&near(b)))?;
        Some(self.first + best as u64)
    }

    /// Every program that is remembered, in no order.
    pub(super) fn programs(&self) -> impl Iterator<Item = (&Arc<str>, &Track)> {
        self.programs.iter()
    }

    /// What the machine as a whole did, by the names that a law has for it.
    pub(super) fn machine(&self) -> impl Iterator<Item = (&'static str, &VecDeque<f64>)> {
        MACHINE.into_iter().zip(&self.machine)
    }

    /// The laws that the remembered past has kept without being told.
    #[must_use]
    pub fn mine(&self) -> Customs {
        let n = self.times.len();
        let (Some(first), Some(last)) = (self.times.front(), self.times.back()) else { return Customs::default() };
        let past = Past::new(self);
        let mut out = Customs { room: 1.0, samples: n, span_ms: last.saturating_sub(*first), ..Customs::default() };
        if n < SAMPLES {
            return out;
        }
        let signals = self.signals(n / 2);
        let mut drafts: Vec<Draft> = signals.iter().filter_map(|s| s.over(&past)).collect();
        drafts.extend(signals.iter().filter_map(|s| s.returns(&past)));
        drafts.extend(signals.iter().filter_map(Signal::most));
        drafts.extend(signals.iter().filter_map(|s| s.holds(n)));
        drafts.extend(self.plain(&past));
        drafts.extend(behind(&signals, self.cores));

        // What nobody can say yet is said by the first half, and tried on the second.
        drafts.retain(|d| d.first_half(n / 2).is_some());
        out.written = drafts.len();
        out.stood = drafts.iter().filter(|d| d.need(n / 2).is_some_and(|need| need <= 1.0)).count();
        // Whoever went that far beyond had not been keeping a law, but changing.
        drafts.retain(|d| d.need(n / 2).is_some_and(|need| need <= CHANGED));
        out.kept = drafts.len();
        let mut needs: Vec<f64> = drafts.iter().filter_map(|d| d.need(n / 2)).collect();
        out.room = room(&mut needs, STAND);
        // Those that were thrown away needed more than twice as much, and the room is never more than that.
        out.fit = needs.partition_point(|need| *need <= out.room);
        // Friends had to show in both halves. They are given the same room, but have no say in how much that is.
        let (pairs, together) = together(&signals, &past);
        out.pairs = pairs;
        drafts.extend(together.into_iter().filter(|d| d.need(n / 2).is_some_and(|need| need <= CHANGED)));
        drafts.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.weight.total_cmp(&a.weight)));
        let rest: Vec<Vec<f64>> = self.machine[3..].iter().map(|column| column.iter().copied().collect()).collect();
        let mut columns: HashMap<&str, &[f64]> =
            MACHINE[3..].iter().copied().zip(rest.iter().map(Vec::as_slice)).collect();
        columns.extend(signals.iter().map(|s| (s.name.trim_matches('"'), s.values.as_slice())));
        let mut left: HashMap<Kind, usize> = HashMap::new();
        for draft in drafts {
            let left = left.entry(draft.kind).or_insert(draft.kind.quota());
            if *left == 0 {
                continue;
            }
            // The occasions were counted by a shorter way than the law goes. It has the last word.
            // Memory is not remembered sample by sample; there the limit is above the highest value there was.
            let kept = |c: &Custom| c.kind == Kind::Holds || past.kept(&c.law, &columns);
            if let Some(custom) = draft.finish(out.room).filter(kept) {
                out.list.push(custom);
                *left -= 1;
            }
        }
        out
    }

    /// The machine's CPU and network, and the programs that worked the most in the first half, in full columns.
    fn signals(&self, half: usize) -> Vec<Signal> {
        let n = self.times.len();
        let mut busiest: Vec<(f64, &Arc<str>, &Track)> = self
            .programs
            .iter()
            .map(|(name, track)| {
                let early = track.cpu.iter().filter(|(seq, _)| (self.first..self.first + half as u64).contains(seq));
                (early.map(|(_, cpu)| f64::from(*cpu)).sum(), name, track)
            })
            .filter(|(work, ..)| *work > 0.0)
            .collect();
        busiest.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        let machine = MACHINE[..3].iter().zip(&self.machine).map(|(name, column)| {
            let of = if *name == "cpu" { Of::Percent } else { Of::Rate };
            // The machine's own come before any program's.
            Signal::new((*name).to_owned(), of, column.iter().copied().collect(), f64::INFINITY, half)
        });
        let programs = busiest.into_iter().filter_map(|(work, name, track)| {
            let mut column = vec![0.0; n];
            for (seq, cpu) in track.cpu.iter().filter(|(seq, _)| *seq >= self.first) {
                column[(seq - self.first) as usize] = f64::from(*cpu);
            }
            let memory = track.memory.iter().map(|(piece, most)| ((piece * 64).saturating_sub(self.first), *most));
            let signal = Signal::new(name_in_law(name, false)?, Of::Percent, column, work, half);
            Some(Signal { memory: memory.collect(), memory_name: name_in_law(name, true)?, ..signal })
        });
        machine.chain(programs.take(PROGRAMS)).collect()
    }

    /// Limits for what never stops: the CPU over a minute, memory, heat.
    fn plain(&self, past: &Past) -> Vec<Draft> {
        let n = self.times.len();
        // What the CPU does not go below for a whole minute; the values that can still be the least of one.
        let mut minute: VecDeque<(u64, f64)> = VecDeque::new();
        let mut since = 0;
        let lasting = self.machine[CPU].iter().enumerate().filter_map(|(i, v)| {
            let now = past.times[i];
            if past.torn[i] {
                since = i;
                minute.clear();
            }
            minute.retain(|(t, w)| t + 60_000 >= now && w < v);
            minute.push_back((now, *v));
            (now - past.times[since] >= 60_000).then(|| (i, minute[0].1))
        });
        let limit = |name: &str, of, weight, occasions| Draft {
            kind: Kind::Most,
            before: format!("{name} < "),
            after: "",
            of,
            up: true,
            weight,
            occasions,
        };
        let lasting = limit("cpu", Of::Percent, 4e18, pieces(n, lasting));
        let mut out = vec![Draft { after: " in last 1m", ..lasting }];
        for (k, (name, of)) in
            [("mem", Of::Percent), ("swap", Of::Percent), ("temp", Of::Degrees)].into_iter().enumerate()
        {
            let column = &self.machine[3 + k];
            if column.iter().any(|v| *v > 0.0) {
                out.push(limit(name, of, 3e18 - k as f64 * 1e17, pieces(n, column.iter().copied().enumerate())));
            }
        }
        out
    }
}

/// The highest value in every one of twelve pieces of a past of `n` samples.
fn pieces(n: usize, values: impl Iterator<Item = (usize, f64)>) -> Vec<Occasion> {
    let piece = n.div_ceil(PIECES);
    let mut out: Vec<Occasion> = Vec::new();
    for (at, value) in values.filter(|(_, v)| v.is_finite()) {
        match out.last_mut() {
            Some(last) if last.at / piece == at / piece => last.value = last.value.max(value),
            _ => out.push(Occasion { at, value, whole: true }),
        }
    }
    out
}

/// What a value counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Percent,
    Bytes,
    Rate,
    Degrees,
    Time,
}

impl Of {
    const fn scale(self) -> Scale {
        match self {
            Self::Percent | Self::Degrees => Scale::Plain,
            Self::Bytes => Scale::Bytes,
            Self::Rate => Scale::Rate,
            Self::Time => Scale::Time,
        }
    }

    fn words(self, value: f64) -> String {
        match self {
            Self::Percent => format!("{value:.0}%"),
            Self::Bytes => Bytes(value as u64).to_string(),
            Self::Rate => Rate(value as u64).to_string(),
            Self::Degrees => format!("{value:.0}°C"),
            Self::Time => length(value / 1_000.0),
        }
    }
}

/// The clock of the past, and where it can be trusted.
struct Past {
    times: Vec<u64>,
    /// A silence or a clock set back lies between this sample and the one before it.
    torn: Vec<bool>,
    /// The usual time between two samples.
    pace: u64,
}

impl Past {
    fn new(ledger: &Ledger) -> Self {
        let times: Vec<u64> = ledger.times.iter().copied().collect();
        let mut steps: Vec<u64> = times.windows(2).map(|w| w[1].saturating_sub(w[0])).collect();
        steps.sort_unstable();
        let usual = steps.get(steps.len() / 2).copied().unwrap_or(0).max(1);
        let torn = |i: usize| i > 0 && !(1..=usual * 5).contains(&times[i].saturating_sub(times[i - 1]));
        let torn = (0..times.len()).map(torn).collect();
        Self { times, torn, pace: usual }
    }

    /// The time from sample `a` to sample `b`, unless there is a tear between them.
    fn between(&self, a: usize, b: usize) -> Option<f64> {
        (!self.torn[a + 1..=b].contains(&true)).then(|| (self.times[b] - self.times[a]) as f64)
    }

    /// How long every one of `runs` had to wait for `on`, at its worst moment.
    fn answers(&self, runs: &[Range<usize>], on: &[bool]) -> Vec<Occasion> {
        let (n, waits) = (on.len(), waits(on));
        let answer = |run: &Range<usize>| {
            let (mut worst, mut whole, mut i) = (0.0_f64, true, run.start);
            while i < run.end {
                let next = i + waits[i] as usize;
                whole &= next < n;
                worst = worst.max(self.between(i, next.min(n - 1))?);
                i = next + 1;
            }
            // The list of processes is not read at every sample.
            Some(Occasion { at: run.start, value: worst.max(f64::from(AT_ONCE) * self.pace as f64), whole })
        };
        runs.iter().filter_map(answer).collect()
    }

    /// Judges a law by all of the past.
    fn kept(&self, law: &Law, columns: &HashMap<&str, &[f64]>) -> bool {
        let Some(signals) = law.signals().iter().map(|s| columns.get(s.as_str())).collect::<Option<Vec<_>>>() else {
            return false;
        };
        let (mut monitor, mut judged) = (law.monitor(), Vec::new());
        let mut values = Vec::new();
        self.times.iter().enumerate().all(|(i, time)| {
            values.clear();
            values.extend(signals.iter().map(|column| column[i]));
            judged.clear();
            monitor.push(*time, &values, &mut judged);
            judged.iter().all(|j| j.verdict.holds)
        }) && monitor.pending().iter().all(|(best, _)| best.verdict.holds)
    }
}

/// One time that a law is put to the test.
#[derive(Clone, Copy, Debug)]
struct Occasion {
    /// The sample it begins at.
    at: usize,
    /// How far it went.
    value: f64,
    /// It was seen from beginning to end. If not, it went at least so far.
    whole: bool,
}

/// A program, or the machine's CPU or network, and when it is at work.
struct Signal {
    /// As a law calls it.
    name: String,
    of: Of,
    values: Vec<f64>,
    /// How much it did in the first half.
    work: f64,
    /// Above this it is at work, as it is written in a law.
    level: String,
    /// When it is at work for certain, and when it may be: at the level itself.
    strict: Vec<bool>,
    loose: Vec<Range<usize>>,
    /// The highest amounts of memory of every sixty-four samples, where these begin, and what a law calls it.
    memory: Vec<(u64, f64)>,
    memory_name: String,
}

impl Signal {
    /// Finds the level in the first half. A signal that has none is never at work.
    fn new(name: String, of: Of, values: Vec<f64>, work: f64, half: usize) -> Self {
        let mut signal = Self {
            name,
            of,
            values,
            work,
            level: String::new(),
            strict: Vec::new(),
            loose: Vec::new(),
            memory: Vec::new(),
            memory_name: String::new(),
        };
        let early = &signal.values[..half];
        let mut some: Vec<f64> = early.iter().copied().filter(|v| *v > 0.0).collect();
        let zeros = early.len() - some.len();
        let least = if of == Of::Rate { 10_240.0 } else { 10.0 };
        let Some(s) = split(&mut some, zeros).filter(|s| s.share >= TWOFOLD && s.above >= least) else { return signal };
        // As many times above the one group as below the other.
        let middle = omni_core::math::sqrt(s.below.max(s.above / 25.0) * s.above);
        let (mut level, mut text) = of.scale().round(middle, true);
        if level >= s.above {
            (level, text) = of.scale().round(middle, false);
        }
        if level > s.below && level < s.above {
            signal.level = text;
            signal.strict = signal.values.iter().map(|v| *v > level).collect();
            let loose: Vec<bool> = signal.values.iter().map(|v| *v >= level).collect();
            signal.loose = runs(&loose);
        }
        signal
    }

    fn works(&self) -> bool {
        !self.level.is_empty()
    }

    fn draft(&self, kind: Kind, before: String, occasions: Vec<Occasion>) -> Option<Draft> {
        self.works().then_some(Draft { kind, before, after: "", of: Of::Time, up: true, weight: self.work, occasions })
    }

    /// Work that begins is over after a while.
    fn over(&self, past: &Past) -> Option<Draft> {
        let n = self.values.len();
        let occasions = self.loose.iter().filter_map(|run| {
            let end = run.end.min(n - 1);
            let whole = run.start > 0 && run.end < n;
            Some(Occasion { at: run.start, value: past.between(run.start, end)?, whole })
        });
        let (name, level) = (&self.name, &self.level);
        self.draft(Kind::Over, format!("{name} > {level} -> {name} < {level} within "), occasions.collect())
    }

    /// Work that ended begins again after a while.
    fn returns(&self, past: &Past) -> Option<Draft> {
        let n = self.values.len();
        let on = runs(&self.strict);
        let mut occasions = Vec::new();
        let first = on.first()?.start;
        if let Some(value) = past.between(0, first) {
            occasions.push(Occasion { at: 0, value, whole: false });
        }
        for (i, run) in on.iter().enumerate().filter(|(_, run)| run.end < n) {
            let next = on.get(i + 1).map_or(n - 1, |next| next.start);
            if let Some(value) = past.between(run.end, next) {
                occasions.push(Occasion { at: run.end, value, whole: i + 1 < on.len() });
            }
        }
        // What only pauses for a moment was never gone.
        let absent = occasions.iter().filter(|o| o.whole).count();
        let long = on.windows(2).filter(|w| w[1].start - w[0].end >= ABSENT).count();
        let draft = self.draft(Kind::Returns, format!("{} > {} within ", self.name, self.level), occasions)?;
        (long * 2 > absent).then_some(draft)
    }

    /// It has never used more than so much, and never held more memory.
    fn most(&self) -> Option<Draft> {
        if self.of == Of::Rate || !self.work.is_finite() {
            return None;
        }
        let peak = |run: &Range<usize>| self.values[run.clone()].iter().copied().fold(0.0, f64::max);
        let whole = |run: &Range<usize>| run.start > 0 && run.end < self.values.len();
        let occasions = self.loose.iter().map(|run| Occasion { at: run.start, value: peak(run), whole: whole(run) });
        let draft = self.draft(Kind::Most, format!("{} < ", self.name), occasions.collect())?;
        Some(Draft { of: Of::Percent, ..draft })
    }

    /// It never held more memory than so much.
    fn holds(&self, n: usize) -> Option<Draft> {
        let occasions = pieces(n, self.memory.iter().map(|(at, most)| (*at as usize, *most)));
        let draft = Draft {
            kind: Kind::Holds,
            before: format!("{} < ", self.memory_name),
            after: "",
            of: Of::Bytes,
            up: true,
            weight: self.work / 2.0,
            occasions,
        };
        (!self.memory.is_empty()).then_some(draft)
    }
}

/// Who is behind a busy CPU, and how busy it is whenever a program works.
fn behind(signals: &[Signal], cores: usize) -> Vec<Draft> {
    let Some((cpu, others)) = signals.split_first().filter(|(cpu, _)| cpu.works()) else { return Vec::new() };
    let least = |runs: &[Range<usize>], of: &Signal| -> Vec<Occasion> {
        let n = of.values.len();
        let low = |run: &Range<usize>| of.values[run.clone()].iter().copied().fold(f64::INFINITY, f64::min);
        runs.iter().map(|r| Occasion { at: r.start, value: low(r), whole: r.start > 0 && r.end < n }).collect()
    };
    let draft = |a: &Signal, b: &Signal, weight| Draft {
        kind: Kind::Together,
        before: format!("{} > {} -> {} > ", a.name, a.level, b.name),
        after: "",
        of: Of::Percent,
        up: false,
        weight,
        occasions: least(&a.loose, b),
    };
    let programs = || others.iter().filter(|s| s.of == Of::Percent);
    let half = cpu.values.len() / 2;
    // Whoever works as hard while it is not busy is not behind it.
    let at_rest = |s: &Signal| {
        let mut idle: Vec<f64> =
            s.values.iter().zip(&cpu.strict).filter(|(_, busy)| !**busy).map(|(v, _)| *v).collect();
        idle.sort_unstable_by(f64::total_cmp);
        idle.get(idle.len() / 2).copied().unwrap_or(0.0)
    };
    // The two that never do less than so much while the CPU is busy.
    // A tenth of what it is busy with, at least.
    let share = cpu.level.parse::<f64>().unwrap_or(0.0) * cores as f64 / 10.0;
    let mut culprits: Vec<(f64, Draft)> = programs()
        .map(|s| (at_rest(s), draft(cpu, s, 3e18)))
        .filter_map(|(rest, d)| {
            let least = d.first_half(half).map(|(_, least)| least).filter(|least| *least > rest * 2.0)?;
            Some((least, d))
        })
        .filter(|(least, _)| *least >= share)
        .collect();
    culprits.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Draft> = culprits.into_iter().take(2).map(|(_, d)| d).collect();
    // That the CPU is as busy as ever while something runs is no news.
    let ordinary = cpu.values.iter().sum::<f64>() / cpu.values.len() as f64;
    let news = |d: &Draft| d.first_half(half).is_some_and(|(_, extreme)| extreme > ordinary * 1.5);
    out.extend(programs().filter(|s| s.works()).map(|s| draft(s, cpu, s.work)).filter(news));
    out
}

/// Pairs of which one brings the other along, and how many pairs were compared.
fn together(signals: &[Signal], past: &Past) -> (usize, Vec<Draft>) {
    let half = past.times.len() / 2;
    // A part of a signal by itself: when it may be at work, and how long until it is for certain.
    let part = |s: &Signal, at: Range<usize>| {
        let within = |r: &Range<usize>| r.start.max(at.start) - at.start..r.end.min(at.end) - at.start;
        let work = s.loose.iter().filter(|r| r.start < at.end && r.end > at.start).map(within).collect::<Vec<_>>();
        (work, waits(&s.strict[at.clone()]))
    };
    let n = past.times.len();
    let able: Vec<(&Signal, [_; 3])> = signals
        .iter()
        .skip(1)
        .filter(|s| s.works())
        .map(|s| (s, [part(s, 0..half), part(s, half..n), part(s, 0..n)]))
        .filter(|(_, [early, late, _])| early.0.len() >= OCCASIONS && late.0.len() >= OCCASIONS)
        .collect();
    // What is nearly always there follows on everything.
    let busy = |work: &[Range<usize>]| work.iter().map(ExactSizeIterator::len).sum::<usize>();
    let mut found: Vec<(f64, usize, usize)> = Vec::new();
    for (i, (_, a)) in able.iter().enumerate() {
        for (j, (_, b)) in able.iter().enumerate().filter(|(j, (_, b))| *j != i && busy(&b[0].0) * 2 <= half) {
            let chance = |part: usize| {
                let (runs, waits) = (&a[part].0, &b[part].1);
                luck(runs, waits, longest(runs, waits, 0, u32::MAX).max(AT_ONCE), waits.len() / 20 + 1)
            };
            // The whole past is the test. It takes two that go about their business the same way all the time, so
            // each half has to agree: two that merely had the same busy hour stop there. The halves are no two
            // tests to be multiplied, for whoever keeps to a clock meets the same way in both.
            let agree = chance(0) < 1.0 && chance(1) < 1.0;
            found.push((if agree { chance(2) } else { 1.0 }, i, j));
        }
    }
    let pairs = found.len();
    let chances: Vec<f64> = found.iter().map(|f| f.0).collect();
    let passes = discoveries(&chances, FLUKES);
    found.retain(|f| f.0 <= passes);
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut out = Vec::new();
    let mut said: Vec<(usize, usize)> = Vec::new();
    for (p, i, j) in found {
        // The other way round it would say the same again.
        if said.contains(&(j, i)) {
            continue;
        }
        said.push((i, j));
        let (a, b) = (able[i].0, able[j].0);
        out.push(Draft {
            kind: Kind::Together,
            before: format!("{} > {} -> {} > {} within ", a.name, a.level, b.name, b.level),
            after: "",
            of: Of::Time,
            up: true,
            weight: 1e18 * (1.0 - p),
            occasions: past.answers(&a.loose, &b.strict),
        });
    }
    (pairs, out)
}

/// A law without its limit, and everything that is known about where it would have to be.
struct Draft {
    kind: Kind,
    /// The law up to the limit, and what follows on it.
    before: String,
    after: &'static str,
    of: Of,
    /// The limit is the highest value allowed, not the lowest.
    up: bool,
    /// The heavier of two of a kind comes first.
    weight: f64,
    occasions: Vec<Occasion>,
}

impl Draft {
    /// The usual and the most extreme value of some occasions, both as logarithms. Those that were not seen whole count
    /// only for the extreme.
    fn sum_up<'a>(&self, some: impl Iterator<Item = &'a Occasion> + Clone) -> Option<(f64, f64)> {
        let log = |o: &Occasion| ln(o.value.max(1e-9));
        let mut whole: Vec<f64> = some.clone().filter(|o| o.whole).map(log).collect();
        whole.sort_unstable_by(f64::total_cmp);
        let usual = whole.get(whole.len() / 2).copied()?;
        let extreme = some.map(log).reduce(if self.up { f64::max } else { f64::min })?;
        Some((usual, extreme))
    }

    /// The usual and the extreme value in the first half, if that is enough to say something definite.
    fn first_half(&self, half: usize) -> Option<(f64, f64)> {
        let early = self.occasions.iter().filter(|o| o.at < half);
        let (usual, extreme) = self.sum_up(early.clone())?;
        let sharp = (usual - extreme).abs() <= -ln(SHARP);
        (sharp && early.filter(|o| o.whole).count() >= OCCASIONS).then(|| (exp(usual), exp(extreme)))
    }

    /// How far beyond the usual the second half went, if the extreme of the first is 1.
    fn need(&self, half: usize) -> Option<f64> {
        let (usual, extreme) = self.first_half(half)?;
        let (usual, extreme) = (ln(usual), ln(extreme));
        let late = self.occasions.iter().filter(|o| o.at >= half).map(|o| ln(o.value.max(1e-9)));
        let need = late.map(|v| if self.up { v - usual } else { usual - v }).fold(0.0, f64::max);
        Some(need / Self::spread(usual, extreme))
    }

    /// The distance between the two, and never nothing: what was always the same can still be a tenth more.
    fn spread(usual: f64, extreme: f64) -> f64 {
        (usual - extreme).abs().max(0.1)
    }

    /// The law, with a limit that leaves `room`. `None` if it would not say much.
    fn finish(&self, room: f64) -> Option<Custom> {
        let (usual, extreme) = self.sum_up(self.occasions.iter())?;
        let far = room * Self::spread(usual, extreme);
        let limit = if self.up { usual + far } else { usual - far };
        let (mut limit, mut text) = self.of.scale().round(exp(limit), self.up);
        // Nothing may be at the limit itself, only within a time.
        let values = self.occasions.iter().map(|o| o.value);
        let furthest = values.reduce(if self.up { f64::max } else { f64::min })?;
        if self.of != Of::Time && if self.up { limit <= furthest } else { limit >= furthest } {
            let beyond = if self.up { furthest * (1.0 + 1e-9) } else { furthest * (1.0 - 1e-9) };
            (limit, text) = self.of.scale().round(beyond, self.up);
        }
        // Five times the usual is no limit, and a share of the machine is below 100 whatever happens.
        let whole_machine = self.kind == Kind::Most && self.weight >= 1e18 && self.of == Of::Percent;
        if (ln(limit) - usual).abs() > ln(5.0) || whole_machine && limit >= 100.0 {
            return None;
        }
        let law = read(&format!("{}{text}{}", self.before, self.after)).ok()?;
        let last = &self.occasions[self.occasions.len().saturating_sub(DRAWN)..];
        let near = |o: &Occasion| if self.up { o.value / limit } else { limit / o.value };
        Some(Custom {
            law,
            kind: self.kind,
            times: self.occasions.iter().filter(|o| o.whole).count(),
            nearness: last.iter().map(|o| near(o).clamp(0.0, 1.0) as f32).collect(),
            usual: self.of.words(exp(usual)),
            extreme: self.of.words(exp(extreme)),
            up: self.up,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::laws::Trial;
    use omni_collect::{ProcessSample, Source, SyntheticSource};
    use omni_core::Pcg32;

    fn demo(seed: u64, n: usize) -> Vec<Snapshot> {
        let mut source = SyntheticSource::new(seed);
        (0..n).map(|_| source.sample().unwrap()).collect()
    }

    fn mined<'a>(samples: impl IntoIterator<Item = &'a Snapshot>) -> Customs {
        let mut ledger = Ledger::new(Some(1541)).whole();
        samples.into_iter().for_each(|s| ledger.observe(s));
        ledger.mine()
    }

    fn texts(customs: &Customs) -> Vec<String> {
        customs.list.iter().map(|c| c.law.text().to_owned()).collect()
    }

    /// A machine with these programs and nothing else, a sample a second; a value is percent of a core.
    fn machine(programs: &[(&str, Vec<f32>)]) -> Vec<Snapshot> {
        let blank = &demo(1, 1)[0];
        let pid = |i: usize| 100 + i as u32;
        (0..programs[0].1.len())
            .map(|t| {
                let mut s = blank.clone();
                s.timestamp_ms += t as u64 * 1_000;
                s.cpu.total = programs.iter().map(|(_, cpu)| cpu[t]).sum::<f32>() / 12.0;
                let process = |(i, (name, cpu)): (usize, &(&str, Vec<f32>))| ProcessSample {
                    pid: pid(i),
                    name: (*name).into(),
                    cpu: cpu[t],
                    ..blank.processes[0].clone()
                };
                s.processes = programs.iter().enumerate().map(process).collect();
                s
            })
            .collect()
    }

    /// `n` samples of somebody who works for up to `busy` seconds and rests for up to `idle`.
    fn worker(rng: &mut Pcg32, n: usize, busy: u32, idle: u32) -> Vec<f32> {
        let mut out = Vec::new();
        while out.len() < n {
            let rest = 6 + rng.below(idle) as usize;
            out.extend(std::iter::repeat_n(0.0, rest));
            let work = 3 + rng.below(busy) as usize;
            out.extend(std::iter::repeat_n(90.0, work));
        }
        out.truncate(n);
        out
    }

    #[test]
    fn a_day_at_the_desk_has_laws_that_nobody_wrote() {
        let samples = demo(7, 1_500);
        let customs = mined(&samples);
        let texts = texts(&customs);
        for begin in ["rustc > ", "rx > ", "cpu > ", "mem < ", "rustc.mem < "] {
            assert!(texts.iter().any(|t| t.starts_with(begin)), "{begin}: {texts:#?}");
        }
        // A build takes 22 seconds, and the next one begins 75 after the last.
        let build = customs.list.iter().find(|c| c.kind == Kind::Over && c.law.text().starts_with("rustc")).unwrap();
        assert_eq!((build.times, build.nearness.len()), (20, 20));
        let Some(limit) = build.law.shortest_span() else { panic!() };
        assert!((18_000..=25_000).contains(&limit), "{}", build.law);
        assert!(customs.list.iter().any(|c| c.kind == Kind::Together && c.law.text().contains("-> rustc > ")));
        assert!(customs.stood * 10 >= customs.written * 8 && customs.room < 1.5, "{customs:?}");
        // The judge who reads the snapshots themselves finds all of them kept.
        let mut trial = Trial::new(customs.list.iter().map(|c| c.law.clone()).collect());
        samples.iter().for_each(|s| trial.take(s));
        let report = trial.close();
        assert_eq!((report.broken, report.unclear), (0, 0), "{}", report.text);
        // There is nothing to say yet about ten minutes of it, nor about nothing.
        assert!(!mined(&samples[..100]).list.iter().any(|_| true) && mined([]).list.is_empty());
    }

    #[test]
    fn strangers_are_not_called_friends() {
        // Eight programs that have nothing to do with each other, and one that follows the first of them.
        let (mut friends, mut flukes, mut pairs) = (0, 0, 0);
        for seed in 0..30 {
            let mut rng = Pcg32::new(seed, 4);
            let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
            let mut programs: Vec<(&str, Vec<f32>)> =
                names.into_iter().map(|name| (name, worker(&mut rng, 3_000, 9, 90))).collect();
            let mut after = programs[0].1.clone();
            after.rotate_right(3);
            programs.push(("after", after));
            let customs = mined(&machine(&programs));
            pairs += customs.pairs;
            for text in texts(&customs).iter().filter(|t| t.contains(" -> ") && t.contains(" within ")) {
                let who: Vec<&str> = text
                    .split(' ')
                    .filter(|w| w.len() == 1 && w.chars().all(char::is_alphabetic) || *w == "after")
                    .collect();
                match (who[0], who[1]) {
                    (a, b) if a == b => {}
                    ("a", "after") | ("after", "a") => friends += 1,
                    _ => flukes += 1,
                }
            }
        }
        assert_eq!(pairs, 30 * 9 * 8);
        assert!(friends >= 28, "{friends} of 30");
        assert!(flukes <= 5, "{flukes} flukes");
    }

    #[test]
    fn those_who_keep_to_a_clock_are_not_friends_for_that() {
        // Eight or sixteen programs that do something every two, five or ten minutes, each at a time of its own. Every
        // coincidence comes back as surely as they do.
        for (period, programs) in [(120, 16), (300, 8), (300, 16), (600, 8), (600, 16)] {
            let n = 14 * 600;
            let past = Past { times: (0..n as u64).map(|t| t * 1_000).collect(), torn: vec![false; n], pace: 1_000 };
            let mut fooled = 0;
            for seed in 0..100 {
                let mut rng = Pcg32::new(seed, 77);
                let mut clockwork = |i: usize| {
                    let (phase, busy) = (rng.below(period as u32) as usize, 3 + rng.below(4) as usize);
                    let on = |t: usize| (t + period - phase) % period < busy;
                    let column = (0..n).map(|t| if on(t) { 90.0 } else { 0.0 }).collect();
                    Signal::new(format!("p{i}"), Of::Percent, column, 1.0, n / 2)
                };
                // The first one is the CPU's place.
                let signals: Vec<Signal> = (0..=programs).map(&mut clockwork).collect();
                let (pairs, friends) = together(&signals, &past);
                assert_eq!(pairs, programs * (programs - 1));
                fooled += usize::from(!friends.is_empty());
            }
            assert!(fooled <= 10, "{fooled} of 100, every {period} s, {programs} programs");
        }
    }

    #[test]
    fn a_limit_lies_beyond_the_highest_value() {
        // Whole degrees, as sensors have them.
        for usual in 20..100 {
            for highest in usual..usual + 30 {
                let value = |at: usize| f64::from(if at == 5 { highest } else { usual });
                let occasions = (0..12).map(|at| Occasion { at, value: value(at), whole: true }).collect();
                let before = "temp < ".to_owned();
                let of = Of::Degrees;
                let draft = Draft { kind: Kind::Most, before, after: "", of, up: true, weight: 1.0, occasions };
                let law = draft.finish(1.0).unwrap().law;
                let limit: f64 = law.text().strip_prefix("temp < ").unwrap().parse().unwrap();
                assert!(limit > f64::from(highest), "{law} for {usual} and {highest}");
            }
        }
    }

    #[test]
    fn what_a_program_held_before_it_worked_counts() {
        let mut rng = Pcg32::new(4, 4);
        let mut late = vec![0.0; 300];
        late.extend(worker(&mut rng, 900, 6, 20));
        let mut samples = machine(&[("w", late)]);
        for (t, s) in samples.iter_mut().enumerate() {
            s.processes[0].memory = if (70..75).contains(&t) { 4 << 30 } else { (3 << 30) + t as u64 };
        }
        let customs = mined(&samples);
        let laws: Vec<Law> = customs.list.iter().map(|c| c.law.clone()).collect();
        assert!(laws.iter().any(|l| l.text().starts_with("w.mem < ")), "{:?}", texts(&customs));
        let mut trial = Trial::new(laws);
        samples.iter().for_each(|s| trial.take(s));
        let report = trial.close();
        assert_eq!(report.broken, 0, "{}", report.text);
    }

    #[test]
    fn what_changes_is_no_law() {
        // The first one takes as long as ever; the second one takes longer and longer after a while.
        let mut rng = Pcg32::new(3, 3);
        let rounds = 24_usize;
        let (mut steady, mut slower) = (Vec::new(), Vec::new());
        for i in 0..rounds {
            let work = 8 + rng.below(3) as usize;
            steady.extend((0..60).map(|t| if t < work { 80.0 } else { 0.0 }));
            slower.extend(
                (0..60).map(|t| if (15..25 + i % 2 + 4 * i.saturating_sub(15)).contains(&t) { 80.0 } else { 0.0 }),
            );
        }
        let customs = mined(&machine(&[("steady", steady), ("slower", slower)]));
        let texts = texts(&customs);
        assert!(texts.iter().any(|t| t.starts_with("steady > ") && t.contains("-> steady < ")), "{texts:#?}");
        assert!(!texts.iter().any(|t| t.starts_with("slower > ") && t.contains("-> slower < ")), "{texts:#?}");
        assert!(customs.kept < customs.written);
    }

    #[test]
    fn a_silence_is_nobodys_work() {
        let mut rng = Pcg32::new(8, 3);
        let mut samples = machine(&[("w", worker(&mut rng, 1_400, 6, 40))]);
        let asleep = samples.iter().position(|s| s.timestamp_ms % 1_000 == 0 && s.processes[0].cpu > 0.0).unwrap();
        let middle =
            (700..1_400).find(|&i| samples[i].processes[0].cpu > 0.0 && samples[i - 1].processes[0].cpu > 0.0).unwrap();
        assert!(asleep < middle);
        // The laptop is closed for an hour while w works.
        samples[middle..].iter_mut().for_each(|s| s.timestamp_ms += 3_600_000);
        let customs = mined(&samples);
        let work = customs.list.iter().find(|c| c.kind == Kind::Over && c.law.text().starts_with("w > ")).unwrap();
        assert!(work.law.shortest_span().unwrap() <= 15_000, "{}", work.law);
    }

    #[test]
    fn it_forgets_as_if_it_had_never_known() {
        let samples = demo(9, 1_300);
        let mut ledger = Ledger { most: 1_024, ..Ledger::new(Some(1541)) };
        samples.iter().for_each(|s| ledger.observe(s));
        assert_eq!((ledger.len(), ledger.seen(), ledger.is_empty()), (1_024, 1_300, false));
        let short = |c: &Customs| {
            let laws = c.list.iter().filter(|c| !c.law.text().contains(".mem"));
            laws.map(|c| (c.law.text().to_owned(), c.times)).collect::<Vec<_>>()
        };
        // Memory is remembered in pieces of sixty-four samples, which may begin a little earlier.
        assert_eq!(short(&ledger.mine()), short(&mined(&samples[1_300 - 1_024..])));
        // Who is gone for good is gone.
        let quiet = machine(&[("other", vec![50.0; 1_300])]);
        quiet.iter().for_each(|s| ledger.observe(s));
        assert_eq!(ledger.programs.len(), 1);
    }

    #[test]
    fn odd_names_are_quoted() {
        let mut rng = Pcg32::new(8, 5);
        let names = ["Web Content", "load", "x.mem", "say \"hi\"", "all*", "two\nlines", "a\ttab"];
        let programs: Vec<(&str, Vec<f32>)> = names.iter().map(|n| (*n, worker(&mut rng, 900, 6, 50))).collect();
        let samples = machine(&programs);
        let customs = mined(&samples);
        let laws = texts(&customs).join("\n");
        for name in ["\"Web Content\" > ", "load.cpu > ", "x.mem.cpu > ", "\"Web Content.mem\" < "] {
            assert!(laws.contains(name), "{name} in {laws}");
        }
        assert!(!["say", "all", "two", "tab"].iter().any(|name| laws.contains(name)), "{laws}");
        let mut trial = Trial::new(customs.list.iter().map(|c| c.law.clone()).collect());
        samples.iter().for_each(|s| trial.take(s));
        assert_eq!(trial.close().broken, 0);
    }
}
