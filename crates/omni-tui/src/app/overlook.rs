//! The past as land.
//!
//! The samples lie on a strip as long as the past. Folded at regular lengths, as a road map is, the strip becomes a
//! field: along a row time runs from left to right, and the rows stand one behind the other, the newest in front. What
//! the machine does once in every row then stands behind itself, over and over, and a habit becomes a mountain range.
//! Folded at any other length the same range runs aslant, and noise stays hills. So the best row is as long as one turn
//! of the rhythm that a reading has, and that is the first one that is tried.
//!
//! The water around the land may stand as high as a law allows the reading to go. Then what rises out of it are the times
//! at which the law's number was passed, and how they lie says more than how many there are: one long island is a habit,
//! many small ones are chance. And whoever walks beyond the present finds land there too, as high as it is expected to
//! be, but not yet solid.

use super::history::{History, Series};
use omni_collect::Snapshot;
use omni_core::Rhythm;
use omni_core::rhythm::SHORTEST;
use omni_maths::real;
use std::ops::Range;

/// The land is so many samples wide at most, and so many folds deep.
pub const MOST: (usize, usize) = (144, 48);
/// Fewer make no land.
const LEAST: (usize, usize) = (4, 2);
/// With so many samples the first bit of land rises out of the water: two of them have others behind them.
pub const FIRST: usize = LEAST.0 + 2;
/// The samples a rhythm is looked for in.
pub const MEMORY: usize = 1_200;
/// It is looked for again after so many.
const AGAIN: u64 = 30;
/// How quickly the eye follows, in radians per second: it has arrived after half a second, and never swings past.
const PULL: f64 = 11.0;

/// What is as high as the land.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    /// The CPU of the whole machine.
    #[default]
    Cpu,
    /// The memory in use.
    Memory,
    /// What came in and went out over the network.
    Network,
}

impl Reading {
    /// What it is called on the screen.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "memory",
            Self::Network => "network",
        }
    }

    /// Whether a law calls it that.
    #[must_use]
    pub fn is_called(self, name: &str) -> bool {
        matches!((self, name), (Self::Cpu, "cpu") | (Self::Memory, "mem"))
    }

    /// Its value in a sample.
    #[must_use]
    pub fn of(self, shot: &Snapshot) -> f64 {
        match self {
            Self::Cpu => f64::from(shot.cpu.total),
            Self::Memory => shot.memory.used_pct(),
            Self::Network => (shot.network.rx_rate + shot.network.tx_rate) as f64,
        }
    }

    fn series(self, history: &History) -> [Option<&Series>; 2] {
        match self {
            Self::Cpu => [Some(&history.cpu), None],
            Self::Memory => [Some(&history.mem), None],
            Self::Network => [Some(&history.rx), Some(&history.tx)],
        }
    }

    /// The period of this reading, in samples, if it has one now.
    #[must_use]
    pub fn rhythm(self, history: &History) -> Option<usize> {
        let mut recent = vec![0.0; history.cpu.values().len().min(MEMORY)];
        for series in self.series(history).into_iter().flatten() {
            let values = series.values();
            let newest = values.iter().skip(values.len() - recent.len().min(values.len()));
            recent.iter_mut().zip(newest).for_each(|(sum, v)| *sum += v);
        }
        // A share of the machine counts in hundredths of a percent, a rate in parts of the highest one.
        let most = if self == Self::Network { recent.iter().copied().fold(1.0, f32::max) } else { 100.0 };
        rhythm(&recent, most)
    }
}

/// A number that follows another one as a critically damped spring does. It may be sent elsewhere at any time, and goes
/// on from where it is, as fast as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follower {
    /// Where it is.
    pub at: f64,
    /// Where it is going.
    pub to: f64,
    speed: f64,
}

impl Follower {
    /// One that is there already.
    pub(super) const fn new(at: f64) -> Self {
        Self { at, to: at, speed: 0.0 }
    }

    /// Lets `secs` pass, by the closed form: however the time is cut into frames, it arrives at the same place.
    pub(super) fn pass(&mut self, secs: f64) {
        let off = self.at - self.to;
        let push = self.speed + PULL * off;
        let fade = real::exp(-PULL * secs);
        self.at = self.to + (off + push * secs) * fade;
        self.speed = (self.speed - PULL * push * secs) * fade;
        if (self.at - self.to).abs() < 1e-3 && self.speed.abs() < 1e-2 {
            (self.at, self.speed) = (self.to, 0.0);
        }
    }

    /// Whether it is still on its way.
    pub(super) fn moves(&self) -> bool {
        self.at.to_bits() != self.to.to_bits()
    }
}

/// From where the land is looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// Around the middle of the land, in radians; from the front at zero.
    pub turn: Follower,
    /// Above the horizon, in radians.
    pub lift: Follower,
    /// How far away, where at one the whole land is just in the picture.
    pub away: Follower,
}

impl Eye {
    const START: Self = Self::at(-0.42, 0.26);

    /// One that stands still, turned and lifted by so much, from where everything is just in the picture.
    #[must_use]
    pub const fn at(turn: f64, lift: f64) -> Self {
        Self { turn: Follower::new(turn), lift: Follower::new(lift), away: Follower::new(1.0) }
    }

    /// Goes at once to where it was sent.
    pub fn arrive(&mut self) {
        self.each().into_iter().for_each(|f| *f = Follower::new(f.to));
    }

    /// Lets time pass.
    pub fn pass(&mut self, secs: f64) {
        self.each().into_iter().for_each(|f| f.pass(secs));
    }

    /// Whether it is still on its way.
    #[must_use]
    pub fn moves(&self) -> bool {
        [&self.turn, &self.lift, &self.away].iter().any(|f| f.moves())
    }

    fn each(&mut self) -> [&mut Follower; 3] {
        [&mut self.turn, &mut self.lift, &mut self.away]
    }

    /// Turns, lifts and withdraws the eye by so much, within what leaves the land in sight.
    pub fn send(&mut self, turn: f64, lift: f64, away: f64) {
        self.turn.to += turn;
        self.lift.to = (self.lift.to + lift).clamp(0.05, 1.45);
        self.away.to = (self.away.to * away).clamp(0.4, 2.2);
    }
}

/// How the past is folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    /// At the rhythm of the reading, if it has one, or so that the land is as deep as it should be.
    Fitting,
    /// Every so many samples.
    Every(usize),
}

/// From so high the eye looks into the water.
const INTO: f64 = 0.62;

/// What a reading is expected to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Expected {
    /// The value it is as likely to be above as below.
    pub value: f64,
    /// How narrow the range is that it will most likely be in, from 0 for all there is to 1.
    pub sure: f64,
}

/// The number of a law that the water stands at.
#[derive(Clone, Debug, PartialEq)]
pub struct Tide {
    /// The number, in what the reading counts in.
    pub limit: f64,
    /// Which law it is from; none while that is still being written.
    pub law: Option<usize>,
}

/// The land, as it was last surveyed.
#[derive(Clone, Debug)]
pub struct Field {
    /// Samples in a row.
    pub fold: usize,
    /// How many turns of the rhythm that a reading has are one row; none if it has no rhythm, or if they do not fit.
    pub turns: usize,
    /// Samples that share a height.
    pub step: usize,
    /// Heights in a row, and rows, the newest one last.
    pub size: (usize, usize),
    /// From 0 to 1, row by row; NaN where nothing is known, or nothing has happened yet.
    pub heights: Vec<f64>,
    /// How sure the heights beyond the present are, from 0 to 1, in the order of their samples.
    sure: Vec<f64>,
    /// The first sample of the first row. It may be older than the past.
    first: i64,
    /// The newest sample.
    pub last: u64,
    /// What a height of one stands for.
    pub top: f64,
}

impl Field {
    /// Folds the past that `history` remembers of a reading with this `rhythm`, and after it what is expected.
    #[must_use]
    pub fn survey(
        history: &History,
        reading: Reading,
        fold: Fold,
        rhythm: Option<usize>,
        ahead: &[Expected],
    ) -> Option<Self> {
        let latest = history.latest_seq()?;
        let past = latest as usize + 1;
        if past < FIRST {
            return None;
        }
        let fold = match (fold, rhythm) {
            (Fold::Every(samples), _) => samples,
            (Fold::Fitting, Some(rhythm)) => rhythm * past.div_ceil(rhythm * MOST.1),
            (Fold::Fitting, None) => natural(past),
        };
        let fold = fold.clamp(LEAST.0, (past / 2).max(LEAST.0));
        let turns = rhythm.filter(|rhythm| fold % rhythm == 0).map_or(0, |rhythm| fold / rhythm);
        let step = fold.div_ceil(MOST.0);
        let (wide, before) = (fold.div_ceil(step), ahead.len().div_ceil(fold).min(MOST.1 - LEAST.1));
        let behind = past.div_ceil(fold).clamp(LEAST.1, MOST.1 - before);
        let deep = behind + before;
        let first = past as i64 - (behind * fold) as i64;
        let series = reading.series(history);
        let known = |from: usize, many: usize| {
            let from = u64::try_from(first + from as i64).ok()?;
            let to = (from + many as u64).min(latest + 1);
            series.iter().flatten().map(|series| mean(series, from..to)).sum::<Option<f64>>()
        };
        // The rows beyond the present begin where the past ends.
        let expected = |from: usize, many: usize| {
            let from = from.checked_sub(behind * fold)?;
            let some = ahead.get(from..(from + many).min(ahead.len())).filter(|some| !some.is_empty())?;
            Some(some.iter().map(|e| e.value).sum::<f64>() / some.len() as f64)
        };
        // The last height of a row stands for fewer samples if the others leave no more.
        let mut heights: Vec<f64> = (0..deep * wide)
            .map(|i| (i / wide * fold + i % wide * step, step.min(fold - i % wide * step)))
            .map(|(from, many)| known(from, many).or_else(|| expected(from, many)).unwrap_or(f64::NAN))
            .collect();
        let most = heights.iter().copied().fold(0.0, f64::max);
        let top = if reading == Reading::Network { most.max(1.0) } else { 100.0 };
        heights.iter_mut().for_each(|h| *h /= top);
        let sure = ahead.iter().map(|e| e.sure).collect();
        Some(Self { fold, turns, step, size: (wide, deep), heights, sure, first, last: latest, top })
    }

    /// Whether this is the same land as another one, the same holes in it included.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        let made = |field: &Self| (field.fold, field.turns, field.step, field.size, field.first, field.top.to_bits());
        made(self) == made(other)
            && self.sure == other.sure
            && self
                .heights
                .iter()
                .zip(&other.heights)
                .all(|(a, b)| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan())
    }

    /// The sample at a place of the land, if there was one.
    #[must_use]
    pub fn seq(&self, row: usize, column: usize) -> Option<u64> {
        u64::try_from(self.first + (row * self.fold + column * self.step) as i64).ok()
    }

    /// The row that ends with the present.
    #[must_use]
    pub fn newest(&self) -> usize {
        ((self.last as i64 - self.first) as usize) / self.fold
    }

    /// How sure it is that a height will come true, if it lies beyond the present.
    #[must_use]
    pub fn sureness(&self, row: usize, column: usize) -> Option<f64> {
        let beyond = self.seq(row, column)?.checked_sub(self.last + 1)?;
        Some(self.sure.get(beyond as usize).copied().unwrap_or(0.0))
    }

    /// In how many pieces what lies above a height is: islands, if water stands as high.
    #[must_use]
    pub fn islands(&self, level: f64) -> usize {
        let (wide, past) = (self.size.0, (self.newest() + 1) * self.size.0);
        let dry = |i: usize| i < past && self.heights[i] > level;
        let (mut seen, mut count, mut open) = (vec![false; past], 0, Vec::new());
        for start in 0..past {
            if seen[start] || !dry(start) {
                continue;
            }
            count += 1;
            seen[start] = true;
            open.push(start);
            while let Some(i) = open.pop() {
                let column = i % wide;
                let beside = [(column > 0).then(|| i - 1), (column + 1 < wide).then(|| i + 1), i.checked_sub(wide)];
                for next in beside.into_iter().flatten().chain([i + wide]).filter(|&next| dry(next)) {
                    if !std::mem::replace(&mut seen[next], true) {
                        open.push(next);
                    }
                }
            }
        }
        count
    }

    /// Where a sample lies, or the last one before it that has a place.
    #[must_use]
    pub fn nearest(&self, seq: u64) -> Option<(usize, f64)> {
        self.place(seq.min(self.last + self.sure.len() as u64))
    }

    /// Where a sample lies: its row, and how far along that.
    #[must_use]
    pub fn place(&self, seq: u64) -> Option<(usize, f64)> {
        let past = usize::try_from(seq as i64 - self.first).ok()?;
        let row = past / self.fold;
        (row < self.size.1).then(|| (row, ((past % self.fold) as f64 / self.step as f64).min(self.size.0 as f64 - 1.0)))
    }

    /// How much alike neighbouring rows are, from 0 to 1: the share of the differences in height that is the same in
    /// both. A range that runs straight back scores high, noise nothing.
    #[must_use]
    pub fn likeness(&self) -> Option<f64> {
        let wide = self.size.0;
        let pairs = self
            .heights
            .iter()
            .zip(self.heights[..(self.newest() + 1) * wide].iter().skip(wide))
            .filter(|(a, b)| !(a.is_nan() || b.is_nan()));
        let (n, a, b) = pairs.clone().fold((0.0, 0.0, 0.0), |(n, x, y), (a, b)| (n + 1.0, x + a, y + b));
        if n < 2.0 * wide as f64 {
            return None;
        }
        let (a, b) = (a / n, b / n);
        let sums = pairs.fold([0.0; 3], |[ab, aa, bb], (x, y)| {
            let (x, y) = (x - a, y - b);
            [ab + x * y, aa + x * x, bb + y * y]
        });
        let spread = real::sqrt(sums[1] * sums[2]);
        (spread > 0.0).then(|| (sums[0] / spread).max(0.0))
    }
}

/// The mean of a stretch of samples, put together from the largest pieces that are remembered as a whole.
fn mean(series: &Series, stretch: Range<u64>) -> Option<f64> {
    let (mut at, mut sum) = (stretch.start, 0.0);
    while at < stretch.end {
        let zoom = at.trailing_zeros().min((stretch.end - at).ilog2());
        let many = 1u64 << zoom;
        sum += f64::from(series.dot(zoom, at >> zoom, stretch.end)?.mean()) * many as f64;
        at += many;
    }
    (stretch.start < stretch.end).then(|| sum / (stretch.end - stretch.start) as f64)
}

/// The period of the samples up to now, if they have one. `most` is the largest value they can take.
#[must_use]
pub fn rhythm(recent: &[f32], most: f32) -> Option<usize> {
    let recent: Vec<u16> = recent.iter().map(|v| (v / most * 10_000.0).clamp(0.0, 10_000.0) as u16).collect();
    let mut rhythm = Rhythm::new(MEMORY);
    (1..=recent.len()).for_each(|n| rhythm.push(&recent[..n]));
    let period = rhythm.period(recent.len())?;
    // Whatever returns after some time does so after twice that as well, and in noise the second return may be the
    // closer one. The shortest is the one that is meant.
    let alike = |lag: usize| {
        let missed: f64 = recent.iter().zip(&recent[lag..]).map(|(a, b)| f64::from(a.abs_diff(*b)).powi(2)).sum();
        missed / (recent.len() - lag) as f64
    };
    let whole = alike(period);
    let shorter = [4, 3, 2].into_iter().filter(|n| period % n == 0 && period / n >= SHORTEST).map(|n| period / n);
    Some(shorter.into_iter().find(|&lag| alike(lag) < 2.0 * whole).unwrap_or(period))
}

/// A round number of samples that makes land about half as deep as it is wide.
fn natural(past: usize) -> usize {
    const STEPS: [usize; 4] = [1, 2, 3, 6];
    let wanted = real::sqrt(past as f64 * 3.0);
    let round =
        |i: usize| if i < 3 { [10, 20, 30][i] } else { 60 * STEPS[(i - 3) % 4] * 10usize.pow(((i - 3) / 4) as u32) };
    (0..24).map(round).find(|&fold| fold as f64 >= wanted).unwrap_or(past)
}

/// The view of the land.
#[derive(Clone, Debug)]
pub struct Overlook {
    /// What is high where the land is high.
    pub reading: Reading,
    /// How the past is folded.
    pub fold: Fold,
    /// From where it is looked at.
    pub eye: Eye,
    /// Whether the eye goes where it is sent without a way in between.
    pub still: bool,
    /// How high the water stands, as a part of the height of the land.
    pub sea: Follower,
    /// Why it stands there.
    pub tide: Option<Tide>,
    /// Where it returns to once no law is being written.
    pub kept: Option<Tide>,
    /// How high the eye was before the water rose.
    low: Option<f64>,
    /// The land and the sample it was surveyed at.
    field: Option<(u64, Field)>,
    /// The rhythm of the reading, and when it was found.
    rhythm: Option<(u64, Option<usize>)>,
}

impl Overlook {
    /// Opens the view, from the front and a little above.
    #[must_use]
    pub fn new(still: bool) -> Self {
        Self {
            reading: Reading::Cpu,
            fold: Fold::Fitting,
            eye: Eye::START,
            still,
            sea: Follower::new(0.0),
            tide: None,
            kept: None,
            low: None,
            field: None,
            rhythm: None,
        }
    }

    /// The land.
    #[must_use]
    pub fn field(&self) -> Option<&Field> {
        self.field.as_ref().map(|(_, field)| field)
    }

    /// Surveys the land again if it is time: with every sample as long as the past is short, then less often.
    /// Beyond the present lies what is expected.
    pub fn follow(&mut self, history: &History, ahead: &[Expected]) {
        let Some(latest) = history.latest_seq() else { return };
        let old = |(at, field): &(u64, Field)| {
            latest.abs_diff(*at) >= field.step as u64 || field.sure.is_empty() != ahead.is_empty()
        };
        let due = self.field.as_ref().is_none_or(old);
        // A new land takes a moment to be lit, and that must not be seen in how the eye moves.
        if due && (self.field.is_none() || !self.moves()) {
            self.survey(history, latest, ahead);
        }
    }

    fn survey(&mut self, history: &History, latest: u64, ahead: &[Expected]) {
        if self.rhythm.is_none_or(|(at, _)| latest.abs_diff(at) >= AGAIN) {
            self.rhythm = Some((latest, self.reading.rhythm(history)));
        }
        let rhythm = self.rhythm.and_then(|(_, rhythm)| rhythm);
        self.field = Field::survey(history, self.reading, self.fold, rhythm, ahead).map(|field| (latest, field));
    }

    /// Looks at something else, or folds the past anew: at once, even while the eye moves. A row that is longer than half
    /// of the past has nothing behind it, so what is asked for beyond that is not done.
    pub fn refold(&mut self, history: &History, reading: Reading, fold: Fold) {
        if reading != self.reading {
            self.rhythm = None;
        }
        let most = history.latest_seq().map_or(0, |latest| (latest as usize).div_ceil(2));
        self.fold = match fold {
            Fold::Every(samples) if samples > most.max(LEAST.0) => self.fold,
            Fold::Every(samples) => Fold::Every(samples.max(LEAST.0)),
            Fold::Fitting => fold,
        };
        self.reading = reading;
        if let Some(latest) = history.latest_seq() {
            self.survey(history, latest, &[]);
        }
    }

    /// Lets the water rise or fall to a law's number, or away. The eye rises with it: from low down one sees the sky in
    /// it, and not what lies in it.
    pub fn flood(&mut self, tide: Option<Tide>) {
        let top = self.field().map_or(1.0, |field| field.top);
        // Over the highest land there is water enough.
        self.sea.to = tide.as_ref().map_or(0.0, |tide| (tide.limit / top).clamp(0.0, 1.05));
        let lift = &mut self.eye.lift;
        match (self.tide.is_some(), tide.is_some()) {
            (false, true) if lift.to < INTO => self.low = Some(std::mem::replace(&mut lift.to, INTO)),
            // Whoever has lifted the eye since then keeps it where it is.
            (true, false) if lift.to.to_bits() == INTO.to_bits() => lift.to = self.low.take().unwrap_or(INTO),
            _ => {}
        }
        if self.still {
            self.sea = Follower::new(self.sea.to);
            *lift = Follower::new(lift.to);
        }
        self.tide = tide;
    }

    /// Sends the eye elsewhere.
    pub fn send(&mut self, turn: f64, lift: f64, away: f64) {
        self.eye.send(turn, lift, away);
        if self.still {
            self.eye.arrive();
        }
    }

    /// Lets time pass.
    pub fn pass(&mut self, secs: f64) {
        self.eye.pass(secs);
        self.sea.pass(secs);
    }

    /// Whether the next picture will be another one, even if nothing happens.
    #[must_use]
    pub fn moves(&self) -> bool {
        self.eye.moves() || self.sea.moves()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::sync::Arc;

    /// A past in which the CPU did as `load` says.
    fn past(len: u64, load: impl Fn(u64) -> f64) -> History {
        let mut history = History::new(600);
        for seq in 0..len {
            let mut shot = Snapshot { timestamp_ms: seq * 1_000, ..Snapshot::default() };
            shot.cpu.total = load(seq) as f32;
            history.push(Arc::new(shot));
        }
        history
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]

        /// Another way to count them: every dry place takes the least number around it until nothing changes any more.
        #[test]
        fn islands_are_counted_like_numbers_that_spread(
            load in prop::collection::vec(0u8..100, 12..240), fold in 4usize..20, level in 0.0..1.0f64,
        ) {
            let history = past(load.len() as u64, |seq| f64::from(load[seq as usize]));
            let field = Field::survey(&history, Reading::Cpu, Fold::Every(fold), None, &[]).unwrap();
            let (wide, deep) = field.size;
            let mut names: Vec<usize> =
                field.heights.iter().enumerate().map(|(i, h)| if *h > level { i } else { usize::MAX }).collect();
            loop {
                let before = names.clone();
                for i in (0..wide * deep).filter(|i| before[*i] < usize::MAX) {
                    let (row, column) = (i / wide, i % wide);
                    let near = |other: &usize| (other / wide).abs_diff(row) + (other % wide).abs_diff(column) <= 1;
                    names[i] = (0..wide * deep).filter(near).map(|other| before[other]).min().unwrap();
                }
                if names == before {
                    break;
                }
            }
            let count = names.iter().enumerate().filter(|(i, name)| i == *name).count();
            prop_assert_eq!(field.islands(level), count);
        }
    }

    #[test]
    fn what_is_expected_is_land_beyond_the_present_and_changes_nothing_before_it() {
        let history = past(300, |seq| (seq % 50) as f64);
        let ahead: Vec<Expected> =
            (0..60).map(|i| Expected { value: f64::from(i) / 2.0, sure: 1.0 - f64::from(i) / 100.0 }).collect();
        let survey = |ahead: &[Expected]| Field::survey(&history, Reading::Cpu, Fold::Every(50), None, ahead).unwrap();
        let (without, with) = (survey(&[]), survey(&ahead));
        assert_eq!((without.size, with.size), ((50, 6), (50, 8)));
        assert_eq!((without.newest(), with.newest()), (5, 5));
        assert_eq!(with.heights[..300], without.heights[..], "the past is what it was");
        assert_eq!((with.likeness(), with.islands(0.3)), (without.likeness(), without.islands(0.3)));
        for (i, expected) in ahead.iter().enumerate() {
            let (row, column) = with.place(300 + i as u64).unwrap();
            assert_eq!((row, column as usize), (6 + i / 50, i % 50));
            assert!((with.heights[row * 50 + i % 50] - expected.value / 100.0).abs() < 1e-12);
            assert_eq!(with.sureness(row, i % 50), Some(expected.sure));
        }
        assert!(with.heights[360..].iter().all(|h| h.is_nan()), "beyond that nobody knows anything");
        assert_eq!((with.sureness(5, 49), with.seq(5, 49)), (None, Some(299)));
        // A long past makes room for what comes after it.
        let long = past(4_000, |seq| (seq % 50) as f64);
        let field = Field::survey(&long, Reading::Cpu, Fold::Every(50), None, &ahead).unwrap();
        assert_eq!((field.size.1, field.newest()), (MOST.1, MOST.1 - 3));
        // Several samples to a height, and a present that lies at the end of its row all the same.
        let coarse = past(3_000, |seq| (seq % 50) as f64);
        let field = Field::survey(&coarse, Reading::Cpu, Fold::Every(1_000), None, &ahead).unwrap();
        assert!(field.step > 1 && field.size.1 == field.newest() + 2, "{:?}", (field.step, field.size));
        let first = ahead[..field.step].iter().map(|e| e.value).sum::<f64>() / field.step as f64;
        assert!((field.heights[(field.newest() + 1) * field.size.0] - first / 100.0).abs() < 1e-12);
    }

    #[test]
    fn a_rhythm_becomes_a_range_and_a_wrong_fold_does_not() {
        let history = past(1_500, |t| if t % 75 < 20 { 80.0 } else { 10.0 });
        let field = Field::survey(&history, Reading::Cpu, Fold::Fitting, Reading::Cpu.rhythm(&history), &[]).unwrap();
        assert_eq!((field.fold, field.turns), (75, 1));
        // What is long ago is only known as the mean of a few samples, so the edges of the old folds are blurred.
        assert!(field.likeness().unwrap() > 0.95, "{:?}", field.likeness());
        let aslant = Field::survey(&history, Reading::Cpu, Fold::Every(97), None, &[]).unwrap();
        assert!(aslant.turns == 0 && aslant.likeness().unwrap() < 0.3, "{:?}", aslant.likeness());
        let thrice = Field::survey(&history, Reading::Cpu, Fold::Every(225), Some(75), &[]).unwrap();
        assert_eq!((thrice.fold, thrice.turns), (225, 3));
        // What is asked for may not be possible, and then it is not said of what there is.
        let least = Field::survey(&history, Reading::Cpu, Fold::Every(0), Some(75), &[]).unwrap();
        assert_eq!((least.fold, least.turns), (LEAST.0, 0));
    }

    #[test]
    fn a_land_is_itself_with_holes_and_all() {
        // Regression: what is not known is not even equal to itself, and so the land was lit anew for every picture.
        let load = |t: u64| if t % 75 < 20 { 80.0 } else { 10.0 };
        let survey = |len| Field::survey(&past(len, load), Reading::Cpu, Fold::Every(75), None, &[]).unwrap();
        for len in [1_200, 1_201, 1_260] {
            let (land, next) = (survey(len), survey(len + 1));
            assert_eq!(land.heights.iter().any(|h| h.is_nan()), len != 1_200);
            assert!(land.is(&land.clone()) && land.is(&survey(len)) && !land.is(&next) && !next.is(&land));
        }
    }

    #[test]
    fn every_reading_has_a_rhythm_of_its_own_or_none() {
        let mut history = History::new(600);
        for seq in 0..1_000u64 {
            let mut shot = Snapshot { timestamp_ms: seq * 1_000, ..Snapshot::default() };
            shot.cpu.total = if seq % 60 < 20 { 80.0 } else { 10.0 };
            shot.network.rx_rate = if seq % 45 < 9 { 9_000_000 } else { 100_000 };
            history.push(Arc::new(shot));
        }
        let found = [Reading::Cpu, Reading::Memory, Reading::Network].map(|reading| reading.rhythm(&history));
        assert_eq!(found, [Some(60), None, Some(45)]);
        let mut overlook = Overlook::new(false);
        overlook.follow(&history, &[]);
        assert_eq!(overlook.field().map(|field| (field.fold, field.turns)), Some((60, 1)));
        overlook.refold(&history, Reading::Network, Fold::Fitting);
        assert_eq!(overlook.field().map(|field| (field.fold, field.turns)), Some((45, 1)));
    }

    #[test]
    fn the_land_is_folded_anew_at_once_even_while_the_eye_moves() {
        // Regression: it was gone until the eye had arrived, and a second key then found nothing to fold.
        let history = past(900, |t| if t % 75 < 20 { 80.0 } else { 10.0 });
        let mut overlook = Overlook::new(false);
        overlook.follow(&history, &[]);
        overlook.send(0.4, 0.0, 1.0);
        assert!(overlook.moves());
        for wanted in [150, 300, 150, 75] {
            overlook.refold(&history, Reading::Cpu, Fold::Every(wanted));
            assert_eq!(overlook.field().map(|field| field.fold), Some(wanted));
        }
    }

    #[test]
    fn a_row_does_not_grow_with_the_past() {
        // Regression: too long a row was cut to half of the past, and that grew with every sample.
        let load = |t: u64| if t % 75 < 20 { 80.0 } else { 10.0 };
        let mut overlook = Overlook::new(false);
        overlook.follow(&past(1_000, load), &[]);
        let fold = |overlook: &Overlook| overlook.field().map(|field| (field.fold, field.turns));
        for (wanted, there) in [(150, 150), (300, 300), (600, 300)] {
            overlook.refold(&past(1_000, load), Reading::Cpu, Fold::Every(wanted));
            assert_eq!(fold(&overlook), Some((there, there / 75)));
        }
        for len in 1_001..1_100 {
            overlook.follow(&past(len, load), &[]);
            assert_eq!(fold(&overlook), Some((300, 4)), "{len}");
        }
    }

    #[test]
    fn a_spike_is_seen_however_long_the_rows_are() {
        for step in 1..=5 {
            // One sample of a hundred percent among a row of heights that stand for `step` samples each.
            let (fold, at) = (MOST.0 * step, 1_731);
            let history = past(4_000, |t| if t == at { 100.0 } else { 0.0 });
            let field = Field::survey(&history, Reading::Cpu, Fold::Every(fold), None, &[]).unwrap();
            let (row, column) = field.place(at).unwrap();
            let all: f64 = field.heights.iter().filter(|h| !h.is_nan()).sum();
            assert_eq!(field.step, step);
            assert!((all * step as f64 - 1.0).abs() < 1e-6, "{all} for {step}");
            assert!(field.heights[row * field.size.0 + column as usize] > 0.0, "it is where its time says");
        }
    }

    proptest! {
        #[test]
        fn every_place_leads_to_a_sample_and_back(len in FIRST as u64..3_000, fold in 0usize..700) {
            let history = past(len, |t| (t % 90) as f64);
            let field = Field::survey(&history, Reading::Cpu, Fold::Every(fold), None, &[]).unwrap();
            prop_assert_eq!(field.heights.len(), field.size.0 * field.size.1);
            prop_assert_eq!(field.place(len - 1).map(|p| p.0), Some(field.size.1 - 1), "now is in the last fold");
            for (i, height) in field.heights.iter().enumerate() {
                let (row, column) = (i / field.size.0, i % field.size.0);
                match field.seq(row, column) {
                    None => prop_assert!(height.is_nan(), "land before the beginning"),
                    Some(seq) => {
                        prop_assert_eq!(field.place(seq), Some((row, column as f64)));
                        prop_assert_eq!(seq >= len, height.is_nan());
                    }
                }
                prop_assert!(height.is_nan() || (0.0..=1.0).contains(height));
            }
        }

        #[test]
        fn the_eye_arrives_however_time_is_cut(cuts in prop::collection::vec(0.001f64..0.2, 1..40), to in -3.0f64..3.0) {
            let (mut often, mut once) = (Follower::new(0.4), Follower::new(0.4));
            (often.to, once.to) = (to, to);
            let all: f64 = cuts.iter().sum();
            cuts.iter().for_each(|secs| often.pass(*secs));
            once.pass(all);
            prop_assert!((often.at - once.at).abs() < 3e-3, "{} and {}", often.at, once.at);
            // Critically damped from rest: it never swings past.
            prop_assert!((often.at - to) * (0.4 - to) >= -1e-9);
            often.pass(5.0);
            prop_assert!(!often.moves());
        }
    }
}
