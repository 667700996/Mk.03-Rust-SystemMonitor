//! The hidden clocks of a machine: what comes back at regular times, by what kind of clock, and when next.
//!
//! Work that returns does so for one of three reasons. A _clock_ on the wall starts it, as cron does: then it may be
//! late, but the next one is not late because of that. Or a _timer_ is wound up at every start: then every delay is
//! handed on, and in a day the seconds add up. Or somebody _rests_ for so long once the work is done: then a long run
//! puts off all that follows. Seen once, they look the same. Seen often, they differ in how their errors grow.
//!
//! **One model for clock and timer.** The beat `n` is due at `θₙ`, and `θₙ₊₁ = θₙ + P + w`. It is seen at `θₙ + v`. A
//! clock has `w = 0`, a timer `v = 0`, and what lies between has some of both. Kalman's filter learns `θ` and `P` from
//! beat to beat; as the scale of the errors is learned from the same beats, the next one is foretold by Student's
//! distribution. A rest is a timer that is wound up when the work is over.
//!
//! **How sure.** Every beat is foretold before it is looked at. The chance that the foretelling gave to what then
//! happened is held against the most that chance could have given it: for the gap `d` since the last start, no more than
//! [`FAVOUR`]` / d` for every unit of time. So a stranger is any process at all that, whatever it knows of its own past,
//! favours no length of a gap by more than that. The product of these ratios over all beats is a bet against the
//! stranger, and by Ville's inequality its chance ever to win a factor of `1 / α` is at most `α`. Nothing is assumed
//! about how the stranger does behave, and it does no harm to look again with every new beat.
//!
//! ```
//! use omni_oracle::pulse::{Kind, Run, listen};
//!
//! // Every sixty seconds by the clock, up to two seconds late, for three.
//! let late = [0.0, 2.0, 0.0, 1.0, 0.0, 0.0, 2.0, 1.0, 0.0, 1.0, 0.0, 2.0];
//! let runs: Vec<Run> = (0..12).map(|i| f64::from(i) * 60.0 + late[i as usize]).map(|t| Run { start: t, end: t + 3.0 }).collect();
//! let pulse = listen(&runs, 1.0).unwrap();
//! assert!(pulse.kind == Kind::Clock && (pulse.period - 60.0).abs() < 0.2 && pulse.chance() < 1e-3);
//! assert!(pulse.next(1).low < 720.0 && 720.0 < pulse.next(1).high);
//! ```

use alloc::vec::Vec;
use omni_core::math::{abs, floor, sqrt};
use omni_maths::chance::Student;
use omni_maths::real::{exp, ln};

/// How much a stranger may favour some length of a gap: the chance that a gap lies between `d` and `d + d/100` is never
/// more than three in a hundred. Gaps that are drawn from a normal distribution keep to that if they are spread by a
/// seventh of their length or more, those of random calls by a wide margin.
pub const FAVOUR: f64 = 3.0;
/// How much of the error stays: from a clock, where none does, to a timer, where all does.
const MIXES: [f64; 5] = [0.0, 0.004, 0.04, 0.3, 1.0];
/// Whatever keeps less of an error than this is a clock: in a hundred beats it is off by less than a single error.
const CLOCKLIKE: f64 = 0.01;
/// What is thought of the error before anything is known, in steps of the samples and in parts of the period.
const GUESSES: [(f64, f64); 2] = [(0.3, 0.0), (0.3, 0.01)];
/// How many starts out of so many have nothing to do with the beat, as long as nothing is known about it.
const STRAY: (f64, f64) = (0.5, 16.0);
/// How often a beat is left out.
const LEFT_OUT: f64 = 0.1;
/// Hypotheses that are followed: the best ones, and besides them the youngest.
const BEST: usize = 14;
const YOUNG: usize = 60;
/// Beats after which a hypothesis is no longer young, and how far one may fall behind where it began.
const GROWN: u32 = 6;
const PATIENCE: f64 = 12.0;
/// As long as a hypothesis has won so much and is right, no others are thought of. That spares a fifth of the work, and among
/// 1350 made-up programs it changed nothing that was heard.
const TRUSTED: f64 = 12.0;
/// By so many samples the length of the work has to vary, for it alone tells a rest from a timer. That it is seen in whole
/// samples makes for half a one.
const GRAIN: f64 = 0.7;
/// How many times less likely the simpler of two explanations may be.
const NEARLY: f64 = 8.0;
/// Fewest beats that are called a pulse.
pub const FEWEST: u32 = 5;
/// So large a share of what is foretold should lie in the range that is given.
pub const PROMISE: f64 = 0.9;

/// The kinds, the simplest first.
const KINDS: [Kind; 3] = [Kind::Clock, Kind::Timer, Kind::Rest];

/// Something was at work from `start` to `end`, in seconds since any moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    /// The first sample at which it was seen at work.
    pub start: f64,
    /// The last one.
    pub end: f64,
}

/// What makes it come back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A clock that goes on whatever the work does. No delay is handed on.
    Clock,
    /// A timer that starts anew with every start. Delays add up.
    Timer,
    /// A pause of the same length once the work is done.
    Rest,
}

/// When something is expected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Due {
    /// The most likely time.
    pub at: f64,
    /// It is before that in one of twenty cases, and after `high` in another.
    pub low: f64,
    /// See `low`.
    pub high: f64,
}

/// A beat that was seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    /// When.
    pub at: f64,
    /// When it was expected: of the first two there was no telling.
    pub due: Option<Due>,
    /// How many beats had been left out before it.
    pub left_out: u32,
}

/// A pulse that was heard.
#[derive(Clone, Debug, PartialEq)]
pub struct Pulse {
    /// What is behind it, as far as anybody can tell.
    pub kind: Kind,
    /// How likely each of the three is, in the order in which they are listed, if one of them it is.
    pub likely: [f64; 3],
    /// The time from one beat to the next; for a rest the length of the pause.
    pub period: f64,
    /// The usual error of one beat.
    pub error: f64,
    /// Every beat, in order.
    pub beats: Vec<Beat>,
    /// Starts since the first beat that did not belong to it.
    pub strays: u32,
    /// The logarithm of what a bet against a stranger would have won.
    pub evidence: f64,
    state: State,
}

/// What is known of a pulse after some beats. Variances are in units of that of a single error, which is itself learned.
#[derive(Clone, Copy, Debug, PartialEq)]
struct State {
    /// When the last beat was due, and the period.
    at: f64,
    period: f64,
    /// Their variances, and how they vary together.
    spread: [f64; 3],
    /// How much of an error stays.
    mix: f64,
    /// Twice the shape of what is known about the scale of the errors, and the sum of their squares.
    freedom: f64,
    squares: f64,
    /// The distribution that belongs to so much freedom.
    shape: Student,
}

/// A foretelling: the middle, the width, and the shape.
#[derive(Clone, Copy, Debug)]
struct Guess {
    at: f64,
    scale: f64,
    shape: Student,
    /// The variance before the scale.
    spread: f64,
}

impl State {
    /// After two beats at `from` and `to` that lie `beats` periods apart.
    fn new(from: f64, to: f64, beats: f64, mix: f64, error: f64) -> Self {
        let (seen, stays) = (1.0 - mix, mix);
        let period = (to - from) / beats;
        // The last due time has the error of one sighting; the period that of two and of what stayed.
        let spread = [seen, seen / beats, (2.0 * seen + beats * stays) / (beats * beats)];
        Self { at: to, period, spread, mix, freedom: 2.0, squares: 2.0 * error * error, shape: Student::new(2.0) }
    }

    /// When the beat after `beats` more is seen.
    fn foretell(&self, beats: f64) -> Guess {
        let [at, both, period] = self.spread;
        let spread = at + 2.0 * beats * both + beats * beats * period + beats * self.mix + (1.0 - self.mix);
        let scale = sqrt(spread * self.squares / self.freedom);
        Guess { at: self.at + beats * self.period, scale, shape: self.shape, spread }
    }

    /// Learns from a beat that was seen `beats` periods after the last.
    fn learn(&mut self, seen: f64, beats: f64, guess: &Guess) {
        let [at, both, period] = self.spread;
        let miss = seen - guess.at;
        let (ahead, along) =
            (at + 2.0 * beats * both + beats * beats * period + beats * self.mix, both + beats * period);
        let (gain, slope) = (ahead / guess.spread, along / guess.spread);
        self.at = guess.at + gain * miss;
        self.period += slope * miss;
        self.spread = [ahead - gain * ahead, along - gain * along, period - slope * along];
        self.squares += miss * miss / guess.spread;
        self.freedom += 1.0;
        self.shape = Student::new(self.freedom);
    }

    /// The usual error of a single beat.
    fn error(&self) -> f64 {
        sqrt(self.squares / self.freedom)
    }
}

impl Guess {
    /// The range that holds all but one in ten.
    fn due(&self) -> Due {
        let wide = self.scale * self.shape.exceeded_by((1.0 - PROMISE) / 2.0);
        Due { at: self.at, low: self.at - wide, high: self.at + wide }
    }

    /// The chance that it falls into the sample at `seen`, by the length of that. Samples are never finer than `step`,
    /// so a density may not claim more than is seen of it.
    fn density(&self, seen: f64, step: f64) -> f64 {
        let place = |x: f64| (x - self.at) / self.scale;
        // No chance worth the work: a stray is likelier.
        if place(seen) * place(seen) > 1e4 {
            return 0.0;
        }
        if self.scale > 4.0 * step {
            return exp(self.shape.ln_density(place(seen))) / self.scale;
        }
        self.shape.between(place(seen - step / 2.0), place(seen + step / 2.0)) / step
    }
}

/// One way in which the starts could hang together, and what it has won.
#[derive(Clone, Debug)]
struct Story {
    rests: bool,
    state: State,
    /// The start that was its last beat.
    last: usize,
    /// Its first two beats, and which of the [`GUESSES`] it started from.
    began: (usize, usize),
    guess: usize,
    beats: u32,
    strays: u32,
    /// The logarithm of its share in the bet when it began, and now.
    stake: f64,
    won: f64,
    /// The logarithm of the chance it gave to all that happened. By this those are compared that say different things
    /// about the same starts: for a bet a rest is held against the gap since the end of the work, the others are not.
    told: f64,
}

/// Every time a gap may be longer by one period, the chance is a little smaller; all of them together make up one.
fn left_out(beats: f64) -> f64 {
    if beats < 1.5 { 1.0 - LEFT_OUT } else { LEFT_OUT / (beats * (beats - 1.0)) }
}

impl Story {
    /// How likely it says a start at `run` is, the last having been `before`: as its own beat, and as a stranger to it.
    fn expect(&self, runs: &[Run], next: usize, step: f64) -> (f64, f64, f64, Guess) {
        let (run, before) = (runs[next], runs[next - 1]);
        let from = if self.rests { before.end } else { before.start };
        // The state of a rest counts from the end of the work before.
        let (seen, beats) = if self.rests {
            (run.start - from, 1.0)
        } else {
            (run.start, ((run.start - self.state.at) / self.state.period + 0.5).max(1.0))
        };
        let beats = (beats as u32).max(1);
        let guess = self.state.foretell(f64::from(beats));
        let astray = (STRAY.0 + f64::from(self.strays)) / (STRAY.1 + f64::from(self.strays + self.beats));
        let own = (1.0 - astray) * left_out(f64::from(beats)) * guess.density(seen, step);
        // A stranger may come at any time, about as soon as the next beat or later.
        let (gap, usual) = (run.start - from, self.state.period);
        let stray = astray * usual / ((usual + gap) * (usual + gap));
        (own, stray, f64::from(beats), guess)
    }

    /// Bets on the start number `next`, and learns from it.
    fn hear(&mut self, runs: &[Run], next: usize, step: f64) {
        let (own, stray, beats, guess) = self.expect(runs, next, step);
        let before = if self.rests { runs[next - 1].end } else { runs[next - 1].start };
        let gap = (runs[next].start - before).max(step);
        let told = ln(own + stray);
        self.told += told;
        self.won += told + ln(gap / FAVOUR);
        if own > stray {
            let seen = if self.rests { runs[next].start - before } else { runs[next].start };
            self.state.learn(seen, beats, &guess);
            if self.rests {
                self.state.at = 0.0;
            }
            self.last = next;
            self.beats += 1;
        } else {
            self.strays += 1;
        }
    }
}

/// Listens for a pulse in what something did: `runs` in order, taken from samples that lie `step` seconds apart. If there
/// are several, the one that is best attested is told.
#[must_use]
pub fn listen(runs: &[Run], step: f64) -> Option<Pulse> {
    listen_by(runs, step, None)
}

/// The same for whoever knows what the clock on the wall showed at moment 0, in seconds since a midnight: what begins on
/// the minute, every time, is not likely to do so by accident.
#[must_use]
pub fn listen_by(runs: &[Run], step: f64, wall: Option<f64>) -> Option<Pulse> {
    let mut ear = Ear::new(step);
    ear.wall = wall;
    ear.hear(runs);
    ear.tell(runs)
}

/// Somebody who listens while it happens, and need not begin again with every start.
#[derive(Clone, Debug)]
pub struct Ear {
    step: f64,
    /// Starts that were heard.
    heard: usize,
    /// All that could be going on, what has won the most first.
    stories: Vec<Story>,
    /// The logarithm of the chance that a stranger gave to all starts so far.
    strange: f64,
    /// What the clock on the wall showed at moment 0, if somebody knows.
    wall: Option<f64>,
}

impl Ear {
    /// For samples that lie `step` seconds apart.
    #[must_use]
    pub fn new(step: f64) -> Self {
        Self { step, heard: 0, stories: Vec::new(), strange: 0.0, wall: None }
    }

    /// Takes in what is new in `runs`, which have to go on from those of the last time.
    pub fn hear(&mut self, runs: &[Run]) {
        for next in self.heard.max(1)..runs.len() {
            self.follow(runs, next);
        }
        self.heard = self.heard.max(runs.len());
    }

    /// The logarithm of what the bet against a stranger has won so far.
    #[must_use]
    pub fn evidence(&self) -> f64 {
        sum(self.stories.iter().map(|s| s.won))
    }

    /// What was heard in `runs`, those of the last time.
    #[must_use]
    pub fn tell(&self, runs: &[Run]) -> Option<Pulse> {
        let stories = &self.stories;
        let best = stories.iter().filter(|s| s.beats >= FEWEST).max_by(|a, b| a.won.total_cmp(&b.won))?;
        // Those that were right about the last beat as well differ in what they say is behind it.
        let kin = |s: &&Story| s.last == best.last;
        let of = |kind| stories.iter().filter(kin).filter(move |s| kind_of(s) == kind);
        let mut told = KINDS.map(|kind| sum(of(kind).map(|s| s.told + s.stake)) - ln(variants(kind)));
        let clock = of(Kind::Clock).max_by(|a, b| a.told.total_cmp(&b.told));
        if let (Some(clock), Some(wall)) = (clock, self.wall) {
            told[0] += ln(on_the_minute(&clock.state, wall, self.step));
        }
        let all = sum(told.iter().copied());
        let mut likely = told.map(|told| exp(told - all));
        // A rest is a timer for whoever always takes equally long.
        if !vary(&runs[..=best.last], self.step) {
            let either = f64::midpoint(likely[1], likely[2]);
            (likely[1], likely[2]) = (either, either);
        }
        // What is as simple and nearly as likely goes first. A timer that never errs is a clock, but for one there is more to
        // learn from the first beats, and so it is always a little behind.
        let most = likely.iter().fold(0.0, |most: f64, part| most.max(*part));
        // After a leap of the clock there may be no story left of a timer, though one could have told the same.
        let heard = |kind: Kind| of(kind).next().is_some();
        let kind = KINDS.into_iter().zip(likely).find(|(kind, part)| NEARLY * part >= most && heard(*kind))?.0;
        let told = of(kind).max_by(|a, b| (a.told + a.stake).total_cmp(&(b.told + b.stake)))?;
        let beats = retell(told, runs, self.step);
        let mut state = told.state;
        if told.rests {
            state.at = runs[told.last].end;
        }
        let error = state.error();
        let (period, strays, evidence) = (state.period, told.strays, self.evidence());
        Some(Pulse { kind, likely, period, error, beats, strays, evidence, state })
    }

    /// Lets all the stories bet on the start number `next`, and thinks of new ones that begin with it.
    fn follow(&mut self, runs: &[Run], next: usize) {
        let (step, stories) = (self.step, &mut self.stories);
        for story in &mut *stories {
            story.hear(runs, next, step);
        }
        self.strange -= ln((runs[next].start - runs[next - 1].start).max(step) / FAVOUR);
        if !stories.first().is_some_and(|best| best.won > TRUSTED && best.last == next) {
            stories.extend(begin(runs, next, step, self.strange));
        }
        // Where there are too many, those that lost the most are forgotten: a bet that is given up has won nothing.
        stories.sort_by(|a, b| b.won.total_cmp(&a.won));
        let mut young = 0;
        let mut rank = 0;
        stories.retain(|story| {
            rank += 1;
            let fresh = story.beats < GROWN && story.won > story.stake - PATIENCE;
            young += usize::from(rank > BEST && fresh);
            rank <= BEST || (fresh && young <= YOUNG)
        });
    }
}

/// Whether the work takes so long at one time and so long at another that more is seen of it than the grain of the
/// samples.
fn vary(runs: &[Run], step: f64) -> bool {
    let long = |run: &Run| run.end - run.start;
    let mean = runs.iter().map(long).sum::<f64>() / runs.len() as f64;
    let squares: f64 = runs.iter().map(|run| (long(run) - mean) * (long(run) - mean)).sum();
    squares > GRAIN * GRAIN * step * step * runs.len() as f64
}

/// Whether what a story tells is the work of a clock.
fn kind_of(story: &Story) -> Kind {
    if story.rests {
        Kind::Rest
    } else if story.state.mix < CLOCKLIKE {
        Kind::Clock
    } else {
        Kind::Timer
    }
}

/// How much likelier it is for a clock than for anybody else to be due when this one is. There are two kinds of clocks. A
/// table, as cron has one, begins on the minute, and every five minutes means at five past. Whoever keeps a clock of their
/// own goes by the moment at which they were started, and to them as to all others one moment is as good as the next. So to
/// begin on the minute speaks for a clock, and not to do so speaks against none. Zones of time differ by quarters of an
/// hour, so nothing longer than that is asked for.
fn on_the_minute(state: &State, wall: f64, step: f64) -> f64 {
    let round = floor(state.period / 60.0 + 0.5) * 60.0;
    // Whoever does not take whole minutes has another kind of table.
    if round < 60.0 || abs(state.period - round) > 0.02 * step + 0.001 * round {
        return 1.0;
    }
    let long = if floor(900.0 / round) * round == 900.0 { round } else { 900.0 };
    // It is seen up to a sample later, and may itself be a little late.
    let near = |mark: f64| {
        let after = wall + state.at + 0.5 * step;
        let after = after - floor(after / mark) * mark;
        if after <= 2.5 * step { mark / (2.5 * step) } else { 0.0 }
    };
    let (minute, whole) = (near(60.0), if round > 900.0 { near(60.0) } else { near(long) });
    1.0 + f64::midpoint(minute, whole)
}

/// How many variants there are of the stories of one kind.
fn variants(kind: Kind) -> f64 {
    let clocks = MIXES.iter().filter(|mix| **mix < CLOCKLIKE).count();
    match kind {
        Kind::Clock => clocks as f64,
        Kind::Timer => (MIXES.len() - clocks) as f64,
        Kind::Rest => 1.0,
    }
}

/// The logarithm of a sum, from the logarithms of its parts.
fn sum(parts: impl Iterator<Item = f64> + Clone) -> f64 {
    let most = parts.clone().fold(f64::NEG_INFINITY, |most, part| if part > most { part } else { most });
    if most == f64::NEG_INFINITY { most } else { most + ln(parts.map(|part| exp(part - most)).sum()) }
}

/// The stories whose second beat is the start number `second`. Up to then they have nothing to say, and leave it to the
/// stranger, who gave it the chance `strange`.
fn begin(runs: &[Run], second: usize, step: f64, strange: f64) -> impl Iterator<Item = Story> + '_ {
    let firsts = second.saturating_sub(2)..second;
    let ways = MIXES.into_iter().map(|mix| (false, mix)).chain([(true, 1.0)]);
    let ways = ways.flat_map(|way| (0..GUESSES.len()).map(move |guess| (way, guess)));
    let count = ((MIXES.len() + 1) * GUESSES.len() * 2) as f64;
    // All of them together may stake no more than one: the later a story begins, the less it may.
    let stake = -ln(count * second as f64 * (second + 1) as f64);
    firsts.flat_map(move |first| {
        ways.clone().filter_map(move |((rests, mix), guess)| {
            let (steps, part) = GUESSES[guess];
            let from = if rests { runs[second - 1].end } else { runs[first].start };
            let period = runs[second].start - from;
            // A rest is known from one gap, and what is hardly longer than a sample is none.
            if period < 4.0 * step || (rests && first + 1 != second) {
                return None;
            }
            let error = steps * step + part * period;
            let mut state = State::new(from, runs[second].start, 1.0, mix, error);
            if rests {
                (state.at, state.spread) = (0.0, [0.0, 0.0, 1.0]);
            }
            let strays = (second - first - 1) as u32;
            Some(Story {
                rests,
                state,
                last: second,
                began: (first, second),
                guess,
                beats: 2,
                strays,
                stake,
                won: stake,
                told: strange,
            })
        })
    })
}

/// Tells a story again from its first beat, and writes down what was expected each time.
fn retell(story: &Story, runs: &[Run], step: f64) -> Vec<Beat> {
    let (first, second) = story.began;
    let same = |s: &Story| {
        let mix = s.state.mix.to_bits() == story.state.mix.to_bits();
        mix && (s.rests, s.began, s.guess) == (story.rests, story.began, story.guess)
    };
    let at = |i: usize, due, left_out| Beat { at: runs[i].start, due, left_out };
    let mut beats = alloc::vec![at(first, None, 0), at(second, None, 0)];
    let Some(mut twin) = begin(runs, second, step, 0.0).find(same) else { return beats };
    for next in second + 1..=story.last {
        let (own, stray, apart, guess) = twin.expect(runs, next, step);
        if own > stray {
            let from = if twin.rests { runs[next - 1].end } else { 0.0 };
            let due = guess.due();
            let due = Due { at: due.at + from, low: due.low + from, high: due.high + from };
            beats.push(at(next, Some(due), apart as u32 - 1));
        }
        twin.hear(runs, next, step);
    }
    beats
}

impl Pulse {
    /// At most how likely it is that a stranger to all regularity looks as regular as this at any time.
    #[must_use]
    pub fn chance(&self) -> f64 {
        if self.evidence <= 0.0 { 1.0 } else { exp(-self.evidence) }
    }

    /// When the beat after so many more is due, if the work before a rest is over. For a rest only the first is known:
    /// the others wait for work of unknown length.
    #[must_use]
    pub fn next(&self, beats: u32) -> Due {
        self.state.foretell(f64::from(beats)).due()
    }

    /// Of the beats that could be foretold, how many came within the range that was given, and how many there were.
    #[must_use]
    pub fn kept(&self) -> (usize, usize) {
        let told = self.beats.iter().filter_map(|beat| Some((beat.at, beat.due?)));
        (told.clone().filter(|(at, due)| due.low <= *at && *at <= due.high).count(), told.count())
    }

    /// How many beats are overdue at `now`: those whose range had ended by then.
    #[must_use]
    pub fn overdue(&self, now: f64) -> u32 {
        let guess = ((now - self.state.at) / self.period).max(0.0) as u32;
        let late = |beats: &u32| self.next(*beats).high < now;
        (guess.saturating_sub(2)..=guess + 1).filter(|beats| *beats > 0).take_while(late).last().unwrap_or(0)
    }
}

/// Which of several finds may be told if at most a share of `flukes` of what is told shall be wrong on average, whatever
/// the finds have to do with each other (Wang and Ramdas, 2022). `evidence` are the logarithms of the bets; the answer
/// is the least that has to be won.
#[must_use]
pub fn bar(evidence: &[f64], flukes: f64) -> f64 {
    let mut sorted: Vec<f64> = evidence.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let need = |told: usize| ln(sorted.len() as f64 / (flukes * told as f64));
    let told = (1..=sorted.len()).rev().find(|told| sorted[told - 1] >= need(*told));
    told.map_or(f64::INFINITY, need)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use omni_core::rng::Pcg32;
    use proptest::prelude::*;

    /// What was at work from each of these moments on for so long, as samples a second apart show it.
    fn runs(starts: impl IntoIterator<Item = (f64, f64)>) -> Vec<Run> {
        starts.into_iter().map(|(at, long)| Run { start: at.ceil(), end: (at + long).ceil() }).collect()
    }

    /// Starts by a clock, by a timer and after a rest, each up to `late` seconds late.
    fn made(kind: Kind, count: u32, period: f64, late: f64, long: (f64, f64), rng: &mut Pcg32) -> Vec<Run> {
        let mut last = 0.0;
        runs((0..count).map(|i| {
            let error = late * rng.next_f64();
            let work = long.0 + (long.1 - long.0) * rng.next_f64();
            let start = if kind == Kind::Clock { f64::from(i) * period + error } else { last + period + error };
            last = if kind == Kind::Rest { start + work } else { start };
            (start, work)
        }))
    }

    #[test]
    fn each_kind_is_told_from_the_others() {
        let mut rng = Pcg32::new(1, 1);
        for kind in KINDS {
            for (period, late) in [(60.0, 2.0), (300.0, 9.0), (25.0, 3.0)] {
                for _ in 0..10 {
                    let pulse = listen(&made(kind, 150, period, late, (4.0, 14.0), &mut rng), 1.0).unwrap();
                    assert!(pulse.kind == kind && pulse.likely[kind as usize] > 0.5, "{kind:?} {period}: {pulse:?}");
                    let mean = if kind == Kind::Clock { period } else { period + late / 2.0 };
                    assert!((pulse.period / mean - 1.0).abs() < 0.01, "{kind:?}: {} for {mean}", pulse.period);
                    let (beats, strays) = (pulse.beats.len(), pulse.strays);
                    assert!(pulse.chance() < 1e-20 && beats >= 147 && strays < 3, "{kind:?} {period}: {beats}");
                }
            }
        }
    }

    /// Of the kinds that are said to be so and so likely, about as many are the right ones.
    #[test]
    fn how_likely_a_kind_is_said_to_be_is_how_often_it_is_one() {
        let mut rng = Pcg32::new(7, 7);
        for count in [12, 40] {
            let mut bins = [(0.0, 0.0, 0.0); 4];
            for i in 0..600 {
                let kind = KINDS[i % 3];
                let period = 30.0 + 200.0 * rng.next_f64();
                let late = 0.5 + 5.0 * rng.next_f64();
                let pulse = listen(&made(kind, count, period, late, (3.0, 12.0), &mut rng), 1.0).unwrap();
                for (other, likely) in KINDS.into_iter().zip(pulse.likely) {
                    let bin = &mut bins[((likely * 4.0) as usize).min(3)];
                    *bin = (bin.0 + likely, bin.1 + f64::from(u8::from(other == kind)), bin.2 + 1.0);
                }
            }
            for (said, were, all) in bins.into_iter().filter(|bin| bin.2 > 100.0) {
                assert!(
                    (said - were).abs() < 0.12 * all,
                    "{count} beats: {said} of {all} were to be right, {were} were"
                );
            }
        }
    }

    #[test]
    fn a_rest_is_no_timer_only_where_the_work_takes_now_longer_and_now_shorter() {
        let mut rng = Pcg32::new(8, 8);
        for kind in [Kind::Timer, Kind::Rest] {
            let pulse = listen(&made(kind, 80, 90.0, 6.0, (5.4, 5.4), &mut rng), 1.0).unwrap();
            assert_eq!((pulse.likely[1], pulse.kind), (pulse.likely[2], Kind::Timer), "{kind:?}");
            assert!(pulse.likely[1] > 0.4, "{:?}", pulse.likely);
        }
    }

    #[test]
    fn a_timer_that_never_errs_is_called_a_clock_and_nobody_claims_to_know() {
        let pulse = listen(&runs((0..80).map(|i| (f64::from(i) * 60.0, 3.0))), 1.0).unwrap();
        assert_eq!(pulse.kind, Kind::Clock);
        assert!(pulse.likely.iter().all(|part| *part < 0.7), "{:?}", pulse.likely);
    }

    #[test]
    fn beats_that_are_left_out_and_starts_that_are_none_are_told() {
        let mut rng = Pcg32::new(2, 2);
        for _ in 0..20 {
            let mut starts: Vec<f64> = (0..60).filter(|i| i % 9 != 4).map(|i| f64::from(i) * 100.0).collect();
            let strays = [3.0, 17.0, 29.0, 41.0].map(|beat| beat * 100.0 + 20.0 + 60.0 * rng.next_f64());
            starts.extend(strays);
            starts.sort_by(f64::total_cmp);
            let pulse = listen(&runs(starts.into_iter().map(|at| (at, 2.0))), 1.0).unwrap();
            assert_eq!((pulse.strays, pulse.beats.len()), (4, 53));
            assert_eq!(pulse.beats.iter().map(|beat| beat.left_out).sum::<u32>(), 7);
            assert!(pulse.beats.iter().all(|beat| beat.at % 100.0 == 0.0));
        }
    }

    /// The meanest stranger there can be: it knows the bet, and chooses its gaps from the narrowest range of lengths that
    /// it may. Its chance ever to look like a pulse is still below what is promised.
    #[test]
    fn no_stranger_wins_more_often_than_promised() {
        let mut rng = Pcg32::new(3, 3);
        let narrow = |rng: &mut Pcg32| exp(ln(50.0) + rng.next_f64() / FAVOUR);
        let calls = |rng: &mut Pcg32| 4.0 - 60.0 * ln(1.0 - rng.next_f64());
        let bursts = |rng: &mut Pcg32| if rng.below(5) > 0 { 5.0 } else { 6.0 + 300.0 * rng.next_f64() };
        let strangers: [&dyn Fn(&mut Pcg32) -> f64; 3] = [&narrow, &calls, &bursts];
        for (which, gap) in strangers.into_iter().enumerate() {
            let (mut fooled, tries) = (0, 600);
            for _ in 0..tries {
                let mut at = 0.0;
                let starts = runs((0..50).map(|_| {
                    at += gap(&mut rng);
                    (at, 1.0)
                }));
                // Whoever looks after every start gives it as many chances.
                let mut ear = Ear::new(1.0);
                fooled += u32::from((2..=50).any(|n| {
                    ear.hear(&starts[..n]);
                    ear.evidence() > ln(20.0)
                }));
            }
            assert!(f64::from(fooled) <= 0.05 * f64::from(tries), "stranger {which} fooled it {fooled} times");
        }
    }

    /// Runs that take a second, at these times.
    fn short(starts: impl IntoIterator<Item = f64>) -> Vec<Run> {
        starts.into_iter().map(|start| Run { start, end: start + 1.0 }).collect()
    }

    #[test]
    fn a_clock_that_leaps_is_still_heard() {
        // A service that was started anew in between, a clock on the wall that was set back, and one set back late.
        for (count, leap, after) in [(60, 30.0, 30), (120, -5.0, 60), (100, 17.0, 90)] {
            let runs = short((0..count).map(|i| f64::from(i) * 60.0 + if i < after { 0.0 } else { leap }));
            let pulse = listen(&runs, 1.0).unwrap_or_else(|| panic!("{leap} s after {after} beats: nothing is heard"));
            // Nobody who was wound up when the work began, or was over, knows of a leap: to them it is one odd gap.
            let period = pulse.period + f64::from(u8::from(pulse.kind == Kind::Rest));
            assert!((period - 60.0).abs() < 0.1 && pulse.beats.len() as i32 >= count - 11, "{leap}: {period}");
            assert!(pulse.evidence > 50.0 && (pulse.likely.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn what_begins_on_the_minute_is_a_clock_on_the_wall() {
        let heard = |every: f64, first: f64, wall: Option<f64>| {
            let runs = short((0..40).map(|i| first + f64::from(i) * every));
            listen_by(&runs, 1.0, wall).unwrap().likely[0]
        };
        for every in [60.0, 300.0, 3_600.0] {
            // At moment 0 the clock on the wall showed twenty past seven and ten seconds.
            let blind = heard(every, 50.0, None);
            let (on, off) = (heard(every, 590.0, Some(26_410.0)), heard(every, 613.0, Some(26_410.0)));
            assert!(blind < 0.4 && on > 0.8, "{every}: {blind} {on}");
            // Who begins at another second may have a clock of their own. That speaks against nothing.
            assert_eq!(off.to_bits(), blind.to_bits(), "{every}: {blind} {off}");
            // A sample or two late it may be, and no more.
            let (late, later) = (heard(every, 591.0, Some(26_410.0)), heard(every, 594.0, Some(26_410.0)));
            assert!(late > 0.8 && later.to_bits() == blind.to_bits(), "{every}: {blind} {late} {later}");
        }
        // Every five minutes is at five past. Every hour may be at any minute, for zones of time differ.
        let wall = Some(26_410.0);
        assert!(heard(300.0, 650.0, wall) < heard(300.0, 590.0, wall));
        assert_eq!(heard(3_600.0, 650.0, wall).to_bits(), heard(3_600.0, 590.0, wall).to_bits());
        // Who counts in other steps does not go by the minute, and is not asked for it.
        assert_eq!(heard(47.0, 50.0, Some(26_410.0)).to_bits(), heard(47.0, 50.0, None).to_bits());
    }

    /// Nobody can tell a clock that never errs from a timer that never does, and so nobody is sure of either.
    #[test]
    fn a_perfect_clock_is_never_said_to_be_a_timer() {
        let mut rng = Pcg32::new(5, 5);
        for second in [17.0, 30.0, 59.0] {
            for count in [20, 60, 120] {
                let runs: Vec<Run> = (0..count)
                    .map(|i| f64::from(i) * 60.0 + second)
                    .map(|start| Run { start, end: start + 2.0 + f64::from(rng.below(9)) })
                    .collect();
                let [clock, timer, _] = listen_by(&runs, 1.0, Some(0.0)).unwrap().likely;
                assert!(clock > 0.3 && timer < 0.7, "{count} beats at :{second}: clock {clock}, timer {timer}");
            }
        }
    }

    #[test]
    fn what_comes_far_from_where_it_was_expected_is_unlikely_and_not_impossible() {
        let guess = State::new(0.0, 60.0, 1.0, 0.0, 2.0).foretell(1.0);
        let chance = [0.0, 3.0, 8.0, 30.0].map(|far| guess.density(guess.at + far * guess.scale, 1.0));
        assert!(chance.windows(2).all(|two| two[0] > two[1] && two[1] > 1e-6), "{chance:?}");
        // All the samples together get the whole of it, but for the little that lies beyond.
        let all: f64 = (-400..400).map(|i| guess.density(guess.at + f64::from(i), 1.0)).sum();
        assert!((all - 1.0).abs() < 0.02, "{all}");
    }

    #[test]
    fn five_beats_are_enough_and_four_are_not() {
        let heard = |count: u32| listen(&short((0..count).map(|i| f64::from(i) * 60.0)), 1.0);
        assert!(heard(4).is_none());
        assert_eq!(heard(5).unwrap().beats.len(), 5);
    }

    #[test]
    fn a_rest_bets_on_the_rest_and_not_on_the_whole_gap() {
        // Work of very different length, and then always the same rest: between starts there is nothing to win.
        let mut rng = Pcg32::new(4, 9);
        let mut at = 0.0;
        let runs: Vec<Run> = (0..30)
            .map(|_| {
                let run = Run { start: at, end: at + (5.0 + 200.0 * rng.next_f64()).round() };
                at = run.end + 30.0;
                run
            })
            .collect();
        let pulse = listen(&runs, 1.0).unwrap();
        assert!(pulse.kind == Kind::Rest && pulse.likely[2] > 0.99 && (pulse.period - 30.0).abs() < 0.1);
        // For each rest the bet wins about what its exactness is worth: a second out of thirty, and never more.
        let most = 29.0 * ln(30.0 / FAVOUR);
        assert!(pulse.evidence > 0.5 * most && pulse.evidence < most, "{} of {most}", pulse.evidence);
    }

    #[test]
    fn a_clock_is_foretold_as_by_regression() {
        let mut rng = Pcg32::new(4, 4);
        let seen: Vec<f64> = (0..30).map(|i| 7.0 + 90.0 * f64::from(i) + 5.0 * rng.next_f64()).collect();
        let mut state = State::new(seen[0], seen[1], 1.0, 0.0, 1.0);
        for n in 2..seen.len() {
            let guess = state.foretell(1.0);
            // Mean and slope over all beats so far, and how far off the line is at the next.
            let count = n as f64;
            let (middle, mean) = ((count - 1.0) / 2.0, seen[..n].iter().sum::<f64>() / count);
            let places: f64 = (0..n).map(|i| (i as f64 - middle).powi(2)).sum();
            let slope = (0..n).map(|i| (i as f64 - middle) * (seen[i] - mean)).sum::<f64>() / places;
            let next = mean + slope * (count - middle);
            let off = 1.0 + 1.0 / count + (count - middle).powi(2) / places;
            assert!((guess.at - next).abs() < 1e-9 && (guess.spread - off).abs() < 1e-9, "{guess:?}, {next}, {off}");
            let squares: f64 = (0..n).map(|i| (seen[i] - mean - slope * (i as f64 - middle)).powi(2)).sum();
            assert!((state.squares - 2.0 - squares).abs() < 1e-7, "{} and {squares}", state.squares);
            state.learn(seen[n], 1.0, &guess);
        }
    }

    #[test]
    fn the_range_that_is_given_is_kept_as_often_as_promised() {
        let mut rng = Pcg32::new(5, 5);
        for kind in KINDS {
            let (mut kept, mut told, mut last) = (0, 0, 0);
            for _ in 0..60 {
                let all = made(kind, 61, 120.0, 8.0, (5.0, 30.0), &mut rng);
                let pulse = listen(&all[..60], 1.0).unwrap();
                (kept, told) = (kept + pulse.kept().0, told + pulse.kept().1);
                let due = pulse.next(1);
                last += u32::from(due.low <= all[60].start && all[60].start <= due.high);
            }
            assert!(f64::from(kept as u32) >= PROMISE * f64::from(told as u32), "{kind:?}: {kept} of {told}");
            assert!(last >= 52, "{kind:?}: {last} of 60");
        }
    }

    #[test]
    fn a_clock_that_stopped_is_missed() {
        let starts = |count: u32| runs((0..count).map(|i| (f64::from(i) * 50.0, 3.0)));
        let pulse = listen(&starts(20), 1.0).unwrap();
        assert_eq!([950.0, 999.0, 1_003.0, 1_060.0, 1_500.0].map(|now| pulse.overdue(now)), [0, 0, 1, 2, 10]);
        // How sure one is of a timer falls with every beat, that of a clock hardly.
        let mut rng = Pcg32::new(6, 6);
        let wide = |kind, rng: &mut Pcg32| {
            let pulse = listen(&made(kind, 100, 100.0, 5.0, (3.0, 4.0), rng), 1.0).unwrap();
            let wide = |beats| pulse.next(beats).high - pulse.next(beats).low;
            wide(50) / wide(1)
        };
        assert!(wide(Kind::Clock, &mut rng) < 1.6);
        assert!(wide(Kind::Timer, &mut rng) > 5.0);
    }

    #[test]
    fn nothing_and_nonsense_have_no_pulse() {
        assert_eq!(listen(&[], 1.0), None);
        assert_eq!(listen(&runs((0..4).map(|i| (f64::from(i) * 60.0, 1.0))), 1.0), None, "too few");
        assert!(listen(&[Run { start: 5.0, end: 5.0 }; 40], 1.0).is_none(), "all at once");
        let fast = listen(&runs((0..200).map(|i| (f64::from(i) * 3.0, 1.0))), 1.0);
        assert!(fast.is_none_or(|pulse| pulse.chance() >= 1.0), "faster than the samples can tell");
    }

    #[test]
    fn the_bar_holds_down_the_share_of_flukes() {
        assert_eq!(bar(&[], 0.1), f64::INFINITY);
        assert_eq!(bar(&[1.0, 2.0], 0.1), f64::INFINITY);
        // One of ten has to win a hundred, all ten only ten each.
        let mut one = [0.0; 10];
        one[3] = 5.0;
        assert!((bar(&one, 0.1) - ln(100.0)).abs() < 1e-12);
        assert!((bar(&[2.4; 10], 0.1) - ln(10.0)).abs() < 1e-12);
    }

    proptest! {
        /// When it all began does not matter, nor in which unit time is told.
        #[test]
        fn neither_the_beginning_nor_the_unit_changes_what_is_heard(
            seed in 0u64..1_000, shift in 0u32..1_000_000, unit in prop::sample::select(std::vec![0.25, 2.0, 1024.0]),
        ) {
            let kind = KINDS[seed as usize % 3];
            let all = made(kind, 30, 80.0, 6.0, (4.0, 20.0), &mut Pcg32::new(seed, 9));
            let moved = |at: f64| (at + f64::from(shift)) * unit;
            let other: Vec<Run> = all.iter().map(|run| Run { start: moved(run.start), end: moved(run.end) }).collect();
            let (one, two) = (listen(&all, 1.0).unwrap(), listen(&other, unit).unwrap());
            prop_assert_eq!((one.kind, one.beats.len(), one.strays), (two.kind, two.beats.len(), two.strays));
            prop_assert!((one.period * unit - two.period).abs() < 1e-6 * two.period);
            prop_assert!((one.evidence - two.evidence).abs() < 1e-4, "{} and {}", one.evidence, two.evidence);
        }
    }
}
