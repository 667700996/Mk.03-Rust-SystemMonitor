//! A stream remembered at every scale at once.
//!
//! A ring keeps the newest samples and forgets the rest. A [`Pyramid`] keeps the same number of entries at
//! every scale: pairs of samples, fours, eights and so on, each level reaching twice as far back as the one
//! below. Nothing is ever forgotten altogether, it only grows coarser, and memory grows with the logarithm of
//! the time: a year of one sample a second takes 25 levels.
//!
//! Buckets are aligned: bucket `i` of level `k` always covers the samples `i · 2ᵏ .. (i + 1) · 2ᵏ`. What has
//! been drawn from one stays as it is while time moves on.
//!
//! What a bucket holds is up to its type, which only has to say how two neighbours [`merge`](Merge::merge).

use crate::ring::Ring;
use alloc::vec::Vec;

/// What can stand for a stretch of a stream.
pub trait Merge: Clone {
    /// Takes in the stretch that follows this one directly.
    fn merge(&mut self, newer: &Self);
}

/// A stretch of a series: its extremes and its mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    /// Smallest value.
    pub min: f32,
    /// Largest value.
    pub max: f32,
    sum: f64,
    count: u64,
}

impl Extent {
    /// The mean of all values.
    #[must_use]
    pub fn mean(&self) -> f32 {
        // Rounding must not carry it past the extremes.
        ((self.sum / self.count as f64) as f32).clamp(self.min, self.max)
    }
}

impl From<f32> for Extent {
    fn from(v: f32) -> Self {
        Self { min: v, max: v, sum: f64::from(v), count: 1 }
    }
}

impl Merge for Extent {
    fn merge(&mut self, newer: &Self) {
        self.min = self.min.min(newer.min);
        self.max = self.max.max(newer.max);
        self.sum += newer.sum;
        self.count += newer.count;
    }
}

/// A stretch about which nothing is known does not change what is known about its neighbour.
impl<T: Merge> Merge for Option<T> {
    fn merge(&mut self, newer: &Self) {
        match (self.as_mut(), newer) {
            (Some(older), Some(newer)) => older.merge(newer),
            (None, Some(_)) => self.clone_from(newer),
            (_, None) => {}
        }
    }
}

#[derive(Clone, Debug)]
struct Level<T> {
    whole: Ring<T>,
    /// The first half of the next bucket, once there is one.
    half: Option<T>,
}

/// A stream at every scale; see the [module documentation](self).
///
/// ```
/// use omni_core::pyramid::{Extent, Pyramid};
///
/// let mut p = Pyramid::new(4);
/// (0..1_000).for_each(|i| p.push(Extent::from(i as f32)));
/// // Level 3: eight samples to a bucket. The newest one is still filling.
/// let bucket = p.get(3, 124).unwrap();
/// assert_eq!((bucket.min, bucket.max, bucket.mean()), (992.0, 999.0, 995.5));
/// // The beginning is known in coarse terms only.
/// assert!(p.get(3, 0).is_none());
/// let (level, bucket) = p.finest(3, 0).unwrap();
/// assert_eq!((level, bucket.max), (8, 255.0));
/// ```
#[derive(Clone, Debug)]
pub struct Pyramid<T> {
    capacity: usize,
    pushed: u64,
    levels: Vec<Level<T>>,
}

impl<T: Merge> Pyramid<T> {
    /// A pyramid that keeps the newest `capacity` buckets of every level.
    ///
    /// # Panics
    /// Panics if `capacity` is zero.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "a pyramid needs room for a bucket");
        Self { capacity, pushed: 0, levels: Vec::new() }
    }

    /// A pyramid for a stream that is joined late: `blank` stands for each of the `missed` samples before it.
    ///
    /// # Panics
    /// Panics if `capacity` is zero.
    #[must_use]
    pub fn joining(capacity: usize, missed: u64, blank: &T) -> Self {
        let mut pyramid = Self::new(capacity);
        pyramid.pushed = missed;
        let levels = u64::BITS - missed.leading_zeros();
        let level = |k| {
            let whole = missed.checked_shr(k).unwrap_or(0);
            let kept = whole.min(capacity as u64);
            let mut ring = Ring::starting_at(capacity, whole - kept);
            (0..kept).for_each(|_| drop(ring.push(blank.clone())));
            Level { whole: ring, half: (missed >> (k - 1) & 1 == 1).then(|| blank.clone()) }
        };
        pyramid.levels = (1..=levels).map(level).collect();
        pyramid
    }

    /// Takes in one sample. Amortised O(1): every second one completes a pair, every fourth a four, and so on.
    pub fn push(&mut self, sample: T) {
        self.pushed += 1;
        let mut carry = sample;
        for level in &mut self.levels {
            let Some(mut older) = level.half.take() else {
                level.half = Some(carry);
                return;
            };
            older.merge(&carry);
            level.whole.push(older.clone());
            carry = older;
        }
        self.levels.push(Level { whole: Ring::with_capacity(self.capacity), half: Some(carry) });
    }

    /// Samples taken in so far.
    #[must_use]
    pub const fn total_pushed(&self) -> u64 {
        self.pushed
    }

    /// Number of levels. The coarsest one always reaches back to the first sample.
    #[must_use]
    pub fn levels(&self) -> u32 {
        self.levels.len() as u32
    }

    /// Bucket `index` of `level`, if it is kept. The newest bucket may still be filling. Level 0, the samples
    /// themselves, is not kept.
    #[must_use]
    pub fn get(&self, level: u32, index: u64) -> Option<T> {
        let this = self.levels.get((level as usize).checked_sub(1)?)?;
        if index != this.whole.total_pushed() {
            return this.whole.get_seq(index).cloned();
        }
        // What the levels up to this one still hold in hand, the older parts higher up.
        let mut parts = self.levels[..level as usize].iter().rev().filter_map(|l| l.half.as_ref());
        let mut bucket = parts.next()?.clone();
        parts.for_each(|p| bucket.merge(p));
        Some(bucket)
    }

    /// The part of bucket `index` of `level` that lies before sample `end`, put together from smaller buckets and,
    /// with `single`, a sample. Where none of them is kept any more, it is what [`finest`](Self::finest) finds.
    #[must_use]
    pub fn until(&self, level: u32, index: u64, end: u64, single: impl FnOnce(u64) -> Option<T>) -> Option<T> {
        let mut from = index << level;
        let length = end.min(self.pushed).checked_sub(from).filter(|&n| n > 0)?;
        let mut part: Option<T> = None;
        if length < 1 << level && end < self.pushed {
            for k in (1..level).rev().filter(|k| length >> k & 1 == 1) {
                part.merge(&self.get(k, from >> k));
                from += 1 << k;
            }
            if length & 1 == 1 {
                part.merge(&single(from));
            }
        }
        part.or_else(|| self.finest(level, index).map(|(_, bucket)| bucket))
    }

    /// Everything kept around sample `seq`, the shortest stretch first: on every level the bucket it falls into or,
    /// while that one is filling, its first half, which may end before `seq`.
    pub fn around(&self, seq: u64) -> impl Iterator<Item = &T> {
        (1u32..).zip(&self.levels).filter_map(move |(k, level)| {
            let index = seq >> k;
            let filling = level.half.as_ref().filter(|_| index == level.whole.total_pushed());
            level.whole.get_seq(index).or(filling)
        })
    }

    /// Bucket `index` of `level` or, where that is forgotten, the smallest kept one around it, with its level.
    #[must_use]
    pub fn finest(&self, level: u32, index: u64) -> Option<(u32, T)> {
        if index > self.pushed.checked_sub(1)?.checked_shr(level).unwrap_or(0) {
            return None;
        }
        // Asked for more than there has been, it answers with all of it.
        let first = level.clamp(1, self.levels());
        (first..=self.levels()).find_map(|k| Some((k, self.get(k, index >> k.saturating_sub(level))?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The samples it covers, so that a wrong order or a gap shows.
    #[derive(Clone, Debug, PartialEq)]
    struct Run(u64, u64);

    impl Merge for Run {
        fn merge(&mut self, newer: &Self) {
            assert_eq!(self.1, newer.0, "neighbours, the older first");
            self.1 = newer.1;
        }
    }

    proptest! {
        #[test]
        fn every_bucket_covers_its_samples_and_nothing_is_lost(n in 1u64..3_000, capacity in 1usize..40) {
            let mut p = Pyramid::new(capacity);
            (0..n).for_each(|i| p.push(Run(i, i + 1)));
            for level in 1..=p.levels() {
                let newest = (n - 1) >> level;
                for index in 0..=newest + 1 {
                    let run = Run(index << level, ((index + 1) << level).min(n));
                    let kept = index <= newest && index + capacity as u64 >= n >> level;
                    prop_assert_eq!(p.get(level, index), kept.then_some(run), "level {}", level);
                }
            }
            // Whatever is asked for, there is an answer that contains it, and it is the smallest one kept.
            for seq in 0..n {
                let (level, run) = p.finest(0, seq).unwrap();
                prop_assert!(run.0 <= seq && seq < run.1);
                prop_assert!((1..level).all(|k| p.get(k, seq >> k).is_none()));
            }
            prop_assert!(p.finest(0, n).is_none());
            for level in p.levels()..p.levels() + 3 {
                prop_assert_eq!(p.finest(level, 0), Some((p.levels(), Run(0, n))));
                prop_assert_eq!(p.finest(level, 1), None);
            }
        }

        #[test]
        fn a_part_of_a_bucket_ends_where_it_is_told_to(n in 1u64..600, level in 0u32..8, cut in any::<prop::sample::Index>()) {
            let mut p = Pyramid::new(64);
            (0..n).for_each(|i| p.push(Run(i, i + 1)));
            let end = cut.index(n as usize) as u64 + 1;
            let (index, single) = ((end - 1) >> level, |i| Some(Run(i, i + 1)));
            // All of its parts are at most 64 buckets old, whatever their size.
            if n - (index << level) <= 64 {
                prop_assert_eq!(p.until(level, index, end, single).filter(|_| level > 0), (level > 0).then_some(Run(index << level, end)));
            }
            prop_assert_eq!(p.until(level, (end >> level) + 1, end, single), None);
        }

        #[test]
        fn joining_late_is_like_having_heard_nothing(missed in 0u64..700, n in 1u64..300, capacity in 1usize..20) {
            let mut joined = Pyramid::joining(capacity, missed, &None);
            let mut all = Pyramid::new(capacity);
            (0..missed).for_each(|_| all.push(None));
            for i in missed..missed + n {
                joined.push(Some(Run(i, i + 1)));
                all.push(Some(Run(i, i + 1)));
            }
            prop_assert_eq!((joined.levels(), joined.total_pushed()), (all.levels(), all.total_pushed()));
            for level in 1..=all.levels() {
                for index in 0..=(missed + n) >> level {
                    prop_assert_eq!(joined.get(level, index), all.get(level, index));
                }
            }
        }

        #[test]
        fn an_extent_is_what_a_loop_finds(values in prop::collection::vec(-1e6f32..1e6, 1..300)) {
            let mut p = Pyramid::new(8);
            values.iter().for_each(|&v| p.push(Extent::from(v)));
            for level in 1..=p.levels() {
                for (index, chunk) in values.chunks(1 << level).enumerate() {
                    let Some(e) = p.get(level, index as u64) else { continue };
                    prop_assert_eq!(e.min, chunk.iter().copied().fold(f32::INFINITY, f32::min));
                    prop_assert_eq!(e.max, chunk.iter().copied().fold(f32::NEG_INFINITY, f32::max));
                    let mean = chunk.iter().map(|&v| f64::from(v)).sum::<f64>() / chunk.len() as f64;
                    prop_assert!((f64::from(e.mean()) - mean).abs() <= 0.1, "{} {}", e.mean(), mean);
                }
            }
        }
    }

    #[test]
    fn memory_grows_with_the_logarithm_of_time() {
        let mut p = Pyramid::new(16);
        (0..1u64 << 20).for_each(|i| p.push(Run(i, i + 1)));
        assert_eq!(p.levels(), 21);
        assert!(p.levels.iter().all(|l| l.whole.len() <= 16));
        assert!(Pyramid::<Extent>::new(4).finest(0, 0).is_none());
    }
}
