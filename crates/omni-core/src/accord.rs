//! How well two series agree, and whether that is luck: their correlation at every shift in time at once.
//!
//! Two programs that both work now and then agree a little by accident, and the more slowly they change the more. No
//! formula for independent samples applies to them. But the series themselves know: moved against each other by an
//! hour, whatever they have to do with each other is gone and all the accidents are still there. So the agreement as
//! it is counts only if hardly any other shift does as well.
//!
//! One program may be a little behind the other. So what is judged is the best agreement among a few shifts around
//! zero, and it is held against the best among as many shifts around every other place. If one of those is better, the
//! chance is how often that happens. If none is, counting says no more than "rarer than one in so many", and among
//! hundreds of pairs that is too little to believe any single one. Then the tail of the others is continued: the peaks
//! above their median are taken to lie beyond it as exponentially distributed distances do (Davison and Smith, 1990),
//! and as the scale of that is itself guessed from a handful of peaks, the tail is as much fatter as such a guess
//! deserves. For series that hold only a few bursts altogether that is still too thin: whoever asks should not rest
//! on the chance alone.
//!
//! A shift leaves some of each series without a counterpart, and what is left is judged by itself. Letting the end meet
//! the beginning instead would be simpler, but it breaks the step of whatever keeps to a clock: two strangers that both
//! work once a minute would seem to agree best as they are, though they do so at every full minute.
//!
//! That takes the correlation at some `n` shifts of every pair. By the convolution theorem they cost one Fourier
//! transform together, and as they are real numbers, one transform does for two pairs. The transform (Cooley and
//! Tukey, 1965) goes from the usual order into a scrambled one and back, so nothing is ever put in order.
//!
//! ```
//! use omni_core::accord::Accords;
//!
//! let a: Vec<f64> = (0..200).map(|i| f64::from(u8::from(i % 23 < 5 || i == 40))).collect();
//! let mut b = a.clone();
//! b.rotate_right(2); // The same, two samples later.
//! let mut all = Vec::new();
//! Accords::new(&[a, b]).each(|i, j, accord| all.push((i, j, accord)));
//! assert_eq!((all[0].0, all[0].1, all[0].2.lag), (0, 1, 2));
//! ```

use crate::math::{abs, inverse_sqrt, sqrt};
use alloc::vec::Vec;

/// How two series agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accord {
    /// Their correlation as they are, from −1 to 1.
    pub now: f64,
    /// Their correlation when they agree the best, among shifts of at most [`NEARBY`], or fewer if the series are short.
    pub best: f64,
    /// How many samples the second one is behind then.
    pub lag: isize,
    /// How likely it is that two which have nothing to do with each other agree so well around some place. It behaves
    /// like a p-value if both go about their business the same way all the time.
    pub chance: f64,
}

/// How far to either side a better agreement is looked for.
pub const NEARBY: usize = 10;

/// Where less than this share of what two series do is left, they are judged as if there were so much, or a single
/// beat of each would do for perfect agreement.
const LEAST: f64 = 0.25;

/// What cannot be told apart from rounding.
const DUST: f64 = 1e-9;

/// Complex numbers, the real parts apart from the imaginary ones, so that several are worked on at a time.
#[derive(Clone, Debug)]
struct Wave {
    re: Vec<f64>,
    im: Vec<f64>,
}

/// Several series of one length, ready to be compared.
#[derive(Clone, Debug)]
pub struct Accords {
    n: usize,
    /// Half the unit circle, clockwise: in one step, in two, in four, and so on.
    circles: Vec<Wave>,
    /// The transform of each series, in the order it comes out.
    spectra: Vec<Wave>,
    /// How much of the squares of each series lies before every sample, and the end.
    before: Vec<Vec<f64>>,
}

impl Accords {
    /// Takes the series in. All count as long as the shortest; one that never changes agrees with nothing.
    #[must_use]
    pub fn new<S: AsRef<[f64]>>(series: &[S]) -> Self {
        let n = series.iter().map(|s| s.as_ref().len()).min().unwrap_or(0);
        // Twice the length, so that the end of one does not meet the beginning of the other unnoticed.
        let circles = circles((2 * n).next_power_of_two());
        let shapes: Vec<Vec<f64>> = series.iter().map(|s| shape(&s.as_ref()[..n])).collect();
        let before = shapes.iter().map(|shape| {
            let mut sum = 0.0;
            let squares = shape.iter().map(|v| {
                sum += v * v;
                sum
            });
            core::iter::once(0.0).chain(squares).collect()
        });
        let before = before.collect();
        let spectra = shapes.into_iter().map(|shape| spectrum(shape, &circles)).collect();
        Self { n, circles, spectra, before }
    }

    /// The correlation of every pair at every shift of at most half the length: `tell(i, j, shifts)`, where the middle
    /// of `shifts` is how the two agree as they are, and `s` places after it how the `i`-th agrees with what the `j`-th
    /// did `s` samples later.
    pub fn shifts(&self, mut tell: impl FnMut(usize, usize, &[f64])) {
        let (n, size) = (self.n, 1 << self.circles.len());
        if n == 0 {
            return;
        }
        let count = self.spectra.len();
        let pairs: Vec<(usize, usize)> = (0..count).flat_map(|i| (i + 1..count).map(move |j| (i, j))).collect();
        let mut work = Wave { re: alloc::vec![0.0; size], im: alloc::vec![0.0; size] };
        let half = n / 2;
        let mut out = alloc::vec![0.0; 2 * half + 1];
        for two in pairs.chunks(2) {
            work.re.fill(0.0);
            work.im.fill(0.0);
            for (which, &(i, j)) in two.iter().enumerate() {
                let (a, b) = (&self.spectra[i], &self.spectra[j]);
                let factors = a.re.iter().zip(&a.im).zip(b.re.iter().zip(&b.im));
                for ((re, im), ((ar, ai), (br, bi))) in work.re.iter_mut().zip(&mut work.im).zip(factors) {
                    // The second is held against the first as it is mirrored in time.
                    let (r, i) = (ar * br + ai * bi, ar * bi - ai * br);
                    // The second pair goes along as the imaginary part.
                    let (r, i) = if which == 0 { (r, i) } else { (-i, r) };
                    *re += r;
                    *im += i;
                }
            }
            backward(&mut work, &self.circles);
            for (part, &(i, j)) in [&work.re, &work.im].into_iter().zip(two) {
                let (earlier, later) = out.split_at_mut(half);
                later.copy_from_slice(&part[..=half]);
                earlier.copy_from_slice(&part[size - half..]);
                let (a, b) = (&self.before[i], &self.before[j]);
                for (s, slot) in later.iter_mut().enumerate() {
                    *slot = share(*slot / size as f64, a[n - s], b[n] - b[s]);
                }
                for (s, slot) in earlier.iter_mut().rev().enumerate().map(|(s, slot)| (s + 1, slot)) {
                    *slot = share(*slot / size as f64, a[n] - a[s], b[n - s]);
                }
                tell(i, j, &out);
            }
        }
    }

    /// What becomes of every pair: `tell(i, j, accord)`.
    pub fn each(&self, mut tell: impl FnMut(usize, usize, Accord)) {
        self.shifts(|i, j, shifts| {
            let half = shifts.len() / 2;
            let now = shifts[half];
            let near = reach(shifts.len());
            let mut best = (0, now);
            for s in 1..=near.min(half) {
                for (lag, c) in [(s as isize, shifts[half + s]), (-(s as isize), shifts[half - s])] {
                    if c > best.1 + DUST {
                        best = (lag, c);
                    }
                }
            }
            tell(i, j, Accord { now, best: best.1, lag: best.0, chance: chance(shifts, near) });
        });
    }
}

/// Half the unit circle in 1, 2, 4 … `size` / 2 steps. The finest step comes from halving the angle no more often than
/// `size` has digits, and a point from no more steps than that, so errors do not add up.
fn circles(size: usize) -> Vec<Wave> {
    let mut all: Vec<Wave> = Vec::new();
    // The cosine and sine of one step: half a turn to begin with.
    let mut step = (-1.0, 0.0);
    while 1 << all.len() < size {
        let finer = match all.last() {
            None => Wave { re: alloc::vec![1.0], im: alloc::vec![0.0] },
            Some(last) => {
                step = if step.0 < 0.0 {
                    (0.0, -1.0)
                } else {
                    let cos = sqrt(f64::midpoint(1.0, step.0));
                    (cos, step.1 / (2.0 * cos))
                };
                let on = |(re, im): (&f64, &f64)| (re * step.0 - im * step.1, re * step.1 + im * step.0);
                let points = last.re.iter().zip(&last.im);
                let (re, im) = points.flat_map(|p| [(*p.0, *p.1), on(p)]).unzip();
                Wave { re, im }
            }
        };
        all.push(finer);
    }
    all
}

/// How far around a place its best agreement is looked for, given so many shifts: there have to be some thirty places.
fn reach(shifts: usize) -> usize {
    (shifts / 60).clamp(1, NEARBY)
}

/// How likely it is that the agreement around a place is as good as it is around the middle of `shifts`.
fn chance(shifts: &[f64], near: usize) -> f64 {
    let (half, wide) = (shifts.len() / 2, 2 * near + 1);
    if half < near + wide {
        return 1.0;
    }
    let peak = |middle: usize| {
        let c = shifts[middle - near..=middle + near].iter().copied().fold(-1.0, f64::max);
        // Correlations are crowded near one. On this scale those of strangers are about normally distributed.
        c * inverse_sqrt((1.0 - c * c).max(1e-4))
    };
    let here = peak(half);
    // To both sides, going away. The slope of our own peak says nothing about others.
    let places = (half - near) / wide;
    let side = |sign: isize| {
        let mut last = here;
        let mut slope = true;
        let peaks = (1..=places).map(move |k| peak(half.wrapping_add_signed(sign * (k * wide) as isize)));
        peaks.filter(move |p| {
            slope = slope && *p < last;
            last = *p;
            !slope
        })
    };
    let mut others: Vec<f64> = side(-1).chain(side(1)).collect();
    let count = others.len() as f64;
    if others.is_empty() {
        return 1.0;
    }
    others.sort_unstable_by(f64::total_cmp);
    let middle = others[others.len() / 2];
    let better = others.iter().filter(|p| **p >= here - DUST).count() as f64;
    if here <= middle + DUST {
        return (better + 1.0) / (count + 1.0);
    }
    let beyond: Vec<f64> = others.iter().map(|p| p - middle).filter(|d| *d > 0.0).collect();
    let peaks = beyond.len().max(1);
    // Their mean distance is the scale. With a scale from so many the tail is a power, not yet an exponential.
    let away = (here - middle) / beyond.iter().sum::<f64>().max(DUST);
    let mut tail = peaks as f64 / count;
    for _ in 0..peaks {
        tail /= 1.0 + away;
    }
    if better > 0.0 { tail.max((better + 1.0) / (count + 1.0)) } else { tail }
}

/// A series that is brought to a mean of zero and a length of one.
fn shape(series: &[f64]) -> Vec<f64> {
    let mean = series.iter().sum::<f64>() / series.len().max(1) as f64;
    let length = sqrt(series.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>());
    // Something that is constant but for rounding has no shape. What is no number has none either.
    let still = !length.is_finite() || length <= abs(mean) * DUST;
    series.iter().map(|v| if still { 0.0 } else { (v - mean) / length }).collect()
}

/// A sum of products as a share of what it could be, given the two sums of squares.
fn share(products: f64, a: f64, b: f64) -> f64 {
    products * inverse_sqrt((a * b).max(LEAST * LEAST))
}

/// The transform of a series.
fn spectrum(mut re: Vec<f64>, circles: &[Wave]) -> Wave {
    let size = 1 << circles.len();
    re.resize(size, 0.0);
    let mut out = Wave { re, im: alloc::vec![0.0; size] };
    forward(&mut out, circles);
    out
}

/// The Fourier transform. What comes out is in the order of the reversed digits.
fn forward(wave: &mut Wave, circles: &[Wave]) {
    for circle in circles.iter().skip(1).rev() {
        let half = circle.re.len();
        for (re, im) in wave.re.chunks_exact_mut(2 * half).zip(wave.im.chunks_exact_mut(2 * half)) {
            let ((ur, vr), (ui, vi)) = (re.split_at_mut(half), im.split_at_mut(half));
            for (((ur, ui), (vr, vi)), (wr, wi)) in
                ur.iter_mut().zip(ui).zip(vr.iter_mut().zip(vi)).zip(circle.re.iter().zip(&circle.im))
            {
                let (r, i) = (*ur - *vr, *ui - *vi);
                *ur += *vr;
                *ui += *vi;
                *vr = r * wr - i * wi;
                *vi = r * wi + i * wr;
            }
        }
    }
    neighbours(wave);
}

/// The step with only one point on the circle, in which there is nothing to be turned.
fn neighbours(wave: &mut Wave) {
    for part in [&mut wave.re, &mut wave.im] {
        for two in part.chunks_exact_mut(2) {
            (two[0], two[1]) = (two[0] + two[1], two[0] - two[1]);
        }
    }
}

/// Undoes [`forward`], but for a factor of the length.
fn backward(wave: &mut Wave, circles: &[Wave]) {
    neighbours(wave);
    for circle in circles.iter().skip(1) {
        let half = circle.re.len();
        for (re, im) in wave.re.chunks_exact_mut(2 * half).zip(wave.im.chunks_exact_mut(2 * half)) {
            let ((ur, vr), (ui, vi)) = (re.split_at_mut(half), im.split_at_mut(half));
            for (((ur, ui), (vr, vi)), (wr, wi)) in
                ur.iter_mut().zip(ui).zip(vr.iter_mut().zip(vi)).zip(circle.re.iter().zip(&circle.im))
            {
                let (r, i) = (*vr * wr + *vi * wi, *vi * wr - *vr * wi);
                *vr = *ur - r;
                *vi = *ui - i;
                *ur += r;
                *ui += i;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::{Pcg32, fbm};
    use alloc::vec;
    use proptest::prelude::*;

    /// By the definition.
    fn plainly(a: &[f64], b: &[f64], shift: isize) -> f64 {
        let whole = |v: &[f64]| {
            let mean = v.iter().sum::<f64>() / v.len() as f64;
            let length = v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>().sqrt();
            v.iter().map(|x| if length < 1e-9 { 0.0 } else { (x - mean) / length }).collect::<Vec<f64>>()
        };
        let (a, b) = (whole(a), whole(b));
        let there = |t: usize| t.checked_add_signed(shift).filter(|u| *u < b.len());
        let pairs: Vec<(f64, f64)> = (0..a.len()).filter_map(|t| Some((a[t], b[there(t)?]))).collect();
        let sum = |of: fn(&(f64, f64)) -> f64| pairs.iter().map(of).sum::<f64>();
        sum(|p| p.0 * p.1) / (sum(|p| p.0 * p.0) * sum(|p| p.1 * p.1)).sqrt().max(LEAST)
    }

    proptest! {
        #[test]
        fn every_shift_is_what_the_definition_says(
            series in (1usize..90, 2usize..6).prop_flat_map(|(n, k)| vec(proptest::collection::vec(0.0f64..500.0, n), k))
        ) {
            let mut pairs = 0;
            Accords::new(&series).shifts(|i, j, shifts| {
                pairs += 1;
                let half = series[i].len() / 2;
                assert_eq!(shifts.len(), 2 * half + 1);
                for (s, c) in shifts.iter().enumerate() {
                    let shift = s as isize - half as isize;
                    let wanted = plainly(&series[i], &series[j], shift);
                    assert!((c - wanted).abs() < 1e-9, "{i} {j} moved by {shift}: {c}, not {wanted}");
                }
            });
            prop_assert_eq!(pairs, series.len() * (series.len() - 1) / 2);
        }
    }

    fn vec<S: Strategy>(one: S, k: usize) -> impl Strategy<Value = Vec<S::Value>> {
        proptest::collection::vec(one, k)
    }

    fn compare(a: &[f64], b: &[f64]) -> Accord {
        let mut found = None;
        Accords::new(&[a, b]).each(|_, _, accord| found = Some(accord));
        found.unwrap()
    }

    #[test]
    fn who_follows_whom_and_by_how_much() {
        let a: Vec<f64> = (0..500).map(|t| fbm(1, f64::from(t) / 6.0, 3)).collect();
        let mut b = a.clone();
        b.rotate_right(3);
        let late = compare(&a, &b);
        assert!(late.lag == 3 && late.best > 0.999 && late.now < late.best, "{late:?}");
        assert!(late.chance < 1e-6, "being late is no reason for doubt: {late:?}");
        assert_eq!(compare(&b, &a).lag, -3);
        let same = compare(&a, &a);
        assert!(same.lag == 0 && same.now > 0.999 && same.chance < 1e-6, "{same:?}");
    }

    #[test]
    fn slow_strangers_are_no_friends() {
        // They swing so slowly that a third of the pairs correlate by more than 0.3, and it means nothing.
        let mut rng = Pcg32::new(7, 7);
        let (mut high, mut lucky) = (0, 0);
        for _ in 0..200 {
            let [a, b] = [rng.next_u64(), rng.next_u64()]
                .map(|seed| (0..600).map(|t| fbm(seed, f64::from(t) / 50.0, 2)).collect::<Vec<f64>>());
            let accord = compare(&a, &b);
            high += usize::from(accord.now.abs() > 0.3);
            lucky += usize::from(accord.chance <= 0.05);
        }
        assert!(high > 40, "{high} of 200 look alike");
        assert!((2..=22).contains(&lucky), "{lucky} of 200 at a chance of one in twenty");
    }

    #[test]
    fn slow_friends_are_not_held_against_themselves() {
        // The better part of a minute after such a pair agrees the best it still agrees well. That is no other luck.
        let mut rng = Pcg32::new(7, 7);
        let mut chances: Vec<f64> = (0..15)
            .map(|_| {
                let seed = rng.next_u64();
                let slow: Vec<f64> = (0..900).map(|t| fbm(seed, f64::from(t) / 60.0, 2)).collect();
                let other: Vec<f64> = slow.iter().map(|v| v + 0.25 * rng.next_f64()).collect();
                compare(&slow, &other).chance
            })
            .collect();
        chances.sort_by(f64::total_cmp);
        assert!(chances[7] < 1e-4, "{chances:?}");
    }

    #[test]
    fn the_same_clock_is_a_coincidence_at_every_turn() {
        // Whether the turns fill the time or not.
        for n in [900, 930, 1_000] {
            let mut rng = Pcg32::new(1, 1);
            let mut clock = || -> Vec<f64> {
                (0..n).map(|t| if t % 60 < 9 { 60.0 + 40.0 * rng.next_f64() } else { 0.0 }).collect()
            };
            let accord = compare(&clock(), &clock());
            assert!(accord.now > 0.9 && accord.chance > 0.05, "{n}: {accord:?}");
        }
    }

    #[test]
    fn a_chance_is_about_as_rare_as_it_says() {
        // Strangers of every temper: noise, slow and quick swings, rare bursts, clocks.
        let mut rng = Pcg32::new(11, 3);
        let mut chances = Vec::new();
        for round in 0..12 {
            let n = [105, 300, 600, 900][round % 4];
            let series: Vec<Vec<f64>> = (0..26)
                .map(|i| {
                    let (seed, slow) = (rng.next_u64(), 1.0 + 30.0 * rng.next_f64());
                    let mut own = Pcg32::new(seed, 1);
                    let (mut left, phase) = (0, (own.next_f64() * 60.0) as usize);
                    let value = |t: usize| match i % 4 {
                        0 => own.next_f64(),
                        1 => fbm(seed, t as f64 / slow, 3),
                        2 => {
                            left = if own.next_f64() < 0.03 { 8 } else { left - i32::from(left > 0) };
                            f64::from(left > 0) * own.next_f64()
                        }
                        _ => f64::from((t + phase) % 60 < 7) + 0.2 * own.next_f64(),
                    };
                    (0..n).map(value).collect()
                })
                .collect();
            Accords::new(&series).each(|_, _, accord| chances.push(accord.chance));
        }
        let share = |most: f64| chances.iter().filter(|c| **c <= most).count() as f64 / chances.len() as f64;
        let shares = [0.1, 0.01, 0.001, 0.0001].map(share);
        // Never more often than it says, and not so much more rarely that nothing would ever be believed.
        let fair = (0.01..0.1).contains(&shares[0]) && shares[1] < 0.01 && shares[2] < 0.001 && shares[3] < 0.0005;
        assert!(fair, "of {} pairs: {shares:?}", chances.len());
    }

    #[test]
    fn what_never_changes_agrees_with_nothing() {
        let a: Vec<f64> = (0..40).map(f64::from).collect();
        for still in [vec![0.0; 40], vec![0.1; 40], vec![f64::NAN; 40], vec![f64::INFINITY; 40]] {
            let accord = compare(&a, &still);
            assert_eq!((accord.now, accord.chance, accord.lag), (0.0, 1.0, 0), "{still:?}");
        }
        Accords::new(&[vec![], vec![]]).each(|_, _, _| panic!("there is nothing to say"));
        Accords::new::<Vec<f64>>(&[]).each(|_, _, _| panic!("there is nobody"));
        assert_eq!(compare(&[1.0], &[2.0]).chance, 1.0);
    }
}
