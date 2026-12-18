//! Sliding-window extrema in amortised O(1).
//!
//! A naïve "maximum of the last *w* samples" costs O(w) per sample. The
//! *monotonic deque* trick keeps only the samples that can still become the
//! extremum: when a new value arrives, every older value it dominates is
//! discarded from the back, so the deque is always sorted and its front is
//! the answer. Each sample is pushed and popped at most once, giving
//! amortised O(1) per observation and O(w) worst-case memory.
//!
//! Minimum and maximum share one implementation, selected at compile time by
//! a `const bool` parameter — there is no runtime branch on the direction.

use alloc::collections::VecDeque;

/// Sliding-window extremum over the last `window` observations.
///
/// `MAX = true` tracks the maximum, `MAX = false` the minimum. Use the
/// [`SlidingMax`] / [`SlidingMin`] aliases.
///
/// NaN observations still occupy a slot in the window but never become the
/// extremum.
#[derive(Clone, Debug)]
pub struct SlidingExtremum<const MAX: bool> {
    window: u64,
    seq: u64,
    /// `(sequence number, value)`, strictly monotonic in value.
    deque: VecDeque<(u64, f64)>,
}

/// Sliding-window maximum.
///
/// ```
/// use omni_core::SlidingMax;
///
/// let mut max = SlidingMax::new(3);
/// let seen: Vec<_> = [1.0, 5.0, 2.0, 3.0, 1.0, 0.5]
///     .into_iter()
///     .map(|x| max.push(x).unwrap())
///     .collect();
/// assert_eq!(seen, [1.0, 5.0, 5.0, 5.0, 3.0, 3.0]);
/// ```
pub type SlidingMax = SlidingExtremum<true>;

/// Sliding-window minimum.
pub type SlidingMin = SlidingExtremum<false>;

impl<const MAX: bool> SlidingExtremum<MAX> {
    /// Creates a tracker for a window of `window` observations.
    ///
    /// # Panics
    ///
    /// Panics if `window` is zero.
    #[must_use]
    pub fn new(window: usize) -> Self {
        assert!(window > 0, "window must be non-zero");
        Self { window: window as u64, seq: 0, deque: VecDeque::new() }
    }

    /// `true` if `a` is at least as extreme as `b`, so `b` can never win again.
    #[inline]
    fn dominates(a: f64, b: f64) -> bool {
        if MAX { a >= b } else { a <= b }
    }

    /// Observes `x` and returns the extremum of the current window.
    pub fn push(&mut self, x: f64) -> Option<f64> {
        let seq = self.seq;
        self.seq += 1;

        // Expire the front if it has slid out of the window.
        while let Some(&(s, _)) = self.deque.front() {
            if seq - s >= self.window {
                self.deque.pop_front();
            } else {
                break;
            }
        }

        if !x.is_nan() {
            while let Some(&(_, back)) = self.deque.back() {
                if Self::dominates(x, back) {
                    self.deque.pop_back();
                } else {
                    break;
                }
            }
            self.deque.push_back((seq, x));
        }
        self.get()
    }

    /// The extremum of the current window, or `None` if it holds only NaNs.
    #[inline]
    #[must_use]
    pub fn get(&self) -> Option<f64> {
        self.deque.front().map(|&(_, v)| v)
    }

    /// Number of candidate values currently retained (≤ window size).
    #[inline]
    #[must_use]
    pub fn candidates(&self) -> usize {
        self.deque.len()
    }

    /// Forgets every observation.
    pub fn clear(&mut self) {
        self.deque.clear();
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use proptest::prelude::*;
    use std::vec::Vec;

    #[test]
    fn nan_is_ignored() {
        let mut min = SlidingMin::new(2);
        assert_eq!(min.push(f64::NAN), None);
        assert_eq!(min.push(3.0), Some(3.0));
        assert_eq!(min.push(f64::NAN), Some(3.0));
        assert_eq!(min.push(f64::NAN), None);
    }

    #[test]
    fn decreasing_input_keeps_window_candidates() {
        let mut max = SlidingMax::new(4);
        for x in (0..100).rev() {
            max.push(f64::from(x));
            assert!(max.candidates() <= 4);
        }
        assert_eq!(max.get(), Some(3.0));
    }

    proptest! {
        #[test]
        fn matches_brute_force(window in 1usize..20, xs in proptest::collection::vec(-1e6f64..1e6, 1..300)) {
            let mut max = SlidingMax::new(window);
            let mut min = SlidingMin::new(window);
            for i in 0..xs.len() {
                let lo = i.saturating_sub(window - 1);
                let slice: Vec<f64> = xs[lo..=i].to_vec();
                let expected_max = slice.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let expected_min = slice.iter().copied().fold(f64::INFINITY, f64::min);
                prop_assert_eq!(max.push(xs[i]), Some(expected_max));
                prop_assert_eq!(min.push(xs[i]), Some(expected_min));
            }
        }
    }
}
