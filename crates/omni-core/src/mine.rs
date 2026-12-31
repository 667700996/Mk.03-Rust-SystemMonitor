//! What a law that nobody wrote needs: two groups in one series, the wait for the next time, how much of an
//! agreement is luck, and how much room a limit has to leave for what has not been seen yet.
//!
//! None of it knows what the numbers are. A monitor that proposes laws of its own puts the four together:
//!
//! 1. [`split`] finds the level that tells *at work* from *at rest*.
//! 2. [`waits`] turns two such series into one number per sample: how long until the other one is at work.
//! 3. [`luck`] moves one series against the other in time. An agreement that survives most shifts is none.
//!    [`discoveries`] keeps the share of flukes low when hundreds of pairs were tried (Benjamini and
//!    Hochberg, 1995).
//! 4. [`room`] learns from laws written on one half of the past and tried on the other how much room to leave,
//!    so that nine in ten of them would have stood: the quantile of conformal prediction (Vovk, Gammerman and
//!    Shafer, 2005), over laws instead of over samples. Its promise for the next law is only as good as the likeness
//!    of that law to those it learnt from.

use crate::math::floor;
use alloc::vec::Vec;
use core::ops::Range;

/// A level that parts a series into two groups.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    /// The highest value of the lower group.
    pub below: f64,
    /// The lowest value of the upper group.
    pub above: f64,
    /// How much of the variance the two groups explain, from 0 to 1. A straight ramp has 0.75, a bell curve 0.64.
    pub share: f64,
}

/// The division of `values`, and of `zeros` more that are zero, into two groups with the least variance within them.
/// Sorts the values. `None` if there is only one value, or if one of them is not a number or below zero.
///
/// ```
/// use omni_core::mine::split;
///
/// let s = split(&mut [5.0, 100.0, 110.0, 4.0, 90.0], 3).unwrap();
/// assert_eq!((s.below, s.above), (5.0, 90.0));
/// ```
#[must_use]
pub fn split(values: &mut [f64], zeros: usize) -> Option<Split> {
    if values.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return None;
    }
    values.sort_unstable_by(f64::total_cmp);
    let count = (values.len() + zeros) as f64;
    let sum: f64 = values.iter().sum();
    let mean = sum / count;
    let spread: f64 = values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() + zeros as f64 * mean * mean;
    if spread.is_nan() || spread <= 0.0 {
        return None;
    }
    // Between the groups lies n₁·n₂/n · (m₁ − m₂)², which is all of the spread that is not within them.
    let mut best: Option<(f64, f64, f64)> = None;
    let (mut n, mut lower, mut last) = (zeros as f64, 0.0, 0.0);
    for &v in values.iter() {
        if n > 0.0 && v > last {
            let apart = lower / n - (sum - lower) / (count - n);
            let between = n * (count - n) / count * apart * apart;
            if best.is_none_or(|b| between > b.0) {
                best = Some((between, last, v));
            }
        }
        (n, lower, last) = (n + 1.0, lower + v, v);
    }
    best.map(|(between, below, above)| Split { below, above, share: (between / spread).min(1.0) })
}

/// The unbroken runs of `true`.
#[must_use]
pub fn runs(on: &[bool]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, _) in on.iter().enumerate().filter(|(_, on)| **on) {
        match out.last_mut() {
            Some(last) if last.end == i => last.end += 1,
            _ => out.push(Range { start: i, end: i + 1 }),
        }
    }
    out
}

/// How many samples each one has to wait until `on`, itself included; `u32::MAX` if that never comes.
#[must_use]
pub fn waits(on: &[bool]) -> Vec<u32> {
    let mut out = alloc::vec![u32::MAX; on.len()];
    let mut wait = u32::MAX;
    for (slot, on) in out.iter_mut().zip(on).rev() {
        wait = if *on { 0 } else { wait.saturating_add(1) };
        *slot = wait;
    }
    out
}

/// The longest wait of any sample in `runs` if `waits` are moved against them by `shift` samples, the last of which is
/// followed by the first. Gives up at the first one above `limit` and returns that.
#[must_use]
pub fn longest(runs: &[Range<usize>], waits: &[u32], shift: usize, limit: u32) -> u32 {
    let n = waits.len();
    let wait = |i: usize| match waits[i % n] {
        // The wait at the end of the series goes on at its beginning.
        u32::MAX => waits[0].saturating_add((n - i % n) as u32),
        wait => wait,
    };
    let mut most = 0;
    for run in runs {
        let mut i = run.start;
        while i < run.end {
            let w = wait(i + shift);
            most = most.max(w);
            if w > limit {
                return w;
            }
            // Until that work begins every wait is shorter.
            i += w as usize + 1;
        }
    }
    most
}

/// How often the longest wait of the samples in `runs` would be `most` or less if `waits` were moved against them in
/// time: over every shift, the true position among them, so that the answer is never zero. It is a p-value for two
/// series that go about their business the same way all the time: if they have nothing to do with each other, it is
/// `p` or less no more often than in a share of `p` of all cases, also if both keep to a clock. Two that were merely
/// both at work in the same hour of the day look like friends to it.
///
/// Gives up once `enough` shifts keep up, and says 1.
#[must_use]
pub fn luck(runs: &[Range<usize>], waits: &[u32], most: u32, enough: usize) -> f64 {
    let n = waits.len();
    if n == 0 {
        return 1.0;
    }
    // Where the wait is too long. A shift fails if it brings one of these places into one of the runs.
    let long: Vec<bool> = (0..n).map(|i| longest(&[Range { start: 0, end: 1 }], waits, i, most) > most).collect();
    let long = self::runs(&long);
    let kept = if long.len() * runs.len() <= 2 * n {
        // Few enough to mark all shifts at which any two of them meet: where that begins, and where it ends.
        let mut marks = alloc::vec![0i32; n + 1];
        for run in runs.iter().filter(|r| !r.is_empty()) {
            for long in &long {
                let (from, shifts) = ((long.start + n + 1 - run.end) % n, (run.len() + long.len() - 1).min(n));
                marks[from] += 1;
                marks[(from + shifts).min(n)] -= 1;
                if from + shifts > n {
                    marks[0] += 1;
                    marks[from + shifts - n] -= 1;
                }
            }
        }
        let mut meetings = 0;
        let free = marks[..n].iter().filter(|mark| {
            meetings += **mark;
            meetings == 0
        });
        free.count()
    } else {
        // So many of them that most shifts fail at the first ones.
        (0..n).filter(|shift| longest(runs, waits, *shift, most) <= most).take(enough).count()
    };
    if kept >= enough { 1.0 } else { kept.max(1) as f64 / n as f64 }
}

/// Which of the `chances` (p-values) can be called discoveries if a share of `flukes` among them is bearable: the
/// procedure of Benjamini and Hochberg. Returns the largest chance that passes.
#[must_use]
pub fn discoveries(chances: &[f64], flukes: f64) -> f64 {
    let mut sorted = chances.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    let of = sorted.len() as f64;
    let passes = |(i, p): (usize, &f64)| (*p <= flukes * (i + 1) as f64 / of).then_some(*p);
    sorted.iter().enumerate().rev().find_map(passes).unwrap_or(-1.0)
}

/// What a limit has to allow, in units of the distance between the usual and the most extreme value seen, so that a
/// share of `keep` of all laws will stand. `needs` says what each of them would have needed when it was tried on
/// samples it was not written from. Sorts them.
///
/// If the next law is one like these, its need is as likely to take any place among them as any other. So it is no
/// larger than the ⌈(n + 1)·keep⌉-th of n with a probability of `keep`. With too few of them the largest has to do,
/// for which that is n in n + 1. Never less than 1, or a limit would be broken by the very past it is drawn from.
#[must_use]
pub fn room(needs: &mut [f64], keep: f64) -> f64 {
    needs.sort_unstable_by(f64::total_cmp);
    let place = -floor(-((needs.len() + 1) as f64 * keep)) as usize;
    needs.get(place.clamp(1, needs.len().max(1)) - 1).copied().unwrap_or(1.0).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Pcg32;
    use proptest::prelude::*;

    /// By the definition: the largest wait of any sample in a run.
    fn by_hand(runs: &[Range<usize>], on: &[bool], shift: usize) -> u32 {
        let n = on.len();
        let wait = |i: usize| (0..n).find(|k| on[(i + k) % n]).map_or(u32::MAX, |k| k as u32);
        runs.iter().flat_map(Clone::clone).map(|i| wait(i + shift)).max().unwrap_or(0)
    }

    proptest! {
        #[test]
        fn no_level_parts_a_series_better(values in prop::collection::vec(0u8..40, 1..40), zeros in 0usize..10) {
            let mut sorted: Vec<f64> = values.iter().map(|v| f64::from(*v)).collect();
            let all: Vec<f64> = sorted.iter().copied().chain(core::iter::repeat_n(0.0, zeros)).collect();
            let within = |part: &[f64]| {
                let mean = part.iter().sum::<f64>() / part.len().max(1) as f64;
                part.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>()
            };
            let cost = |level: f64| {
                let (a, b): (Vec<f64>, Vec<f64>) = all.iter().partition(|v| **v < level);
                (!a.is_empty() && !b.is_empty()).then(|| within(&a) + within(&b))
            };
            let best = (0..=40).filter_map(|level| cost(f64::from(level))).min_by(f64::total_cmp);
            let found = split(&mut sorted, zeros);
            prop_assert_eq!(found.is_some(), best.is_some());
            if let (Some(found), Some(best)) = (found, best) {
                prop_assert!(found.below < found.above);
                let cost = cost(found.above).unwrap();
                prop_assert!(cost - best < 1e-6, "{} against {}", cost, best);
                prop_assert!((found.share - (1.0 - cost / within(&all))).abs() < 1e-9);
            }
        }

        #[test]
        fn luck_counts_the_shifts_that_would_do(
            a in prop::collection::vec(prop::bool::weighted(0.3), 1..60),
            seed in any::<u64>(),
        ) {
            let mut rng = Pcg32::new(seed, 1);
            let b: Vec<bool> = a.iter().map(|_| rng.below(4) == 0).collect();
            let runs = runs(&a);
            prop_assert_eq!(runs.iter().map(ExactSizeIterator::len).sum::<usize>(), a.iter().filter(|on| **on).count());
            let true_one = by_hand(&runs, &b, 0);
            prop_assert_eq!(longest(&runs, &waits(&b), 0, u32::MAX), true_one);
            let kept = (0..a.len()).filter(|shift| by_hand(&runs, &b, *shift) <= true_one).count();
            let share = luck(&runs, &waits(&b), true_one, usize::MAX);
            prop_assert!((share - kept as f64 / a.len() as f64).abs() < 1e-12, "{} against {}", share, kept);
            let hasty = luck(&runs, &waits(&b), true_one, 3);
            prop_assert_eq!(hasty, if kept < 3 { share } else { 1.0 });
            // A bar that the true position itself does not clear.
            let bar = true_one.saturating_sub(1);
            let kept = (0..a.len()).filter(|shift| by_hand(&runs, &b, *shift) <= bar).count().max(1);
            let share = luck(&runs, &waits(&b), bar, usize::MAX);
            prop_assert!((share - kept as f64 / a.len() as f64).abs() < 1e-12, "{} against {}", share, kept);
        }
    }

    #[test]
    fn a_wait_ends_with_the_next_work() {
        assert_eq!(waits(&[false, false, true, true, false]), [2, 1, 0, 0, u32::MAX]);
        assert!(waits(&[]).is_empty());
    }

    #[test]
    fn strangers_agree_no_more_often_than_luck_allows() {
        // Two programs that never heard of each other, a thousand times: a chance of 5% comes up in 5% of them.
        let mut rng = Pcg32::new(11, 3);
        let mut lucky = 0;
        for _ in 0..1_000 {
            let mut series = |busy: u32, idle: u32| {
                let mut on = Vec::new();
                while on.len() < 300 {
                    let n = 1 + rng.below(idle) as usize;
                    on.extend(core::iter::repeat_n(false, n));
                    let n = 1 + rng.below(busy) as usize;
                    on.extend(core::iter::repeat_n(true, n));
                }
                on.truncate(300);
                on
            };
            let (a, b) = (series(6, 70), series(9, 25));
            let runs = runs(&a);
            lucky += usize::from(luck(&runs, &waits(&b), by_hand(&runs, &b, 0), usize::MAX) <= 0.05);
        }
        assert!((20..=62).contains(&lucky), "{lucky} of 1000");
    }

    #[test]
    fn a_few_discoveries_stand_out() {
        // The third passes on its own (0.03 ≤ 0.1·3/5), and takes along what is smaller.
        assert_eq!(discoveries(&[0.9, 0.05, 0.001, 0.03, 0.4], 0.1), 0.05);
        assert_eq!(discoveries(&[0.9, 0.3, 0.2], 0.1), -1.0);
        assert_eq!(discoveries(&[], 0.1), -1.0);
    }

    #[test]
    fn nine_in_ten_stand() {
        // Whatever the needs look like, the limit learnt from 19 holds for the 20th nine times in ten.
        let mut rng = Pcg32::new(5, 9);
        let mut stood = 0;
        for _ in 0..4_000 {
            let mut needs: Vec<f64> = (0..20).map(|_| 1.0 + 1.0 / (0.01 + f64::from(rng.below(1_000)) / 1e3)).collect();
            let next = needs.pop().unwrap();
            stood += usize::from(next <= room(&mut needs, 0.9));
        }
        assert!((3_500..=3_720).contains(&stood), "{stood} of 4000");
        assert_eq!(room(&mut [], 0.9), 1.0);
        assert_eq!(room(&mut [0.2, 0.4], 0.9), 1.0);
        assert_eq!(room(&mut [0.2, 3.0], 0.9), 3.0);
    }
}
