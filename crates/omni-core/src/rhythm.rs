//! Finding the period of a load that repeats itself.
//!
//! A backup every five minutes, a build every seventy-five seconds: if a series has
//! a period `p`, it differs little from itself `p` samples ago. [`Rhythm`] keeps, for
//! every lag, the sum of squared differences between the newest samples and those one
//! lag before them. Like the distances of [`AnalogSearch`](crate::AnalogSearch) the
//! sums are integers that gain one term and lose one term per sample, so they are
//! exact and cost O(1) per lag. The difference is the length: a twin is a likeness of
//! forty samples, a period has to hold for half the memory.

use alloc::vec::Vec;

/// Shortest period looked for. Anything faster is texture, not rhythm.
pub const SHORTEST: usize = 20;
/// Longest period looked for.
pub const LONGEST: usize = 300;
/// A lag needs this many pairs of samples, and as many as it is long.
const MIN_PAIRS: usize = 40;
/// How many times better than the average lag a period has to be.
const CLEARLY: f64 = 5.0;
/// Mean squared difference that is noise in any case: 1 % of CPU, in hundredths.
const NOISE: f64 = 1e4;

/// Tells the period of a series from its own past.
///
/// ```
/// use omni_core::Rhythm;
///
/// // Busy for ten samples in every thirty-five.
/// let load: Vec<u16> = (0..200).map(|i| if i % 35 < 10 { 9_000 } else { 1_000 }).collect();
/// let mut rhythm = Rhythm::new(600);
/// for seen in 1..=load.len() {
///     rhythm.push(&load[..seen]);
/// }
/// assert_eq!(rhythm.period(load.len()), Some(35));
/// ```
#[derive(Clone, Debug)]
pub struct Rhythm {
    window: usize,
    /// Sum of squared differences per lag, from one up.
    sums: Vec<u64>,
}

impl Rhythm {
    /// Looks at the last `memory` samples: half of them are compared with earlier
    /// ones, so the longest period is the other half.
    #[must_use]
    pub fn new(memory: usize) -> Self {
        let window = memory / 2;
        let longest = window.min(LONGEST);
        Self { window, sums: alloc::vec![0; longest] }
    }

    /// Takes in the last of `values`, which holds the whole memory or everything so far.
    pub fn push(&mut self, values: &[u16]) {
        let Some(t) = values.len().checked_sub(1) else { return };
        let square = |t: usize, lag: usize| u64::from(values[t].abs_diff(values[t - lag])).pow(2);
        for (lag, sum) in (1..=t).zip(&mut self.sums) {
            *sum += square(t, lag);
            if let Some(old) = t.checked_sub(self.window).filter(|&old| old >= lag) {
                *sum -= square(old, lag);
            }
        }
    }

    /// Mean squared difference at `lag` after `seen` samples.
    fn difference(&self, lag: usize, seen: usize) -> Option<f64> {
        let pairs = seen.checked_sub(lag)?.min(self.window);
        let sum = *self.sums.get(lag.checked_sub(1)?)?;
        (pairs >= lag.min(self.window).max(MIN_PAIRS)).then(|| sum as f64 / pairs as f64)
    }

    /// The period after `seen` samples, if there is one: the shortest lag that is
    /// nearly as good as the best, which must be five times better than the average.
    ///
    /// Any slow curve resembles itself a moment ago. So lags count only once the
    /// difference has been average: a period is a return, not a lingering.
    #[must_use]
    pub fn period(&self, seen: usize) -> Option<usize> {
        let differences = (1..).map_while(|lag| Some((lag, self.difference(lag, seen)?)));
        let (sum, n) = differences.clone().fold((0.0, 0.0), |(sum, n), (_, d)| (sum + d, n + 1.0));
        let mut returns = differences.skip_while(|&(_, d)| d * n < sum).skip_while(|&(lag, _)| lag < SHORTEST);
        let best = returns.clone().map(|(_, d)| d).fold(f64::INFINITY, |best, d| if d < best { d } else { best });
        if best * CLEARLY * n >= sum {
            return None;
        }
        // Multiples of the period are as good as the period, give or take the noise.
        let start = returns.find(|&(_, d)| d <= best * 1.2 + NOISE)?.0;
        // Walk down to the bottom of this valley.
        let at = |lag| self.difference(lag, seen).unwrap_or(f64::INFINITY);
        (start..=LONGEST).find(|&lag| at(lag + 1) >= at(lag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Pcg32;
    use proptest::prelude::*;

    /// Feeds `xs` the way a forecaster does, from a buffer that forgets the old.
    fn fed(xs: &[u16], memory: usize) -> Rhythm {
        let mut rhythm = Rhythm::new(memory);
        let mut recent = Vec::new();
        for &x in xs {
            if recent.len() >= 2 * memory {
                recent.drain(..recent.len() - memory);
            }
            recent.push(x);
            rhythm.push(&recent);
        }
        rhythm
    }

    /// A burst of a quarter of every `period` samples, with noise of a few percent.
    fn bursts(n: usize, period: usize, rng: &mut Pcg32) -> Vec<u16> {
        let level = |i: usize| if i % period < period / 4 { 8_000 } else { 1_000 };
        (0..n).map(|i| level(i) + rng.below(600) as u16).collect()
    }

    #[test]
    fn every_period_in_range_is_found_and_not_one_of_its_multiples() {
        let mut rng = Pcg32::new(3, 3);
        for period in [SHORTEST, 33, 75, 130, 200, LONGEST] {
            let xs = bursts(900, period, &mut rng);
            assert_eq!(fed(&xs, 600).period(900), Some(period));
        }
        // Too fast and too slow for it.
        assert_eq!(fed(&bursts(900, 450, &mut rng), 600).period(900), None);
        assert_eq!(fed(&bursts(900, 75, &mut rng), 38).period(900), None, "a memory of 38 holds no pair");
    }

    #[test]
    fn noise_steps_and_silence_have_no_period() {
        let mut rng = Pcg32::new(4, 4);
        let noise: Vec<u16> = (0..700).map(|_| rng.below(10_000) as u16).collect();
        let step: Vec<u16> = (0..700).map(|i| if i < 350 { 1_000 } else { 8_000 }).collect();
        // The same bursts, twenty to eighty samples apart at random.
        let (mut loose, mut busy) = (Vec::new(), 0);
        while loose.len() < 700 {
            loose.extend([9_000; 15]);
            loose.resize(loose.len() + 20 + rng.below(61) as usize, 1_000);
            busy += 1;
        }
        assert!(busy > 8);
        for xs in [noise, step, alloc::vec![4_200; 700], loose] {
            assert_eq!(fed(&xs, 600).period(xs.len()), None);
        }
    }

    proptest! {
        #[test]
        fn differences_equal_their_definition(
            xs in proptest::collection::vec(0u16..=10_000, 1..260),
            memory in 2usize..120,
        ) {
            let rhythm = fed(&xs, memory);
            let (n, window) = (xs.len(), memory / 2);
            for lag in 1..=window {
                let pairs = window.min(n.saturating_sub(lag));
                let newest = n - pairs..n;
                let sum: u64 = newest.map(|t| u64::from(xs[t].abs_diff(xs[t - lag])).pow(2)).sum();
                prop_assert_eq!(rhythm.sums[lag - 1], sum, "lag {}", lag);
            }
        }
    }
}
