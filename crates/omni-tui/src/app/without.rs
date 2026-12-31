//! The same past, without one program.
//!
//! Every sample says what a program used, so what the machine would have looked like without it is a
//! subtraction, except for all that nobody can know. Some CPU time is in no row: that of programs which came and went
//! between two lists, and of those that omni may not look into. On a machine that was busy to the last core others would
//! have taken what the program left, and would have been done with it sooner. Nothing tells how much of its memory was
//! shared, or what was swapped out to make room for it. So the answer is not one number but the two it
//! must lie between, and a law is only acquitted or convicted if it is so at every value in between
//! ([`Law::between`](omni_core::Law::between)).
//!
//! What a program makes others do is not in its row either. If an [experiment](super::experiment) has measured
//! it, that is taken away with it.

use super::experiment::Findings;
use super::history::{DOTS, History};
use super::laws::{Alibi, Watched};
use omni_collect::{ProcessKey, ProcessSample, Snapshot};
use omni_core::pyramid::Merge;
use omni_core::{Pyramid, Ring};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// From here on, in percent of the whole machine, somebody may have been waiting for a core.
const BUSY: f32 = 95.0;
/// The most samples that are looked back upon at once.
const MOST: usize = 3_600;

/// `roots` and all their descendants, parents before their children.
pub(super) fn family(shot: &Snapshot, roots: impl IntoIterator<Item = ProcessKey>) -> Vec<ProcessKey> {
    let mut all: Vec<ProcessKey> = roots.into_iter().collect();
    if all.is_empty() {
        return all;
    }
    let mut pids: HashSet<u32> = all.iter().map(|k| k.pid).collect();
    let mut before = 0;
    // Nearly always one pass finds all of them and the next one that there are no more.
    while before < all.len() {
        before = all.len();
        for p in &shot.processes {
            if p.parent.is_some_and(|parent| pids.contains(&parent)) && pids.insert(p.pid) {
                all.push(p.key());
            }
        }
    }
    all
}

/// What an experiment has shown a program to cause, all in percent of a core.
#[derive(Clone, Debug, PartialEq)]
pub struct Causes {
    /// What it used itself.
    own: f64,
    /// What all others use because of it, at least and at most.
    others: [f64; 2],
    /// What those use for which that was shown.
    moved: Vec<(Arc<str>, [f64; 2])>,
}

impl Causes {
    /// What `found` says, if there is anything to say.
    #[must_use]
    pub fn of(found: &Findings) -> Option<Self> {
        let ends = |e: &omni_core::trial::Effect| [e.low, e.high];
        (found.own.mean > 0.0 && !found.moved.is_empty()).then(|| Self {
            own: found.own.mean,
            others: ends(&found.others),
            moved: found.moved.iter().map(|(name, e)| (Arc::clone(name), ends(e))).collect(),
        })
    }
}

/// The program that is thought away: every process of that name, with everything that ever ran below them.
#[derive(Clone, Debug)]
pub struct Program {
    /// Its name.
    pub name: Arc<str>,
    causes: Option<Causes>,
    /// The first sample in which it ran, and the last.
    span: Option<(u64, u64)>,
    /// Its processes, also those whose parents have left.
    members: Vec<ProcessKey>,
    /// Work that others may have had to put off for it, in percent of a core times milliseconds.
    behind: f64,
    last_ms: Option<u64>,
}

impl Program {
    /// The program `name`, and what an experiment has shown it to cause, if there was one.
    #[must_use]
    pub const fn new(name: Arc<str>, causes: Option<Causes>) -> Self {
        Self { name, causes, span: None, members: Vec::new(), behind: 0.0, last_ms: None }
    }

    /// The same program before anything has happened, but who belongs to it and since when is not forgotten.
    fn again(self) -> Self {
        Self { behind: 0.0, last_ms: None, ..self }
    }

    /// Whether it has run at any of the samples.
    #[must_use]
    pub const fn ran(&self) -> bool {
        self.span.is_some()
    }

    /// Whether what it makes others do is known, too.
    #[must_use]
    pub const fn knows_causes(&self) -> bool {
        self.causes.is_some()
    }

    /// What is gone from `shot`, sample number `seq`, without it.
    pub(super) fn gone(&mut self, seq: u64, shot: &Snapshot) -> Gone {
        let alive = |k: &ProcessKey| shot.process(k.pid).is_some_and(|p| p.key() == *k);
        self.members.retain(alive);
        let named = shot.processes.iter().filter(|p| p.name == self.name && p.pid > 1);
        let mut roots = std::mem::take(&mut self.members);
        named.map(ProcessSample::key).for_each(|k| {
            if !roots.contains(&k) {
                roots.push(k);
            }
        });
        self.members = family(shot, roots);
        let mut gone = Gone { pids: self.members.iter().map(|k| k.pid).collect(), ..Gone::default() };

        let (mut listed, mut resident, mut unread) = (0.0, 0, false);
        for p in &shot.processes {
            listed += f64::from(p.cpu);
            resident += p.memory;
            if gone.has(p.pid) {
                gone.cpu += f64::from(p.cpu);
                gone.memory += p.memory;
                unread |= p.memory == 0;
            }
        }
        let used = f64::from(shot.cpu.total) * shot.cpu.per_core.len().max(1) as f64;
        // CPU time that is in no row may have been its own, whether it is in the list or not.
        gone.unlisted = (used - listed).max(0.0);
        let present = !gone.pids.is_empty();
        gone.recent = present || self.span.is_some_and(|(_, last)| last + 1 == seq);
        if present {
            let (first, last) = self.span.unwrap_or((seq, seq));
            self.span = Some((first.min(seq), last.max(seq)));
        }
        gone.since = self.span.is_some_and(|(first, _)| first <= seq);
        gone.swapped = shot.memory.swap_used;
        if unread || gone.swapped > 0 {
            gone.unlisted_memory = shot.memory.used.saturating_sub(resident);
        }

        if let Some(causes) = &self.causes {
            // As much of the effect as there was of the cause; if there was more of it, perhaps no more than was seen.
            let share = gone.cpu / causes.own;
            let scaled = |[low, high]: [f64; 2]| {
                let ends = [low, high].map(|e| [e * share.min(1.0), e * share]);
                let ends = [ends[0][0], ends[0][1], ends[1][0], ends[1][1]];
                [ends.iter().copied().fold(f64::MAX, f64::min), ends.iter().copied().fold(f64::MIN, f64::max)]
            };
            let mut sum = [0.0; 2];
            for (name, effect) in &causes.moved {
                let of = shot.processes.iter().filter(|p| p.name == *name && !gone.has(p.pid));
                let most: f64 = of.map(|p| f64::from(p.cpu)).sum();
                let effect = scaled(*effect).map(|e| e.min(most));
                sum = [sum[0] + effect[0], sum[1] + effect[1]];
                gone.moved.push((Arc::clone(name), effect));
            }
            let all = scaled(causes.others);
            gone.caused = [sum[0].min(all[0]), sum[1].max(all[1])];
        }

        // Work that was held up is done as soon as there is room for it, and so would not have been there later.
        let rest = (used - gone.cpu).max(0.0);
        let step = self.last_ms.map_or(0, |last| shot.timestamp_ms.saturating_sub(last)) as f64;
        self.last_ms = Some(shot.timestamp_ms);
        if step > 0.0 {
            gone.late = (self.behind / step).min(rest);
            self.behind -= gone.late * step;
        }
        gone.busy = gone.cpu > 0.0 && shot.cpu.total >= BUSY;
        if gone.busy {
            self.behind += gone.cpu * step;
        }
        gone
    }
}

/// What one sample loses with a program. CPU is in percent of a core.
#[derive(Clone, Debug, Default)]
pub struct Gone {
    pids: HashSet<u32>,
    cpu: f64,
    /// In bytes; pages shared with others are counted in full.
    memory: u64,
    /// What no process is known to have used.
    unlisted: f64,
    unlisted_memory: u64,
    /// Memory that is swapped out, and that others may have back.
    swapped: u64,
    /// Others may have wanted what it used, …
    busy: bool,
    /// … and may have done this much now for that reason.
    late: f64,
    /// It ran in this sample or in the one before.
    recent: bool,
    /// It has run at some time until now. What it did may not be over: the machine stays warm for a while.
    since: bool,
    /// What others use because of it, at least and at most: all of them, and each.
    caused: [f64; 2],
    moved: Vec<(Arc<str>, [f64; 2])>,
}

impl Gone {
    /// Whether the process is one of those that are gone.
    #[must_use]
    pub fn has(&self, pid: u32) -> bool {
        self.pids.contains(&pid)
    }

    /// How many processes are gone.
    #[must_use]
    pub fn count(&self) -> usize {
        self.pids.len()
    }

    /// Bytes per second. What a program has sent last may be counted when it is gone.
    #[must_use]
    pub const fn traffic(&self, was: f64) -> [f64; 2] {
        [if self.recent { 0.0 } else { was }, was]
    }

    /// Something that outlasts it, such as heat.
    #[must_use]
    pub const fn lasting(&self, was: f64) -> [f64; 2] {
        [if self.since { was.min(0.0) } else { was }, was]
    }

    /// CPU of the whole machine, in percent.
    #[must_use]
    pub fn total(&self, shot: &Snapshot) -> [f64; 2] {
        let (was, cores) = (f64::from(shot.cpu.total), shot.cpu.per_core.len().max(1) as f64);
        let low = was - (self.cpu + self.caused[1] + self.unlisted + self.late) / cores;
        let high = was - (self.cpu + self.caused[0]) / cores;
        [low, if self.busy { high.max(was) } else { high }].map(|v| v.clamp(0.0, 100.0))
    }

    /// CPU of the busiest core. Which core a program ran on is not known, nor where others would have run.
    #[must_use]
    pub fn busiest(&self, shot: &Snapshot) -> [f64; 2] {
        let Some(was) = shot.cpu.per_core.iter().copied().reduce(f32::max).map(f64::from) else { return [f64::NAN; 2] };
        let low = was - (self.cpu + self.caused[1].max(0.0) + self.unlisted + self.late);
        let high = if self.busy { 100.0 } else { (was - self.caused[0].min(0.0)).min(100.0) };
        [low.max(self.total(shot)[0]).min(was), high]
    }

    /// CPU of the programs that `named` picks and that are still there, in percent of a core, if they used `was`.
    #[must_use]
    pub fn others(&self, was: f64, named: impl Fn(&str) -> bool) -> [f64; 2] {
        let sum = |sum: [f64; 2], e: [f64; 2]| [sum[0] + e[0], sum[1] + e[1]];
        let [least, most] = self.moved.iter().filter(|(name, _)| named(name)).map(|(_, e)| *e).fold([0.0; 2], sum);
        [was - most - self.late, was - least + if self.busy { self.cpu } else { 0.0 }].map(|v| v.max(0.0))
    }

    /// Memory in use, in bytes.
    #[must_use]
    pub fn memory(&self, shot: &Snapshot) -> [u64; 2] {
        let was = shot.memory.used;
        if !self.since {
            return [was; 2];
        }
        let least = was.saturating_sub(self.memory).saturating_sub(self.unlisted_memory);
        // What had to make room for it would still be there.
        let most = was.saturating_sub(self.memory).saturating_add(self.swapped).min(shot.memory.total);
        [least, most.max(was)]
    }
}

/// One sample without the program: what CPU and memory would have been, in percent, between two values each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// CPU of the whole machine.
    pub cpu: [f32; 2],
    /// Memory in use.
    pub mem: [f32; 2],
    /// Processes that would not have been there.
    pub gone: u32,
}

impl Moment {
    /// The higher of each of their values.
    #[must_use]
    pub fn higher(self, other: Self) -> Self {
        let higher = |a: [f32; 2], b: [f32; 2]| [a[0].max(b[0]), a[1].max(b[1])];
        Self { cpu: higher(self.cpu, other.cpu), mem: higher(self.mem, other.mem), gone: self.gone.max(other.gone) }
    }
}

/// What a stretch of samples came to: the highest values, and all about the sample that is kept whole of it.
#[derive(Clone, Debug)]
struct Stretch {
    top: Moment,
    busiest: (u64, f32, Moment),
}

impl Merge for Stretch {
    fn merge(&mut self, newer: &Self) {
        self.top = self.top.higher(newer.top);
        // The first of equals, as in the history.
        if newer.busiest.1 > self.busiest.1 {
            self.busiest = newer.busiest;
        }
    }
}

/// The past without a program, from the oldest sample that was kept whole when the question was asked.
#[derive(Clone, Debug)]
pub struct Without {
    program: Program,
    /// Number of the first sample.
    base: u64,
    moments: Ring<Moment>,
    /// All of them, by dots: `None` before the first.
    deep: Pyramid<Option<Stretch>>,
    /// The CPU of all of them added up, and the highest, as it would have been and as it was.
    sum: ([f64; 2], f64),
    peak: ([f32; 2], f32),
    laws: Vec<Alibi>,
    /// Their numbers.
    numbers: Vec<usize>,
}

impl Without {
    /// Thinks `program` away from everything in `history`, and judges `laws` again.
    #[must_use]
    pub fn new(program: Program, history: &History, laws: &[Watched]) -> Self {
        let end = history.latest_seq().map_or(0, |seq| seq + 1);
        let base = history.first_seq().max(end.saturating_sub(MOST as u64));
        let numbers = laws.iter().map(Watched::number).collect();
        let laws = laws.iter().map(|w| Alibi::new(w.law())).collect();
        let moments = Ring::with_capacity(history.capacity().min(MOST));
        let mut me = Self {
            program: program.again(),
            base,
            moments,
            deep: Pyramid::joining(DOTS, base, &None),
            sum: ([0.0; 2], 0.0),
            peak: ([0.0; 2], 0.0),
            laws,
            numbers,
        };
        (base..end).filter_map(|seq| history.snapshot(seq)).for_each(|shot| me.add(shot));
        me.laws.iter_mut().for_each(Alibi::settle);
        me
    }

    /// Takes in the newest sample.
    pub fn take(&mut self, shot: &Snapshot) {
        self.add(shot);
        self.laws.iter_mut().for_each(Alibi::glance);
    }

    fn add(&mut self, shot: &Snapshot) {
        let gone = self.program.gone(self.span().end, shot);
        self.laws.iter_mut().for_each(|law| law.take(shot, &gone));
        let whole = shot.memory.total.max(1) as f64;
        let moment = Moment {
            cpu: gone.total(shot).map(|v| v as f32),
            mem: gone.memory(shot).map(|v| (v as f64 / whole * 100.0) as f32),
            gone: gone.count() as u32,
        };
        let was = shot.cpu.total;
        self.deep.push(Some(Stretch { top: moment, busiest: (self.span().end, was, moment) }));
        self.moments.push(moment);
        for (i, cpu) in moment.cpu.into_iter().enumerate() {
            self.sum.0[i] += f64::from(cpu);
            self.peak.0[i] = self.peak.0[i].max(cpu);
        }
        self.sum.1 += f64::from(was);
        self.peak.1 = self.peak.1.max(was);
    }

    /// The same with other laws. Those it knows keep their record; the others are judged from the oldest sample on
    /// that is kept whole.
    #[must_use]
    pub fn judge(mut self, history: &History, laws: &[Watched]) -> Self {
        let mut known: HashMap<usize, Alibi> = self.numbers.drain(..).zip(self.laws.drain(..)).collect();
        let mut program = self.program.clone().again();
        let mut new: Vec<(usize, Alibi)> = Vec::new();
        new.extend(laws.iter().filter(|w| !known.contains_key(&w.number())).map(|w| (w.number(), Alibi::new(w.law()))));
        if !new.is_empty() {
            let end = history.latest_seq().map_or(0, |seq| seq + 1);
            for seq in history.first_seq().max(end.saturating_sub(MOST as u64))..end {
                let Some(shot) = history.snapshot(seq) else { continue };
                let gone = program.gone(seq, shot);
                new.iter_mut().for_each(|(_, law)| law.take(shot, &gone));
            }
            new.iter_mut().for_each(|(_, law)| law.settle());
        }
        known.extend(new);
        for number in laws.iter().map(Watched::number) {
            let Some(law) = known.remove(&number) else { continue };
            self.numbers.push(number);
            self.laws.push(law);
        }
        self
    }

    /// The program that is thought away.
    #[must_use]
    pub const fn program(&self) -> &Program {
        &self.program
    }

    /// Sample `seq`, if it is still known: a recent one, or one that the history still keeps whole.
    #[must_use]
    pub fn at(&self, seq: u64) -> Option<&Moment> {
        let single = self.moments.get_seq(seq.checked_sub(self.base)?);
        let whole = || self.deep.around(seq).flatten().find(|s| s.busiest.0 == seq).map(|s| &s.busiest.2);
        single.or_else(whole)
    }

    /// The highest values among the `2^zoom` samples of dot `index` that come before `end`, or where that is no
    /// longer known, in the shortest stretch around them.
    #[must_use]
    pub fn dot(&self, zoom: u32, index: u64, end: u64) -> Option<Moment> {
        if zoom == 0 {
            if let Some(moment) = self.at(index) {
                return Some(*moment);
            }
        }
        let single = |seq| self.at(seq).map(|&top| Some(Stretch { top, busiest: (seq, 0.0, top) }));
        self.deep.until(zoom, index, end, single).flatten().map(|stretch| stretch.top)
    }

    /// The samples it covers.
    #[must_use]
    pub fn span(&self) -> std::ops::Range<u64> {
        self.base..self.base + self.moments.total_pushed()
    }

    /// The mean and the highest CPU over all of them, and what they were.
    #[must_use]
    pub fn cpu(&self) -> [([f32; 2], f32); 2] {
        let count = self.moments.total_pushed().max(1) as f64;
        [(self.sum.0.map(|s| (s / count) as f32), (self.sum.1 / count) as f32), self.peak]
    }

    /// What becomes of the laws, in their order.
    #[must_use]
    pub fn laws(&self) -> &[Alibi] {
        &self.laws
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::model::{CpuSample, MemorySample, ProcState, ProcessSample};
    use omni_core::Law;
    use proptest::prelude::*;

    fn process(pid: u32, parent: u32, name: &str, cpu: f32) -> ProcessSample {
        let state = ProcState::Running;
        ProcessSample { pid, parent: Some(parent), name: name.into(), cpu, memory: 100, start_time: 1, state }
    }

    /// Two cores, and whatever the processes use together.
    fn shot(processes: Vec<ProcessSample>, at: u64) -> Snapshot {
        let total = (processes.iter().map(|p| p.cpu).sum::<f32>() / 2.0).min(100.0);
        Snapshot {
            timestamp_ms: at * 1_000,
            cpu: CpuSample { per_core: vec![total; 2], total, load: [1.0; 3] },
            memory: MemorySample { used: 1_000, total: 2_000, ..Default::default() },
            processes,
            ..Snapshot::default()
        }
    }

    fn program(name: &str) -> Program {
        Program::new(name.into(), None)
    }

    #[test]
    fn a_program_goes_with_everything_below_it() {
        let s = shot(
            vec![
                process(1, 0, "init", 0.0),
                process(10, 1, "cargo", 10.0),
                process(11, 10, "rustc", 60.0),
                process(12, 11, "ld", 10.0),
                process(20, 1, "rustc", 20.0),
                process(30, 1, "editor", 20.0),
            ],
            0,
        );
        let gone = program("cargo").gone(0, &s);
        assert_eq!((gone.count(), gone.cpu, gone.has(12), gone.has(20)), (3, 80.0, true, false));
        assert_eq!((gone.total(&s), gone.memory(&s)), ([20.0; 2], [700, 1_000]));
        assert_eq!(gone.busiest(&s), [20.0, 60.0]);
        let gone = program("rustc").gone(0, &s);
        assert_eq!((gone.count(), gone.total(&s)), (3, [15.0; 2]));
        let gone = program("init").gone(0, &s);
        assert_eq!((gone.count(), gone.total(&s)), (0, [60.0; 2]), "there is no machine without it");
        assert_eq!(program("nobody").gone(0, &s).total(&s), [60.0; 2]);
    }

    #[test]
    fn on_a_busy_machine_others_may_have_taken_what_it_left() {
        let s = shot(vec![process(10, 1, "hog", 120.0), process(11, 1, "waits", 80.0)], 0);
        let gone = program("hog").gone(0, &s);
        assert_eq!(gone.total(&s), [40.0, 100.0]);
        assert_eq!(gone.others(80.0, |name| name == "waits"), [80.0, 200.0]);
        // Who did nothing left nothing.
        let s = shot(vec![process(10, 1, "hog", 0.0), process(11, 1, "waits", 200.0)], 0);
        assert_eq!(program("hog").gone(0, &s).total(&s), [100.0; 2]);
    }

    #[test]
    fn cpu_time_that_is_in_no_row_may_have_been_its_own() {
        // Compilers that come and go between two lists: the machine is at 90, and 10 of it are in the list.
        let mut s = shot(vec![process(10, 1, "editor", 20.0)], 0);
        s.cpu.total = 90.0;
        assert_eq!(program("cc").gone(0, &s).total(&s), [10.0, 90.0]);
        // One that may not be looked into says nothing about its memory either.
        let secret =
            |memory| vec![process(10, 1, "editor", 20.0), ProcessSample { memory, ..process(11, 1, "secret", 0.0) }];
        let s = shot(secret(0), 0);
        assert_eq!(program("secret").gone(0, &s).memory(&s), [100, 1_000]);
        let s = shot(secret(300), 0);
        assert_eq!(program("secret").gone(0, &s).memory(&s), [700, 1_000]);
        // What was swapped out for it would still be there.
        let mut s = shot(secret(300), 0);
        s.memory.swap_used = 400;
        assert_eq!(program("secret").gone(0, &s).memory(&s), [100, 1_100]);
        assert_eq!(program("nobody").gone(0, &s).memory(&s), [1_000; 2]);
    }

    #[test]
    fn work_that_was_held_up_would_not_have_been_there_later() {
        let mut hog = program("hog");
        let mut total = |seq: u64, hog_cpu: f32, worker: f32| {
            let s = shot(vec![process(10, 1, "hog", hog_cpu), process(11, 1, "worker", worker)], seq);
            hog.gone(seq, &s).total(&s)
        };
        assert_eq!(total(0, 0.0, 40.0), [20.0; 2]);
        assert_eq!(total(1, 150.0, 50.0), [25.0, 100.0]);
        // 150 may be left over; the worker needs two samples for them, if it does nothing else.
        assert_eq!(total(2, 0.0, 100.0), [0.0, 50.0]);
        assert_eq!(total(3, 0.0, 100.0), [25.0, 50.0]);
        assert_eq!(total(4, 0.0, 100.0), [50.0; 2]);
    }

    #[test]
    fn who_once_belonged_to_it_always_does() {
        let mut make = program("make");
        let tree = vec![process(10, 1, "make", 0.0), process(11, 10, "sh", 0.0), process(12, 11, "cc", 80.0)];
        assert_eq!(make.gone(0, &shot(tree, 0)).count(), 3);
        // The shell has left, and so has make, and the compiler is an orphan. Its number is not enough to be taken for it.
        let orphan = process(12, 1, "cc", 80.0);
        assert_eq!(make.gone(1, &shot(vec![orphan.clone()], 1)).total(&shot(vec![orphan.clone()], 1)), [0.0; 2]);
        let other = ProcessSample { start_time: 2, ..orphan };
        assert_eq!(make.gone(2, &shot(vec![other], 2)).count(), 0);
    }

    #[test]
    fn what_was_known_stays_known_when_the_laws_change() {
        let mut history = History::new(16);
        for i in 0..8u64 {
            history.push(Arc::new(shot(vec![process(10, 1, "hog", 50.0)], i)));
        }
        let mut without = Without::new(program("hog"), &history, &[]);
        for i in 8..30u64 {
            let s = Arc::new(shot(vec![], i));
            without.take(&s);
            history.push(s);
        }
        // Its samples are gone, but the machine may still be warm from it.
        let law = super::super::laws::watch(Law::parse("load < 0.5").unwrap(), &history);
        let (span, was) = (without.span(), without.cpu());
        let without = without.judge(&history, &[law]);
        let answer = without.laws()[0].answer().unwrap();
        assert_eq!((answer.was, answer.least, answer.most), (16, 0, 16));
        // No more is forgotten for a new law, nor for one that goes; and those that stay keep their record.
        assert_eq!((without.span(), without.cpu()), (span.clone(), was));
        let mut laws = super::super::laws::Laws::default();
        laws.add(Law::parse("load < 0.5").unwrap(), &history);
        let mut without = without.judge(&history, &[]).judge(&history, laws.list());
        let next = shot(vec![], 30);
        without.take(&next);
        history.push(Arc::new(next));
        laws.add(Law::parse("cpu < 50").unwrap(), &history);
        let samples: Vec<u64> =
            without.judge(&history, laws.list()).laws().iter().map(|a| a.answer().unwrap().samples).collect();
        assert_eq!((samples, span), (vec![17, 16], 0..30));
    }

    #[test]
    fn what_an_experiment_found_goes_with_it() {
        let effect =
            |low: f64, high: f64| omni_core::trial::Effect { mean: f64::midpoint(low, high), low, high, p: 0.01 };
        let found = Findings {
            own: effect(10.0, 10.0),
            usual: None,
            others: effect(20.0, 30.0),
            machine: effect(0.0, 0.0),
            rest: [effect(0.0, 0.0); 3],
            moved: vec![("server".into(), effect(20.0, 30.0))],
            tested: 1,
        };
        let mut client = Program::new("client".into(), Causes::of(&found));
        assert!(client.knows_causes() && !program("client").knows_causes());
        let of = |client: f32, server: f32| {
            shot(vec![process(10, 1, "client", client), process(20, 1, "server", server)], 0)
        };
        let s = of(10.0, 50.0);
        assert_eq!(client.gone(0, &s).total(&s), [10.0, 15.0]);
        assert_eq!(client.gone(0, &s).others(50.0, |name| name == "server"), [20.0, 30.0]);
        // Half of the cause has half of the effect, twice of it as much again or no more, …
        let s = of(5.0, 50.0);
        assert_eq!(client.gone(0, &s).total(&s), [17.5, 20.0]);
        let s = of(20.0, 70.0);
        assert_eq!(client.gone(0, &s).total(&s), [5.0, 25.0]);
        // A program that holds others back leaves them more: the busiest core may even be busier than it was.
        let found =
            Findings { others: effect(-60.0, -50.0), moved: vec![("server".into(), effect(-60.0, -50.0))], ..found };
        let mut brake = Program::new("client".into(), Causes::of(&found));
        let s = of(10.0, 30.0);
        let gone = brake.gone(0, &s);
        assert_eq!((gone.total(&s), gone.busiest(&s)), ([40.0, 45.0], [20.0, 80.0]));
        // … and nobody used less than nothing.
        let s = of(10.0, 25.0);
        assert_eq!(client.gone(0, &s).total(&s), [0.0, 2.5]);
        // What the server did not use, somebody else must have: all of them together were measured, too.
        let mut s = of(10.0, 5.0);
        s.processes.push(process(30, 1, "editor", 45.0));
        s.cpu.total = 30.0;
        let gone = client.gone(0, &s);
        assert_eq!((gone.total(&s), gone.others(5.0, |name| name == "server")), ([10.0, 22.5], [0.0; 2]));
    }

    #[test]
    fn laws_are_judged_again() {
        let mut history = History::new(100);
        for i in 0..30u64 {
            // A build from 10 to 19 that fills half of the machine, and at 19 all of it.
            let cc = match i {
                10..19 => 100.0,
                19 => 180.0,
                _ => 0.0,
            };
            let mut processes = vec![process(20, 1, "editor", 20.0)];
            processes.extend((cc > 0.0).then(|| process(30, 1, "cc", cc)));
            let mut shot = shot(processes, i);
            shot.network.rx_rate = if cc > 0.0 { 10 } else { 0 };
            history.push(Arc::new(shot));
        }
        let law = |text: &str| super::super::laws::watch(Law::parse(text).unwrap(), &history);
        let laws =
            ["cpu < 50", "editor < 10", "mem < 50", "cc < 50", "cpu * mem < 50", "rx < 5", "load < 0.5"].map(law);
        let without = Without::new(program("cc"), &history, &laws);
        let answers: Vec<_> = without.laws().iter().map(Alibi::answer).collect();
        let known = |a: usize| answers[a].map(|a| (a.samples, a.was, a.least, a.most));
        assert_eq!(known(0), Some((30, 10, 0, 1)), "at the last one others may have taken over");
        assert_eq!(known(1), Some((30, 30, 21, 30)), "of nine later ones, the work may have been done by then");
        assert_eq!(known(2), Some((30, 30, 20, 30)), "how much of its memory was its own is not known");
        assert_eq!(known(3), Some((30, 10, 0, 0)));
        assert_eq!(known(4), None, "a product has no two ends");
        assert_eq!(known(5), Some((30, 10, 0, 10)), "traffic ends with the program");
        assert_eq!(known(6), Some((30, 30, 10, 30)), "but the load average outlasts it");
        assert_eq!(without.at(12).unwrap().cpu, [10.0; 2]);
        assert_eq!(without.at(19).unwrap().cpu, [10.0, 100.0]);
        assert_eq!(without.dot(2, 4, 30).unwrap().cpu, [10.0, 100.0]);
        assert_eq!(without.cpu(), [([7.0, 13.0], 28.0), ([10.0, 100.0], 100.0)]);
        assert_eq!((without.span(), without.at(30), without.program().ran()), (0..30, None, true));
        assert!(!Without::new(program("nobody"), &history, &laws).program().ran());
    }

    #[test]
    fn it_reaches_as_deep_as_the_history() {
        let mut history = History::new(50);
        let mut without = Without::new(program("cc"), &history, &[]);
        for i in 0..2_000u64 {
            let cc = if i % 100 == 7 { 150.0 } else { 0.0 };
            history.push(Arc::new(shot(vec![process(20, 1, "editor", 20.0), process(30, 1, "cc", cc)], i)));
            without.take(history.snapshot(i).unwrap());
        }
        assert!(history.first_seq() > 1_900);
        // A moment that is kept whole is kept without the program, too.
        let whole: Vec<u64> = (0..1_900).filter(|&seq| history.snapshot(seq).is_some()).collect();
        assert!(whole.len() > 10 && whole.iter().any(|seq| seq % 100 == 7), "{whole:?}");
        for seq in whole {
            let left = without.at(seq).unwrap_or_else(|| panic!("{seq} is not known")).cpu;
            assert_eq!(left[0], 10.0, "{seq}");
        }
        assert_eq!(without.dot(8, 0, 2_000).unwrap().cpu[0], 10.0);
        let [(mean, was), (_, peak)] = without.cpu();
        assert_eq!((mean[0], peak), (10.0, 85.0), "of all samples, not of those kept");
        assert!((was - 10.75).abs() < 0.01, "{was}");
    }

    proptest! {
        /// Taking a program away never adds to the machine, and what is left lies between nothing and what was.
        #[test]
        fn nothing_grows_by_what_is_missing(
            cpus in proptest::collection::vec((0u32..8, 0.0f32..80.0), 1..12), name in 0u32..4,
        ) {
            let named = |(i, &(parent, cpu)): (usize, &(u32, f32))| {
                process(i as u32 + 2, parent + 1, &format!("p{}", i % 4), cpu)
            };
            let s = shot(cpus.iter().enumerate().map(named).collect(), 0);
            let gone = program(&format!("p{name}")).gone(0, &s);
            let was = f64::from(s.cpu.total);
            for [low, high] in [gone.total(&s), gone.busiest(&s)] {
                let most = if was < 95.0 { was } else { 100.0 };
                prop_assert!(0.0 <= low && low <= high && high <= most, "{low} {high} {was}");
            }
            let left: f64 = s.processes.iter().filter(|p| !gone.has(p.pid)).map(|p| f64::from(p.cpu)).sum();
            // Unless the machine was full, the rest is what the rest used.
            if was < 95.0 {
                prop_assert!((gone.total(&s)[1] - left / 2.0).abs() < 1e-3);
            }
            prop_assert!(gone.memory(&s)[1] == s.memory.used);
        }
    }
}
