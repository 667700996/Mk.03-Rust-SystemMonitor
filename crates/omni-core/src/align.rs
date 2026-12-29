//! Lining up two series that tell the same story at a different pace.
//!
//! Two runs of the same job never keep the same time: one compiles a little longer, the
//! other starts a little later. [`align`] finds the pairing of samples that costs least,
//! where a pair costs the difference of its values and every sample one series lingers
//! costs a `patience` on top (dynamic time warping; Sakoe & Chiba, 1978). The cheapest
//! of all pairings is found, not merely a good one.
//!
//! The textbook method keeps a table of every pair, 600 MB for two recordings of two and
//! a half hours. Here two rows are enough: the cheapest way through the middle row is
//! found from both ends, then each half is solved in turn (Hirschberg, 1975). That
//! doubles the work, but makes the memory grow with the length, not with its square.
//!
//! One series may stop before the other has told everything. So the pairing begins at
//! both beginnings but ends where either series does, at the end with the lowest cost
//! per sample; what the longer one still has to tell is left alone. Finding that end
//! takes one more pass over all pairs.

use alloc::vec::Vec;

/// Pairs every sample of `a` with one of `b`: the result holds, per sample of `a`, the
/// index of the last sample of `b` it is paired with. It never decreases. If `b` stops
/// first, it is shorter than `a`. Empty if either series is.
///
/// ```
/// use omni_core::align::align;
///
/// let before = [1, 1, 9, 9, 1, 1, 1];
/// let after = [1, 1, 1, 1, 9, 9, 9, 1, 1];
/// // The bursts meet, though one starts later and lasts longer.
/// let pairs = align(&after, &before, 1);
/// assert!(pairs[4..7].iter().all(|&j| before[j as usize] == 9));
/// ```
#[must_use]
pub fn align(a: &[u16], b: &[u16], patience: u32) -> Vec<u32> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut aligner = Aligner { a, b, patience: u64::from(patience), from: Vec::new(), to: Vec::new() };
    let (last_a, last_b) = aligner.end();
    let mut pairs = alloc::vec![0; last_a + 1];
    aligner.solve((0, last_a), (0, last_b), &mut pairs);
    pairs
}

struct Aligner<'a> {
    a: &'a [u16],
    b: &'a [u16],
    patience: u64,
    /// Cost of the cheapest way from the start to each column of the middle row, and
    /// from each column of the row after it to the end.
    from: Vec<u64>,
    to: Vec<u64>,
}

/// Fills `row` with the cheapest cost from the first pair of `a` and `b` to each pair of
/// the last sample of `a`.
fn sweep<'s>(
    a: impl Iterator<Item = &'s u16>,
    b: &(impl Iterator<Item = &'s u16> + Clone),
    patience: u64,
    row: &mut Vec<u64>,
    mut after_each: impl FnMut(&[u64]),
) {
    row.clear();
    for (i, &x) in a.enumerate() {
        // Costs of the pairs before (same sample of a) and diagonally before.
        let (mut left, mut diagonal) = (u64::MAX / 2, if i == 0 { 0 } else { u64::MAX / 2 });
        if i == 0 {
            row.resize(b.clone().count(), u64::MAX / 2);
        }
        for (cell, &y) in row.iter_mut().zip(b.clone()) {
            let best = diagonal.min(left.min(*cell) + patience);
            diagonal = *cell;
            left = best + u64::from(x.abs_diff(y));
            *cell = left;
        }
        after_each(row);
    }
}

impl Aligner<'_> {
    /// The pair to end at: one of them is the last of its series.
    fn end(&mut self) -> (usize, usize) {
        let (last_a, last_b) = (self.a.len() - 1, self.b.len() - 1);
        let mut ends = Vec::with_capacity(self.a.len() + self.b.len());
        let mut i = 0;
        sweep(self.a.iter(), &self.b.iter(), self.patience, &mut self.from, |row| {
            ends.push((row[last_b], i, last_b));
            i += 1;
        });
        ends.extend(self.from.iter().enumerate().map(|(j, &cost)| (cost, last_a, j)));
        // Compares cost per sample, without dividing. Of equals, the longest is taken.
        let samples = |i: usize, j: usize| (i + j + 2) as u128;
        let cheaper = |x: &(u64, usize, usize), y: &(u64, usize, usize)| {
            let per_sample = u128::from(x.0) * samples(y.1, y.2);
            per_sample.cmp(&(u128::from(y.0) * samples(x.1, x.2))).then((y.1 + y.2).cmp(&(x.1 + x.2)))
        };
        ends.into_iter().min_by(cheaper).map_or((last_a, last_b), |(_, i, j)| (i, j))
    }

    /// Finds the cheapest way from pair (a0, b0) to pair (a1, b1).
    fn solve(&mut self, (a0, a1): (usize, usize), (b0, b1): (usize, usize), pairs: &mut [u32]) {
        if a0 == a1 {
            pairs[a0] = b1 as u32;
            return;
        }
        let middle = a0.midpoint(a1);
        let (a, b, patience) = (self.a, &self.b[b0..=b1], self.patience);
        sweep(a[a0..=middle].iter(), &b.iter(), patience, &mut self.from, |_| {});
        sweep(a[middle + 1..=a1].iter().rev(), &b.iter().rev(), patience, &mut self.to, |_| {});
        // From the middle row the way goes on in the same column, or in the next.
        let last = b.len() - 1;
        let steps = (0..=last).flat_map(|j| [(j, j, patience), (j, j + 1, 0)]).filter(|s| s.1 <= last);
        let cheapest = steps.min_by_key(|&(j, next, wait)| self.from[j] + self.to[last - next] + wait);
        let Some((j, next, _)) = cheapest else { return };
        self.solve((a0, middle), (b0, b0 + j), pairs);
        self.solve((middle + 1, a1), (b0 + next, b1), pairs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The cheapest cost of ending at each pair, by the textbook table.
    fn table(a: &[u16], b: &[u16], patience: u64) -> Vec<Vec<u64>> {
        let mut rows: Vec<Vec<u64>> = Vec::new();
        for (i, &x) in a.iter().enumerate() {
            let mut row = Vec::new();
            for (j, &y) in b.iter().enumerate() {
                let far = u64::MAX / 2;
                let up = if i > 0 { rows[i - 1][j] + patience } else { far };
                let left = if j > 0 { row[j - 1] + patience } else { far };
                let diagonal = if i > 0 && j > 0 { rows[i - 1][j - 1] } else { far };
                let best = if i == 0 && j == 0 { 0 } else { up.min(left).min(diagonal) };
                row.push(best + u64::from(x.abs_diff(y)));
            }
            rows.push(row);
        }
        rows
    }

    /// What `pairs` costs, with the columns it skips paired where they cost least.
    fn cost(a: &[u16], b: &[u16], patience: u64, pairs: &[u32]) -> u64 {
        // Between two rows the way either steps down or diagonally, then right to the pair.
        let mut total = 0;
        let mut at = 0;
        for (i, (&x, &pair)) in a.iter().zip(pairs).enumerate() {
            let end = pair as usize;
            let right = |start: usize| -> u64 {
                let values: u64 = b[start..=end].iter().map(|&y| u64::from(x.abs_diff(y))).sum();
                values + (end - start) as u64 * patience
            };
            total += match i {
                0 => right(0),
                _ if end > at => (right(at) + patience).min(right(at + 1)),
                _ => right(at) + patience,
            };
            at = end;
        }
        total
    }

    #[test]
    fn a_series_is_its_own_match_and_an_empty_one_has_none() {
        let a: Vec<u16> = (0..200u32).map(|i| (i * 7_919 % 10_000) as u16).collect();
        assert!(align(&a, &a, 100).iter().enumerate().all(|(i, &j)| i == j as usize));
        assert!(align(&a, &[], 1).is_empty() && align(&[], &a, 1).is_empty());
        assert_eq!((align(&a, &[a[0]], 1), align(&[a[0]], &a, 1)), (alloc::vec![0], alloc::vec![0]));
    }

    proptest! {
        #[test]
        fn no_pairing_is_cheaper(
            a in proptest::collection::vec(0u16..60, 1..40),
            b in proptest::collection::vec(0u16..60, 1..40),
            patience in 0u32..30,
        ) {
            let pairs = align(&a, &b, patience);
            prop_assert!(pairs.windows(2).all(|w| w[0] <= w[1]));
            let (i, j) = (pairs.len() - 1, *pairs.last().unwrap() as usize);
            prop_assert!(i == a.len() - 1 || j == b.len() - 1, "ends at {i}, {j}");
            let patience = u64::from(patience);
            let table = table(&a, &b, patience);
            prop_assert_eq!(cost(&a, &b, patience, &pairs), table[i][j]);
            // Nor does any other end cost less per sample.
            let samples = |i: usize, j: usize| (i + j + 2) as u64;
            for (p, row) in table.iter().enumerate() {
                for (q, &cost) in row.iter().enumerate().filter(|&(q, _)| p == a.len() - 1 || q == b.len() - 1) {
                    prop_assert!(table[i][j] * samples(p, q) <= cost * samples(i, j));
                }
            }
        }
    }
}
