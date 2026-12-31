//! Adaptive spike detection.
//!
//! [`SpikeDetector`] scores each observation against an exponentially
//! weighted baseline *before* folding it in, so a spike cannot mask itself.
//! Three refinements make it usable on real telemetry rather than textbook
//! Gaussians:
//!
//! * **warm-up** — no verdicts until the baseline has seen enough samples;
//! * **noise floor** — a minimum σ, so a perfectly idle machine (σ ≈ 0) does
//!   not flag a 0.3 % blip as a "40σ event";
//! * **refractory period** — after an alert, the detector stays quiet for a
//!   while, so one sustained burst yields one event, not twenty.

use crate::math;
use crate::stats::EwmStats;

/// A detected deviation from the learned baseline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anomaly {
    /// The offending observation.
    pub value: f64,
    /// Baseline mean at the time of the observation.
    pub baseline: f64,
    /// Signed distance from the baseline in (floored) standard deviations.
    pub z: f64,
    /// For so many observations right before this one the value may have been as odd without a word: the baseline was
    /// still being learned, or the last alert was not long ago.
    pub unseen: u32,
}

/// Exponentially weighted z-score detector with warm-up and refractory period.
///
/// ```
/// use omni_core::SpikeDetector;
///
/// let mut d = SpikeDetector::new(30, 4.0).with_noise_floor(1.0);
/// for i in 0..60 {
///     assert!(d.observe(10.0 + (i % 3) as f64).is_none());
/// }
/// let spike = d.observe(60.0).expect("a 50-point jump is anomalous");
/// assert!(spike.z > 4.0);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct SpikeDetector {
    stats: EwmStats,
    threshold: f64,
    warmup: u64,
    noise_floor: f64,
    refractory: u32,
    quiet_for: u32,
    unseen: u32,
    only_upward: bool,
}

impl SpikeDetector {
    /// A detector whose baseline spans roughly `span` samples and which fires
    /// when `|z| > threshold`.
    #[must_use]
    pub fn new(span: u32, threshold: f64) -> Self {
        Self {
            stats: EwmStats::with_span(span),
            threshold,
            warmup: u64::from(span.max(2)),
            noise_floor: 1e-9,
            refractory: span / 2,
            quiet_for: 0,
            unseen: 0,
            only_upward: true,
        }
    }

    /// Minimum standard deviation used when scoring.
    #[must_use]
    pub fn with_noise_floor(mut self, sigma: f64) -> Self {
        self.noise_floor = sigma.max(1e-12);
        self
    }

    /// Samples to stay silent after an alert.
    #[must_use]
    pub fn with_refractory(mut self, samples: u32) -> Self {
        self.refractory = samples;
        self
    }

    /// Whether drops (negative z) are reported too. Upward-only by default,
    /// because for load metrics a sudden *drop* is rarely actionable.
    #[must_use]
    pub fn bidirectional(mut self) -> Self {
        self.only_upward = false;
        self
    }

    /// Scores `x` against the baseline, then learns from it.
    pub fn observe(&mut self, x: f64) -> Option<Anomaly> {
        if x.is_nan() {
            return None;
        }
        let learning = self.stats.count() < self.warmup;
        let verdict = match (self.stats.mean(), self.stats.std_dev()) {
            (Some(mean), Some(sd)) if self.stats.count() >= self.warmup => {
                let z = (x - mean) / sd.max(self.noise_floor);
                let magnitude = if self.only_upward { z } else { math::abs(z) };
                (magnitude > self.threshold).then_some(Anomaly { value: x, baseline: mean, z, unseen: self.unseen })
            }
            _ => None,
        };
        self.stats.push(x);

        // What is odd and not told is remembered until something normal comes.
        let silent = learning || (self.quiet_for > 0 && verdict.is_some());
        self.unseen = if silent { self.unseen.saturating_add(1) } else { 0 };
        if self.quiet_for > 0 {
            self.quiet_for -= 1;
            return None;
        }
        if verdict.is_some() {
            self.quiet_for = self.refractory;
        }
        verdict
    }

    /// The learned baseline mean.
    #[must_use]
    pub fn baseline(&self) -> Option<f64> {
        self.stats.mean()
    }

    /// The learned baseline standard deviation.
    #[must_use]
    pub fn sigma(&self) -> Option<f64> {
        self.stats.std_dev()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Pcg32;

    #[test]
    fn silent_during_warmup() {
        let mut d = SpikeDetector::new(20, 3.0);
        assert!(d.observe(0.0).is_none());
        assert!(d.observe(1000.0).is_none());
    }

    #[test]
    fn sustained_burst_reports_once() {
        let mut d = SpikeDetector::new(20, 3.0).with_noise_floor(0.5).with_refractory(50);
        let mut rng = Pcg32::new(1, 1);
        for _ in 0..100 {
            d.observe(10.0 + rng.next_f64());
        }
        let alerts = (0..30).filter(|_| d.observe(95.0).is_some()).count();
        assert_eq!(alerts, 1);
    }

    #[test]
    fn an_alert_says_for_how_long_it_may_have_been_too_late() {
        let mut d = SpikeDetector::new(20, 3.0).with_noise_floor(0.5).with_refractory(5);
        // Whatever came while it learned may have been odd; nobody could tell.
        (0..20).for_each(|_| assert!(d.observe(10.0).is_none()));
        assert_eq!(d.observe(90.0).unwrap().unseen, 20);
        // One normal value, and the next alert is on time, or as late as the silence made it.
        let mut d = SpikeDetector::new(20, 3.0).with_noise_floor(0.5).with_refractory(5);
        (0..40).for_each(|_| assert!(d.observe(10.0).is_none()));
        assert_eq!(d.observe(90.0).unwrap().unseen, 0);
        (0..3).for_each(|_| assert!(d.observe(10.0).is_none()));
        (0..2).for_each(|_| assert!(d.observe(500.0).is_none()));
        assert_eq!(d.observe(5_000.0).unwrap().unseen, 2);
    }

    #[test]
    fn drops_need_bidirectional_mode() {
        let mut up = SpikeDetector::new(10, 3.0).with_noise_floor(0.1);
        let mut both = SpikeDetector::new(10, 3.0).with_noise_floor(0.1).bidirectional();
        for _ in 0..40 {
            up.observe(50.0);
            both.observe(50.0);
        }
        assert!(up.observe(0.0).is_none());
        let drop = both.observe(0.0).unwrap();
        assert!(drop.z < -3.0);
        assert!((drop.baseline - 50.0).abs() < 1e-9);
    }

    #[test]
    fn noise_does_not_trigger() {
        let mut d = SpikeDetector::new(30, 5.0).with_noise_floor(2.0);
        let mut rng = Pcg32::new(9, 3);
        let false_alarms = (0..10_000).filter(|_| d.observe(40.0 + 4.0 * rng.next_f64()).is_some()).count();
        assert_eq!(false_alarms, 0);
    }
}
