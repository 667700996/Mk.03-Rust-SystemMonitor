//! What does a program cause?
//!
//! Its row says what it uses. What it makes the others do shows only when it is
//! not there for a moment, and even then the machine may have been about to
//! calm down anyway. So omni pauses it over and over, in [`PAIRS`] pairs of one stretch with
//! and one without it. A coin decides which of the two comes first, and
//! [`judge`] counts what the coins alone could have done.

use omni_collect::hold::HoldError;
use omni_collect::{ProcState, ProcessKey, ProcessSample, Snapshot};
use omni_core::Pcg32;
use omni_core::trial::{Effect, judge};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// Pairs of stretches in an experiment.
pub const PAIRS: usize = 10;
/// How long a stretch lasts at least, and at least three samples.
const STRETCH: Duration = Duration::from_secs(3);
/// How many samples before the experiment tell what the program usually uses, and how many of them it takes.
const BEFORE: (u64, usize) = (30, 5);
/// How long after a change the machine is left to settle, and at least one sample.
const SETTLE: Duration = Duration::from_secs(1);
/// How many times longer a stretch may get while it waits for a new list of processes.
const PATIENCE: u64 = 5;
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
    super::without::family(shot, [key])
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
        meant.max_by(|a, b| a.cpu.total_cmp(&b.cpu)).map(ProcessSample::key)
    }
}

/// What the subject and its descendants use when nobody pauses them, in percent of a core, by the samples
/// from `first` to `last` that `shot` still has. None if those are too few to say.
pub fn usual<'a>(key: ProcessKey, first: u64, last: u64, shot: impl Fn(u64) -> Option<&'a Snapshot>) -> Option<f64> {
    let shots = (first.max((last + 1).saturating_sub(BEFORE.0))..=last).filter_map(shot);
    let shots = shots.filter(|s| s.processes.iter().any(|p| p.key() == key));
    let used: Vec<f64> = shots
        .map(|s| {
            let family: HashSet<u32> = family(s, key).iter().map(|k| k.pid).collect();
            s.processes.iter().filter(|p| family.contains(&p.pid)).map(|p| f64::from(p.cpu)).sum()
        })
        .collect();
    (used.len() >= BEFORE.1).then(|| used.iter().sum::<f64>() / used.len() as f64)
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
    /// Samples of the machine, and those of them with a new list of processes.
    samples: f64,
    lists: f64,
    /// Sums, in the order of [`Measure`].
    machine: [f64; 6],
    /// Percent of a core by program, the subject's left out.
    programs: HashMap<Arc<str>, f64>,
}

/// What is measured of the whole machine; the first two come from the list of processes.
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
    fn add_machine(&mut self, shot: &Snapshot) {
        let machine = f64::from(shot.cpu.total) * shot.cpu.per_core.len() as f64;
        let (memory, net) = (shot.memory.used as f64, shot.network);
        let now = [machine, memory, net.rx_rate as f64, net.tx_rate as f64];
        self.machine[2..].iter_mut().zip(now).for_each(|(sum, v)| *sum += v);
        self.samples += 1.0;
    }

    fn add_programs(&mut self, shot: &Snapshot, family: &HashSet<u32>) {
        for p in shot.processes.iter().filter(|p| p.cpu > 0.0) {
            let own = family.contains(&p.pid);
            self.machine[usize::from(!own)] += f64::from(p.cpu);
            if !own {
                *self.programs.entry(Arc::clone(&p.name)).or_default() += f64::from(p.cpu);
            }
        }
        self.lists += 1.0;
    }

    fn mean(&self, what: Measure) -> f64 {
        let count = if matches!(what, Measure::Own | Measure::Others) { self.lists } else { self.samples };
        self.machine[what as usize] / count.max(1.0)
    }

    fn program(&self, name: &str) -> f64 {
        self.programs.get(name).map_or(0.0, |sum| sum / self.lists.max(1.0))
    }
}

/// What an experiment found: always with the program minus without it.
#[derive(Clone, Debug, PartialEq)]
pub struct Findings {
    /// What it uses itself, in percent of a core.
    pub own: Effect,
    /// What it used before it was ever paused, if that is known.
    pub usual: Option<f64>,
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
    Done(Box<Findings>),
    /// It was given up, and why.
    Ended(String),
}

/// One experiment.
#[derive(Clone, Debug)]
pub struct Experiment {
    subject: Subject,
    /// The coins: in these pairs the pause comes first.
    paused_first: [bool; PAIRS],
    /// The last sample before each stretch that has begun.
    begun: Vec<u64>,
    /// The last sample so far.
    seen: u64,
    /// The last sample with a new list of processes, which not every one has.
    listed: u64,
    list: Vec<ProcessSample>,
    /// Samples in a stretch at least, and how many of them it is given to settle.
    stretch: u64,
    settle: u64,
    /// The longest gap between samples that is not an interruption.
    gap_ms: u64,
    last_ms: u64,
    stretches: Vec<Stretch>,
    usual: Option<f64>,
    state: State,
}

/// How many samples it takes to cover `time`, and at least `least`.
fn samples(time: Duration, least: u64, interval: Duration) -> u64 {
    (time.as_nanos().div_ceil(interval.as_nanos().max(1)) as u64).max(least)
}

impl Experiment {
    /// Begins right after sample `seq`, `shot`, with a pause or without. `usual` is what the subject used
    /// before ([`usual`]).
    #[must_use]
    pub fn begin(
        subject: Subject,
        seq: u64,
        shot: &Snapshot,
        interval: Duration,
        usual: Option<f64>,
        coin: &mut Pcg32,
    ) -> (Self, Option<Hold>) {
        let me = Self {
            subject,
            paused_first: std::array::from_fn(|_| coin.below(2) == 1),
            begun: vec![seq],
            seen: seq,
            listed: seq,
            list: shot.processes.clone(),
            stretch: samples(STRETCH, 3, interval),
            settle: samples(SETTLE, 1, interval),
            // The demo's clock runs in seconds, whatever the interval.
            gap_ms: 3 * interval.as_millis() as u64 + 3_000,
            last_ms: shot.timestamp_ms,
            stretches: vec![Stretch::default()],
            usual,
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
        (self.begun.len(), self.is_running() && self.pauses(self.begun.len() - 1))
    }

    /// The order of all stretches that have begun: whether the program was paused.
    pub fn order(&self) -> impl Iterator<Item = bool> + '_ {
        (0..self.begun.len()).map(|i| self.pauses(i))
    }

    /// Samples until it is over, if no stretch has to be longer than planned.
    #[must_use]
    pub fn left(&self) -> u64 {
        let done = self.begun.last().map_or(0, |begun| self.seen - begun);
        let begun = self.begun.len() as u64;
        (2 * PAIRS as u64 - begun) * self.stretch + self.stretch.saturating_sub(done)
    }

    /// Whether the program was paused while sample `seq` was taken.
    #[must_use]
    pub fn paused_at(&self, seq: u64) -> bool {
        let begun = self.begun.partition_point(|begun| *begun < seq);
        begun > 0 && seq <= self.seen && self.pauses(begun - 1)
    }

    /// Whether the program is being paused while the next sample is taken.
    #[must_use]
    pub fn is_pausing(&self) -> bool {
        self.is_running() && self.pauses(self.begun.len() - 1)
    }

    /// The first and the last sample it was made with, so far.
    #[must_use]
    pub fn span(&self) -> (u64, u64) {
        (self.begun[0] + 1, self.seen)
    }

    /// What has to change for stretch `i` to begin.
    fn command(&self, i: usize, shot: &Snapshot, interval: Duration) -> Option<Hold> {
        if self.pauses(i) {
            // Twice as long as it should take, but no pause outlives a stalled omni for long. Told again at the
            // start of a second pause in a row, which finds children that were born since.
            let limit = interval * (2 * self.stretch) as u32 + Duration::from_secs(2);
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
        let i = self.begun.len() - 1;
        let gap = shot.timestamp_ms.saturating_sub(self.last_ms);
        self.last_ms = shot.timestamp_ms;
        if !shot.processes.iter().any(|p| p.key() == self.subject.key) {
            return self.end(format!("{} ended after {} of {PAIRS} pairs", self.subject.name, i / 2));
        }
        if gap > self.gap_ms {
            return self.end("the measurements were interrupted".to_owned());
        }
        // What has settled counts. A list of processes covers the time since the one before, so that has
        // to have settled too; and the source may repeat a list.
        let settled = self.begun[i] + self.settle;
        if seq > settled {
            self.stretches[i].add_machine(shot);
        }
        if self.list != shot.processes {
            if self.listed >= settled {
                let family = family(shot, self.subject.key).iter().map(|k| k.pid).collect();
                self.stretches[i].add_programs(shot, &family);
            }
            self.listed = seq;
            self.list.clone_from(&shot.processes);
        }
        if self.stretches[i].lists == 0.0 && seq >= self.begun[i] + PATIENCE * self.stretch {
            return self.end("the list of processes stands still".to_owned());
        }
        if seq < self.begun[i] + self.stretch || self.stretches[i].lists == 0.0 {
            return None;
        }
        if i + 1 == 2 * PAIRS {
            self.state = State::Done(Box::new(self.findings()));
            return Some(Hold::free());
        }
        self.begun.push(seq);
        self.stretches.push(Stretch::default());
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
        let whole = if self.is_running() { (self.begun.len() - 1) / 2 } else { self.begun.len() / 2 };
        let pairs = self.stretches.chunks_exact(2).take(whole).enumerate();
        pairs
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
            usual: self.usual,
            others: judged[0],
            machine: judged[1],
            rest: [judged[2], judged[3], judged[4]],
            moved,
            tested,
        }
    }
}

impl Findings {
    /// What the program used before, if it clearly uses more between the pauses: it may be doing then what it
    /// could not do meanwhile, and make the others do more than they usually would.
    #[must_use]
    pub fn catches_up(&self) -> Option<f64> {
        self.usual.filter(|usual| self.own.low > (usual * 1.2).max(usual + LEAST))
    }

    /// The answer in a sentence.
    #[must_use]
    pub fn verdict(&self) -> String {
        let (own, others) = (self.own.mean, self.others.mean);
        let uses = match self.catches_up() {
            Some(usual) => format!("uses {own:.1}% of a core between the pauses ({usual:.1}% before them)"),
            None => format!("uses {own:.1}% of a core"),
        };
        if is_real(&self.others) {
            let does = if others > 0.0 { "makes the others use" } else { "keeps the others from" };
            return format!("{uses} and {does} {:.1}%", others.abs());
        }
        let Some(((name, first), rest)) = self.moved.split_first() else {
            let kinds = ["memory in use", "bytes received", "bytes sent"];
            let real: Vec<&str> = self.rest.iter().zip(kinds).filter(|(e, _)| is_real(e)).map(|(_, k)| k).collect();
            return match real.as_slice() {
                [] => format!("{uses}; that it moves anything else is not shown"),
                moved => format!("{uses} and moves {}; no other program is shown to move", moved.join(" and ")),
            };
        };
        let does = if first.mean > 0.0 { "makes" } else { "keeps" };
        let what = if first.mean > 0.0 { "use" } else { "from" };
        let more = if rest.is_empty() { String::new() } else { format!(", and moves {} more", rest.len()) };
        format!("{uses} and {does} {name} {what} {:.1}%{more}", first.mean.abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::model::{CpuSample, MemorySample, NetworkSample};
    use proptest::prelude::*;

    fn process(pid: u32, parent: u32, name: &str, cpu: f32) -> ProcessSample {
        let parent = Some(parent).filter(|&p| p > 0);
        ProcessSample { pid, parent, name: name.into(), cpu, memory: 1, start_time: 7, state: ProcState::Running }
    }

    fn key(pid: u32) -> ProcessKey {
        ProcessKey { pid, start_time: 7 }
    }

    /// A machine where a client keeps a server busy, unless the client is paused.
    struct Toy {
        rng: Pcg32,
        now: u64,
        held: Vec<ProcessKey>,
        /// How much of the last second the client ran, and of every second since the last list.
        ran: f32,
        since: Vec<f32>,
        /// What the client is said to have used before.
        usual: Option<f64>,
        /// How much of the server's work is for the client.
        share: f32,
    }

    impl Toy {
        fn new(seed: u64, share: f32) -> Self {
            Self { rng: Pcg32::new(seed, 1), now: 0, held: Vec::new(), ran: 1.0, since: Vec::new(), share, usual: None }
        }

        fn sample(&mut self) -> Snapshot {
            self.now += 1;
            let noise = |rng: &mut Pcg32, most: f64| (rng.next_f64() * most) as f32;
            // A change takes half a second to arrive, and a list covers all the time since the one before.
            let runs = f32::from(u8::from(!self.held.contains(&key(10))));
            let lately = f32::midpoint(self.ran, runs);
            self.ran = runs;
            self.since.push(lately);
            let runs = self.since.iter().sum::<f32>() / self.since.len() as f32;
            let processes = vec![
                process(1, 0, "init", 0.0),
                process(10, 1, "client", 4.0 * runs),
                process(11, 10, "helper", 1.0 * runs),
                process(20, 1, "server", 30.0 * (1.0 - self.share * (1.0 - runs)) + noise(&mut self.rng, 2.0)),
                process(30, 1, "storm", noise(&mut self.rng, 400.0)),
                process(40, 1, "omni", 1.0),
            ];
            let total = processes.iter().map(|p| p.cpu).sum::<f32>() / 8.0;
            Snapshot {
                timestamp_ms: self.now * 1_000,
                cpu: CpuSample { per_core: vec![total; 8], total, load: [0.0; 3] },
                memory: MemorySample {
                    used: 5_000 + u64::from(self.rng.below(9)),
                    total: 10_000,
                    ..Default::default()
                },
                network: NetworkSample { rx_rate: (100.0 + 800.0 * lately) as u64, ..Default::default() },
                processes,
                ..Snapshot::default()
            }
        }
    }

    const SECOND: Duration = Duration::from_secs(1);

    /// Makes a whole experiment on the client. `omit` says at which samples the list of processes is an old one.
    fn run(toy: &mut Toy, coin: u64, omit: impl Fn(u64) -> bool) -> Experiment {
        let first = toy.sample();
        toy.since.clear();
        let subject = Subject::choose(&first, key(10), Some(40)).unwrap();
        let (mut e, hold) = Experiment::begin(subject, 5, &first, SECOND, toy.usual, &mut Pcg32::new(coin, 0));
        let obey = |toy: &mut Toy, hold: Option<Hold>| {
            if let Some(hold) = hold {
                assert_eq!(hold.keys.is_empty(), hold.limit.is_zero());
                toy.held = hold.keys;
            }
        };
        obey(toy, hold);
        let mut old = first;
        for seq in 6..500 {
            let paused = !toy.held.is_empty();
            let mut shot = toy.sample();
            if omit(seq) {
                shot.processes.clone_from(&old.processes);
            } else {
                toy.since.clear();
            }
            let hold = e.observe(seq, &shot, SECOND);
            obey(toy, hold);
            assert_eq!(e.paused_at(seq), paused, "sample {seq}");
            old = shot;
            if !e.is_running() {
                break;
            }
        }
        assert!(toy.held.is_empty(), "nobody stays behind");
        e
    }

    fn found(e: &Experiment) -> &Findings {
        match e.state() {
            State::Done(found) => found,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_a_program_makes_another_do_is_found_in_a_storm() {
        let e = run(&mut Toy::new(3, 0.5), 9, |_| false);
        let found = found(&e);
        assert_eq!(e.span(), (6, 65), "ten pairs of twice three samples");
        assert_eq!((found.own.mean, found.own.low, found.own.high), (5.0, 5.0, 5.0), "with the helper below it");
        assert_eq!(found.moved.len(), 1, "{found:?}");
        let (name, effect) = &found.moved[0];
        assert_eq!(&**name, "server");
        assert!(effect.low <= 15.0 && 15.0 <= effect.high && effect.high - effect.low < 2.0, "{effect:?}");
        assert!(!is_real(&found.others), "the storm hides it in the sum: {:?}", found.others);
        assert_eq!((found.rest[1].mean, is_real(&found.rest[1]), is_real(&found.rest[0])), (800.0, true, false));
        assert_eq!(found.tested, 3);
        assert_eq!(found.verdict(), format!("uses 5.0% of a core and makes server use {:.1}%", effect.mean));
    }

    #[test]
    fn coins_alone_seldom_make_a_discovery() {
        let fooled = (0..200).filter(|&seed| {
            let e = run(&mut Toy::new(seed, 0.0), seed + 1_000, |_| false);
            found(&e).moved.iter().any(|_| true) || is_real(&found(&e).others) || is_real(&found(&e).machine)
        });
        let fooled = fooled.count();
        assert!(fooled <= 20, "{fooled} of 200, where 10 are promised");
    }

    #[test]
    fn old_lists_of_processes_are_not_taken_for_new_ones() {
        // Every other list is old: a stretch then waits for one that lies in it with its whole past.
        for phase in 0..2 {
            let e = run(&mut Toy::new(3, 0.5), 9, |seq| seq % 2 == phase);
            let found = found(&e);
            assert_eq!((found.own.low, found.own.high), (5.0, 5.0), "nothing of one half has leaked into the other");
            assert!(found.moved.iter().any(|(name, _)| &**name == "server"));
        }
        let e = run(&mut Toy::new(3, 0.5), 9, |seq| seq % 3 != 0);
        assert_eq!((found(&e).own.low, found(&e).own.high), (5.0, 5.0));
        assert!(e.span().1 > 65, "it took longer");
    }

    #[test]
    fn an_experiment_that_is_disturbed_has_no_verdict() {
        let mut toy = Toy::new(1, 0.5);
        let first = toy.sample();
        let begin = |first: &Snapshot| {
            let subject = Subject::choose(first, key(10), None).unwrap();
            Experiment::begin(subject, 0, first, SECOND, None, &mut Pcg32::new(1, 1)).0
        };
        let why = |e: &Experiment| match e.state() {
            State::Ended(why) => why.clone(),
            other => panic!("{other:?}"),
        };
        let mut e = begin(&first);
        let mut gone = toy.sample();
        gone.processes.retain(|p| p.pid != 10);
        assert_eq!(e.observe(1, &gone, SECOND), Some(Hold::free()));
        assert_eq!(why(&e), "client ended after 0 of 10 pairs");
        assert_eq!(e.observe(2, &toy.sample(), SECOND), None);

        let mut e = begin(&first);
        toy.now += 60;
        assert_eq!(e.observe(1, &toy.sample(), SECOND), Some(Hold::free()));
        assert_eq!(why(&e), "the measurements were interrupted");

        let mut e = begin(&first);
        assert_eq!(e.held(&Ok(2)), None);
        assert_eq!(e.held(&Err(HoldError::Denied)), Some(Hold::free()));
        assert_eq!(why(&e), "client: permission denied");
        assert_eq!(e.held(&Err(HoldError::Denied)), None, "once is enough");

        let mut e = begin(&first);
        let mut same = toy.sample();
        let ended = (1..99).find(|&seq| {
            (same.timestamp_ms, same.processes) = (seq * 1_000, first.processes.clone());
            e.observe(seq, &same, SECOND) == Some(Hold::free()) && !e.is_running()
        });
        assert_eq!((ended, why(&e).as_str()), (Some(15), "the list of processes stands still"));

        // The last pause ended early, which is only known when it is over.
        let mut e = run(&mut Toy::new(1, 0.5), 1, |_| false);
        assert!(e.held(&Err(HoldError::Expired)).is_some());
        assert!(why(&e).contains("stalled"));
    }

    #[test]
    fn a_program_that_makes_up_for_its_pauses_is_told_from_one_that_does_not() {
        // It uses 5% between the pauses.
        for (before, told) in [(None, false), (Some(5.0), false), (Some(4.7), false), (Some(2.5), true)] {
            let mut toy = Toy { usual: before, ..Toy::new(3, 0.5) };
            let e = run(&mut toy, 3, |_| false);
            let said = found(&e).verdict();
            assert_eq!(said.contains("between the pauses (2.5% before them)"), told, "{said}");
        }
        let mut toy = Toy::new(1, 0.5);
        let shots: Vec<Snapshot> = (0..40).map(|_| toy.sample()).collect();
        let at = |seq: u64| shots.get(seq as usize);
        assert_eq!(usual(key(10), 0, 39, at), Some(5.0));
        assert_eq!(usual(key(10), 36, 39, at), None, "four are too few");
        assert_eq!(usual(key(99), 0, 39, at), None);
    }

    #[test]
    fn what_else_moves_is_not_denied() {
        let mut found = found(&run(&mut Toy::new(1, 0.0), 1, |_| false)).clone();
        assert!(found.moved.is_empty() && is_real(&found.rest[1]), "{found:?}");
        let said = "uses 5.0% of a core and moves bytes received; no other program is shown to move";
        assert_eq!(found.verdict(), said);
        found.rest[1].p = 1.0;
        assert!(found.verdict().ends_with("that it moves anything else is not shown"));
    }

    #[test]
    fn some_processes_are_not_to_be_paused() {
        let mut shot = Toy::new(1, 0.5).sample();
        shot.processes.push(process(50, 60, "zsh", 0.0));
        shot.processes.push(process(60, 1, "-zsh", 0.0));
        shot.processes.push(process(51, 50, "omni", 0.0));
        shot.processes.sort_by_key(|p| p.pid);
        let choose = |pid| Subject::choose(&shot, key(pid), Some(51));
        assert!(choose(1).unwrap_err().contains("everything runs below it"));
        assert!(choose(51).unwrap_err().contains("itself"));
        assert!(choose(50).unwrap_err().contains("omni itself runs below zsh"));
        assert!(choose(60).unwrap_err().contains("omni itself runs below -zsh"));
        assert!(choose(99).unwrap_err().contains("has ended"));
        let stranger = ProcessKey { start_time: 8, ..key(10) };
        assert!(Subject::choose(&shot, stranger, Some(51)).is_err());
        let client = choose(10).unwrap();
        assert_eq!((client.below, client.shell), (1, None));
        shot.processes[1].parent = Some(60);
        assert_eq!(Subject::choose(&shot, key(10), None).unwrap().shell.as_deref(), Some("-zsh"));
        shot.processes[1].state = ProcState::Stopped;
        assert!(Subject::choose(&shot, key(10), None).unwrap_err().contains("does not run"));
        assert_eq!(Subject::find(&shot, "20"), Some(key(20)));
        assert_eq!(Subject::find(&shot, "omni"), Some(key(40)), "the busier of two");
        assert_eq!(Subject::find(&shot, "nobody"), None);
    }

    proptest! {
        /// A family is what a walk up from every process says it is, even if the tree has loops.
        #[test]
        fn a_family_is_everybody_with_the_ancestor(parents in prop::collection::vec(0u32..12, 1..12), root in 1u32..12) {
            let root = root.min(parents.len() as u32);
            let processes: Vec<_> = (1..).zip(&parents).map(|(pid, &parent)| process(pid, parent, "p", 0.0)).collect();
            let shot = Snapshot { processes, ..Snapshot::default() };
            let family = family(&shot, key(root));
            prop_assert_eq!(family[0], key(root));
            let below = |pid: u32| {
                let up = std::iter::successors(Some(pid), |&p| parents.get(p as usize - 1).copied().filter(|&q| q > 0 && q as usize <= parents.len()));
                up.take(20).any(|p| p == root)
            };
            for pid in 1..=parents.len() as u32 {
                prop_assert_eq!(family.iter().filter(|k| k.pid == pid).count(), usize::from(below(pid)), "pid {}", pid);
            }
        }
    }
}
