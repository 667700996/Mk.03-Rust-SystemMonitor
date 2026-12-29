//! Exact streaming nearest-neighbour search over a series' own past.
//!
//! "When did it last look like this?" compares the newest `m` samples with
//! every earlier stretch of `m` samples. Done from scratch that costs
//! O(n · m) per sample. But two stretches a fixed *lag* apart overlap almost
//! entirely with the two that were compared one sample ago:
//!
//! ```text
//!   D(t, lag) = D(t-1, lag) + (x[t] - x[t-lag])² - (x[t-m] - x[t-m-lag])²
//! ```
//!
//! so one addition and one subtraction per lag keep every distance current:
//! O(n) per sample, whatever the length of the stretch.
//!
//! Sliding sums like this one normally drift, because each float rounds a
//! little differently on the way out than on the way in. Here nothing rounds.
//! omni's percentages are whole hundredths (0 to 10,000), so every term is an
//! integer, and a sum of at most [`MAX_WINDOW`] of them fits in 32 bits: the
//! distances are exact after any number of updates.

use alloc::vec::Vec;

/// Largest value a series may hold: 100 % in hundredths.
pub const FULL_SCALE: u16 = 10_000;

/// Longest stretch that can be compared: 42 squares of `10_000` still fit in
/// a `u32`, 43 do not.
pub const MAX_WINDOW: usize = (u32::MAX / (FULL_SCALE as u32 * FULL_SCALE as u32)) as usize;

/// An earlier moment that looked like the present one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Twin {
    /// How many samples ago it was.
    pub lag: u32,
    /// Sum of squared differences over the window, in squared hundredths.
    pub distance: u32,
}

/// Squared distances between the newest window and every earlier one.
///
/// ```
/// use omni_core::AnalogSearch;
///
/// // A saw-tooth with a period of five samples.
/// let mut search = AnalogSearch::new(100, 4);
/// for i in 0..60 {
///     search.push((i % 5) * 1_000);
/// }
/// let mut twins = Vec::new();
/// search.nearest(2, 1, &mut twins);
/// assert_eq!([twins[0].lag, twins[1].lag], [5, 10]);
/// assert_eq!(twins[0].distance, 0);
/// ```
#[derive(Clone, Debug)]
pub struct AnalogSearch {
    window: usize,
    span: usize,
    /// The newest samples, oldest first; compacted when it doubles.
    recent: Vec<i32>,
    /// `dist[span - lag]`, so that it runs in the same direction as `recent`.
    dist: Vec<u32>,
}

impl AnalogSearch {
    /// Compares stretches of `window` samples up to `span` samples apart.
    ///
    /// # Panics
    ///
    /// Panics if `span` is zero or `window` is not in `1..=MAX_WINDOW`.
    #[must_use]
    pub fn new(span: usize, window: usize) -> Self {
        assert!(span > 0, "span must be non-zero");
        assert!((1..=MAX_WINDOW).contains(&window), "window must be in 1..=MAX_WINDOW");
        Self { window, span, recent: Vec::new(), dist: alloc::vec![0; span] }
    }

    /// Samples compared per stretch.
    #[inline]
    #[must_use]
    pub const fn window(&self) -> usize {
        self.window
    }

    /// Observes one sample; anything above [`FULL_SCALE`] counts as that.
    pub fn push(&mut self, x: u16) {
        let keep = self.span + self.window;
        if self.recent.len() >= 2 * keep {
            self.recent.drain(..self.recent.len() - keep);
        }
        let x = i32::from(x.min(FULL_SCALE));
        self.recent.push(x);
        let t = self.recent.len() - 1;

        // The pair of samples that enters every window…
        let lags = t.min(self.span);
        let entering = &self.recent[t - lags..t];
        for (d, &past) in self.dist[self.span - lags..].iter_mut().zip(entering) {
            *d = d.wrapping_add((x - past).unsigned_abs().pow(2));
        }
        // …and the pair that leaves it, where the window was already full.
        if let Some(t) = t.checked_sub(self.window) {
            let (x, lags) = (self.recent[t], t.min(self.span));
            let leaving = &self.recent[t - lags..t];
            for (d, &past) in self.dist[self.span - lags..].iter_mut().zip(leaving) {
                *d = d.wrapping_sub((x - past).unsigned_abs().pow(2));
            }
        }
    }

    /// The longest lag at which a whole window can be compared.
    fn max_lag(&self) -> usize {
        self.recent.len().saturating_sub(self.window).min(self.span)
    }

    /// Distance between the newest window and the one `lag` samples before it.
    #[must_use]
    pub fn distance(&self, lag: usize) -> Option<u32> {
        (1..=self.max_lag()).contains(&lag).then(|| self.dist[self.span - lag])
    }

    /// Finds the `k` closest stretches at least `min_lag` samples back, closest
    /// first (the more recent of two equals first).
    ///
    /// Neighbouring lags describe the same episode shifted by one sample, so
    /// only local minima of the distance count. That is not one per episode:
    /// noise can leave several minima around it, and `min_lag` itself counts as
    /// one even if the distance keeps falling towards smaller lags.
    pub fn nearest(&self, k: usize, min_lag: usize, out: &mut Vec<Twin>) {
        out.clear();
        let at = |lag: usize| self.distance(lag).unwrap_or(u32::MAX);
        for lag in min_lag.max(1)..=self.max_lag() {
            let distance = at(lag);
            if out.len() == k && out.last().is_none_or(|worst| distance >= worst.distance) {
                continue;
            }
            let newer = if lag > min_lag { at(lag - 1) } else { u32::MAX };
            if distance < newer && distance <= at(lag + 1) {
                let i = out.partition_point(|t| t.distance <= distance);
                out.truncate(k - 1);
                out.insert(i, Twin { lag: lag as u32, distance });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::rng::Pcg32;
    use proptest::prelude::*;

    /// The definition, computed from scratch.
    fn brute_force(xs: &[u16], window: usize, lag: usize) -> Option<u32> {
        let start = xs.len().checked_sub(window + lag)?;
        let (old, new) = (&xs[start..start + window], &xs[start + lag..]);
        Some(old.iter().zip(new).map(|(&a, &b)| u32::from(a.abs_diff(b)).pow(2)).sum())
    }

    #[test]
    fn the_widest_window_of_the_largest_differences_does_not_overflow() {
        let mut s = AnalogSearch::new(60, MAX_WINDOW);
        let xs: Vec<u16> = (0..200).map(|i| if i % 2 == 0 { 0 } else { FULL_SCALE }).collect();
        xs.iter().for_each(|&x| s.push(x));
        assert_eq!(s.distance(1), Some(42 * 100_000_000));
        assert_eq!(s.distance(2), Some(0));
    }

    #[test]
    fn a_million_updates_do_not_drift() {
        let mut rng = Pcg32::new(9, 9);
        let mut s = AnalogSearch::new(64, 16);
        let mut tail = Vec::new();
        for _ in 0..1_000_000 {
            let x = rng.below(u32::from(FULL_SCALE) + 1) as u16;
            s.push(x);
            tail.push(x);
            if tail.len() == 200 {
                tail.drain(..100);
            }
        }
        for lag in 1..=64 {
            assert_eq!(s.distance(lag), brute_force(&tail, 16, lag), "lag {lag}");
        }
    }

    #[test]
    fn a_flat_line_is_found_only_at_its_edge() {
        let mut s = AnalogSearch::new(100, 5);
        (0..80).for_each(|_| s.push(4_200));
        let mut twins = Vec::new();
        s.nearest(8, 3, &mut twins);
        assert_eq!(twins, [Twin { lag: 3, distance: 0 }]);
        s.nearest(0, 1, &mut twins);
        assert!(twins.is_empty());
    }

    proptest! {
        #[test]
        fn distances_equal_brute_force(
            xs in proptest::collection::vec(0u16..=FULL_SCALE, 0..160),
            span in 1usize..50,
            window in 1usize..=MAX_WINDOW,
        ) {
            let mut s = AnalogSearch::new(span, window);
            for t in 0..xs.len() {
                s.push(xs[t]);
                for lag in 0..=span + 1 {
                    let expected = if (1..=span).contains(&lag) { brute_force(&xs[..=t], window, lag) } else { None };
                    prop_assert_eq!(s.distance(lag), expected, "t {} lag {}", t, lag);
                }
            }
        }

        #[test]
        fn nearest_is_the_best_of_the_local_minima(
            xs in proptest::collection::vec(0u16..40, 0..120),
            k in 0usize..6,
            min_lag in 1usize..20,
        ) {
            let mut s = AnalogSearch::new(80, 4);
            xs.iter().for_each(|&x| s.push(x));
            let d = |lag: usize| if lag < min_lag { None } else { brute_force(&xs, 4, lag).filter(|_| lag <= 80) };
            let mut expected: Vec<Twin> = (min_lag..=80)
                .filter_map(|lag| {
                    let distance = d(lag)?;
                    let minimum = d(lag - 1).is_none_or(|n| distance < n) && d(lag + 1).is_none_or(|o| distance <= o);
                    minimum.then_some(Twin { lag: lag as u32, distance })
                })
                .collect();
            expected.sort_by_key(|t| (t.distance, t.lag));
            expected.truncate(k);
            let mut twins = Vec::new();
            s.nearest(k, min_lag, &mut twins);
            prop_assert_eq!(twins, expected);
        }
    }
}
