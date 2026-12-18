//! Streaming quantiles with the P² algorithm.
//!
//! Jain & Chlamtac, *"The P² algorithm for dynamic calculation of quantiles
//! and histograms without storing observations"*, CACM 28(10), 1985.
//!
//! Five markers track the minimum, the target quantile, the maximum and two
//! midpoints between them. Each observation shifts the markers' integer
//! positions; whenever a marker drifts more than one position from where it
//! *should* be, its height is moved along a piecewise-parabolic (P²)
//! interpolation through its neighbours — or linearly if the parabola would
//! break monotonicity. The estimator uses constant memory (five heights and
//! five positions) and constant time per observation, which is exactly what a
//! renderer that wants "p99 frame time since launch" needs.

/// A constant-memory estimator of a single quantile `p`.
///
/// ```
/// use omni_core::{P2Quantile, Pcg32};
///
/// let mut rng = Pcg32::new(7, 0);
/// let mut median = P2Quantile::new(0.5);
/// for _ in 0..50_000 {
///     median.push(rng.next_f64());
/// }
/// assert!((median.estimate().unwrap() - 0.5).abs() < 0.01);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct P2Quantile {
    p: f64,
    /// Marker heights.
    q: [f64; 5],
    /// Actual marker positions (1-based, as in the paper).
    n: [f64; 5],
    /// Desired marker positions.
    np: [f64; 5],
    /// Increments of the desired positions per observation.
    dn: [f64; 5],
    count: u64,
}

impl P2Quantile {
    /// Creates an estimator for quantile `p`.
    ///
    /// # Panics
    ///
    /// Panics unless `0 < p < 1`.
    #[must_use]
    pub fn new(p: f64) -> Self {
        assert!(p > 0.0 && p < 1.0, "quantile must be in (0, 1)");
        Self {
            p,
            q: [0.0; 5],
            n: [1.0, 2.0, 3.0, 4.0, 5.0],
            np: [1.0, 1.0 + 2.0 * p, 1.0 + 4.0 * p, 3.0 + 2.0 * p, 5.0],
            dn: [0.0, p / 2.0, p, f64::midpoint(1.0, p), 1.0],
            count: 0,
        }
    }

    /// The quantile being estimated.
    #[must_use]
    pub const fn quantile(&self) -> f64 {
        self.p
    }

    /// Number of observations.
    #[must_use]
    pub const fn count(&self) -> u64 {
        self.count
    }

    /// Observes `x`. NaN is ignored.
    pub fn push(&mut self, x: f64) {
        if x.is_nan() {
            return;
        }
        if self.count < 5 {
            // Insertion sort into the first five slots.
            let mut i = self.count as usize;
            self.q[i] = x;
            while i > 0 && self.q[i - 1] > self.q[i] {
                self.q.swap(i - 1, i);
                i -= 1;
            }
            self.count += 1;
            return;
        }
        self.count += 1;

        // 1. Find the cell k such that q[k] <= x < q[k+1], extending the extremes.
        let k = if x < self.q[0] {
            self.q[0] = x;
            0
        } else if x >= self.q[4] {
            self.q[4] = x;
            3
        } else {
            (1..=4).find(|&i| x < self.q[i]).map_or(3, |i| i - 1)
        };

        // 2. Shift the positions of the markers above the cell.
        for i in (k + 1)..5 {
            self.n[i] += 1.0;
        }
        for i in 0..5 {
            self.np[i] += self.dn[i];
        }

        // 3. Nudge the three interior markers back towards their desired spot.
        for i in 1..4 {
            let d = self.np[i] - self.n[i];
            let room_above = self.n[i + 1] - self.n[i];
            let room_below = self.n[i - 1] - self.n[i];
            if (d >= 1.0 && room_above > 1.0) || (d <= -1.0 && room_below < -1.0) {
                let d = if d > 0.0 { 1.0 } else { -1.0 };
                let candidate = self.parabolic(i, d);
                self.q[i] = if self.q[i - 1] < candidate && candidate < self.q[i + 1] {
                    candidate
                } else {
                    self.linear(i, d)
                };
                self.n[i] += d;
            }
        }
    }

    /// Piecewise-parabolic prediction (equation 5 of the paper).
    fn parabolic(&self, i: usize, d: f64) -> f64 {
        let (q, n) = (&self.q, &self.n);
        q[i] + d / (n[i + 1] - n[i - 1])
            * ((n[i] - n[i - 1] + d) * (q[i + 1] - q[i]) / (n[i + 1] - n[i])
                + (n[i + 1] - n[i] - d) * (q[i] - q[i - 1]) / (n[i] - n[i - 1]))
    }

    /// Linear fallback when the parabola would overshoot a neighbour.
    fn linear(&self, i: usize, d: f64) -> f64 {
        let j = if d > 0.0 { i + 1 } else { i - 1 };
        self.q[i] + d * (self.q[j] - self.q[i]) / (self.n[j] - self.n[i])
    }

    /// The current estimate, or `None` before the first observation.
    ///
    /// With fewer than five observations the exact nearest-rank quantile of
    /// the stored samples is returned.
    #[must_use]
    pub fn estimate(&self) -> Option<f64> {
        match self.count {
            0 => None,
            c @ 1..=4 => {
                let idx = crate::math::floor(self.p * (c - 1) as f64 + 0.5) as usize;
                Some(self.q[idx.min(c as usize - 1)])
            }
            _ => Some(self.q[2]),
        }
    }

    /// Smallest observation so far.
    #[must_use]
    pub fn min(&self) -> Option<f64> {
        (self.count > 0).then_some(self.q[0])
    }

    /// Largest observation so far.
    #[must_use]
    pub fn max(&self) -> Option<f64> {
        match self.count {
            0 => None,
            c @ 1..=4 => Some(self.q[c as usize - 1]),
            _ => Some(self.q[4]),
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::rng::Pcg32;
    use proptest::prelude::*;
    use std::vec::Vec;

    fn exact(mut xs: Vec<f64>, p: f64) -> f64 {
        xs.sort_by(f64::total_cmp);
        xs[((xs.len() - 1) as f64 * p).round() as usize]
    }

    #[test]
    fn small_counts_are_exact() {
        let mut q = P2Quantile::new(0.5);
        assert_eq!(q.estimate(), None);
        q.push(3.0);
        assert_eq!(q.estimate(), Some(3.0));
        q.push(1.0);
        q.push(2.0);
        assert_eq!(q.estimate(), Some(2.0));
        assert_eq!(q.min(), Some(1.0));
        assert_eq!(q.max(), Some(3.0));
    }

    #[test]
    fn tracks_tail_quantiles_of_skewed_data() {
        // Exponential distribution: a long right tail, like latency.
        let mut rng = Pcg32::new(42, 1);
        let mut xs = Vec::new();
        let mut p99 = P2Quantile::new(0.99);
        let mut p90 = P2Quantile::new(0.90);
        for _ in 0..100_000 {
            let x = -(1.0 - rng.next_f64()).ln();
            xs.push(x);
            p99.push(x);
            p90.push(x);
        }
        let truth99 = exact(xs.clone(), 0.99);
        let truth90 = exact(xs, 0.90);
        assert!((p99.estimate().unwrap() - truth99).abs() / truth99 < 0.02);
        assert!((p90.estimate().unwrap() - truth90).abs() / truth90 < 0.02);
    }

    proptest! {
        #[test]
        fn estimate_is_bounded_by_extremes(p in 0.01f64..0.99, xs in proptest::collection::vec(-1e6f64..1e6, 1..500)) {
            let mut q = P2Quantile::new(p);
            for &x in &xs {
                q.push(x);
            }
            let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let est = q.estimate().unwrap();
            prop_assert!(est >= lo && est <= hi, "{} not in [{}, {}]", est, lo, hi);
            prop_assert_eq!(q.min(), Some(lo));
            prop_assert_eq!(q.max(), Some(hi));
        }

        #[test]
        fn markers_stay_sorted(xs in proptest::collection::vec(-1e3f64..1e3, 5..300)) {
            let mut q = P2Quantile::new(0.9);
            for &x in &xs {
                q.push(x);
                if q.count() >= 5 {
                    prop_assert!(q.q.windows(2).all(|w| w[0] <= w[1]), "{:?}", q.q);
                }
            }
        }
    }
}
