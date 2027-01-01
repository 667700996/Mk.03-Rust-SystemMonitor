//! A job that can wait, run in the lulls of the machine.
//!
//! `omni --lull 20m --within 2h -- backup` has twenty minutes of work and two hours for it. [`Pilot`] decides at every
//! sample whether the job should run until the next one. The forecast of omni says what the others will do in the next
//! minute; what comes after that is in the [`Plan`], which knows only the habits of the machine but looks as far as the deadline.
//! [`Lull`] keeps the accounts of a real job: which processes belong to it, how long it ran, what it was in the
//! way of.

use super::without::family;
use omni_collect::{ProcessKey, Snapshot};
use omni_core::Forecaster;
use omni_core::forecast::{Band, Fan};
use omni_core::lull::{Chain, Plan};
use std::ops::RangeInclusive;
use std::time::Duration;

/// Most steps a plan has, and the shortest step, in milliseconds.
const STEPS: u64 = 256;
const SHORTEST: u64 = 5_000;
/// What a beginning or an interruption costs, in milliseconds of a machine that is all in use.
const SWITCH: f64 = 500.0;
/// How often a plan is made anew in all the time there is, from what has been learned since.
const PLANS: u64 = 32;
/// Samples the forecast learns from, and how many it has to have seen before it is asked: the first ones know so little
/// that they expect everything, and a calm machine would be taken for one about to be busy.
const MEMORY: usize = 600;
const SEASON: usize = 120;
/// How much a new sample counts in what is usual.
const USUAL: f64 = 0.2;
/// So long before the last moment nobody asks any more, in milliseconds: it takes a while to wake a job.
const MARGIN_MS: u64 = 250;
/// More than so many samples of time between two of them, and the machine has slept.
pub const ASLEEP: u64 = 10;

/// What has to be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Errand {
    /// How long the job runs if nobody interrupts it, in milliseconds.
    pub takes_ms: u64,
    /// How long there is until it has to be done.
    pub within_ms: u64,
    /// It may wait, but is never interrupted.
    pub whole: bool,
}

impl Errand {
    fn step_ms(&self) -> u64 {
        self.within_ms.div_ceil(STEPS).max(SHORTEST)
    }

    fn plan(&self, chain: &Chain) -> Plan {
        let step = self.step_ms();
        let steps = |ms: u64| ms.div_ceil(step).max(1) as usize;
        Plan::solve(chain, steps(self.within_ms), steps(self.takes_ms), SWITCH / step as f64, self.whole)
    }
}

/// The habits of a machine, learned in steps of so many milliseconds.
#[derive(Clone, Debug)]
pub struct Habits {
    chain: Chain,
    step_ms: u64,
    ms: u64,
    load: f64,
}

impl Habits {
    /// Of a machine nothing is known of, as `errand` needs them.
    #[must_use]
    pub fn new(errand: &Errand) -> Self {
        Self { chain: Chain::new(), step_ms: errand.step_ms(), ms: 0, load: 0.0 }
    }

    /// For `ms` milliseconds, others used `share` of the machine.
    pub fn learn(&mut self, ms: u64, share: f64) {
        self.ms += ms;
        self.load += share * ms as f64;
        if self.ms >= self.step_ms {
            self.chain.learn(self.load / self.ms as f64);
            (self.ms, self.load) = (0, 0.0);
        }
    }

    /// What comes next does not follow on what was before.
    pub const fn pause(&mut self) {
        (self.ms, self.load) = (0, 0.0);
        self.chain.pause();
    }

    /// How many milliseconds they were learned from.
    #[cfg(test)]
    pub fn known_ms(&self) -> u64 {
        self.chain.steps() as u64 * self.step_ms
    }
}

/// One step of the way so far.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stretch {
    /// The mean share of the machine that others used.
    pub share: f64,
    /// For how much of it the job ran.
    pub ran: f64,
    /// How long it is, in milliseconds.
    pub ms: u64,
}

/// Decides when the job runs.
#[derive(Clone, Debug)]
pub struct Pilot {
    /// What has to be done.
    pub errand: Errand,
    habits: Habits,
    plan: Plan,
    planned_ms: u64,
    /// Time since the beginning, and how much of it the job ran.
    pub passed_ms: u64,
    /// How long the job has run.
    pub worked_ms: u64,
    /// Whether it runs from here to the next sample.
    pub running: bool,
    /// How often it was begun or taken up again.
    pub starts: usize,
    /// What others used while it ran and all the time, in milliseconds of the whole machine.
    met: f64,
    seen: f64,
    /// Every step so far.
    tape: Vec<Stretch>,
    /// The time between the last two samples, and what others used then.
    sample_ms: u64,
    share: f64,
    /// Whether there was no more time to spare once: then it runs to the end, for time does not come back.
    hurried: bool,
}

impl Pilot {
    /// Sets out with what is known of the machine.
    #[must_use]
    pub fn new(errand: Errand, habits: Habits) -> Self {
        let plan = errand.plan(&habits.chain);
        Self {
            errand,
            habits,
            plan,
            planned_ms: 0,
            passed_ms: 0,
            worked_ms: 0,
            running: false,
            starts: 0,
            met: 0.0,
            seen: 0.0,
            tape: Vec::new(),
            sample_ms: 1_000,
            share: 0.0,
            hurried: false,
        }
    }

    /// `ms` milliseconds have passed in which others used `share` of the machine, and in which the job did as it was
    /// told.
    pub fn pass(&mut self, ms: u64, share: f64) {
        let share = share.clamp(0.0, 1.0);
        let (long, end) = (self.errand.step_ms(), self.passed_ms + ms);
        // Nobody looks at what comes after the deadline step by step.
        while self.passed_ms < end.min(2 * self.errand.within_ms) {
            let step = (self.passed_ms / long) as usize;
            if self.tape.len() <= step {
                self.tape.resize(step + 1, Stretch::default());
            }
            let ms = (end - self.passed_ms).min(long - self.passed_ms % long);
            let stretch = &mut self.tape[step];
            stretch.ms += ms;
            let part = ms as f64 / stretch.ms as f64;
            stretch.share += (share - stretch.share) * part;
            stretch.ran += (f64::from(u8::from(self.running)) - stretch.ran) * part;
            self.passed_ms += ms;
        }
        self.passed_ms = end;
        self.seen += share * ms as f64;
        if self.running {
            self.worked_ms += ms;
            self.met += share * ms as f64;
        }
        (self.sample_ms, self.share) = (ms.max(1), share);
        self.habits.learn(ms, share);
    }

    /// What the sample said on which it sets out: before it there is nothing to be decided.
    pub const fn set_out(&mut self, sample_ms: u64, share: f64) {
        (self.sample_ms, self.share) = (if sample_ms == 0 { 1_000 } else { sample_ms }, share);
    }

    /// The machine slept for so long: time that nobody could have used.
    pub fn sleep(&mut self, ms: u64) {
        self.passed_ms += ms;
        self.habits.pause();
    }

    /// Whether the job should run until the next sample, given the forecast of what others will use.
    pub fn decide(&mut self, fan: Option<&Fan>) -> bool {
        if self.passed_ms - self.planned_ms > self.errand.within_ms / PLANS {
            (self.plan, self.planned_ms) = (self.errand.plan(&self.habits.chain), self.passed_ms);
        }
        let step = self.errand.step_ms() as f64;
        let part = self.sample_ms as f64 / step;
        let (left, work) = (self.left_ms() as f64 / step, self.work_ms() as f64 / step);
        // One sample more than has to be: the next one may take longer than the last.
        self.hurried |= work > 0.0 && 2.0f64.mul_add(part, work) > left;
        let run = match fan.map(soon) {
            _ if self.hurried => work > 0.0,
            Some((near, then)) => self.plan.decide(left, work, part, &near, &then, self.running),
            // Without a forecast there are the habits.
            None if work > 0.0 && !(self.errand.whole && self.running) => {
                self.plan.runs(left.ceil() as usize, work.ceil() as usize, self.share, self.running)
            }
            None => work > 0.0,
        };
        self.starts += usize::from(run && !self.running);
        self.running = run;
        run
    }

    /// Nothing holds it from here on.
    fn hurry(&mut self) {
        self.starts += usize::from(!self.running);
        (self.hurried, self.running) = (true, true);
    }

    /// Whether the job would run after so many more steps, if none of its work were done until then, and others used `share`
    /// of the machine.
    #[must_use]
    pub fn would_run(&self, steps: usize, share: f64) -> bool {
        let step = self.errand.step_ms();
        let left = (self.left_ms().div_ceil(step) as usize).saturating_sub(steps);
        left > 0 && self.plan.runs(left, self.work_ms().div_ceil(step) as usize, share, false)
    }

    /// Time to the deadline.
    #[must_use]
    pub const fn left_ms(&self) -> u64 {
        self.errand.within_ms.saturating_sub(self.passed_ms)
    }

    /// Work left, as far as was said.
    #[must_use]
    pub const fn work_ms(&self) -> u64 {
        self.errand.takes_ms.saturating_sub(self.worked_ms)
    }

    /// The share of the machine that others used while the job ran, and all the time.
    #[must_use]
    pub fn in_the_way(&self) -> [Option<f64>; 2] {
        [(self.met, self.worked_ms), (self.seen, self.passed_ms)].map(|(load, ms)| (ms > 0).then(|| load / ms as f64))
    }

    /// The share of the machine that others used up to the last sample, if there was one.
    #[must_use]
    pub fn others(&self) -> Option<f64> {
        (self.passed_ms > 0).then_some(self.share)
    }

    /// How long a step is.
    #[must_use]
    pub fn step_ms(&self) -> u64 {
        self.errand.step_ms()
    }

    /// Every step so far, and how many there are in all.
    #[must_use]
    pub fn tape(&self) -> (&[Stretch], usize) {
        (&self.tape, self.errand.within_ms.div_ceil(self.errand.step_ms()) as usize)
    }
}

/// The load to be expected at each of the next samples, and loads that are as likely as each other after them. The outer
/// edges of the forecast are left out: they are drawn wide enough to keep a promise, not to say what is likely.
fn soon(fan: &Fan) -> (Vec<f64>, [f64; 3]) {
    let likely = |b: &Band| [b.inner.0, b.median, b.inner.1].map(|hundredths| f64::from(hundredths) / 10_000.0);
    let near = fan.bands().iter().map(|b| likely(b).iter().sum::<f64>() / 3.0).collect();
    (near, likely(&fan.bands()[fan.bands().len() - 1]))
}

/// Hundredths of a percent, as the forecast counts.
fn hundredths(share: f64) -> u16 {
    (share.clamp(0.0, 1.0) * 10_000.0).round() as u16
}

/// How far the job is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// It has not begun.
    Waiting,
    /// It has begun, and runs or rests.
    Begun,
    /// It is done, with this status, if there was a process to have one.
    Done(Option<i32>),
    /// A signal has ended it.
    Killed(i32),
    /// It could not be begun.
    Failed(String),
}

/// What becomes of a real job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// It has begun, as this process.
    Began(ProcessKey),
    /// It could not wait any longer to hear from omni, or the deadline would have been missed: from now on it runs.
    Hurried,
    /// Somebody else has stopped it while it should run, or lets it go on.
    Halted(bool),
    /// It cannot be paused, for this reason: from now on it runs.
    Unstoppable(String),
    /// What it said last.
    Said(String),
    /// It has ended with this status.
    Ended(i32),
    /// This signal has ended it.
    Killed(i32),
    /// It could not be begun.
    Failed(String),
}

/// A job, and everything that is known about it.
#[derive(Clone, Debug)]
pub struct Lull {
    /// Decides.
    pub pilot: Pilot,
    /// What to call it, and whether there is a real job behind it: otherwise it is only imagined.
    pub name: String,
    real: bool,
    /// How far it is.
    pub stage: Stage,
    /// The last line it wrote.
    pub said: Option<String>,
    /// Why it cannot be paused.
    pub unstoppable: Option<String>,
    oracle: Forecaster,
    heard: usize,
    /// Whether somebody else has stopped it: the system does so with a job in the background that asks for something.
    pub stuck: bool,
    /// The processes of the job that are known.
    family: Vec<ProcessKey>,
    /// What of the CPU no process in the list accounts for while the job rests, in percent of a core.
    unseen: f64,
    /// Lately begun processes in the list while it ran, those of the job and all, the older the less.
    young: [f64; 2],
    last_ms: Option<u64>,
    /// The time between the two samples before.
    usual_ms: u64,
    /// The samples through which it ran.
    ran: Vec<RangeInclusive<u64>>,
}

impl Lull {
    /// A job that a process does, or one that is only imagined.
    #[must_use]
    pub fn new(errand: Errand, habits: Habits, command: Option<String>) -> Self {
        Self {
            pilot: Pilot::new(errand, habits),
            real: command.is_some(),
            name: command.unwrap_or_else(|| "an imagined job".to_owned()),
            stage: Stage::Waiting,
            said: None,
            unstoppable: None,
            stuck: false,
            oracle: Forecaster::new(MEMORY),
            heard: 0,
            family: Vec::new(),
            unseen: 0.0,
            young: [0.0; 2],
            last_ms: None,
            usual_ms: 0,
            ran: Vec::new(),
        }
    }

    /// What the job used of the machine, in percent of a core.
    ///
    /// A build is a crowd of processes, most of which come and go between two samples and are in no list. What they use
    /// shows in the total all the same. As much of it as there is while the job rests is none of its business; the rest is
    /// divided as the processes are that have begun lately and are in the list.
    fn own(&mut self, shot: &Snapshot, interval_ms: u64) -> f64 {
        let cores = shot.cpu.per_core.len().max(1) as f64;
        let total = f64::from(shot.cpu.total) * cores;
        let unseen = (total - shot.processes.iter().map(|p| f64::from(p.cpu)).sum::<f64>()).max(0.0);
        let seen = self.family.iter().filter_map(|key| shot.process(key.pid)).map(|p| f64::from(p.cpu)).sum::<f64>();
        if self.stage != Stage::Begun || !self.pilot.running || !self.real {
            let part = if self.heard == 0 { 1.0 } else { USUAL };
            self.unseen += (unseen - self.unseen) * part;
            return seen;
        }
        let since = (shot.timestamp_ms.saturating_sub(interval_ms) / 1_000).saturating_sub(1);
        self.young = self.young.map(|n| n * (1.0 - USUAL));
        for p in shot.processes.iter().filter(|p| p.start_time >= since) {
            self.young[1] += 1.0;
            self.young[0] += f64::from(u8::from(self.family.contains(&p.key())));
        }
        // Without anybody young for a while there is nobody to have done it.
        let part = self.young[0] / (self.young[1] + 0.25);
        (seen + (unseen - self.unseen).max(0.0) * part).min(total)
    }

    /// Takes note of the sample `seq` and decides what happens until the next one, in about `interval`.
    pub fn observe(&mut self, seq: u64, shot: &Snapshot, interval: Duration) {
        if self.ended() {
            return;
        }
        if !self.family.is_empty() {
            // Whoever once belonged to it always does, even if its parent has ended.
            self.family.retain(|key| shot.process(key.pid).is_some_and(|p| p.key() == *key));
            self.family = family(shot, std::mem::take(&mut self.family));
        }
        let interval_ms = interval.as_millis() as u64;
        let own = self.own(shot, interval_ms);
        let cores = shot.cpu.per_core.len().max(1) as f64;
        let share = ((f64::from(shot.cpu.total) - own / cores) / 100.0).clamp(0.0, 1.0);
        self.oracle.push(hundredths(share));
        self.heard += 1;
        let passed = self.last_ms.map(|last| shot.timestamp_ms.saturating_sub(last));
        self.last_ms = Some(shot.timestamp_ms);
        if let Some(ms) = passed {
            // Nobody works while the machine sleeps, but the deadline comes nearer. A recording may have been made at
            // another pace: two long gaps in a row are no sleep.
            let usual = interval_ms.max(1_000).max(self.usual_ms);
            self.usual_ms = ms;
            if self.pilot.running && self.stuck {
                // Whoever is stopped by somebody else does nothing either, though it should run.
                self.pilot.sleep(ms);
            } else if ms > ASLEEP * usual {
                let usual = interval_ms.max(1);
                self.pilot.sleep(ms - usual);
                self.pilot.pass(usual, share);
            } else {
                self.pilot.pass(ms, share);
            }
            if self.pilot.running && !self.stuck {
                match self.ran.last_mut() {
                    Some(range) if *range.end() + 1 == seq => *range = *range.start()..=seq,
                    _ => self.ran.push(seq..=seq),
                }
            }
        } else {
            self.pilot.set_out(interval_ms, share);
        }
        if !self.real && self.pilot.work_ms() == 0 {
            self.stage = Stage::Done(None);
            self.pilot.running = false;
            return;
        }
        // Whoever takes longer than was said, or cannot be paused, is let run to the end.
        let late = self.pilot.work_ms() == 0 || (self.unstoppable.is_some() && self.stage == Stage::Begun);
        if late {
            self.pilot.running = true;
        } else {
            let ripe = self.heard >= SEASON;
            // The next sample is as far away as the interval says, whatever the last one took.
            self.pilot.sample_ms = self.pilot.sample_ms.max(interval_ms);
            self.pilot.decide(self.oracle.fan().filter(|_| ripe));
        }
        if self.pilot.running && !self.real {
            self.stage = Stage::Begun;
        }
    }

    /// Takes note of what became of the job, at a time on the same clock as that of the samples.
    pub fn hear(&mut self, news: News, now_ms: u64) {
        if let (News::Ended(_) | News::Killed(_), Stage::Begun, Some(last)) = (&news, &self.stage, self.last_ms) {
            // It does not wait for a sample to end. If the clock was set, there is no knowing.
            let since = now_ms.saturating_sub(last);
            if since <= ASLEEP * self.pilot.sample_ms {
                self.pilot.pass(since, self.pilot.share);
            }
        }
        match news {
            News::Began(key) => {
                self.stage = Stage::Begun;
                self.family = vec![key];
            }
            News::Said(line) => self.said = Some(line),
            News::Hurried => self.pilot.hurry(),
            News::Halted(halted) => self.stuck = halted,
            News::Unstoppable(why) => {
                self.unstoppable = Some(why);
                self.pilot.running = true;
            }
            News::Ended(status) => self.stage = Stage::Done(Some(status)),
            News::Killed(signal) => self.stage = Stage::Killed(signal),
            News::Failed(why) => self.stage = Stage::Failed(why),
        }
        if self.ended() {
            self.pilot.running = false;
        }
    }

    /// Whether there is nothing more to decide.
    #[must_use]
    pub const fn ended(&self) -> bool {
        matches!(self.stage, Stage::Done(_) | Stage::Killed(_) | Stage::Failed(_))
    }

    /// Whether a process does it.
    #[must_use]
    pub const fn is_real(&self) -> bool {
        self.real
    }

    /// The processes of the job, the first one first.
    #[must_use]
    pub fn family(&self) -> &[ProcessKey] {
        &self.family
    }

    /// Whether it ran up to the sample `seq`.
    #[must_use]
    pub fn ran_at(&self, seq: u64) -> bool {
        let next = self.ran.partition_point(|range| *range.end() < seq);
        self.ran.get(next).is_some_and(|range| range.contains(&seq))
    }

    /// The time of the last sample it has seen.
    #[must_use]
    pub const fn last_ms(&self) -> Option<u64> {
        self.last_ms
    }

    /// For how long it may still rest from now on, even if nothing is ever decided again.
    #[must_use]
    pub fn spare(&self, now_ms: u64) -> Duration {
        let since = now_ms.saturating_sub(self.last_ms.unwrap_or(now_ms));
        Duration::from_millis(self.choice_ms().saturating_sub(since).saturating_sub(MARGIN_MS))
    }

    /// How many milliseconds are left until it runs whatever the others do, if there is a choice until then.
    #[must_use]
    pub const fn choice_ms(&self) -> u64 {
        self.pilot.left_ms().saturating_sub(self.pilot.work_ms())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::{ProcState, ProcessSample, Source, SyntheticSource};
    use proptest::prelude::*;

    const SECOND: Duration = Duration::from_secs(1);
    const JOB: ProcessKey = ProcessKey { pid: 77_000, start_time: 5 };

    fn errand(takes: u64, within: u64) -> Errand {
        Errand { takes_ms: takes * 1_000, within_ms: within * 1_000, whole: false }
    }

    fn fresh(errand: Errand, command: Option<&str>) -> Lull {
        Lull::new(errand, Habits::new(&errand), command.map(str::to_owned))
    }

    /// Goes through the demo until the job is done, and returns the samples.
    fn through(lull: &mut Lull, seed: u64) -> Vec<Snapshot> {
        let mut source = SyntheticSource::new(seed);
        let mut shots = Vec::new();
        for seq in 0..20_000 {
            let shot = source.sample().unwrap();
            lull.observe(seq, &shot, SECOND);
            shots.push(shot);
            if lull.ended() {
                break;
            }
        }
        shots
    }

    #[test]
    fn a_job_runs_between_the_builds_of_the_demo() {
        // The builds take a good quarter of the time and nearly the whole machine.
        let mut lull = fresh(errand(300, 1_800), None);
        let shots = through(&mut lull, 3);
        let [ran, all] = lull.pilot.in_the_way().map(Option::unwrap);
        assert!(ran < 0.14 && all > 0.25, "{ran} of {all}");
        assert_eq!((lull.stage.clone(), lull.pilot.worked_ms), (Stage::Done(None), 300_000));
        // It has learned on the way.
        assert!(lull.pilot.habits.known_ms() > lull.pilot.passed_ms / 2);
        // The marks on the chart, the tape and the accounts tell the same.
        let marked: Vec<usize> = (0..shots.len()).filter(|seq| lull.ran_at(*seq as u64)).collect();
        assert_eq!(marked.len(), 300);
        let mean = marked.iter().map(|i| f64::from(shots[*i].cpu.total)).sum::<f64>() / 300.0;
        assert!((mean / 100.0 - ran).abs() < 1e-3);
        let (tape, steps) = lull.pilot.tape();
        let worked: f64 = tape.iter().map(|s| s.ran * s.ms as f64).sum();
        assert!(tape.len() < steps && (worked - 300_000.0).abs() < 1.0, "{worked}");
    }

    #[test]
    fn it_is_not_in_its_own_way() {
        // The job uses half the machine whenever it runs, by a child whose parent has ended. If that counted, it would stop at once.
        let mut lull = fresh(errand(60, 6_000), Some("backup"));
        let mut source = SyntheticSource::new(1);
        let calm = source.sample().unwrap();
        let mut child = None;
        for seq in 0..400 {
            let mut shot = calm.clone();
            shot.timestamp_ms += seq * 1_000;
            shot.cpu.total = 4.0;
            if lull.stage == Stage::Begun {
                let cpu = if lull.pilot.running { 50.0 * shot.cpu.per_core.len() as f32 } else { 0.0 };
                shot.cpu.total += cpu / shot.cpu.per_core.len() as f32;
                let one = |key: ProcessKey, parent, cpu| ProcessSample {
                    pid: key.pid,
                    start_time: key.start_time,
                    parent,
                    cpu,
                    ..calm.processes[0].clone()
                };
                let below = ProcessKey { pid: 77_001, start_time: 6 };
                if child.is_none_or(|since| seq - since < 5) {
                    shot.processes.push(one(JOB, None, 0.0));
                }
                shot.processes.push(one(below, child.is_none_or(|since| seq - since < 5).then_some(JOB.pid), cpu));
                child = child.or(Some(seq));
            }
            lull.observe(seq, &shot, SECOND);
            if lull.pilot.running && lull.stage == Stage::Waiting {
                lull.hear(News::Began(JOB), 0);
            }
        }
        assert_eq!(lull.pilot.starts, 1, "never interrupted");
        assert!(lull.pilot.in_the_way()[0].unwrap() < 0.05);
        // It takes longer than was said, and is let run.
        assert!(lull.pilot.worked_ms > 300_000 && lull.pilot.running && !lull.ended());
        lull.hear(News::Ended(3), 0);
        assert_eq!((lull.stage, lull.pilot.running), (Stage::Done(Some(3)), false));
    }

    #[test]
    fn when_there_is_no_time_to_lose_it_runs_to_the_end() {
        // After this the worst step is certain, and after that the best: whoever could rest for one would.
        let errand = errand(10, 11);
        let mut habits = Habits::new(&errand);
        (0..4_000).for_each(|t| habits.learn(5_000, [0.6, 0.9, 0.0][t % 3]));
        let mut pilot = Pilot::new(errand, habits);
        pilot.set_out(2_000, 0.6);
        assert!(pilot.decide(None));
        // The samples come faster now, so there would be a moment to spare again; it is not taken for one.
        while pilot.work_ms() > 0 {
            pilot.pass(200, 0.6);
            assert_eq!(pilot.decide(None), pilot.work_ms() > 0);
        }
        assert_eq!(pilot.starts, 1);
    }

    #[test]
    fn a_crowd_that_no_list_shows_is_known_for_what_it_is() {
        // The machine is half in use by processes that live for a moment. One of them is in the list now and then.
        let calm = SyntheticSource::new(1).sample().unwrap();
        let share = |ours: u64, theirs: u64| {
            let mut lull = fresh(errand(60, 60), Some("build"));
            for seq in 0..40 {
                let mut shot = calm.clone();
                shot.timestamp_ms += seq * 1_000;
                let cores = shot.cpu.per_core.len() as f32;
                let seen = shot.processes.iter().map(|p| p.cpu).sum::<f32>() / cores;
                // Three percent are in use by nobody knows whom, as always.
                shot.cpu.total = seen + 3.0 + if seq > 5 { 50.0 } else { 0.0 };
                let mut one = |pid: u64, parent, start_time| {
                    let (pid, name) = (pid as u32, "cc".into());
                    let new = ProcessSample { pid, start_time, parent, name, cpu: 0.0, ..calm.processes[0].clone() };
                    shot.processes.push(new);
                };
                let now = calm.timestamp_ms / 1_000 + seq;
                if seq > 5 {
                    one(u64::from(JOB.pid), None, JOB.start_time);
                    (0..ours).for_each(|i| one(80_000 + seq * 10 + i, Some(JOB.pid), now));
                    (0..theirs).for_each(|i| one(90_000 + seq * 10 + i, Some(1), now));
                }
                lull.observe(seq, &shot, SECOND);
                if seq == 5 {
                    lull.hear(News::Began(JOB), 0);
                }
            }
            lull.pilot.others().unwrap() - f64::from(calm.processes.iter().map(|p| p.cpu).sum::<f32>()) / 100.0 / 12.0
        };
        assert!((share(1, 0) - 0.05).abs() < 0.02, "nearly all of them belong to the job: {}", share(1, 0));
        assert!((share(0, 1) - 0.53).abs() < 0.001, "none of them does");
        assert!((share(1, 1) - 0.28).abs() < 0.02, "one of two does: {}", share(1, 1));
    }

    /// A calm sample of the demo, so many seconds later, with this load and these processes besides.
    fn after(calm: &Snapshot, seconds: u64, load: f32, more: &[(ProcessKey, Option<u32>, ProcState)]) -> Snapshot {
        let mut shot = calm.clone();
        shot.timestamp_ms += seconds * 1_000;
        shot.cpu.total = load;
        shot.processes.extend(more.iter().map(|(key, parent, state)| ProcessSample {
            pid: key.pid,
            start_time: key.start_time,
            parent: *parent,
            state: *state,
            cpu: 0.0,
            ..calm.processes[0].clone()
        }));
        shot
    }

    #[test]
    fn what_comes_up_long_after_the_job_began_is_not_its_doing() {
        // The job is one process that sleeps. After a while somebody whom no list shows takes half of the machine.
        let calm = SyntheticSource::new(1).sample().unwrap();
        let mut lull = fresh(errand(600, 6_000), Some("backup"));
        lull.pilot.hurry();
        let job = [(JOB, None, ProcState::Sleeping)];
        for seq in 0..60 {
            let load = calm.cpu.total + if seq < 50 { 0.0 } else { 50.0 };
            let more = if seq > 5 { &job[..] } else { &[] };
            let begun = ProcessKey { start_time: calm.timestamp_ms / 1_000 + 5, ..JOB };
            let more: Vec<_> = more.iter().map(|(_, parent, state)| (begun, *parent, *state)).collect();
            lull.observe(seq, &after(&calm, seq, load, &more), SECOND);
            if seq == 5 {
                lull.hear(News::Began(begun), 0);
            }
        }
        let others = lull.pilot.others().unwrap() - f64::from(calm.cpu.total) / 100.0;
        assert!((others - 0.5).abs() < 0.01, "{others}");
    }

    #[test]
    fn whoever_is_stopped_by_somebody_else_does_not_work() {
        let calm = SyntheticSource::new(1).sample().unwrap();
        let mut lull = fresh(errand(100, 100), Some("ask"));
        for seq in 0..20 {
            lull.observe(seq, &after(&calm, seq, 5.0, &[(JOB, None, ProcState::Sleeping)]), SECOND);
            match seq {
                0 => lull.hear(News::Began(JOB), 0),
                10 => lull.hear(News::Halted(true), 0),
                _ => {}
            }
        }
        assert!(lull.stuck);
        assert_eq!((lull.pilot.worked_ms, lull.pilot.passed_ms), (10_000, 19_000));
        assert!(lull.ran_at(10) && !lull.ran_at(11));
    }

    #[test]
    fn the_next_sample_may_be_far_away() {
        // With 23 s left for 10 s of work somebody asks for a sample every ten seconds: there will be two more.
        let calm = SyntheticSource::new(1).sample().unwrap();
        let mut lull = fresh(errand(10, 40), None);
        for seq in 0..=17 {
            lull.observe(seq, &after(&calm, seq, 100.0, &[]), if seq < 17 { SECOND } else { 10 * SECOND });
            assert_eq!(lull.pilot.running, seq == 17, "{seq}");
        }
        // Nor is it waited for when nobody says anything any more.
        let mut lull = fresh(errand(10, 40), Some("backup"));
        lull.observe(0, &calm, SECOND);
        assert_eq!(lull.spare(calm.timestamp_ms + 5_000), Duration::from_millis(25_000 - MARGIN_MS));
        assert_eq!(lull.spare(calm.timestamp_ms + 50_000), Duration::ZERO);
        lull.hear(News::Hurried, 0);
        assert!(lull.pilot.running && lull.pilot.starts == 1);
    }

    #[test]
    fn the_tape_has_every_step_however_rarely_somebody_looks() {
        let errand = errand(300, 1_200);
        let mut pilot = Pilot::new(errand, Habits::new(&errand));
        for i in 0..40 {
            pilot.running = i % 2 == 0;
            pilot.pass(30_000, 0.6);
        }
        let (tape, steps) = pilot.tape();
        assert_eq!(tape.len(), steps);
        assert!(tape.iter().all(|s| (s.share - 0.6).abs() < 1e-9 && s.ms > 0));
        assert!((tape.iter().map(|s| s.ran * s.ms as f64).sum::<f64>() - 600_000.0).abs() < 1e-3);
    }

    #[test]
    fn a_job_that_must_not_be_interrupted_waits_before_it_begins() {
        // The machine is in use for five minutes, and has been known to be quiet afterwards.
        let errand = Errand { whole: true, ..errand(60, 1_800) };
        let load = |t: u64| if t % 600 < 300 { 80.0 } else { 1.0 };
        let mut habits = Habits::new(&errand);
        (0..20_000).for_each(|t| habits.learn(1_000, f64::from(load(t)) / 100.0));
        let mut lull = Lull::new(errand, habits, Some("backup".into()));
        let calm = SyntheticSource::new(1).sample().unwrap();
        let begun = (0..1_800).find(|seq| {
            let mut shot = calm.clone();
            (shot.timestamp_ms, shot.cpu.total) = (calm.timestamp_ms + seq * 1_000, load(*seq));
            lull.observe(*seq, &shot, SECOND);
            lull.pilot.running
        });
        // Not at the first moment: the forecast has seen only this beginning, and does not trust the quiet at once.
        assert!(begun.is_some_and(|t| (300..450).contains(&t)), "{begun:?}");
    }

    #[test]
    fn a_slow_pace_is_no_sleep() {
        let shot = SyntheticSource::new(1).sample().unwrap();
        // omni looks every 20 seconds; and a recording was made once a minute.
        for (pace, interval, lost) in [(20_000, 20, 0), (60_000, 1, 1)] {
            let mut lull = fresh(errand(3_000, 3_000), None);
            for seq in 0..11 {
                let mut now = shot.clone();
                now.timestamp_ms += seq * pace;
                lull.observe(seq, &now, Duration::from_secs(interval));
            }
            assert_eq!(lull.pilot.worked_ms / pace, 10 - lost);
        }
    }

    #[test]
    fn it_does_not_take_a_sample_to_end() {
        let mut lull = fresh(errand(60, 60), Some("backup"));
        let shot = SyntheticSource::new(1).sample().unwrap();
        lull.observe(0, &shot, SECOND);
        lull.hear(News::Began(JOB), shot.timestamp_ms);
        lull.hear(News::Ended(0), shot.timestamp_ms + 700);
        assert_eq!((lull.pilot.worked_ms, lull.pilot.passed_ms), (700, 700));
    }

    #[test]
    fn who_cannot_be_paused_runs_to_the_end() {
        let mut lull = fresh(errand(300, 600), Some("backup"));
        let mut source = SyntheticSource::new(1);
        let shot = source.sample().unwrap();
        lull.observe(0, &shot, SECOND);
        lull.hear(News::Began(JOB), 0);
        lull.hear(News::Unstoppable("permission denied".into()), 0);
        for seq in 1..200 {
            let mut busy = shot.clone();
            busy.timestamp_ms += seq * 1_000;
            busy.cpu.total = 99.0;
            lull.observe(seq, &busy, SECOND);
            assert!(lull.pilot.running);
        }
    }

    #[test]
    fn while_the_machine_sleeps_nobody_works_but_time_passes() {
        let mut lull = fresh(errand(60, 3_600), None);
        let shot = SyntheticSource::new(1).sample().unwrap();
        let mut at = shot.timestamp_ms;
        for seq in 0..20 {
            at += if seq == 10 { 1_800_000 } else { 1_000 };
            let mut calm = shot.clone();
            (calm.timestamp_ms, calm.cpu.total) = (at, 1.0);
            lull.observe(seq, &calm, SECOND);
        }
        assert_eq!(lull.pilot.passed_ms, 1_818_000);
        assert!(lull.pilot.worked_ms <= 19_000, "{}", lull.pilot.worked_ms);
        // A clock that is set back takes nothing away.
        let mut early = shot.clone();
        early.timestamp_ms = 5;
        lull.observe(20, &early, SECOND);
        assert_eq!(lull.pilot.passed_ms, 1_818_000);
    }

    #[test]
    fn what_was_learned_before_helps_from_the_beginning() {
        // Hours of a machine that is half busy most of the time, and quiet for a while now and then.
        let errand = errand(120, 7_200);
        let share = |t: u64| if t % 1_000 < 800 { 0.35 } else { 0.01 };
        let mut habits = Habits::new(&errand);
        (0..40_000).for_each(|t| habits.learn(1_000, share(t)));
        assert!(habits.known_ms() > 30_000_000);
        let first = |habits: Habits| {
            let mut pilot = Pilot::new(errand, habits);
            pilot.set_out(1_000, share(0));
            (0..7_200)
                .find(|t| {
                    pilot.decide(None) || {
                        pilot.pass(1_000, share(*t));
                        false
                    }
                })
                .unwrap()
        };
        assert!((790..1_000).contains(&first(habits)));
        // Where it is never quieter there is nothing to wait for, but that has to be known.
        let mut dull = Habits::new(&errand);
        (0..40_000).for_each(|_| dull.learn(1_000, 0.35));
        assert_eq!(first(dull), 0);
        assert!(first(Habits::new(&errand)) > 0);
    }

    proptest! {
        /// Whatever the load does, whatever the forecast says and however unevenly the samples come: a job that takes as
        /// long as was said is done in time, and one that is whole is never interrupted.
        #[test]
        fn no_deadline_is_missed(
            takes in 1u64..400, spare in 0u64..400, whole: bool, seed: u64,
            loads in prop::collection::vec((0.0..100.0f32, 1u64..30), 1..12), wobble in 0u64..300,
        ) {
            let errand = Errand { whole, ..errand(takes, takes + spare) };
            let mut lull = fresh(errand, None);
            let shot = SyntheticSource::new(1).sample().unwrap();
            let loads: Vec<f32> = loads.iter().flat_map(|(load, n)| std::iter::repeat_n(*load, *n as usize)).collect();
            let mut at = shot.timestamp_ms;
            for seq in 0.. {
                let mut now = shot.clone();
                (now.timestamp_ms, now.cpu.total) = (at, loads[seq as usize % loads.len()]);
                lull.observe(seq, &now, SECOND);
                if lull.ended() {
                    break;
                }
                at += 1_000 + omni_core::rng::mix64(seed ^ seq) % (wobble + 1);
            }
            // An imagined job is done when a sample says so.
            let grace = 1_000 + wobble;
            prop_assert!(lull.pilot.passed_ms <= errand.within_ms + grace, "{} of {}", lull.pilot.passed_ms, errand.within_ms);
            prop_assert!(!whole || lull.pilot.starts == 1);
        }
    }
}
