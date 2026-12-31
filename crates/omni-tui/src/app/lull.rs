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

/// Most steps a plan has, and the shortest step, in milliseconds.
const STEPS: u64 = 256;
const SHORTEST: u64 = 5_000;
/// What a beginning or an interruption costs, in milliseconds of a machine that is all in use.
const SWITCH: f64 = 2_500.0;
/// How often a plan is made anew in all the time there is, from what has been learned since.
const PLANS: u64 = 32;
/// Samples the forecast learns from.
const MEMORY: usize = 600;
/// More than so many samples of time between two of them, and the machine has slept.
const ASLEEP: u64 = 10;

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
    #[must_use]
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
        }
    }

    /// `ms` milliseconds have passed in which others used `share` of the machine, and in which the job did as it was
    /// told.
    pub fn pass(&mut self, ms: u64, share: f64) {
        let share = share.clamp(0.0, 1.0);
        let step = (self.passed_ms / self.errand.step_ms()) as usize;
        if self.tape.len() <= step {
            self.tape.resize(step + 1, Stretch::default());
        }
        // Weighed by time: a step can begin or end within a sample, but not by much.
        let stretch = &mut self.tape[step];
        let before = (self.passed_ms % self.errand.step_ms()) as f64;
        let part = ms as f64 / (before + ms as f64).max(1.0);
        stretch.share += (share - stretch.share) * part;
        stretch.ran += (f64::from(u8::from(self.running)) - stretch.ran) * part;
        self.passed_ms += ms;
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
        let run = match fan.map(soon) {
            Some((near, then)) => self.plan.decide(left, work, part, &near, &then, self.running),
            // Without a forecast there are the habits.
            None if work > 0.0 && work + part <= left && !(self.errand.whole && self.running) => {
                self.plan.runs(left.ceil() as usize, work.ceil() as usize, self.share, self.running)
            }
            None => work > 0.0,
        };
        self.starts += usize::from(run && !self.running);
        self.running = run;
        run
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

    /// Every step so far, and how many there are in all.
    #[must_use]
    pub fn tape(&self) -> (&[Stretch], usize) {
        (&self.tape, self.errand.within_ms.div_ceil(self.errand.step_ms()) as usize)
    }
}

/// The load to be expected at each of the next samples, and loads that are as likely as each other after them.
fn soon(fan: &Fan) -> (Vec<f64>, [f64; 5]) {
    let share = |hundredths: u16| f64::from(hundredths) / 10_000.0;
    let mean = |b: &Band| {
        0.15 * (share(b.outer.0) + share(b.outer.1))
            + 0.7 / 3.0 * (share(b.inner.0) + share(b.median) + share(b.inner.1))
    };
    let last = fan.bands()[fan.bands().len() - 1];
    let then = [last.outer.0, last.inner.0, last.median, last.inner.1, last.outer.1].map(share);
    (fan.bands().iter().map(mean).collect(), then)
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
    /// The processes of the job that are known.
    family: Vec<ProcessKey>,
    last_ms: Option<u64>,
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
            oracle: Forecaster::new(MEMORY),
            family: Vec::new(),
            last_ms: None,
            ran: Vec::new(),
        }
    }

    /// Takes note of the sample `seq` and decides what happens until the next one.
    pub fn observe(&mut self, seq: u64, shot: &Snapshot) {
        if self.ended() {
            return;
        }
        if !self.family.is_empty() {
            // Whoever once belonged to it always does, even if its parent has ended.
            self.family.retain(|key| shot.process(key.pid).is_some_and(|p| p.key() == *key));
            self.family = family(shot, std::mem::take(&mut self.family));
        }
        let own: f64 = self.family.iter().filter_map(|key| shot.process(key.pid)).map(|p| f64::from(p.cpu)).sum();
        let cores = shot.cpu.per_core.len().max(1) as f64;
        let share = ((f64::from(shot.cpu.total) - own / cores) / 100.0).clamp(0.0, 1.0);
        self.oracle.push(hundredths(share));
        let passed = self.last_ms.map(|last| shot.timestamp_ms.saturating_sub(last));
        self.last_ms = Some(shot.timestamp_ms);
        if let Some(ms) = passed {
            // Nobody works while the machine sleeps, but the deadline comes nearer.
            let usual = self.pilot.sample_ms.max(1_000);
            if ms > ASLEEP * usual {
                self.pilot.sleep(ms - usual);
                self.pilot.pass(usual, share);
            } else {
                self.pilot.pass(ms, share);
            }
            if self.pilot.running {
                match self.ran.last_mut() {
                    Some(range) if *range.end() + 1 == seq => *range = *range.start()..=seq,
                    _ => self.ran.push(seq..=seq),
                }
            }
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
            self.pilot.decide(self.oracle.fan());
        }
        if self.pilot.running && !self.real {
            self.stage = Stage::Begun;
        }
    }

    /// Takes note of what became of the job.
    pub fn hear(&mut self, news: News) {
        match news {
            News::Began(key) => {
                self.stage = Stage::Begun;
                self.family = vec![key];
            }
            News::Said(line) => self.said = Some(line),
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

    /// How many milliseconds are left until it runs whatever the others do, if there is a choice until then.
    #[must_use]
    pub const fn choice_ms(&self) -> u64 {
        self.pilot.left_ms().saturating_sub(self.pilot.work_ms())
    }
}
