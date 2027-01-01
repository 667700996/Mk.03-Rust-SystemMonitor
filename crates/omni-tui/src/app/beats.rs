//! The hidden clocks of this machine: who comes back at regular times, by what kind of clock, and when next.
//!
//! A [`Ledger`] tells when every program began to work and when it was over, and when the machine as a whole was busier
//! than usual. To each of these [`omni_oracle::pulse`] listens. Many are listened to at once, so what one of them has to
//! win before it is believed grows with their number ([`bar`]). Those that strike together are one clock with several
//! hands, and it is named after the one that started the others.

use super::customs::{Ledger, Track};
use super::laws::name_in_law;
use super::overlook::{Eye, Follower};
use omni_core::mine::split;
use omni_oracle::pulse::{Due, Kind, Pulse, Run, bar, listen_by};
use std::sync::Arc;
use std::time::Duration;

/// Bearable share of flukes among the clocks that are told, on average.
pub const FLUKES: f64 = 0.01;
/// Work that rests for no more samples than this goes on.
const BREATH: u64 = 2;
/// Whoever works for more than this share of the time is heard by the times when it works harder.
const BUSY: f64 = 0.5;
/// Of the past of what never rests, the first part shows only what is hard work, and is not listened to: one of so many.
const LEVELLING: usize = 4;
/// How much of the variance the two groups must explain for there to be hard work. A plain ramp has 0.75.
const TWOFOLD: f64 = 0.8;
/// Two clocks are one if so large a share of the beats of either comes with one of the other.
const TOGETHER: f64 = 0.8;

/// By what a clock was heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    /// It began to work.
    Works,
    /// It was started.
    Starts,
    /// It used more than this, in percent of a core or of the machine, or in bytes per second.
    Above(f64),
}

/// A clock that was heard.
#[derive(Clone, Debug)]
pub struct Clock {
    /// The program, or `cpu`, `rx` or `tx` for the whole machine.
    pub who: Arc<str>,
    /// It is not a program.
    pub machine: bool,
    /// By what it was heard.
    pub sign: Sign,
    /// Who started it, if somebody was seen to.
    pub by: Option<Arc<str>>,
    /// Those that strike with it.
    pub with: Vec<Arc<str>>,
    /// Its beats, in seconds since the first sample.
    pub pulse: Pulse,
    /// What a beat costs as a rule, in seconds of one core.
    pub work: f64,
    /// It is at work, so a rest has not begun.
    pub works: bool,
}

/// All the clocks that were heard up to some moment.
#[derive(Clone, Debug, Default)]
pub struct Beats {
    /// The clocks, the quickest first.
    pub clocks: Vec<Clock>,
    /// To how many signs of life it was listened.
    pub heard: usize,
    /// The moment 0 of every beat, that of the first sample, in milliseconds since 1970.
    pub since: u64,
    /// The moment up to which it was listened, and how far apart samples are, in seconds.
    pub now: f64,
    /// See `now`.
    pub step: f64,
}

/// Something that begins and ends.
struct Stream {
    who: Arc<str>,
    machine: bool,
    sign: Sign,
    by: Option<Arc<str>>,
    runs: Vec<Run>,
    work: f64,
    works: bool,
}

/// The work of a stream: its runs, what one costs as a rule in seconds of one core, and whether it is still at work.
type Work = (Vec<Run>, f64, bool);

/// The times of the samples, up to the last one that counts.
struct Times {
    first: u64,
    at: Vec<f64>,
}

impl Times {
    /// Puts together what lies between short rests. `on` are the numbers of the samples at which it was at work, and
    /// what it did in each. What had begun before anybody looked has no beginning.
    fn runs(&self, on: impl Iterator<Item = (u64, f64)>) -> Work {
        let end = self.first + self.at.len() as u64;
        let at = |seq: u64| self.at[(seq.min(end - 1) - self.first) as usize];
        let (mut runs, mut work, mut last): (Vec<Run>, f64, Option<u64>) = (Vec::new(), 0.0, None);
        let mut whole = false;
        for (seq, value) in on.filter(|(seq, _)| (self.first..end).contains(seq)) {
            if last.is_none_or(|last| seq > last + 1 + BREATH) {
                whole = seq > self.first;
                if whole {
                    runs.push(Run { start: at(seq), end: at(seq + 1) });
                }
            }
            last = Some(seq);
            if let Some(run) = runs.last_mut().filter(|_| whole) {
                run.end = at(seq + 1);
                work += value * (at(seq + 1) - at(seq)) / 100.0;
            }
        }
        let works = last.is_some_and(|last| last + 1 + BREATH >= end);
        let count = runs.len().max(1) as f64;
        (runs, work / count, works)
    }

    /// The runs above the level that parts hard work from the rest in the first part of the past, in the others.
    fn above(&self, values: &[f64], least: f64) -> Option<(f64, Work)> {
        let early = values.len() / LEVELLING;
        let some: Vec<f64> = values[..early].iter().copied().filter(|v| *v > 0.0).collect();
        let two = split(&mut some.clone(), early - some.len()).filter(|s| s.share >= TWOFOLD && s.above >= least)?;
        let level = omni_core::math::sqrt(two.below.max(two.above / 25.0) * two.above);
        let later = Self { first: self.first + early as u64, at: self.at[early..].to_vec() };
        let on = values.iter().enumerate().skip(early).filter(|(_, v)| **v > level);
        Some((level, later.runs(on.map(|(i, v)| (self.first + i as u64, *v)))))
    }
}

impl Ledger {
    /// Everything that could be a clock, up to the sample number `until`.
    fn streams(&self, times: &Times) -> Vec<Stream> {
        let mut streams = Vec::new();
        let end = times.first + times.at.len() as u64;
        for (who, track) in self.programs() {
            let stream = |sign, (runs, work, works)| {
                let by = track.parents.first().cloned();
                Stream { who: Arc::clone(who), machine: false, sign, by, runs, work, works }
            };
            let seen = track.cpu.iter().filter(|(seq, _)| (times.first..end).contains(seq)).count();
            if seen as f64 > BUSY * times.at.len() as f64 {
                let above = times.above(&column(track, times), 10.0);
                streams.extend(above.map(|(level, runs)| stream(Sign::Above(level), runs)));
            } else if seen > 0 {
                let on = track.cpu.iter().map(|(seq, cpu)| (*seq, f64::from(*cpu)));
                streams.push(stream(Sign::Works, times.runs(on)));
            }
            if track.there.len() > 1 {
                let there = track.there.iter().flat_map(|(from, to)| (*from..=*to).map(|seq| (seq, 0.0)));
                streams.push(stream(Sign::Starts, times.runs(there)));
            }
        }
        for (name, values) in self.machine().take(3) {
            let values: Vec<f64> = values.iter().take(times.at.len()).copied().collect();
            let least = if name == "cpu" { 10.0 } else { 10_240.0 };
            streams.extend(times.above(&values, least).map(|(level, (runs, work, works))| {
                let (who, sign) = (name.into(), Sign::Above(level));
                Stream { who, machine: true, sign, by: None, runs, work, works }
            }));
        }
        streams
    }
}

/// What a program used, sample by sample.
fn column(track: &Track, times: &Times) -> Vec<f64> {
    let mut column = vec![0.0; times.at.len()];
    for (seq, cpu) in track.cpu.iter().filter(|(seq, _)| *seq >= times.first) {
        if let Some(value) = column.get_mut((seq - times.first) as usize) {
            *value = f64::from(*cpu);
        }
    }
    column
}

impl Beats {
    /// Listens to all of the past, or up to the sample number `until`.
    #[must_use]
    pub fn listen(ledger: &Ledger, until: Option<u64>) -> Self {
        Self::listen_to(ledger, until, None)
    }

    /// The same, but if `known` are given only to those: they were believed before, and need not win again.
    fn listen_to(ledger: &Ledger, until: Option<u64>, known: Option<&Self>) -> Self {
        let (all, first) = ledger.times();
        let count = until.map_or(all.len(), |until| (until + 1).saturating_sub(first) as usize).min(all.len()).max(1);
        let Some(last) = all.get(count - 1).filter(|_| count > 1) else { return Self::default() };
        let (at, step) = evenly(&all.iter().take(count).copied());
        let times = Times { first, at };
        // If somebody set the clock, what it shows now counts.
        let since = last.saturating_sub((times.at[count - 1] * 1_000.0) as u64);
        let wall = (since % 86_400_000) as f64 / 1_000.0;
        let mut streams = ledger.streams(&times);
        let is_known = |of: &Self, s: &Stream| of.clocks.iter().any(|c| c.machine == s.machine && c.told(&s.who));
        streams.retain(|stream| known.is_none_or(|known| is_known(known, stream)));
        let pulses: Vec<Option<Pulse>> =
            streams.iter().map(|stream| listen_by(&stream.runs, step, Some(wall))).collect();
        // A bet that was never placed is one that won nothing.
        let evidence: Vec<f64> = pulses.iter().map(|p| p.as_ref().map_or(f64::NEG_INFINITY, |p| p.evidence)).collect();
        let bar = if known.is_some() { 0.0 } else { bar(&evidence, FLUKES) };
        let told = streams.into_iter().zip(pulses).filter_map(|(stream, pulse)| {
            let Stream { who, machine, sign, by, work, works, .. } = stream;
            let pulse = pulse.filter(|pulse| pulse.evidence >= bar)?;
            Some(Clock { who, machine, sign, by, with: Vec::new(), pulse, work, works })
        });
        let mut clocks = one_each(told.collect(), step);
        clocks.sort_by(|a, b| a.pulse.period.total_cmp(&b.pulse.period).then_with(|| a.who.cmp(&b.who)));
        let heard = known.map_or(evidence.len(), |known| known.heard);
        Self { clocks, heard, since, now: times.at[count - 1], step }
    }
}

/// When each sample was taken, in seconds since the first, and how far two of them are apart as a rule. Time does not run
/// backwards: where the clock was set back, the usual step is taken instead.
fn evenly(times: &(impl Iterator<Item = u64> + Clone)) -> (Vec<f64>, f64) {
    let steps = times.clone().zip(times.clone().skip(1)).map(|(one, next)| next.saturating_sub(one));
    let mut usual: Vec<u64> = steps.clone().filter(|ms| *ms > 0).collect();
    let middle = usual.len() / 2;
    let usual = if usual.is_empty() { 1 } else { *usual.select_nth_unstable(middle).1 };
    let mut at = 0;
    let mut all = vec![0.0];
    all.extend(steps.map(|ms| {
        at += if ms > 0 { ms } else { usual };
        at as f64 / 1_000.0
    }));
    (all, usual as f64 / 1_000.0)
}

/// Whether nearly all beats of either have one of the other beside them, at about the same distance.
fn strike_together(a: &Pulse, b: &Pulse, step: f64) -> bool {
    let near = 0.1 * a.period.min(b.period) + 2.0 * step;
    let from = a.beats[0].at.max(b.beats[0].at) - near;
    let share = |a: &Pulse, b: &Pulse| {
        let later = a.beats.iter().filter(|beat| beat.at >= from);
        let with = later.clone().filter(|beat| {
            let next = b.beats.partition_point(|other| other.at < beat.at);
            let sides = [next.checked_sub(1), Some(next)].into_iter().flatten();
            sides.filter_map(|i| b.beats.get(i)).any(|other| (other.at - beat.at).abs() <= near)
        });
        with.count() as f64 / later.count().max(1) as f64
    };
    share(a, b) >= TOGETHER && share(b, a) >= TOGETHER
}

/// By how many samples the beats of one come after those of the other, as a rule.
fn behind(a: &Pulse, b: &Pulse, step: f64) -> i64 {
    let near = |beat: f64| {
        let next = b.beats.partition_point(|other| other.at < beat);
        let sides = [next.checked_sub(1), Some(next)].into_iter().flatten().filter_map(|i| b.beats.get(i));
        sides.map(|other| beat - other.at).min_by(|x, y| x.abs().total_cmp(&y.abs())).unwrap_or(0.0)
    };
    let mut off: Vec<f64> = a.beats.iter().map(|beat| near(beat.at)).collect();
    let middle = off.len() / 2;
    (*off.select_nth_unstable_by(middle, f64::total_cmp).1 / step).round() as i64
}

/// Puts those together that strike together. First comes a program before the machine, then who started others before
/// those, then who strikes first, then the better attested.
fn one_each(mut told: Vec<Clock>, step: f64) -> Vec<Clock> {
    told.sort_by(|a, b| b.pulse.evidence.total_cmp(&a.pulse.evidence).then_with(|| a.who.cmp(&b.who)));
    let mut groups: Vec<Vec<Clock>> = Vec::new();
    for clock in told {
        match groups.iter_mut().find(|group| strike_together(&group[0].pulse, &clock.pulse, step)) {
            Some(group) => group.push(clock),
            None => groups.push(vec![clock]),
        }
    }
    let first = |group: Vec<Clock>| {
        let started = |clock: &Clock| group.iter().filter(|other| other.by.as_ref() == Some(&clock.who)).count();
        let first = &group[0].pulse;
        // Of those that are equal the first is the best attested.
        let rank = |clock: &Clock| (!clock.machine, started(clock), -behind(&clock.pulse, first, step));
        let best = (0..group.len()).rev().max_by_key(|i| rank(&group[*i]))?;
        let mut clock = group[best].clone();
        let mut with: Vec<Arc<str>> = group.iter().map(|c| c.who.clone()).filter(|who| *who != clock.who).collect();
        with.sort();
        with.dedup();
        clock.with = with;
        Some(clock)
    };
    groups.into_iter().filter_map(first).collect()
}

impl Clock {
    /// Whether it or one that strikes with it is called that.
    fn told(&self, who: &str) -> bool {
        *self.who == *who || self.with.iter().any(|other| **other == *who)
    }

    /// How far it has gone from the last time it was due to the next one, in turns; at 1 it is due, and beyond it is late.
    /// As long as a rest has not begun the hand stays where it is.
    #[must_use]
    pub fn turn(&self, now: f64) -> f64 {
        // Where it was between two beats that have been.
        let later = self.pulse.beats.partition_point(|beat| beat.at <= now);
        if let (Some(from), Some(to)) = (later.checked_sub(1), self.pulse.beats.get(later)) {
            let from = self.pulse.beats[from].at;
            return (now - from) / (to.at - from);
        }
        let turn = self.next(now).0.map_or(0.0, |due| (1.0 - (due.at - now) / self.pulse.period).max(0.0));
        // Nobody knows when a rest that is over ends again, so the hand waits in front.
        if self.pulse.kind == Kind::Rest { turn.min(1.0) } else { turn }
    }

    /// The usual time from one beat to the next. After a rest there is work of any length, so there it is the middle one of
    /// all that were seen.
    #[must_use]
    pub fn pace(&self) -> f64 {
        if self.pulse.kind != Kind::Rest {
            return self.pulse.period;
        }
        let mut gaps: Vec<f64> = self.pulse.beats.windows(2).map(|pair| pair[1].at - pair[0].at).collect();
        let middle = gaps.len() / 2;
        *gaps.select_nth_unstable_by(middle, f64::total_cmp).1
    }

    /// A law that is broken when it stops: it has to strike again within the longest time that it ever took, and a little.
    #[must_use]
    pub fn law(&self) -> Option<String> {
        let gaps = self.pulse.beats.windows(2).map(|pair| pair[1].at - pair[0].at);
        let longest = gaps.fold(self.pulse.period, f64::max) + 2.0 * self.pulse.error;
        let secs = (1.1 * longest).ceil().max(2.0);
        let name = if self.machine { (*self.who).to_owned() } else { name_in_law(&self.who, false)? };
        let level = match self.sign {
            Sign::Works => "2%".to_owned(),
            Sign::Above(level) if self.machine && *self.who != *"cpu" => {
                format!("{:.0}KiB/s", (level / 1_024.0).floor())
            }
            Sign::Above(level) => format!("{:.0}%", level.floor()),
            // No law asks whether somebody is there.
            Sign::Starts => return None,
        };
        Some(format!("{name} > {level} within {secs:.0}s"))
    }

    /// When it strikes next after `now`, and how often it has failed to before. A rest that has not begun ends at no time
    /// that anybody knows. One that should have ended is told as it was due, and has failed once more with every time that
    /// usually passes from beat to beat.
    #[must_use]
    pub fn next(&self, now: f64) -> (Option<Due>, u32) {
        if self.pulse.kind == Kind::Rest {
            let due = self.pulse.next(1);
            if self.works {
                return (None, 0);
            }
            let late = now - due.high;
            return (Some(due), if late > 0.0 { 1 + (late / self.pace()) as u32 } else { 0 });
        }
        let missed = self.pulse.overdue(now);
        (Some(self.pulse.next(missed + 1)), missed)
    }
}

/// Listened to again in full after one sample in so many of those that are remembered; in between only what is known is.
const AGAIN: u64 = 400;

/// Whoever walks through the past stands still if there is no step for so many seconds.
const STANDS: f64 = 0.15;
/// Half dots on the ring of the quickest planet, and the shortest time from one picture to the next on its account.
const DOTS: f64 = 480.0;
const SHORTEST: f64 = 0.08;

/// The clocks as they are looked at.
#[derive(Clone, Debug)]
pub struct Clockwork {
    /// What was heard.
    pub beats: Beats,
    /// From where it is looked at.
    pub eye: Eye,
    /// The one that is asked about.
    pub picked: usize,
    /// Its name, for the next time there may be more of them.
    name: Option<Arc<str>>,
    still: bool,
    /// The last sample that was listened to, and the last time that everybody was.
    upto: Option<u64>,
    whole: Option<u64>,
    /// By how many seconds the moment on display is ahead of the last sample.
    pub ahead: f64,
    /// The moment at which the planets are: on its way to the one on display, if somebody has gone elsewhere.
    hand: Follower,
    /// The seconds since the last sample, for time goes on between two of them, as long as somebody looks at the present.
    since: f64,
    live: bool,
    /// Whoever walks through the past hears nothing until they stand still for so many seconds more.
    owed: Option<f64>,
}

impl Clockwork {
    /// The lift of an eye that nobody has sent anywhere.
    pub const LIFT: f64 = 0.74;

    /// One that nobody has listened to yet. If `still`, the eye does not take its time.
    #[must_use]
    pub fn new(still: bool) -> Self {
        Self {
            beats: Beats::default(),
            eye: Eye::at(0.24, Self::LIFT),
            picked: 0,
            name: None,
            still,
            upto: None,
            whole: None,
            ahead: 0.0,
            hand: Follower::new(0.0),
            since: 0.0,
            live: false,
            owed: None,
        }
    }

    /// One that knows these clocks and nobody listens for.
    #[cfg(test)]
    pub(crate) fn of(beats: Beats) -> Self {
        Self { hand: Follower::new(beats.now), beats, ..Self::new(true) }
    }

    /// Goes to the sample number `upto`, and looks `ahead` by so many seconds. If `live`, that is the newest sample, and time
    /// goes on from there. What can be heard of the past is heard at once if it is new, and otherwise as soon as nobody
    /// walks on.
    pub fn follow(&mut self, ledger: &Ledger, upto: u64, ahead: f64, live: bool) {
        let drawn = self.drawn();
        let (before, was) = (self.upto.replace(upto), self.ahead);
        (self.ahead, self.live) = (ahead, live);
        if before == Some(upto) {
            if was.to_bits() != ahead.to_bits() {
                self.go(drawn);
            }
            return;
        }
        let next = before.is_some_and(|before| upto == before + 1);
        if before.is_none() || (next && live && self.owed.is_none()) {
            self.hear(ledger);
            // Time has gone on by itself, and the planets with it.
            (self.hand, self.since) = (Follower::new(self.now()), 0.0);
        } else {
            let (times, first) = ledger.times();
            let count = (upto.saturating_sub(first) as usize + 1).min(times.len());
            let (at, _) = evenly(&times.iter().take(count).copied());
            self.beats.now = at[at.len() - 1];
            self.owed = Some(STANDS);
            self.go(drawn);
        }
    }

    /// Sends the planets from where they are drawn to the moment on display.
    fn go(&mut self, drawn: f64) {
        self.since = 0.0;
        self.hand.at = drawn;
        self.hand.to = self.now();
        if self.still {
            self.hand = Follower::new(self.hand.to);
        }
    }

    /// Listens up to the sample at hand.
    fn hear(&mut self, ledger: &Ledger) {
        let Some(upto) = self.upto else { return };
        // Live, not every sample is worth all the work.
        let soon = |whole: u64| upto > whole && upto - whole < 1 + upto / AGAIN;
        if self.owed.take().is_none() && self.whole.is_some_and(soon) {
            self.beats = Beats::listen_to(ledger, Some(upto), Some(&self.beats));
        } else {
            self.beats = Beats::listen(ledger, Some(upto));
            self.whole = Some(upto);
        }
        let same = |name: &Arc<str>| self.beats.clocks.iter().position(|clock| clock.told(name));
        let last = self.beats.clocks.len().saturating_sub(1);
        self.picked = self.name.as_ref().and_then(same).unwrap_or(self.picked).min(last);
    }

    /// Lets time pass.
    pub fn pass(&mut self, secs: f64, ledger: &Ledger) {
        self.eye.pass(secs);
        self.hand.pass(secs);
        if self.live && !self.still && self.ahead <= 0.0 {
            // No further than to the next sample: if that does not come, nobody knows what happened.
            self.since = (self.since + secs).min(self.beats.step);
        }
        self.owed = self.owed.map(|owed| owed - secs);
        if self.owed.is_some_and(|owed| owed <= 0.0) {
            self.hear(ledger);
        }
    }

    /// The moment at which the planets are drawn.
    #[must_use]
    pub fn drawn(&self) -> f64 {
        self.hand.at + self.since
    }

    /// How long the picture stays as it is: no time at all while something is on its way. The quickest planet moves by half
    /// a dot of a large picture from one to the next. `None` if nothing moves.
    #[must_use]
    pub fn rest(&self) -> Option<Duration> {
        if self.eye.moves() || self.hand.moves() || self.owed.is_some() {
            return Some(Duration::ZERO);
        }
        let runs = self.live && !self.still && self.ahead <= 0.0 && self.since < self.beats.step;
        let quickest = self.beats.clocks.first().filter(|_| runs)?;
        Some(Duration::from_secs_f64((quickest.pulse.period / DOTS).clamp(SHORTEST, 1.0)))
    }

    /// The moment on display, in seconds since the first sample.
    #[must_use]
    pub fn now(&self) -> f64 {
        self.beats.now + self.ahead
    }

    /// The clock that is asked about.
    #[must_use]
    pub fn asked(&self) -> Option<&Clock> {
        self.beats.clocks.get(self.picked)
    }

    /// Asks about the one that is so many further down.
    pub fn pick(&mut self, by: isize) {
        let count = self.beats.clocks.len();
        if count > 0 {
            self.picked = (self.picked as isize + by).rem_euclid(count as isize) as usize;
            self.name = self.asked().map(|clock| Arc::clone(&clock.who));
        }
    }

    /// Sends the eye elsewhere.
    pub fn send(&mut self, turn: f64, lift: f64, away: f64) {
        self.eye.send(turn, lift, away);
        if self.still {
            self.eye.arrive();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::laws::watch;
    use omni_collect::{ProcessSample, Snapshot, Source, SyntheticSource};
    use omni_core::{Law, Pcg32};

    /// The demo, with nobody at work but these programs: for every sample what each of them uses, in percent of a core.
    fn machine(samples: usize, work: impl Fn(usize) -> Vec<(&'static str, f32)>) -> Ledger {
        machine_at(samples, |t| t as u64 * 1_000, work)
    }

    /// The same, if its clock shows at each sample what is given, in milliseconds after nine in the morning.
    fn machine_at(
        samples: usize,
        shows: impl Fn(usize) -> u64,
        work: impl Fn(usize) -> Vec<(&'static str, f32)>,
    ) -> Ledger {
        let blank = SyntheticSource::new(1).sample().unwrap();
        let mut ledger = Ledger::new(None).whole();
        for t in 0..samples {
            let mut s = blank.clone();
            s.timestamp_ms += shows(t);
            let process = |(i, (name, cpu)): (usize, (&'static str, f32))| ProcessSample {
                pid: 100 + i as u32,
                name: name.into(),
                cpu,
                ..blank.processes[0].clone()
            };
            s.processes = work(t).into_iter().enumerate().map(process).collect();
            ledger.observe(&s);
        }
        ledger
    }

    /// Goes there, and waits until all is heard.
    fn walk(works: &mut Clockwork, ledger: &Ledger, upto: u64, ahead: f64) {
        works.follow(ledger, upto, ahead, true);
        works.pass(1.0, ledger);
    }

    /// The demo as it is.
    fn demo(seed: u64, samples: usize) -> (Vec<Snapshot>, Ledger) {
        let mut source = SyntheticSource::new(seed).with_chores();
        let mut ledger = Ledger::new(None).whole();
        let all: Vec<Snapshot> = (0..samples).map(|_| source.sample().unwrap()).collect();
        all.iter().for_each(|s| ledger.observe(s));
        (all, ledger)
    }

    #[test]
    fn the_clocks_that_the_demo_hides_are_found_and_nothing_else() {
        // As they are laid down in the synthetic source: who, how often, and whether a rest.
        let hidden =
            [("systemd", 60.0), ("NetworkManager", 122.0), ("restic", 180.5), ("postgres: checkpointer", 300.0)];
        for seed in [3, 42] {
            let beats = Beats::listen(&demo(seed, 3_600).1, None);
            for (who, period) in hidden {
                let clock = beats.clocks.iter().find(|clock| clock.told(who));
                let clock = clock.unwrap_or_else(|| panic!("{seed}: {who} is not among {:?}", names(&beats)));
                assert!((clock.pulse.period / period - 1.0).abs() < 0.01, "{who}: {}", clock.pulse.period);
                assert_eq!(clock.pulse.kind == Kind::Rest, who == "restic", "{who}: {:?}", clock.pulse.likely);
            }
            // The storms of the compiler and what is received are no chores, but the demo has them at regular times, too.
            let others = beats.clocks.iter().filter(|clock| !hidden.iter().any(|(who, _)| clock.told(who)));
            assert!(others.clone().all(|clock| clock.told("cargo") || clock.told("rx")), "{:?}", names(&beats));
            assert!(beats.heard >= beats.clocks.len());
        }
    }

    fn names(beats: &Beats) -> Vec<(&str, f64)> {
        beats.clocks.iter().map(|clock| (&*clock.who, clock.pulse.period)).collect()
    }

    /// The promise that is made above the list: what has no clock is hardly ever called one.
    #[test]
    fn machines_without_a_clock_have_none() {
        const NAMES: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let mut found = [0; 2];
        for seed in 0..40 {
            let mut rng = Pcg32::new(seed, 1);
            // Everybody is at work now and then: after calls, after pauses of about a length, or in bursts.
            let busy: Vec<Vec<bool>> = (0..NAMES.len())
                .map(|i| {
                    let mut on = vec![false; 1_800];
                    let mut at = 0.0;
                    while (at as usize) < on.len() {
                        let pause = match i % 3 {
                            0 => -40.0 * (1.0 - rng.next_f64()).ln(),
                            1 => 30.0 + 40.0 * rng.next_f64(),
                            _ if rng.below(4) > 0 => 6.0,
                            _ => 200.0 * rng.next_f64(),
                        };
                        at += 5.0 + pause;
                        (at as usize..at as usize + 2)
                            .for_each(|t| on.iter_mut().skip(t).take(1).for_each(|on| *on = true));
                    }
                    on
                })
                .collect();
            let ledger = machine(1_800, |t| {
                NAMES.iter().zip(&busy).map(|(n, on)| (*n, f32::from(u8::from(on[t])) * 40.0)).collect()
            });
            let beats = Beats::listen(&ledger, None);
            assert!(beats.heard >= NAMES.len());
            let bursts =
                |clock: &&Clock| NAMES.iter().position(|name| *name == &*clock.who).is_some_and(|i| i % 3 == 2);
            let some = beats.clocks.iter().filter(bursts).count();
            found[0] += beats.clocks.len() - some;
            found[1] += some;
        }
        // Three of four pauses in a burst are of the same length, and that is more than a stranger may favour one: nobody
        // promises anything about them, and with luck one of them keeps time for a while.
        assert!(found[0] == 0 && found[1] <= 1, "{found:?} of 240 and 80");
    }

    #[test]
    fn whoever_walks_through_the_past_sees_the_planets_go_and_hears_when_they_stand() {
        let (_, ledger) = demo(42, 1_500);
        let mut works = Clockwork::new(false);
        works.follow(&ledger, 1_498, 0.0, true);
        let known = works.beats.clocks.len();
        assert!(known > 2 && works.drawn().to_bits() == works.now().to_bits());
        // Time goes on between two samples, but not beyond the next one, and the next one does not make it leap.
        works.pass(0.4, &ledger);
        assert!((works.drawn() - works.now() - 0.4).abs() < 1e-9);
        let rest = works.rest().unwrap();
        assert!((Duration::from_millis(50)..Duration::from_millis(500)).contains(&rest), "{rest:?}");
        works.pass(5.0, &ledger);
        assert!((works.drawn() - works.now() - 1.0).abs() < 1e-9 && works.rest().is_none());
        let before = works.drawn();
        works.follow(&ledger, 1_499, 0.0, true);
        assert!((works.drawn() - before).abs() < 1e-9);
        // Five steps back in a row: the planets are on their way, and nobody has listened yet.
        for step in 1..=5 {
            works.follow(&ledger, 1_499 - 200 * step, 0.0, false);
            works.pass(0.05, &ledger);
            assert_eq!((works.beats.clocks.len(), works.rest()), (known, Some(Duration::ZERO)));
        }
        assert!(works.drawn() > works.now() + 1.0, "{} is not on the way to {}", works.drawn(), works.now());
        works.pass(0.2, &ledger);
        let heard = Beats::listen(&ledger, Some(499));
        assert_eq!(names(&works.beats), names(&heard));
        works.pass(5.0, &ledger);
        assert!(works.drawn().to_bits() == works.now().to_bits() && works.rest().is_none());
        // Whoever wants nothing to move is there at once.
        let mut still = Clockwork::new(true);
        still.follow(&ledger, 1_499, 0.0, true);
        still.pass(0.4, &ledger);
        still.follow(&ledger, 900, 0.0, false);
        assert!(still.drawn().to_bits() == still.now().to_bits());
    }

    #[test]
    fn the_hand_of_a_clock_goes_round_in_the_past_as_it_did_then() {
        let (_, ledger) = demo(42, 1_500);
        let beats = Beats::listen(&ledger, None);
        for clock in &beats.clocks {
            for pair in clock.pulse.beats.windows(2) {
                let at = |part: f64| clock.turn(pair[0].at + part * (pair[1].at - pair[0].at));
                assert!(at(0.0).abs() < 1e-9 && (at(0.5) - 0.5).abs() < 1e-9 && (at(0.9) - 0.9).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_clock_that_is_set_back_is_not_lost() {
        let job = |t: usize| vec![("job", if t % 50 < 2 { 60.0 } else { 0.0 })];
        for back in [5_000, 3_600_000] {
            // Half way through the clock of the machine is set back, and the job goes on as before.
            let hour = 3_600_000;
            let ledger = machine_at(1_200, |t| hour + t as u64 * 1_000 - if t < 600 { 0 } else { back }, job);
            let beats = Beats::listen(&ledger, None);
            assert_eq!(names(&beats), [("job", 50.0)], "set back by {back} ms");
            assert!((beats.now - 1_199.0).abs() < 1.5, "{} s have gone by", beats.now);
            // What is said about the next one is said in the time that the machine shows now.
            let now = beats.since + (beats.now * 1_000.0) as u64;
            assert!(now.abs_diff(*ledger.times().0.back().unwrap()) < 2);
        }
    }

    /// Runs of three to eight seconds, each after a pause of a minute, until somebody stops them.
    fn resting(t: usize, stop: usize) -> bool {
        let (mut at, mut round) = (20, 0);
        while at <= t && at < stop {
            let long = 3 + (round * 7) % 6;
            if t < at + long {
                return true;
            }
            (at, round) = (at + long + 60, round + 1);
        }
        false
    }

    #[test]
    fn a_rest_that_never_ends_is_a_silence() {
        let ledger = machine(3_600, |t| vec![("backup", if resting(t, 1_800) { 60.0 } else { 0.0 })]);
        let heard = |until: u64| Beats::listen(&ledger, Some(until)).clocks.remove(0);
        let last = heard(3_599).pulse.beats.last().unwrap().at;
        let after = |secs: f64| {
            let clock = heard((last + secs) as u64);
            assert_eq!(clock.pulse.kind, Kind::Rest);
            // It waits in front, however long it takes.
            let (due, missed) = clock.next(last + secs);
            assert!(clock.turn(last + secs) <= 1.0 && due.is_some());
            (missed, due.unwrap().at - last, clock.pace())
        };
        let (none, due, pace) = after(30.0);
        // The pause, and between two beats the work besides.
        assert!(none == 0 && (62.0..70.0).contains(&due) && (63.0..69.0).contains(&pace), "{due} {pace}");
        for times in 1..6 {
            let (missed, still, _) = after(due + 5.0 + pace * f64::from(times - 1));
            assert_eq!((missed, still.to_bits()), (times as u32, due.to_bits()));
        }
    }

    #[test]
    fn what_begins_on_the_minute_by_the_clock_of_the_machine_has_one() {
        // The demo's samples are taken on the second. At nine o'clock it is a full minute.
        let at = |second: usize| {
            let ledger = machine(2_400, |t| vec![("job", if t % 60 == second { 60.0 } else { 0.0 })]);
            Beats::listen(&ledger, None).clocks[0].pulse.likely[0]
        };
        let second = SyntheticSource::new(1).sample().unwrap().timestamp_ms / 1_000 % 60;
        let (on, off) = (at((60 - second as usize) % 60), at(((60 - second as usize) + 17) % 60));
        assert!(on > 0.8 && off < 0.4, "{on} and {off}");
    }

    #[test]
    fn who_starts_others_gives_the_clock_its_name() {
        let blank = SyntheticSource::new(1).sample().unwrap();
        let mut ledger = Ledger::new(None).whole();
        for t in 0..900 {
            let mut s = blank.clone();
            s.timestamp_ms += t * 1_000;
            let on = if t % 60 < 3 { 50.0 } else { 0.0 };
            // By name and by all that is heard the child would come first.
            let process = |pid, parent: Option<u32>, name: &str| ProcessSample {
                pid,
                parent,
                name: name.into(),
                cpu: on,
                ..blank.processes[0].clone()
            };
            s.processes = vec![process(500, None, "make"), process(501, Some(500), "cc")];
            ledger.observe(&s);
        }
        let clock = Beats::listen(&ledger, None).clocks.remove(0);
        assert_eq!((&*clock.who, clock.with.iter().map(|who| &**who).collect::<Vec<_>>()), ("make", vec!["cc"]));
    }

    #[test]
    fn of_a_program_with_two_clocks_nothing_false_is_told() {
        let heard = |samples: usize, at: &dyn Fn(usize) -> bool| {
            Beats::listen(&machine(samples, |t| vec![("job", f32::from(u8::from(at(t))) * 60.0)]), None).clocks
        };
        // At the full minute and twenty seconds after: a beat every twenty seconds, of which each third is left out.
        let pulse = &heard(3_000, &|t| t % 60 == 0 || t % 60 == 20)[0].pulse;
        let left_out: u32 = pulse.beats.iter().map(|beat| beat.left_out).sum();
        assert!((pulse.period - 20.0).abs() < 0.1 && left_out.abs_diff(pulse.beats.len() as u32 / 2) < 3, "{left_out}");
        // One in five of the quicker clock's beats is one of the slower as well, and so it is as if there were no other.
        assert!((heard(7_200, &|t| t % 60 == 0 || t % 300 == 0)[0].pulse.period - 60.0).abs() < 0.1);
        // Two that have nothing to do with each other are strays to each other, and too many.
        for (one, other) in [(60, 97), (60, 77), (100, 130)] {
            assert!(heard(7_200, &|t| t % one == 0 || t % other == 0).is_empty(), "{one} and {other}");
        }
    }

    #[test]
    fn two_that_meet_only_sometimes_are_two() {
        // Every minute, and every two: each second beat of the one comes with one of the other.
        let ledger = machine(2_400, |t| {
            let on = |every: usize| f32::from(u8::from(t % every < 2)) * 50.0;
            vec![("often", on(60)), ("seldom", on(120))]
        });
        let beats = Beats::listen(&ledger, None);
        assert_eq!(names(&beats).iter().map(|(who, _)| *who).collect::<Vec<_>>(), ["often", "seldom"]);
    }

    #[test]
    fn a_hundred_tickets_make_one_win_worth_less() {
        // Won against a stranger by a factor of a few hundred: enough for one alone, and not among many.
        let blip = |t: usize| f32::from(u8::from(t % 50 == (t / 50 * 7) % 4 && t < 750)) * 50.0;
        let alone = Beats::listen(&machine(900, |t| vec![("blip", blip(t))]), None);
        assert_eq!(alone.clocks.len(), 1);
        let win = alone.clocks[0].pulse.evidence;
        assert!((f64::ln(100.0)..f64::ln(6_000.0)).contains(&win), "{}", win.exp());
        let others: Vec<&'static str> = (0..60).map(|i| &*Box::leak(format!("other{i}").into_boxed_str())).collect();
        let crowd = Beats::listen(
            &machine(900, |t| {
                let noise = |i: usize| f32::from(u8::from((t * 7_919 + i * 104_729) % 97 < 2)) * 50.0;
                std::iter::once(("blip", blip(t)))
                    .chain(others.iter().enumerate().map(|(i, n)| (*n, noise(i))))
                    .collect()
            }),
            None,
        );
        assert!(crowd.heard > 60 && !names(&crowd).iter().any(|(who, _)| *who == "blip"), "{:?}", names(&crowd));
    }

    #[test]
    fn short_rests_are_none_and_what_began_before_anybody_looked_has_no_beginning() {
        let times = Times { first: 10, at: (0..30).map(f64::from).collect() };
        let run = |start: u32, end: u32| Run { start: f64::from(start), end: f64::from(end) };
        let on = |seqs: &[u64]| times.runs(seqs.iter().map(|seq| (*seq, 50.0)));
        assert_eq!(on(&[10, 11, 20, 21, 24, 30]).0, [run(10, 15), run(20, 21)]);
        assert_eq!(on(&[11, 20]), (vec![run(1, 2), run(10, 11)], 0.5, false));
        assert!(on(&[20, 38]).2 && !on(&[20, 36]).2, "still at work");
        assert_eq!(on(&[10, 11]).0, []);
    }

    #[test]
    fn who_strikes_together_is_one_clock_named_after_the_program() {
        let ledger = machine(1_200, |t| {
            let on = |after: usize, long: usize| f32::from(u8::from((after..after + long).contains(&(t % 60)))) * 90.0;
            vec![
                ("backup", on(5, 6)),
                ("gzip", on(6, 5)),
                ("idle", 0.0),
                ("other", if t % 97 < 3 { 50.0 } else { 0.0 }),
            ]
        });
        let beats = Beats::listen(&ledger, None);
        let told: Vec<_> = beats.clocks.iter().map(|c| (&*c.who, c.with.len(), c.pulse.period.round())).collect();
        assert_eq!(told, [("backup", 1, 60.0), ("other", 0, 97.0)]);
        assert_eq!(*beats.clocks[0].with[0], *"gzip");
        assert!((beats.clocks[0].work - 6.0 * 0.9).abs() < 0.01, "{}", beats.clocks[0].work);
    }

    #[test]
    fn what_never_rests_is_heard_by_the_times_when_it_works_harder() {
        let ledger = machine(1_600, |t| vec![("server", if t % 80 < 4 { 95.0 } else { 6.0 + (t % 3) as f32 })]);
        let beats = Beats::listen(&ledger, None);
        let clock = &beats.clocks[0];
        assert!((clock.pulse.period - 80.0).abs() < 0.1);
        assert!(matches!(clock.sign, Sign::Above(level) if (10.0..90.0).contains(&level)), "{:?}", clock.sign);
    }

    /// The law that is offered for a clock holds as long as it strikes, and is broken once it has stopped.
    #[test]
    fn the_law_of_a_clock_is_kept_until_it_stops() {
        let (all, ledger) = demo(42, 3_000);
        let beats = Beats::listen(&ledger, None);
        assert!(beats.clocks.iter().any(|clock| clock.machine) && beats.clocks.len() > 4);
        let mut history = crate::app::history::History::new(3_600);
        // Nobody has done any chores yet in the first minute.
        for s in &all[90..] {
            history.push(Arc::new(s.clone()));
        }
        for clock in &beats.clocks {
            let text = clock.law().unwrap();
            let law = Law::parse(&text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let watched = watch(law, &history);
            let (tested, broken) = watched.score();
            assert!(tested > 1_000 && broken == 0, "{text}: {broken} of {tested}");
        }
        // Now nobody works any more.
        for t in 1..600 {
            let mut s = all[all.len() - 1].clone();
            s.timestamp_ms += t * 1_000;
            s.processes.iter_mut().for_each(|p| p.cpu = 0.0);
            (s.network.rx_rate, s.network.tx_rate) = (0, 0);
            history.push(Arc::new(s));
        }
        for clock in &beats.clocks {
            assert!(watch(Law::parse(&clock.law().unwrap()).unwrap(), &history).score().1 > 0, "{:?}", clock.law());
        }
    }

    #[test]
    fn whoever_goes_back_hears_only_what_could_be_heard_then() {
        let ledger = machine(1_000, |t| vec![("late", if t > 400 && t % 50 == 0 { 40.0 } else { 0.0 })]);
        let mut works = Clockwork::new(true);
        walk(&mut works, &ledger, 999, 0.0);
        assert_eq!(names(&works.beats).len(), 1);
        walk(&mut works, &ledger, 380, 0.0);
        assert_eq!((names(&works.beats).len(), works.now()), (0, 380.0));
        walk(&mut works, &ledger, 999, 20.0);
        assert_eq!((names(&works.beats).len(), works.now()), (1, 1_019.0));
        assert!((works.beats.clocks[0].turn(1_024.5) - 0.49).abs() < 0.02, "half of the way to the next beat");
    }

    /// Live, only the clocks that are known are listened to between two full rounds, and that comes to the same.
    #[test]
    fn what_is_heard_in_passing_is_what_is_heard_in_full() {
        let (_, ledger) = demo(42, 1_300);
        let mut works = Clockwork::new(true);
        walk(&mut works, &ledger, 1_199, 0.0);
        assert!(works.beats.clocks.len() > 3);
        for upto in 1_200..1_300 {
            walk(&mut works, &ledger, upto, 0.0);
        }
        let full = Beats::listen(&ledger, Some(1_299));
        for clock in &works.beats.clocks {
            let twin = full.clocks.iter().find(|other| other.told(&clock.who)).unwrap();
            assert_eq!((clock.pulse.beats.len(), clock.pulse.kind), (twin.pulse.beats.len(), twin.pulse.kind));
            assert!((clock.pulse.evidence - twin.pulse.evidence).abs() < 1e-9);
        }
    }

    #[test]
    fn whoever_was_asked_about_stays_so_when_others_come_before() {
        let ledger = machine(1_600, |t| {
            let quick = if t > 700 && t % 40 == 0 { 40.0 } else { 0.0 };
            vec![("slow", if t % 90 == 0 { 40.0 } else { 0.0 }), ("quick", quick)]
        });
        let mut works = Clockwork::new(true);
        walk(&mut works, &ledger, 690, 0.0);
        works.pick(0);
        assert_eq!(*works.asked().unwrap().who, *"slow");
        walk(&mut works, &ledger, 1_599, 0.0);
        assert_eq!((works.beats.clocks.len(), &*works.asked().unwrap().who), (2, "slow"));
        works.pick(1);
        assert_eq!(*works.asked().unwrap().who, *"quick");
    }
}
