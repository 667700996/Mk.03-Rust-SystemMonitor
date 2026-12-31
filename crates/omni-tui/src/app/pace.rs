//! The time between two samples, and when it is so long that nobody was looking.

use omni_core::Ewma;

/// A silence of so many times the usual pace: everything may have changed meanwhile.
const SILENCE: f64 = 5.0;

/// Follows the clock of the samples.
#[derive(Debug)]
pub(super) struct Pace {
    last: Option<u64>,
    usual: Ewma,
    /// The step before, if it was a silence.
    silence: Option<f64>,
}

impl Default for Pace {
    fn default() -> Self {
        Self { last: None, usual: Ewma::with_span(20), silence: None }
    }
}

impl Pace {
    /// The milliseconds since the sample before; `None` for the first one, after a silence much longer than
    /// usual and if the clock was set back.
    pub(super) fn step(&mut self, now: u64) -> Option<u64> {
        let step = now.checked_sub(self.last.replace(now)?)?;
        let secs = step as f64;
        if self.usual.get().is_some_and(|usual| secs > SILENCE * usual.max(100.0)) {
            // Two silences of about the same length are none: somebody chose a slower pace.
            let slower = self.silence.replace(secs).is_some_and(|before| secs.max(before) < 2.0 * secs.min(before));
            if !slower {
                return None;
            }
            self.usual = Ewma::with_span(20);
        }
        self.silence = None;
        self.usual.push(secs);
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silence_is_told_from_a_late_sample() {
        let mut pace = Pace::default();
        let steps = [5_000, 6_000, 7_100, 8_000, 12_000, 13_000, 60_000, 61_000, 40_000, 41_000].map(|t| pace.step(t));
        let none = [0, 6, 8];
        assert!(steps.iter().enumerate().all(|(i, s)| s.is_none() == none.contains(&i)), "{steps:?}");
        assert_eq!(steps[4], Some(4_000));
    }

    #[test]
    fn another_interval_is_no_silence_for_long() {
        let (mut pace, mut now) = (Pace::default(), 0);
        let mut silences = |step: u64, n: usize| {
            (0..n)
                .filter(|_| {
                    now += step;
                    pace.step(now).is_none()
                })
                .count()
        };
        assert_eq!([silences(1_000, 60), silences(10_000, 60), silences(250, 60), silences(2_000, 60)], [1, 1, 0, 1]);
        // A laptop that sleeps now and then, for as long as it likes.
        assert_eq!((0..5).map(|i| silences(3_600_000 + i, 1) + silences(2_000, 30)).sum::<usize>(), 5);
    }
}
