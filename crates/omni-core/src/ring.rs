//! A fixed-capacity circular buffer.
//!
//! [`Ring`] is the storage primitive behind every time series in omni. It
//! allocates once, never reallocates, overwrites its oldest element when full
//! and exposes chronological iteration that is both
//! [`DoubleEndedIterator`] and [`ExactSizeIterator`] (which
//! `slice::Iter::chain` is not), so renderers can walk the most recent `n`
//! samples backwards without collecting.

use alloc::vec::Vec;
use core::iter::FusedIterator;
use core::ops::Index;

/// A bounded FIFO that overwrites its oldest element once full.
///
/// Logical index `0` is always the **oldest** retained element and
/// `len() - 1` the newest.
///
/// ```
/// use omni_core::Ring;
///
/// let mut ring = Ring::with_capacity(3);
/// for x in 1..=5 {
///     ring.push(x);
/// }
/// assert_eq!(ring.iter().copied().collect::<Vec<_>>(), [3, 4, 5]);
/// assert_eq!(ring.iter().rev().next(), Some(&5));
/// assert_eq!(ring[0], 3);
/// ```
#[derive(Clone, Debug)]
pub struct Ring<T> {
    buf: Vec<T>,
    /// Physical index of the oldest element once the buffer is full.
    head: usize,
    capacity: usize,
    /// Total number of values ever pushed; gives every sample a stable
    /// sequence number that survives eviction.
    pushed: u64,
}

impl<T> Ring<T> {
    /// Creates an empty ring able to hold `capacity` elements.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is zero.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        assert!(capacity > 0, "Ring capacity must be non-zero");
        Self { buf: Vec::with_capacity(capacity), head: 0, capacity, pushed: 0 }
    }

    /// Creates an empty ring whose next element gets sequence number `seq`, as if all before it had been evicted.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is zero.
    #[must_use]
    pub fn starting_at(capacity: usize, seq: u64) -> Self {
        Self { pushed: seq, ..Self::with_capacity(capacity) }
    }

    /// Appends `value`, returning the evicted oldest element if the ring was full.
    pub fn push(&mut self, value: T) -> Option<T> {
        self.pushed += 1;
        if self.buf.len() < self.capacity {
            self.buf.push(value);
            None
        } else {
            let evicted = core::mem::replace(&mut self.buf[self.head], value);
            self.head = (self.head + 1) % self.capacity;
            Some(evicted)
        }
    }

    /// Number of retained elements.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// `true` when nothing has been pushed (or after [`clear`](Self::clear)).
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// `true` once the next push will evict.
    #[inline]
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.buf.len() == self.capacity
    }

    /// Maximum number of retained elements.
    #[inline]
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Total number of elements ever pushed, including evicted ones.
    #[inline]
    #[must_use]
    pub fn total_pushed(&self) -> u64 {
        self.pushed
    }

    /// Sequence number (0-based, monotonically increasing across the ring's
    /// lifetime) of the oldest retained element.
    #[inline]
    #[must_use]
    pub fn first_seq(&self) -> u64 {
        self.pushed - self.buf.len() as u64
    }

    /// Looks an element up by its lifetime sequence number.
    #[must_use]
    pub fn get_seq(&self, seq: u64) -> Option<&T> {
        let offset = seq.checked_sub(self.first_seq())?;
        self.get(usize::try_from(offset).ok()?)
    }

    /// Mutable access by lifetime sequence number.
    #[must_use]
    pub fn get_seq_mut(&mut self, seq: u64) -> Option<&mut T> {
        let offset = usize::try_from(seq.checked_sub(self.first_seq())?).ok()?;
        let at = (offset < self.len()).then(|| self.physical(offset))?;
        self.buf.get_mut(at)
    }

    /// Removes every element, keeping the allocation and the sequence counter.
    pub fn clear(&mut self) {
        self.buf.clear();
        self.head = 0;
    }

    #[inline]
    fn physical(&self, logical: usize) -> usize {
        let i = self.head + logical;
        if i >= self.capacity { i - self.capacity } else { i }
    }

    /// Element at logical index `i` (0 = oldest).
    #[must_use]
    pub fn get(&self, i: usize) -> Option<&T> {
        (i < self.len()).then(|| &self.buf[self.physical(i)])
    }

    /// The most recently pushed element.
    #[must_use]
    pub fn latest(&self) -> Option<&T> {
        self.len().checked_sub(1).and_then(|i| self.get(i))
    }

    /// The two contiguous halves, oldest first.
    #[must_use]
    pub fn as_slices(&self) -> (&[T], &[T]) {
        let (newer, older) = self.buf.split_at(self.head);
        (older, newer)
    }

    /// Chronological iterator (oldest → newest).
    #[must_use]
    pub fn iter(&self) -> Iter<'_, T> {
        Iter { ring: self, front: 0, back: self.len() }
    }

    /// Iterator over the most recent `n` elements, oldest first.
    #[must_use]
    pub fn tail(&self, n: usize) -> Iter<'_, T> {
        let len = self.len();
        Iter { ring: self, front: len - n.min(len), back: len }
    }
}

impl<T> Index<usize> for Ring<T> {
    type Output = T;

    fn index(&self, i: usize) -> &T {
        self.get(i).expect("Ring index out of bounds")
    }
}

impl<'a, T> IntoIterator for &'a Ring<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<T> Extend<T> for Ring<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for value in iter {
            self.push(value);
        }
    }
}

/// Chronological iterator over a [`Ring`].
#[derive(Clone, Debug)]
pub struct Iter<'a, T> {
    ring: &'a Ring<T>,
    front: usize,
    back: usize,
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        if self.front == self.back {
            return None;
        }
        let item = &self.ring.buf[self.ring.physical(self.front)];
        self.front += 1;
        Some(item)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.back - self.front;
        (n, Some(n))
    }

    #[inline]
    fn nth(&mut self, n: usize) -> Option<&'a T> {
        self.front = self.front.saturating_add(n).min(self.back);
        self.next()
    }
}

impl<T> DoubleEndedIterator for Iter<'_, T> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front == self.back {
            return None;
        }
        self.back -= 1;
        Some(&self.ring.buf[self.ring.physical(self.back)])
    }
}

impl<T> ExactSizeIterator for Iter<'_, T> {}
impl<T> FusedIterator for Iter<'_, T> {}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::collections::VecDeque;
    use proptest::prelude::*;
    use std::vec::Vec;

    #[test]
    #[should_panic(expected = "non-zero")]
    fn zero_capacity_is_rejected() {
        let _ = Ring::<u8>::with_capacity(0);
    }

    #[test]
    fn sequence_numbers_survive_eviction() {
        let mut ring = Ring::with_capacity(2);
        ring.extend([10, 11, 12]);
        assert_eq!(ring.first_seq(), 1);
        assert_eq!(ring.get_seq(0), None);
        assert_eq!(ring.get_seq(1), Some(&11));
        assert_eq!(ring.get_seq(2), Some(&12));
        assert_eq!(ring.get_seq(3), None);
        assert_eq!(ring.get_seq_mut(0), None);
        assert_eq!(ring.get_seq_mut(3), None);
        *ring.get_seq_mut(2).unwrap() += 5;
        assert_eq!(ring.iter().copied().collect::<Vec<_>>(), [11, 17]);
    }

    #[test]
    fn tail_and_slices() {
        let mut ring = Ring::with_capacity(4);
        ring.extend(0..6);
        assert_eq!(ring.tail(2).copied().collect::<Vec<_>>(), [4, 5]);
        assert_eq!(ring.tail(99).len(), 4);
        let (a, b) = ring.as_slices();
        assert_eq!([a, b].concat(), [2, 3, 4, 5]);
    }

    proptest! {
        /// The ring must be observationally identical to a bounded VecDeque.
        #[test]
        fn behaves_like_bounded_deque(cap in 1usize..32, ops in proptest::collection::vec(any::<i32>(), 0..200)) {
            let mut ring = Ring::with_capacity(cap);
            let mut model = VecDeque::new();
            for v in ops {
                let evicted = ring.push(v);
                model.push_back(v);
                let expected = (model.len() > cap).then(|| model.pop_front()).flatten();
                prop_assert_eq!(evicted, expected);
                prop_assert_eq!(ring.len(), model.len());
                prop_assert!(ring.iter().eq(model.iter()));
                prop_assert!(ring.iter().rev().eq(model.iter().rev()));
                prop_assert_eq!(ring.latest(), model.back());
                for (i, v) in model.iter().enumerate() {
                    prop_assert_eq!(&ring[i], v);
                }
            }
        }
    }
}
