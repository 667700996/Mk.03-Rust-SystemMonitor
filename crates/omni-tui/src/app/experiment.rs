//! What does a program cause?
//!
//! Its row says what it uses. What it makes the others do shows only when it is
//! not there for a moment, and even then the machine may have been about to
//! calm down anyway. So omni pauses it over and over, in [`PAIRS`] pairs of one stretch with
//! and one without it. A coin decides which of the two comes first, and
//! [`judge`] counts what the coins alone could have done.

use omni_collect::hold::HoldError;
use omni_collect::{ProcState, ProcessKey, Snapshot};
use omni_core::Pcg32;
use omni_core::trial::{Effect, judge};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// Pairs of stretches in an experiment.
pub const PAIRS: usize = 10;
/// How long a stretch lasts at least, and at least three samples.
const STRETCH: Duration = Duration::from_secs(3);
/// How long after a change the machine is left to settle, and at least one sample.
const SETTLE: Duration = Duration::from_secs(1);
/// Any slower, and programs would have to stand still for too long.
pub const SLOWEST: Duration = Duration::from_secs(2);
/// The share of false alarms, and of intervals that miss.
pub const MISS: f64 = 0.05;
/// Programs that use less than this, in percent of a core, are not looked at one by one.
const LEAST: f64 = 0.5;

/// The process to experiment on, with everything below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subject {
    /// Identity (PID + start time).
    pub key: ProcessKey,
    /// Its name.
    pub name: Arc<str>,
    /// How many descendants it has.
    pub below: usize,
    /// The shell that started it, which will take it for a suspended job.
    pub shell: Option<Arc<str>>,
}

/// `key` and all its descendants, parents before their children.
fn family(shot: &Snapshot, key: ProcessKey) -> Vec<ProcessKey> {
    let mut children: HashMap<u32, Vec<ProcessKey>> = HashMap::new();
    for p in &shot.processes {
        children.entry(p.parent.unwrap_or(0)).or_default().push(p.key());
    }
    let mut all = vec![key];
    let mut seen = HashSet::from([key.pid]);
    let mut next = 0;
    while next < all.len() {
        let below = children.get(&all[next].pid).into_iter().flatten();
        all.extend(below.filter(|k| seen.insert(k.pid)));
        next += 1;
    }
    all
}

impl Subject {
    /// The process `key`, or why there can be no experiment with it. `observer` is omni itself.
    pub fn choose(shot: &Snapshot, key: ProcessKey, observer: Option<u32>) -> Result<Self, String> {
        let p = shot.processes.iter().find(|p| p.key() == key).ok_or("it has ended")?;
        let name = &p.name;
        if p.pid <= 1 {
            return Err(format!("{name} cannot be paused: everything runs below it"));
        }
        let family = family(shot, key);
        if family.iter().any(|k| Some(k.pid) == observer) {
            let is = Some(p.pid) == observer;
            return Err(if is { "omni cannot pause itself".into() } else { format!("omni itself runs below {name}") });
        }
        if matches!(p.state, ProcState::Stopped | ProcState::Zombie) {
            return Err(format!("{name} does not run"));
        }
        let shells = ["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu"];
        let parent = p.parent.and_then(|pid| shot.process(pid)).map(|q| Arc::clone(&q.name));
        Ok(Self {
            key,
            name: Arc::clone(name),
            below: family.len() - 1,
            shell: parent.filter(|name| shells.contains(&name.trim_start_matches('-'))),
        })
    }

    /// The process that `text` means, by its PID or its name; of several the busiest.
    #[must_use]
    pub fn find(shot: &Snapshot, text: &str) -> Option<ProcessKey> {
        let pid = text.parse().ok();
        let meant = shot.processes.iter().filter(|p| &*p.name == text || Some(p.pid) == pid);
        meant.max_by(|a, b| a.cpu.total_cmp(&b.cpu)).map(omni_collect::ProcessSample::key)
    }
}

/// What the sampler is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    /// Whom to pause; nobody means to let go.
    pub keys: Vec<ProcessKey>,
    /// For how long at most.
    pub limit: Duration,
}

impl Hold {
    /// Lets everybody go.
    #[must_use]
    pub const fn free() -> Self {
        Self { keys: Vec::new(), limit: Duration::ZERO }
    }
}

/// Means over one stretch.
#[derive(Clone, Debug, Default)]
struct Stretch {
    samples: f64,
    /// Sums, in the order of [`Measure`].
    machine: [f64; 6],
    /// Percent of a core by program, the subject's left out.
    programs: HashMap<Arc<str>, f64>,
}

/// What is measured of the whole machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    /// CPU of the subject and its descendants, in percent of a core like all CPU here.
    Own,
    /// CPU of all other programs.
    Others,
    /// CPU of the machine, whoever used it.
    Machine,
    /// Used memory in bytes.
    Memory,
    /// Bytes received per second.
    Received,
    /// Bytes sent per second.
    Sent,
}

impl Stretch {
    fn add(&mut self, shot: &Snapshot, family: &HashSet<u32>) {
        let mut own = 0.0;
        for p in &shot.processes {
            let cpu = f64::from(p.cpu);
            if family.contains(&p.pid) {
                own += cpu;
            } else if cpu > 0.0 {
                *self.programs.entry(Arc::clone(&p.name)).or_default() += cpu;
            }
        }
        let others = shot.processes.iter().map(|p| f64::from(p.cpu)).sum::<f64>() - own;
        let machine = f64::from(shot.cpu.total) * shot.cpu.per_core.len() as f64;
        let (memory, net) = (shot.memory.used as f64, shot.network);
        let now = [own, others, machine, memory, net.rx_rate as f64, net.tx_rate as f64];
        self.machine.iter_mut().zip(now).for_each(|(sum, v)| *sum += v);
        self.samples += 1.0;
    }

    fn mean(&self, what: Measure) -> f64 {
        self.machine[what as usize] / self.samples.max(1.0)
    }

    fn program(&self, name: &str) -> f64 {
        self.programs.get(name).map_or(0.0, |sum| sum / self.samples.max(1.0))
    }
}

/// What an experiment found: always with the program minus without it.
#[derive(Clone, Debug, PartialEq)]
pub struct Findings {
    /// What it uses itself, in percent of a core.
    pub own: Effect,
    /// What it makes all other programs use.
    pub others: Effect,
    /// What the machine does more, whoever does it.
    pub machine: Effect,
    /// Used memory, bytes received and bytes sent per second.
    pub rest: [Effect; 3],
    /// The programs that it moves, the most moved first.
    pub moved: Vec<(Arc<str>, Effect)>,
    /// How many programs were looked at.
    pub tested: usize,
}

/// Whether coins alone would have to be unusually lucky to look like this.
#[must_use]
pub fn is_real(effect: &Effect) -> bool {
    effect.p <= MISS
}

/// Where an experiment stands.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// It is being made.
    Running,
    /// It has been made.
    Done(Findings),
    /// It was given up, and why.
    Ended(String),
}

/// One experiment.
#[derive(Clone, Debug)]
pub struct Experiment {
    subject: Subject,
    /// The coins: in these pairs the pause comes first.
    paused_first: [bool; PAIRS],
    /// The last sample before it began.
    start: u64,
    /// The last sample so far.
    seen: u64,
    /// Samples in a stretch, and how many of them it is given to settle.
    stretch: u64,
    settle: u64,
    /// The longest gap between samples that is not an interruption.
    gap_ms: u64,
    last_ms: u64,
    stretches: Vec<Stretch>,
    state: State,
}

/// How many samples it takes to cover `time`, and at least `least`.
fn samples(time: Duration, least: u64, interval: Duration) -> u64 {
    (time.as_nanos().div_ceil(interval.as_nanos().max(1)) as u64).max(least)
}

impl Experiment {
    /// Begins right after sample `seq`, `shot`, with a pause or without.
    #[must_use]
    pub fn begin(subject: Subject, seq: u64, shot: &Snapshot, interval: Duration, coin: &mut Pcg32) -> (Self, Option<Hold>) {
        let me = Self {
            subject,
            paused_first: std::array::from_fn(|_| coin.below(2) == 1),
            start: seq,
            seen: seq,
            stretch: samples(STRETCH, 3, interval),
            settle: samples(SETTLE, 1, interval),
            // The demo's clock runs in seconds, whatever the interval.
            gap_ms: 3 * interval.as_millis() as u64 + 3_000,
            last_ms: shot.timestamp_ms,
            stretches: Vec::new(),
            state: State::Running,
        };
        let hold = me.command(0, shot, interval);
        (me, hold)
    }

    /// How long a stretch and the whole experiment last if a sample is taken every `interval`.
    #[must_use]
    pub fn lasts(interval: Duration) -> (Duration, Duration) {
        let stretch = interval * samples(STRETCH, 3, interval) as u32;
        (stretch, stretch * 2 * PAIRS as u32)
    }

    /// The process experimented on.
    #[must_use]
    pub fn subject(&self) -> &Subject {
        &self.subject
    }

    /// Where it stands.
    #[must_use]
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Whether it is still being made.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.state == State::Running
    }

    /// Whether the program is paused in stretch `i`.
    fn pauses(&self, i: usize) -> bool {
        self.paused_first.get(i / 2).is_some_and(|first| *first == (i % 2 == 0))
    }

    /// How many stretches have begun, and whether the program is paused in the last of them.
    #[must_use]
    pub fn progress(&self) -> (usize, bool) {
        let i = ((self.seen - self.start) / self.stretch) as usize;
        (i.min(2 * PAIRS - 1) + 1, self.is_running() && self.pauses(i))
    }

    /// The order of all stretches that have begun: whether the program was paused.
    pub fn order(&self) -> impl Iterator<Item = bool> + '_ {
        (0..self.progress().0).map(|i| self.pauses(i))
    }

    /// Samples until it is over.
    #[must_use]
    pub fn left(&self) -> u64 {
        (self.start + self.stretch * 2 * PAIRS as u64).saturating_sub(self.seen)
    }

    /// Whether the program was paused while sample `seq` was taken.
    #[must_use]
    pub fn paused_at(&self, seq: u64) -> bool {
        seq > self.start && seq <= self.seen && self.pauses(((seq - self.start - 1) / self.stretch) as usize)
    }

    /// The first and the last sample it was made with, so far.
    #[must_use]
    pub fn span(&self) -> (u64, u64) {
        (self.start + 1, self.seen)
    }

    /// What has to change for stretch `i` to begin.
    fn command(&self, i: usize, shot: &Snapshot, interval: Duration) -> Option<Hold> {
        if self.pauses(i) {
            // Twice as long as it should take, but no pause outlives a stalled omni for long. Told again at the
            // start of a second pause in a row, which finds children that were born since.
            let limit = interval * (2 * self.stretch) as u32 + Duration::from_secs(1);
            return Some(Hold { keys: family(shot, self.subject.key), limit });
        }
        (i > 0 && self.pauses(i - 1)).then(Hold::free)
    }

    /// Takes the next sample in, and says what has to change after it.
    pub fn observe(&mut self, seq: u64, shot: &Snapshot, interval: Duration) -> Option<Hold> {
        if !self.is_running() {
            return None;
        }
        self.seen = seq;
        let done = seq - self.start;
        let (i, place) = (((done - 1) / self.stretch) as usize, (done - 1) % self.stretch);
        let gap = shot.timestamp_ms.saturating_sub(self.last_ms);
        self.last_ms = shot.timestamp_ms;
        if !shot.processes.iter().any(|p| p.key() == self.subject.key) {
            return self.end(format!("{} ended after {} of {PAIRS} pairs", self.subject.name, i / 2));
        }
        if gap > self.gap_ms {
            return self.end("the measurements were interrupted".to_owned());
        }
        if self.stretches.len() <= i {
            self.stretches.push(Stretch::default());
        }
        if place >= self.settle {
            let family = family(shot, self.subject.key).iter().map(|k| k.pid).collect();
            self.stretches[i].add(shot, &family);
        }
        if done % self.stretch != 0 {
            return None;
        }
        if i + 1 == 2 * PAIRS {
            self.state = State::Done(self.findings());
            return Some(Hold::free());
        }
        self.command(i + 1, shot, interval)
    }

    /// The sampler's answer to the last command.
    pub fn held(&mut self, answer: &Result<usize, HoldError>) -> Option<Hold> {
        // An error after the last stretch means that this one went wrong.
        let Err(e) = answer else { return None };
        if let State::Done(_) = self.state {
            self.state = State::Running;
        }
        self.end(format!("{}: {e}", self.subject.name))
    }

    /// Gives up: what was seen so far is no verdict.
    pub fn end(&mut self, why: String) -> Option<Hold> {
        self.is_running().then(|| {
            self.state = State::Ended(why);
            Hold::free()
        })
    }

    /// The differences by pair: with the program minus without it.
    fn differences(&self, value: impl Fn(&Stretch) -> f64) -> Vec<f64> {
        let whole = self.stretches.chunks_exact(2).enumerate().filter(|(_, pair)| pair[1].samples > 0.0);
        let judged = whole.filter(|(i, _)| ((2 * i + 2) as u64) * self.stretch <= self.seen - self.start);
        judged
            .map(|(i, pair)| {
                let (a, b) = (value(&pair[0]), value(&pair[1]));
                if self.paused_first[i] { b - a } else { a - b }
            })
            .collect()
    }

    /// The differences of the pairs that are complete: of the subject itself and of all other programs.
    #[must_use]
    pub fn pairs(&self) -> [Vec<f64>; 2] {
        [Measure::Own, Measure::Others].map(|what| self.differences(|s| s.mean(what)))
    }

    fn findings(&self) -> Findings {
        // Chosen by what they use in both halves together, which no coin has a say in.
        let mut used: BTreeMap<&Arc<str>, f64> = BTreeMap::new();
        for stretch in &self.stretches {
            for name in stretch.programs.keys() {
                *used.entry(name).or_default() += stretch.program(name) / self.stretches.len() as f64;
            }
        }
        used.retain(|_, mean| *mean >= LEAST);
        let family = [Measure::Others, Measure::Machine, Measure::Memory, Measure::Received, Measure::Sent];
        let of_machine = family.map(|what| self.differences(|s| s.mean(what)));
        let of_programs = used.keys().map(|name| self.differences(|s| s.program(name)));
        let judged = judge(&of_machine.into_iter().chain(of_programs).collect::<Vec<_>>(), MISS);
        let mut moved: Vec<_> = used.keys().map(|name| Arc::clone(name)).zip(judged[5..].iter().copied()).collect();
        let tested = moved.len();
        moved.retain(|(_, effect)| is_real(effect));
        moved.sort_by(|a, b| b.1.mean.abs().total_cmp(&a.1.mean.abs()));
        Findings {
            // Whether pausing it stops it is not a discovery: it is judged alone.
            own: judge(&[self.differences(|s| s.mean(Measure::Own))], MISS)[0],
            others: judged[0],
            machine: judged[1],
            rest: [judged[2], judged[3], judged[4]],
            moved,
            tested,
        }
    }
}

impl Findings {
    /// The answer in a sentence.
    #[must_use]
    pub fn verdict(&self) -> String {
        let (own, others) = (self.own.mean, self.others.mean);
        let uses = format!("uses {own:.1}% of a core");
        if is_real(&self.others) {
            let does = if others > 0.0 { "makes the others use" } else { "keeps the others from" };
            return format!("{uses} and {does} {:.1}%", others.abs());
        }
        let Some(((name, first), rest)) = self.moved.split_first() else {
            return format!("{uses}; that it moves anything else is not shown");
        };
        let does = if first.mean > 0.0 { "makes" } else { "keeps" };
        let what = if first.mean > 0.0 { "use" } else { "from" };
        let more = if rest.is_empty() { String::new() } else { format!(", and moves {} more", rest.len()) };
        format!("{uses} and {does} {name} {what} {:.1}%{more}", first.mean.abs())
    }
}
