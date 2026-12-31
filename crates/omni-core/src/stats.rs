//! Online moments.
//!
//! * [`Welford`] — exact running mean / variance over *all* observations,
//!   numerically stable (no catastrophic cancellation from `Σx² − (Σx)²/n`),
//!   and mergeable across shards with the formula of Chan, Golub and `LeVeque`.
//! * [`Ewma`] / [`EwmStats`] — exponentially weighted mean (and variance),
//!   which forget the past at a configurable rate. This is what lets the
//!   anomaly detector adapt to a machine whose "normal" load drifts.

use crate::math;

/// Welford's numerically stable online mean and variance.
///
/// ```
/// use omni_core::Welford;
///
/// let mut w = Welford::new();
/// for x in [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0] {
///     w.push(x);
/// }
/// assert_eq!(w.mean(), Some(5.0));
/// assert_eq!(w.population_std_dev(), Some(2.0));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Welford {
    n: u64,
    mean: f64,
    m2: f64,
    min: f64,
    max: f64,
}

impl Welford {
    /// An accumulator with no observations.
    #[must_use]
    pub const fn new() -> Self {
        Self { n: 0, mean: 0.0, m2: 0.0, min: f64::INFINITY, max: f64::NEG_INFINITY }
    }

    /// Observes one value. NaN is ignored.
    pub fn push(&mut self, x: f64) {
        if x.is_nan() {
            return;
        }
        self.n += 1;
        let delta = x - self.mean;
        self.mean += delta / self.n as f64;
        self.m2 += delta * (x - self.mean);
        self.min = self.min.min(x);
        self.max = self.max.max(x);
    }

    /// Combines two accumulators as if every observation had been pushed into one
    /// (Chan et al., 1979).
    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        if self.n == 0 {
            return other;
        }
        if other.n == 0 {
            return self;
        }
        let n = self.n + other.n;
        let (na, nb, nf) = (self.n as f64, other.n as f64, n as f64);
        let delta = other.mean - self.mean;
        Self {
            n,
            mean: self.mean + delta * nb / nf,
            m2: self.m2 + other.m2 + delta * delta * na * nb / nf,
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Number of observations.
    #[must_use]
    pub const fn count(&self) -> u64 {
        self.n
    }

    /// Arithmetic mean.
    #[must_use]
    pub fn mean(&self) -> Option<f64> {
        (self.n > 0).then_some(self.mean)
    }

    /// Unbiased sample variance (n − 1 denominator).
    #[must_use]
    pub fn sample_variance(&self) -> Option<f64> {
        (self.n > 1).then(|| self.m2 / (self.n - 1) as f64)
    }

    /// Population variance (n denominator).
    #[must_use]
    pub fn population_variance(&self) -> Option<f64> {
        (self.n > 0).then_some(self.m2 / self.n as f64)
    }

    /// Square root of [`sample_variance`](Self::sample_variance).
    #[must_use]
    pub fn sample_std_dev(&self) -> Option<f64> {
        self.sample_variance().map(math::sqrt)
    }

    /// Square root of [`population_variance`](Self::population_variance).
    #[must_use]
    pub fn population_std_dev(&self) -> Option<f64> {
        self.population_variance().map(math::sqrt)
    }

    /// Smallest observation.
    #[must_use]
    pub fn min(&self) -> Option<f64> {
        (self.n > 0).then_some(self.min)
    }

    /// Largest observation.
    #[must_use]
    pub fn max(&self) -> Option<f64> {
        (self.n > 0).then_some(self.max)
    }
}

impl Extend<f64> for Welford {
    fn extend<I: IntoIterator<Item = f64>>(&mut self, iter: I) {
        iter.into_iter().for_each(|x| self.push(x));
    }
}

/// Exponentially weighted moving average.
///
/// `alpha ∈ (0, 1]` is the weight of the newest observation. Use
/// [`Ewma::with_span`] for the conventional "N-period" parameterisation
/// (`alpha = 2 / (N + 1)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ewma {
    alpha: f64,
    value: Option<f64>,
}

impl Ewma {
    /// # Panics
    ///
    /// Panics unless `0 < alpha <= 1`.
    #[must_use]
    pub fn new(alpha: f64) -> Self {
        assert!(alpha > 0.0 && alpha <= 1.0, "alpha must be in (0, 1]");
        Self { alpha, value: None }
    }

    /// An EWMA whose centre of mass matches an `n`-sample simple moving average.
    #[must_use]
    pub fn with_span(n: u32) -> Self {
        Self::new(2.0 / (f64::from(n.max(1)) + 1.0))
    }

    /// Observes a value and returns the updated average. NaN is ignored.
    pub fn push(&mut self, x: f64) -> Option<f64> {
        if !x.is_nan() {
            self.value = Some(match self.value {
                None => x,
                Some(v) => v + self.alpha * (x - v),
            });
        }
        self.value
    }

    /// Current average.
    #[must_use]
    pub const fn get(&self) -> Option<f64> {
        self.value
    }
}

/// Exponentially weighted mean **and variance** (West, 1979 incremental form).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EwmStats {
    alpha: f64,
    mean: f64,
    var: f64,
    n: u64,
}

impl EwmStats {
    /// # Panics
    ///
    /// Panics unless `0 < alpha <= 1`.
    #[must_use]
    pub fn new(alpha: f64) -> Self {
        assert!(alpha > 0.0 && alpha <= 1.0, "alpha must be in (0, 1]");
        Self { alpha, mean: 0.0, var: 0.0, n: 0 }
    }

    /// Same parameterisation as [`Ewma::with_span`].
    #[must_use]
    pub fn with_span(n: u32) -> Self {
        Self::new(2.0 / (f64::from(n.max(1)) + 1.0))
    }

    /// Observes a value. NaN is ignored.
    pub fn push(&mut self, x: f64) {
        if x.is_nan() {
            return;
        }
        if self.n == 0 {
            self.mean = x;
            self.var = 0.0;
        } else {
            let diff = x - self.mean;
            let incr = self.alpha * diff;
            self.mean += incr;
            self.var = (1.0 - self.alpha) * (self.var + diff * incr);
        }
        self.n += 1;
    }

    /// Observations seen so far.
    #[must_use]
    pub const fn count(&self) -> u64 {
        self.n
    }

    /// Weighted mean.
    #[must_use]
    pub fn mean(&self) -> Option<f64> {
        (self.n > 0).then_some(self.mean)
    }

    /// Weighted variance.
    #[must_use]
    pub fn variance(&self) -> Option<f64> {
        (self.n > 0).then_some(self.var)
    }

    /// Weighted standard deviation.
    #[must_use]
    pub fn std_dev(&self) -> Option<f64> {
        self.variance().map(math::sqrt)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use proptest::prelude::*;
    use std::vec::Vec;

    fn naive(xs: &[f64]) -> (f64, f64) {
        let n = xs.len() as f64;
        let mean = xs.iter().sum::<f64>() / n;
        let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
        (mean, var)
    }

    #[test]
    fn empty_and_single() {
        let mut w = Welford::new();
        assert_eq!(w.mean(), None);
        w.push(3.0);
        assert_eq!(w.mean(), Some(3.0));
        assert_eq!(w.sample_variance(), None);
        assert_eq!(w.population_variance(), Some(0.0));
    }

    #[test]
    fn stable_with_huge_offset() {
        // The textbook Σx² formula loses every significant digit here.
        let mut w = Welford::new();
        w.extend([1e9 + 4.0, 1e9 + 7.0, 1e9 + 13.0, 1e9 + 16.0]);
        assert!((w.sample_variance().unwrap() - 30.0).abs() < 1e-6);
    }

    #[test]
    fn ewma_converges_to_constant() {
        let mut e = Ewma::with_span(10);
        let mut s = EwmStats::with_span(10);
        for _ in 0..500 {
            e.push(42.0);
            s.push(42.0);
        }
        assert!((e.get().unwrap() - 42.0).abs() < 1e-12);
        assert!(s.variance().unwrap() < 1e-12);
    }

    proptest! {
        #[test]
        fn welford_matches_two_pass(xs in proptest::collection::vec(-1e3f64..1e3, 2..200)) {
            let mut w = Welford::new();
            w.extend(xs.iter().copied());
            let (mean, var) = naive(&xs);
            prop_assert!((w.mean().unwrap() - mean).abs() < 1e-9);
            prop_assert!((w.sample_variance().unwrap() - var).abs() < 1e-6 * var.max(1.0));
        }

        #[test]
        fn merge_is_equivalent_to_concatenation(
            a in proptest::collection::vec(-1e3f64..1e3, 0..100),
            b in proptest::collection::vec(-1e3f64..1e3, 0..100),
        ) {
            let mut wa = Welford::new();
            wa.extend(a.iter().copied());
            let mut wb = Welford::new();
            wb.extend(b.iter().copied());
            let mut all = Welford::new();
            all.extend(a.iter().chain(&b).copied());
            let merged = wa.merge(wb);
            prop_assert_eq!(merged.count(), all.count());
            if let (Some(m1), Some(m2)) = (merged.mean(), all.mean()) {
                prop_assert!((m1 - m2).abs() < 1e-9);
            }
            if let (Some(v1), Some(v2)) = (merged.population_variance(), all.population_variance()) {
                prop_assert!((v1 - v2).abs() < 1e-6 * v2.max(1.0));
            }
            prop_assert_eq!(merged.min(), all.min());
            prop_assert_eq!(merged.max(), all.max());
        }

        /// A sum over all that was seen, each weighed by how long ago it was.
        #[test]
        fn ewm_stats_are_a_weighted_mean_and_variance(
            xs in proptest::collection::vec(-1e3f64..1e3, 1..120), span in 1u32..50
        ) {
            let (mut stats, mut average) = (EwmStats::with_span(span), Ewma::with_span(span));
            for &x in &xs {
                stats.push(x);
                average.push(x);
            }
            let alpha = 2.0 / (f64::from(span) + 1.0);
            let ago = |i: usize| (0..xs.len() - 1 - i).fold(1.0, |w, _| w * (1.0 - alpha));
            let weight = |i: usize| ago(i) * if i == 0 { 1.0 } else { alpha };
            let mean: f64 = xs.iter().enumerate().map(|(i, x)| weight(i) * x).sum();
            let var: f64 = xs.iter().enumerate().map(|(i, x)| weight(i) * (x - mean) * (x - mean)).sum();
            prop_assert!((stats.mean().unwrap() - mean).abs() < 1e-8);
            prop_assert!((average.get().unwrap() - mean).abs() < 1e-8);
            prop_assert!((stats.variance().unwrap() - var).abs() < 1e-7 * var.max(1.0));
        }

        #[test]
        fn ewma_stays_within_observed_range(xs in proptest::collection::vec(-1e3f64..1e3, 1..200), span in 1u32..50) {
            let mut e = Ewma::with_span(span);
            let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let values: Vec<f64> = xs.iter().filter_map(|&x| e.push(x)).collect();
            prop_assert!(values.iter().all(|&v| v >= lo - 1e-9 && v <= hi + 1e-9));
        }
    }
}
