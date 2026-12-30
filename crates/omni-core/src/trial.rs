//! What a paired, randomised trial shows, exactly.
//!
//! In every pair one half has the treatment and the other has not, and a coin
//! decides which comes first. If the treatment does nothing, the coin alone
//! decided the sign of every difference, so all `2^pairs` patterns of signs were
//! equally likely, whatever else the machine was busy with. Counting the
//! patterns that would look at least as convincing as the one seen gives a
//! probability that rests on the coins and on nothing about the data[^fisher].
//!
//! Many outcomes are judged at once. Every pattern of signs is applied to all of
//! them together and only the most convincing outcome counts, so the
//! chance of *any* false discovery is held, however they depend on each other
//! (the max-T method[^maxt]).
//!
//! [^fisher]: R. A. Fisher, *The Design of Experiments*, 1935, chapter III.
//! [^maxt]: P. H. Westfall and S. S. Young, *Resampling-Based Multiple Testing*, 1993.
//!
//! ```
//! use omni_core::trial::judge;
//!
//! // Two outcomes over eight pairs: one moves by about 5, one wavers.
//! let moved = vec![5.1, 4.7, 5.3, 4.9, 5.0, 5.2, 4.8, 5.4];
//! let wavers = vec![0.3, -0.4, 0.1, -0.2, 0.5, -0.1, -0.3, 0.2];
//! let found = judge(&[moved, wavers], 0.05);
//! assert_eq!(found[0].p, 2.0 / 256.0);
//! assert!(found[0].low > 4.7 && found[0].high < 5.3);
//! assert!(found[1].p > 0.5);
//! ```

use crate::math;
use alloc::vec;
use alloc::vec::Vec;

/// The most pairs a trial can have: every pattern of signs is looked at.
pub const MOST_PAIRS: usize = 16;

/// What the treatment did to one outcome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effect {
    /// The mean difference.
    pub mean: f64,
    /// A steady effect lies between here…
    pub low: f64,
    /// …and here, but for the share of misses allowed.
    pub high: f64,
    /// The chance that coins alone make any of the outcomes look this convincing.
    pub p: f64,
}

/// How convincing differences are that sum up to `sum`: their sum over the root of the sum
/// of their squares, which no pattern of signs changes.
fn weight(sum: f64, norm: f64) -> f64 {
    if norm > 0.0 { sum.abs() / norm } else { 0.0 }
}

/// Judges the differences of every outcome, pair by pair, with and without the treatment.
/// Each interval misses a steady effect in at most `miss` of all trials; with too few pairs to
/// promise that, it is infinite.
///
/// # Panics
///
/// Panics if the outcomes differ in their number of pairs, or have more than [`MOST_PAIRS`].
#[must_use]
pub fn judge(outcomes: &[Vec<f64>], miss: f64) -> Vec<Effect> {
    let pairs = outcomes.first().map_or(0, Vec::len);
    assert!(pairs <= MOST_PAIRS && outcomes.iter().all(|d| d.len() == pairs), "every outcome has the same few pairs");
    if pairs == 0 {
        let unknown = Effect { mean: 0.0, low: f64::NEG_INFINITY, high: f64::INFINITY, p: 1.0 };
        return vec![unknown; outcomes.len()];
    }
    let norms: Vec<f64> = outcomes.iter().map(|d| math::sqrt(d.iter().map(|v| v * v).sum())).collect();
    // A pattern and its opposite are as convincing: the last sign can stay as it is.
    let patterns = 1usize << (pairs - 1);
    let mut most = vec![0.0f64; patterns];
    for (d, norm) in outcomes.iter().zip(&norms) {
        for (pattern, most) in most.iter_mut().enumerate() {
            let signed = d.iter().enumerate().map(|(i, v)| if pattern >> i & 1 == 1 { -v } else { *v });
            *most = most.max(weight(signed.sum(), *norm));
        }
    }
    let judged = outcomes.iter().zip(&norms).map(|(d, norm)| {
        let sum: f64 = d.iter().sum();
        // Ties count against the discovery, also those that rounding has parted.
        let seen = weight(sum, *norm) - 1e-9;
        let p = most.iter().filter(|m| **m >= seen).count() as f64 / patterns as f64;
        let (low, high) = interval(d, miss);
        Effect { mean: sum / pairs as f64, low, high, p }
    });
    judged.collect()
}

/// The means of all groups of differences part the line into `2^pairs` intervals, and a steady
/// effect is as likely to lie in one as in any other[^hartigan]; so leaving out as many at
/// either end as `miss` allows is exact.
///
/// [^hartigan]: J. A. Hartigan, *Using Subsample Values as Typical Values*, JASA 64, 1969.
fn interval(d: &[f64], miss: f64) -> (f64, f64) {
    let groups = 1usize << d.len();
    let out = (miss / 2.0 * groups as f64) as usize;
    if out == 0 {
        return (f64::NEG_INFINITY, f64::INFINITY);
    }
    let mut sums = vec![0.0f64; groups];
    let mut means: Vec<f64> = (1..groups)
        .map(|group| {
            sums[group] = sums[group & (group - 1)] + d[group.trailing_zeros() as usize];
            sums[group] / f64::from(group.count_ones())
        })
        .collect();
    means.sort_unstable_by(f64::total_cmp);
    (means[out - 1], means[means.len() - out])
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const PAIRS: usize = 6;

    /// Every trial the coins could have made of the same `weather`: what the two halves
    /// of each pair would have differed by anyway, and an effect on top.
    fn every_trial(weather: &[Vec<f64>], effects: &[f64]) -> impl Iterator<Item = Vec<Effect>> {
        (0..1u32 << PAIRS).map(move |coins| {
            let seen = weather.iter().zip(effects).map(|(w, effect)| {
                w.iter().enumerate().map(|(i, v)| effect + if coins >> i & 1 == 1 { -v } else { *v }).collect()
            });
            judge(&seen.collect::<Vec<Vec<f64>>>(), 0.1)
        })
    }

    fn weather() -> impl Strategy<Value = Vec<Vec<f64>>> {
        let value = prop_oneof![Just(0.0), -1.0..1.0, -100.0..100.0, Just(3.0)];
        prop::collection::vec(prop::collection::vec(value, PAIRS), 1..6)
    }

    proptest! {
        /// Over all throws of the coins, an outcome that nothing happened to is
        /// called a discovery no more often than promised, whatever the weather and
        /// whatever happened to the others.
        #[test]
        fn false_discoveries_are_as_rare_as_promised(
            weather in weather(),
            effects in prop::collection::vec(prop_oneof![Just(0.0), -50.0..50.0], 6),
            level in 1usize..12,
        ) {
            let level = level as f64 / 32.0;
            let fooled = every_trial(&weather, &effects)
                .filter(|found| found.iter().zip(&effects).any(|(e, effect)| *effect == 0.0 && e.p <= level))
                .count();
            prop_assert!(fooled as f64 <= level * 64.0, "{fooled} of 64 at {level}");
        }

        /// Over all throws of the coins, the interval misses a steady effect no more often than promised.
        #[test]
        fn intervals_miss_as_rarely_as_promised(
            weather in weather(),
            effects in prop::collection::vec(-50.0..50.0f64, 6),
        ) {
            for (i, effect) in effects.iter().enumerate().take(weather.len()) {
                let missed = every_trial(&weather, &effects)
                    .filter(|found| *effect < found[i].low - 1e-9 || *effect > found[i].high + 1e-9)
                    .count();
                prop_assert!(missed <= 6, "{missed} of 64");
            }
        }
    }

    #[test]
    fn the_promises_are_not_kept_by_silence() {
        // Weather without ties: the counts are met, not merely respected.
        let weather = vec![vec![1.0, 2.0, 4.0, 8.0, 16.0, 32.0]];
        let trials: Vec<_> = every_trial(&weather, &[0.0]).collect();
        assert_eq!(trials.iter().filter(|found| found[0].p <= 0.25).count(), 16);
        assert_eq!(trials.iter().filter(|found| found[0].low > 0.0 || found[0].high < 0.0).count(), 6);
    }

    #[test]
    fn a_steady_effect_is_found_and_measured() {
        let d = [vec![4.0; 10], vec![0.0; 10]];
        let found = judge(&d, 0.05);
        assert_eq!(found[0], Effect { mean: 4.0, low: 4.0, high: 4.0, p: 2.0 / 1024.0 });
        assert_eq!((found[1].mean, found[1].p), (0.0, 1.0));
    }

    #[test]
    fn too_few_pairs_promise_nothing() {
        let found = judge(&[vec![5.0, 5.0]], 0.05);
        assert_eq!((found[0].low, found[0].high, found[0].p), (f64::NEG_INFINITY, f64::INFINITY, 0.5));
        assert_eq!(judge(&[vec![]], 0.05)[0].p, 1.0);
        assert!(judge(&[], 0.05).is_empty());
    }
}
