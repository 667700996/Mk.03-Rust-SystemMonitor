//! Forecast bands that keep their promise on any data.
//!
//! [`Forecaster`] watches one percentage and, after every sample, issues a
//! [`Fan`]: for each of the next [`HORIZON`] samples a median, a 50 % band and a
//! 90 % band. Three ideas are stacked:
//!
//! 1. **Experts.** Six simple forecasters each spread their belief over
//!    1 % bins: *uniform* knows nothing, *habit* expects the usual values,
//!    *inertia* expects the usual changes from here, and two *twin* experts
//!    replay what followed the past stretches most like the present one
//!    (found by [`AnalogSearch`]). If the load has a period (found by [`Rhythm`]),
//!    *rhythm* expects the same moment of the last cycles once more.
//! 2. **Weights.** Every horizon mixes the experts by Bayes' rule: an expert's
//!    weight is multiplied by the probability it gave to what then happened.
//!    A 2 % share is handed round each time, so an expert that was wrong for an
//!    hour is back within a few lessons when the machine changes its ways.
//! 3. **A guarantee.** The mixture may still be wrong, so a [`Guard`] watches
//!    the band itself: every miss widens it, every hit narrows it a little.
//!    That alone bounds the misses, *whatever the data do*: no distribution, no
//!    independence, not even good faith is assumed. The idea is adaptive
//!    conformal inference (Gibbs & Candès, 2021); the bound here also covers the
//!    delay of an `h`-sample forecast and holds exactly, in integers.
//!
//! The arithmetic is add, subtract, multiply and divide only, which IEEE 754
//! rounds the same way everywhere: a replay reproduces its forecasts bit for bit.

use crate::analog::{AnalogSearch, FULL_SCALE, Twin};
use crate::rhythm::Rhythm;
use crate::ring::Ring;
use alloc::vec::Vec;

/// How many samples ahead a [`Fan`] reaches.
pub const HORIZON: usize = 60;
/// Number of forecasters that are mixed.
pub const EXPERTS: usize = 6;
/// What the experts are called, in the order of [`Forecaster::weights`].
pub const EXPERT_NAMES: [&str; EXPERTS] = ["uniform", "habit", "inertia", "twin values", "twin changes", "rhythm"];

/// Samples needed before the first forecast.
const WARMUP: usize = 30;
/// Samples compared when looking for twins, and how many twins are used at most.
const TWIN_WINDOW: usize = 40;
const TWINS: usize = 12;
/// The closest three always count. A further one has to be within four times
/// the distance of the closest, plus 2 % per sample: resemblance, not rank.
const SURE_TWINS: usize = 3;
const LIKENESS: u32 = 4;
const TOLERANCE: u32 = TWIN_WINDOW as u32 * 200 * 200;
/// Inertia needs at least this many earlier changes over the same horizon.
const MIN_CHANGES: usize = 12;
/// Cycles the rhythm expert takes the median of, at most.
const CYCLES: usize = 8;
/// Belief is spread over bins of 1 %.
const BINS: usize = 100;
const BIN: usize = FULL_SCALE as usize / BINS;
/// Smoothing radii, in bins, for experts that predict values and changes.
const VALUE_BLUR: usize = 3;
const CHANGE_BLUR: usize = 1;
const RHYTHM_BLUR: usize = 2;
/// Weight handed round after each lesson, and belief kept uniform in a band.
const SHARE: f64 = 0.02;
const FLOOR: f64 = 0.03;

const UNIFORM: usize = 0;
const HABIT: usize = 1;
const INERTIA: usize = 2;
const TWIN_VALUES: usize = 3;
const TWIN_CHANGES: usize = 4;
#[cfg(test)]
const RHYTHM: usize = 5;

/// Where one future sample is expected, in hundredths of a percent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Band {
    /// Lower and upper edge of the 90 % band.
    pub outer: (u16, u16),
    /// Lower and upper edge of the 50 % band, inside the outer one.
    pub inner: (u16, u16),
    /// As likely to be exceeded as not.
    pub median: u16,
}

fn within((lo, hi): (u16, u16), x: u16) -> bool {
    (lo..=hi).contains(&x)
}

/// The bands for the next [`HORIZON`] samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fan {
    bands: [Band; HORIZON],
}

impl Fan {
    /// The band `h` samples ahead, for `h` in `1..=HORIZON`.
    #[must_use]
    pub fn at(&self, h: usize) -> Option<&Band> {
        self.bands.get(h.checked_sub(1)?)
    }

    /// Every band, nearest first.
    #[must_use]
    pub const fn bands(&self) -> &[Band; HORIZON] {
        &self.bands
    }
}

/// Keeps a band's miss rate at one in `every` or less in the long run, for any
/// sequence of outcomes.
///
/// The guard is an account of hits, opened with a `credit`. A hit pays in one, a
/// miss costs `every - 1`. The balance sets the share of belief left outside the
/// band: one in `every` at the opening balance, more above it, less below. At
/// zero or less the band is the whole scale, which nothing can miss. So a run
/// of misses always ends, and misses have to be paid for with hits:
///
/// > **every · missed < scored + credit + (every − 1) · h**
///
/// *Proof.* Each hit adds one to the balance B (or less, at the ceiling) and each
/// miss takes `every − 1`, so B ≤ credit + scored − every · missed. B cannot fall
/// far below zero either: once a miss takes it to zero or less, new bands cannot
/// be missed, and only the h − 1 forecasts still waiting for their outcome can
/// add to that miss, so B > −(every − 1) · h. Put the two together. ∎
///
/// For the 90 % band that reads *10 · missed < scored + 200 + 9 · h*.
#[derive(Clone, Copy, Debug)]
pub struct Guard {
    every: i64,
    credit: i64,
    balance: i64,
    scored: u64,
    missed: u64,
}

impl Guard {
    /// Allows one miss in `every`, given at least two. A larger `credit` rides out longer runs of
    /// misses before it opens the band, and proves less.
    #[must_use]
    pub const fn new(every: i64, credit: i64) -> Self {
        Self { every, credit, balance: credit, scored: 0, missed: 0 }
    }

    /// The share of belief to leave outside the next band; at zero or less, none.
    #[must_use]
    pub fn outside(&self) -> f64 {
        self.balance as f64 / (self.every * self.credit) as f64
    }

    /// Takes in whether one more band held what happened.
    pub fn score(&mut self, hit: bool) {
        self.scored += 1;
        self.missed += u64::from(!hit);
        // The ceiling leaves nine tenths outside, so a band never closes completely.
        let ceiling = self.every * self.credit * 9 / 10;
        self.balance = (self.balance + if hit { 1 } else { 1 - self.every }).min(ceiling);
    }

    /// Forecasts judged so far.
    #[must_use]
    pub const fn scored(&self) -> u64 {
        self.scored
    }

    /// Forecasts whose band did not contain what happened.
    #[must_use]
    pub const fn missed(&self) -> u64 {
        self.missed
    }

    /// The most misses the proof allows after `scored` forecasts `h` samples ahead.
    #[must_use]
    pub const fn bound(&self, h: usize) -> u64 {
        let every = self.every as u64;
        // The inequality is strict, so the last whole miss below it counts.
        (self.scored + self.credit as u64 + (every - 1) * h as u64 - 1) / every
    }
}

/// A smoothed histogram, exact in integers until it is weighted: even a memory of
/// 100,000 samples, blurred by the wider radius, stays below 2³².
#[derive(Clone, Copy)]
struct Belief {
    mass: [u32; BINS],
    total: u32,
}

impl Belief {
    const EMPTY: Self = Self { mass: [0; BINS], total: 0 };

    /// The last bin centre at or below a value, and how far past it the value is.
    #[inline]
    fn place(value: i32) -> (u32, u32) {
        let at = value.clamp(BIN as i32 / 2, i32::from(FULL_SCALE) - BIN as i32 / 2) as u32 - BIN as u32 / 2;
        (at / BIN as u32, at % BIN as u32)
    }

    /// Adds one possible value, shared between the two nearest bin centres.
    #[inline]
    fn add(&mut self, value: i32) {
        let (i, part) = Self::place(value);
        let i = i as usize;
        self.mass[i] += BIN as u32 - part;
        // The last centre has no neighbour, but then nothing is left to share.
        self.mass[(i + 1).min(BINS - 1)] += part;
        self.total += BIN as u32;
    }

    /// Adds many values. How many fall between two centres, and how far past the lower
    /// one they are together, says all there is to say, and both fit one addition.
    /// Neighbours tend to fall into the same bins: taking turns with four tallies
    /// keeps one addition from waiting for the last.
    fn add_all(&mut self, values: &[i32]) {
        let mut tallies = [[0u64; BINS]; 4];
        // Eight at a time are placed in one go, by vector instructions where there are any.
        let mut places = [(0, 0); 8];
        for values in values.chunks(places.len()) {
            for (place, &value) in places.iter_mut().zip(values) {
                *place = Self::place(value);
            }
            for (i, &(bin, part)) in places[..values.len()].iter().enumerate() {
                tallies[i % 4][bin as usize % BINS] += u64::from(part) << 32 | 1;
            }
        }
        let mut carried = 0;
        for (i, mass) in self.mass.iter_mut().enumerate() {
            let tally: u64 = tallies.iter().map(|t| t[i]).sum();
            let (count, parts) = (tally as u32, (tally >> 32) as u32);
            *mass += BIN as u32 * count - parts + carried;
            carried = parts;
            self.total += BIN as u32 * count;
        }
    }

    /// Two passes of a moving sum of `2 · radius + 1` bins, reflected at the ends:
    /// close to a triangular kernel, and no belief is lost.
    fn blur(mut self, radius: usize) -> Self {
        for _ in 0..2 {
            let mut padded = [0; BINS + 2 * VALUE_BLUR];
            padded[radius..radius + BINS].copy_from_slice(&self.mass);
            for i in 0..radius {
                padded[radius - 1 - i] = self.mass[i];
                padded[radius + BINS + i] = self.mass[BINS - 1 - i];
            }
            self.mass = [0; BINS];
            for shift in 0..=2 * radius {
                for (m, &p) in self.mass.iter_mut().zip(&padded[shift..]) {
                    *m += p;
                }
            }
            self.total *= 2 * radius as u32 + 1;
        }
        self
    }
}

/// Learns one percentage and forecasts it. See the [module docs](self).
///
/// ```
/// use omni_core::Forecaster;
///
/// // A load that alternates between 10 % and 70 %, half a minute each.
/// let mut f = Forecaster::new(600);
/// for i in 0..620u32 {
///     f.push(if i / 30 % 2 == 0 { 1_000 } else { 7_000 });
/// }
/// // Twenty samples into the low half, it sees the high one coming.
/// let fan = f.fan().unwrap();
/// assert!(fan.at(5).unwrap().median < 2_000);
/// assert!(fan.at(20).unwrap().median > 6_000);
/// ```
#[derive(Clone, Debug)]
pub struct Forecaster {
    memory: usize,
    /// Samples ever seen.
    count: u64,
    /// The newest samples, oldest first; compacted when it doubles.
    recent: Vec<u16>,
    search: AnalogSearch,
    rhythm: Rhythm,
    /// Per origin, for the last `HORIZON` origins.
    issued: Ring<Issue>,
    weights: Vec<[f64; EXPERTS]>,
    guards: Vec<(Guard, Guard)>,
}

impl Forecaster {
    /// A forecaster that learns from the last `memory` samples.
    ///
    /// # Panics
    ///
    /// Panics if `memory` is less than two or more than 100,000, the most for which
    /// the tallies of belief are sure to fit their integers.
    #[must_use]
    pub fn new(memory: usize) -> Self {
        assert!((2..=100_000).contains(&memory), "memory must be in 2..=100000");
        Self {
            memory,
            count: 0,
            recent: Vec::new(),
            search: AnalogSearch::new(memory - 1, TWIN_WINDOW),
            rhythm: Rhythm::new(memory),
            issued: Ring::with_capacity(HORIZON),
            weights: alloc::vec![[1.0 / EXPERTS as f64; EXPERTS]; HORIZON],
            guards: alloc::vec![(Guard::new(10, 200), Guard::new(2, 100)); HORIZON],
        }
    }

    /// Observes one sample, in hundredths of a percent, and forecasts from it.
    pub fn push(&mut self, x: u16) {
        let x = x.min(FULL_SCALE);
        let keep = self.memory + HORIZON;
        if self.recent.len() >= 2 * keep {
            self.recent.drain(..self.recent.len() - keep);
        }
        self.recent.push(x);
        self.search.push(x);
        self.rhythm.push(&self.recent);

        self.settle(x);

        let mut twins = Vec::with_capacity(TWINS);
        self.search.nearest(TWINS, HORIZON, &mut twins);
        if let Some(closest) = twins.first() {
            let limit = closest.distance.saturating_mul(LIKENESS).saturating_add(TOLERANCE);
            twins.truncate(twins.partition_point(|t| t.distance <= limit).max(SURE_TWINS));
        }
        let values = remembered(&self.recent, self.memory);
        let cycle = self.rhythm.period(self.recent.len()).map(|period| Cycle::new(values, period));
        let past = Past { values, twins: &twins, cycle: cycle.as_ref() };
        let fan = (self.recent.len() >= WARMUP).then(|| self.issue(&past));
        self.issued.push(Issue { twins, cycle, fan });
        self.count += 1;
    }

    /// The forecast made at the newest sample, once there have been enough.
    #[must_use]
    pub fn fan(&self) -> Option<&Fan> {
        self.issued.latest()?.fan.as_ref()
    }

    /// The past moments most like the newest one, closest first. All of them
    /// are at least [`HORIZON`] samples old, so what followed is known.
    #[must_use]
    pub fn twins(&self) -> &[Twin] {
        self.issued.latest().map_or(&[], |issue| &issue.twins)
    }

    /// How much each expert counts `h` samples ahead; sums to one.
    #[must_use]
    pub fn weights(&self, h: usize) -> Option<&[f64; EXPERTS]> {
        self.weights.get(h.checked_sub(1)?)
    }

    /// The scorekeepers of the 90 % and the 50 % band `h` samples ahead.
    #[must_use]
    pub fn guards(&self, h: usize) -> Option<&(Guard, Guard)> {
        self.guards.get(h.checked_sub(1)?)
    }

    /// Judges the forecasts that were waiting for `x`, and learns from them.
    fn settle(&mut self, x: u16) {
        let now = self.recent.len() - 1;
        for h in 1..=HORIZON.min(self.issued.len()) {
            let Issue { twins, cycle, fan } = &self.issued[self.issued.len() - h];
            let Some(band) = fan.as_ref().and_then(|f| f.at(h)) else { break };
            let (outer, inner) = &mut self.guards[h - 1];
            outer.score(within(band.outer, x));
            inner.score(within(band.inner, x));

            // Consecutive outcomes far ahead are nearly the same news, and
            // counting them all would make the weights lurch.
            if self.count % h.div_ceil(2) as u64 != 0 {
                continue;
            }
            let past = Past { values: remembered(&self.recent[..=now - h], self.memory), twins, cycle: cycle.as_ref() };
            let habit = past.habit();
            let bin = (usize::from(x) / BIN).min(BINS - 1);
            let likelihood = core::array::from_fn(|e| {
                past.belief(e, h, &habit).map(|b| f64::from(b.mass[bin]) / f64::from(b.total))
            });
            learn(&mut self.weights[h - 1], &likelihood);
        }
    }

    /// Mixes the experts' beliefs and cuts the bands out of the result.
    fn issue(&self, past: &Past<'_>) -> Fan {
        let habit = past.habit();
        let mut fan = Fan { bands: [Band::default(); HORIZON] };
        for (i, band) in fan.bands.iter_mut().enumerate() {
            let (mut density, mut awake) = ([0.0; BINS], 0.0);
            for (e, &weight) in self.weights[i].iter().enumerate() {
                let Some(belief) = past.belief(e, i + 1, &habit) else { continue };
                awake += weight;
                let scale = weight / f64::from(belief.total);
                for (d, &m) in density.iter_mut().zip(&belief.mass) {
                    *d += scale * f64::from(m);
                }
            }
            for d in &mut density {
                *d = (1.0 - FLOOR) * *d / awake + FLOOR / BINS as f64;
            }
            let (outer, inner) = &self.guards[i];
            // Widening the outer band to hold the inner one can only add hits,
            // so the bound on its misses is unaffected.
            *band = cut(&density, outer.outside().min(inner.outside()), inner.outside());
        }
        fan
    }
}

/// A forecast, and what it was made from.
#[derive(Clone, Debug)]
struct Issue {
    twins: Vec<Twin>,
    cycle: Option<Cycle>,
    fan: Option<Fan>,
}

/// The newest `memory` of the samples.
fn remembered(values: &[u16], memory: usize) -> &[u16] {
    &values[values.len().saturating_sub(memory)..]
}

/// A period, and what it was worth so far.
#[derive(Clone, Debug)]
struct Cycle {
    period: usize,
    /// How far the samples of the newer half of the memory were from the same moment
    /// of the cycles before them. Kept, because every lesson asks for them again.
    surprises: Vec<i16>,
}

impl Cycle {
    fn new(values: &[u16], period: usize) -> Self {
        let mut cycle = Self { period, surprises: Vec::new() };
        let newer = period.max(values.len() / 2)..values.len();
        cycle.surprises = newer.map(|i| values[i] as i16 - cycle.expects(values, i) as i16).collect();
        cycle
    }

    /// The median of the samples at the same moment as `i` in the last few cycles.
    fn expects(&self, values: &[u16], i: usize) -> u16 {
        let (len, period) = (values.len(), self.period);
        let first = if i < len { i - period } else { i - (i - len + period) / period * period };
        let mut seen = [0; CYCLES];
        let mut n = 0;
        while n < CYCLES && first >= n * period {
            seen[n] = values[first - n * period];
            n += 1;
        }
        let seen = &mut seen[..n];
        seen.sort_unstable();
        seen[(n - 1) / 2].midpoint(seen[n / 2])
    }
}

/// What an expert may look at: the samples up to the moment of the forecast.
struct Past<'a> {
    values: &'a [u16],
    twins: &'a [Twin],
    cycle: Option<&'a Cycle>,
}

impl Past<'_> {
    /// Every remembered value. It is the same for every horizon.
    fn habit(&self) -> Belief {
        let mut belief = Belief::EMPTY;
        self.values.iter().for_each(|&v| belief.add(i32::from(v)));
        belief.blur(VALUE_BLUR)
    }

    /// What `expert` believes about the sample `h` ahead, or `None` while it has
    /// too little to go on. A silent expert is left out of the mixture.
    fn belief(&self, expert: usize, h: usize, habit: &Belief) -> Option<Belief> {
        let values = self.values;
        let now = i32::from(*values.last()?);
        let mut belief = Belief::EMPTY;
        match expert {
            UNIFORM => return Some(Belief { mass: [1; BINS], total: BINS as u32 }),
            HABIT => return Some(*habit),
            INERTIA => {
                let changes = values.len().checked_sub(h).filter(|&n| n >= MIN_CHANGES)?;
                let changes = values[..changes].iter().zip(&values[h..]);
                let changed: Vec<i32> = changes.map(|(&from, &to)| now + i32::from(to) - i32::from(from)).collect();
                belief.add_all(&changed);
            }
            TWIN_VALUES | TWIN_CHANGES => {
                for twin in self.twins {
                    let then = values.len() - 1 - twin.lag as usize;
                    let (from, to) = (i32::from(values[then]), i32::from(values[then + h]));
                    belief.add(if expert == TWIN_VALUES { to } else { now + to - from });
                }
            }
            _ => {
                let cycle = self.cycle?;
                let expected = i32::from(cycle.expects(values, values.len() - 1 + h));
                let surprised: Vec<i32> = cycle.surprises.iter().map(|&s| expected + i32::from(s)).collect();
                belief.add_all(&surprised);
            }
        }
        (belief.total > 0).then(|| {
            belief.blur(match expert {
                TWIN_VALUES => VALUE_BLUR,
                TWIN_CHANGES | INERTIA => CHANGE_BLUR,
                _ => RHYTHM_BLUR,
            })
        })
    }
}

/// Bayes' rule with a fixed share (Herbster & Warmuth, 1998). An expert that was
/// silent is treated as if it had said what the others said together, so only the
/// share changes its weight (specialists: Freund, Schapire, Singer & Warmuth, 1997).
fn learn(weights: &mut [f64; EXPERTS], likelihood: &[Option<f64>; EXPERTS]) {
    let (mut awake, mut evidence) = (0.0, 0.0);
    for (w, l) in weights.iter().zip(likelihood) {
        if let Some(l) = l {
            awake += w;
            evidence += w * l;
        }
    }
    let average = evidence / awake;
    for (w, l) in weights.iter_mut().zip(likelihood) {
        *w = (1.0 - SHARE) * *w * l.map_or(1.0, |l| l / average) + SHARE / EXPERTS as f64;
    }
}

/// Cuts bands that leave the shares `outer` and `inner` of the belief outside,
/// half on each side. `outer <= inner`.
fn cut(density: &[f64; BINS], outer: f64, inner: f64) -> Band {
    let (o, i) = (outer / 2.0, inner / 2.0);
    let (mut bin, mut below) = (0, 0.0);
    // The share of belief below each edge, in rising order, so one pass does.
    let [a, b, c, d, e] = [o, i, 0.5, 1.0 - i, 1.0 - o].map(|share| {
        while bin < BINS - 1 && below + density[bin] < share {
            below += density[bin];
            bin += 1;
        }
        let part = crate::math::clamp((share - below) / density[bin], 0.0, 1.0);
        (bin as f64 + part) * BIN as f64
    });
    // Rounded outwards, so that rounding cannot turn a hit into a miss.
    let (down, up) = (|x: f64| x as u16, |x: f64| (x as u16 + u16::from(x > f64::from(x as u16))).min(FULL_SCALE));
    let edges = |outside: f64, lo: f64, hi: f64| if outside > 0.0 { (down(lo), up(hi)) } else { (0, FULL_SCALE) };
    Band { outer: edges(outer, a, e), inner: edges(inner, b, d), median: (c + 0.5) as u16 }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::rng::Pcg32;
    use proptest::prelude::*;

    fn check_guarantee(f: &Forecaster) -> Result<(), TestCaseError> {
        for h in 1..=HORIZON {
            let (outer, inner) = f.guards(h).unwrap();
            let h = h as u64;
            prop_assert!(10 * outer.missed() < outer.scored() + 200 + 9 * h, "90 %, h {h}: {outer:?}");
            prop_assert!(2 * inner.missed() < inner.scored() + 100 + h, "50 %, h {h}: {inner:?}");
        }
        Ok(())
    }

    /// The bin at the edge of the whole scale that lies outside most bands.
    fn spite(f: &Forecaster) -> u16 {
        let waiting = |h: usize| f.issued.len().checked_sub(h).and_then(|i| f.issued[i].fan.as_ref()?.at(h).copied());
        let misses = |x: u16| (1..=HORIZON).filter(|&h| waiting(h).is_some_and(|b| !within(b.outer, x))).count();
        (0..=FULL_SCALE).step_by(50).max_by_key(|&x| misses(x)).unwrap()
    }

    #[test]
    fn the_guarantee_survives_an_adversary_who_sees_every_band() {
        // Each sample is chosen, after the bands are issued, to miss as many as it can.
        let mut f = Forecaster::new(120);
        for _ in 0..3_000 {
            f.push(spite(&f));
        }
        check_guarantee(&f).unwrap();
        let missed: u64 = (1..=HORIZON).map(|h| f.guards(h).unwrap().0.missed()).sum();
        assert!(missed > 10_000, "the adversary does hurt: {missed} misses");
        for h in [1, HORIZON] {
            let outer = f.guards(h).unwrap().0;
            assert!(outer.missed() <= outer.bound(h), "{} > {}", outer.missed(), outer.bound(h));
        }
    }

    #[test]
    fn weights_move_to_the_expert_that_was_right_and_can_come_back() {
        let mut w = [1.0 / EXPERTS as f64; EXPERTS];
        for _ in 0..200 {
            learn(&mut w, &[Some(0.01), Some(0.02), Some(0.5), None, None, Some(0.01)]);
        }
        // The two silent experts keep their weight, up to the share handed round.
        assert!(w[INERTIA] > 0.5 && w[UNIFORM] < 0.01, "{w:?}");
        assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        for _ in 0..12 {
            learn(&mut w, &[Some(0.01), Some(0.5), Some(0.02), None, None, Some(0.01)]);
        }
        assert!(w[HABIT] > w[INERTIA], "{w:?}");
    }

    #[test]
    fn blurring_moves_belief_but_loses_none() {
        for value in [0, 49, 50, 5_037, 9_950, 10_000, -400, 12_000] {
            for radius in [VALUE_BLUR, CHANGE_BLUR] {
                let mut b = Belief::EMPTY;
                b.add(value);
                let b = b.blur(radius);
                assert_eq!(b.mass.iter().sum::<u32>(), b.total, "value {value}, radius {radius}");
                let bin = (value.clamp(0, 9_999) / 100) as usize;
                assert!(b.mass[bin] > 0);
                assert!(b.mass.iter().enumerate().all(|(i, &m)| m == 0 || i.abs_diff(bin) <= 2 * radius + 1));
            }
        }
    }

    #[test]
    fn many_values_add_up_like_one_after_the_other() {
        let values: Vec<i32> = (-300..10_400).step_by(7).chain([0, 49, 50, 9_949, 9_950, 10_000]).collect();
        let (mut one_by_one, mut at_once) = (Belief::EMPTY, Belief::EMPTY);
        values.iter().for_each(|&v| one_by_one.add(v));
        at_once.add_all(&values);
        assert_eq!((one_by_one.mass, one_by_one.total), (at_once.mass, at_once.total));
    }

    #[test]
    fn a_constant_load_gets_a_narrow_band_and_a_short_past_a_silent_one() {
        let mut f = Forecaster::new(600);
        for i in 0..400 {
            assert_eq!(f.fan().is_some(), i >= WARMUP, "sample {i}");
            f.push(4_200);
        }
        for b in f.fan().unwrap().bands() {
            assert!(within(b.outer, 4_200) && b.outer.1 - b.outer.0 <= 500, "{b:?}");
        }
        assert!((1..=HORIZON).all(|h| f.guards(h).unwrap().0.missed() == 0));
        // The smallest history the command line accepts.
        let mut f = Forecaster::new(16);
        (0..200).for_each(|i| f.push(i * 50));
        assert!(f.fan().is_some() && f.twins().is_empty());
    }

    #[test]
    fn a_strict_clock_is_trusted_and_a_broken_one_is_dropped() {
        // Ninety-one samples, so that no twin window or lesson is in step with it.
        let mut rng = Pcg32::new(6, 6);
        let mut load = |i: usize| if i % 91 < 25 { 8_000 } else { 1_000 } + rng.below(300) as u16;
        let mut f = Forecaster::new(600);
        (0..91 * 12).for_each(|i| f.push(load(i)));
        let rhythm = |f: &Forecaster| f.weights(40).unwrap()[RHYTHM];
        assert!(rhythm(&f) > 0.5, "{:?}", f.weights(40));
        // Narrow and right on all but a few samples next to the edges, two bursts away.
        let bands = (1..).zip(f.fan().unwrap().bands());
        let good = bands.filter(|(h, b)| within(b.outer, load(91 * 12 - 1 + h)) && b.outer.1 - b.outer.0 < 1_500);
        let good = good.count();
        assert!(good >= 40, "{good} of 60");
        // The clock stops: its expert falls silent, then the period is forgotten.
        (0..400).for_each(|_| f.push(1_000));
        assert!(f.issued.latest().unwrap().cycle.is_none());
    }

    #[test]
    fn a_cycle_is_the_median_of_the_same_moments_and_never_looks_ahead() {
        let values: Vec<u16> = (0..100).map(|i| i % 30 * 100 + i / 30).collect();
        let cycle = Cycle::new(&values, 30);
        // Sample 95 is at 5 of 30, as were 65, 35 and 5: tens for the place, units for the cycle.
        assert_eq!(cycle.expects(&values, 95), 501);
        // Sample 100 has not happened; 70, 40 and 10 have. Sample 135 repeats 75, not 105.
        assert_eq!((cycle.expects(&values, 100), cycle.expects(&values, 135)), (1_001, 1_501));
        assert_eq!(cycle.surprises.len(), 50, "over the newer half of the memory");
    }

    #[test]
    fn a_rhythm_is_seen_coming_and_a_shuffled_one_is_not() {
        // The same 90-sample rhythm twice: once in order, once without it.
        let shape = |i: u32| if i % 90 < 25 { 9_000 } else { 1_500 };
        let mut rng = Pcg32::new(5, 5);
        let (mut rhythm, mut noise) = (Forecaster::new(600), Forecaster::new(600));
        for i in 0..(90 * 9 + 60) {
            rhythm.push(shape(i));
            noise.push(shape(rng.below(90)));
        }
        assert!(rhythm.twins()[0].lag % 90 == 0 && rhythm.twins()[0].distance == 0);
        // Sixty samples into the period, the next burst starts in 31 samples and lasts 25.
        let burst = |f: &Forecaster, h: usize| f.fan().unwrap().at(h).unwrap().median > 5_000;
        let right = |f: &Forecaster| (1..=HORIZON).filter(|&h| burst(f, h) == (31..=55).contains(&h)).count();
        assert!(right(&rhythm) >= 50, "all but a few next to the edges, not {}", right(&rhythm));
        assert!(!(1..=HORIZON).any(|h| burst(&noise, h)), "three samples in four are low");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        #[test]
        fn bands_are_nested_and_the_guarantee_holds_on_any_series(
            // Runs of a level with jitter: calm, jumps and saturation all occur.
            runs in proptest::collection::vec((0u16..=FULL_SCALE, 0u16..400, 1usize..90), 1..14),
            memory in 2usize..300,
        ) {
            let mut f = Forecaster::new(memory);
            let mut rng = Pcg32::new(1, 1);
            for (level, jitter, n) in runs {
                for _ in 0..n {
                    f.push(level.saturating_add(rng.below(u32::from(jitter) + 1) as u16));
                    if let Some(fan) = f.fan() {
                        for b in fan.bands() {
                            prop_assert!(b.outer.0 <= b.inner.0 && b.inner.0 <= b.median, "{:?}", b);
                            prop_assert!(b.median <= b.inner.1 && b.inner.1 <= b.outer.1 && b.outer.1 <= FULL_SCALE);
                        }
                    }
                    check_guarantee(&f)?;
                    for h in [1, 7, HORIZON] {
                        let sum: f64 = f.weights(h).unwrap().iter().sum();
                        prop_assert!((sum - 1.0).abs() < 1e-9);
                    }
                }
            }
        }

        #[test]
        fn a_forecast_depends_only_on_what_was_remembered(
            old in proptest::collection::vec(0u16..=FULL_SCALE, 0..80),
            xs in proptest::collection::vec(0u16..=FULL_SCALE, 60..200),
        ) {
            // With equal weights and guards, samples beyond the memory change nothing:
            // compaction of the buffers must not show through.
            let mut a = Forecaster::new(20);
            let mut b = Forecaster::new(20);
            old.iter().for_each(|&x| a.push(x));
            for &x in &xs {
                a.push(x);
                b.push(x);
            }
            b.weights.clone_from(&a.weights);
            b.guards.clone_from(&a.guards);
            let issue = |f: &Forecaster| {
                f.issue(&Past { values: remembered(&f.recent, 20), twins: f.twins(), cycle: None })
            };
            prop_assert_eq!(issue(&a), issue(&b));
        }
    }
}
