//! Where to put things on a map, so that what belongs together is near and everything else is not.
//!
//! A distance on a map is a promise, and a flat one cannot keep them all. This layout asks for little: things that are
//! [tied](Layout::tie) want to be a certain distance apart, and all others *at least* some distance, because "they
//! have nothing to do with each other" does not say how much. The sum of all squares by which the map breaks these
//! promises is its *stress*.
//!
//! It is brought down by majorisation (de Leeuw, 1977): with everything else held still, the stress of one point lies
//! below a round bowl that touches it where the point is. The bottom of a bowl is known without searching, and because
//! this one is round, the best place *inside the frame* is the nearest one to it. So no step ever makes the map worse,
//! no matter how the frame cuts in. A step that goes on to nearly twice the way still does not, and gets there sooner.
//!
//! ```
//! use omni_core::atlas::Layout;
//!
//! let mut map = Layout::new(3, (4.0, 2.0), 1.5, 7);
//! map.tie(0, 1, 0.5);
//! map.settle(1_000);
//! assert!((map.distance(0, 1) - 0.5).abs() < 0.01 && map.distance(0, 2) > 1.49);
//! assert!(map.stress() < 0.001);
//! ```

use crate::math::{clamp, inverse_sqrt, sqrt};
use crate::rng::Pcg32;
use alloc::vec::Vec;

/// How far a step goes, where 1 is to the bottom of the bowl. Below 2 no step can make the map worse.
const STRIDE: f64 = 1.8;
/// A round in which no point went farther than this, in units of what is apart, is the last one.
const STILL: f64 = 1e-4;

/// Points in a frame.
#[derive(Clone, Debug)]
pub struct Layout {
    size: (f64, f64),
    apart: f64,
    /// Distances wanted by those that are tied, by row and column; zero for all others.
    ties: Vec<f64>,
    points: Vec<(f64, f64)>,
}

impl Layout {
    /// `count` points anywhere in a frame of this `size`. Those that are not tied want to be `apart` or farther.
    #[must_use]
    pub fn new(count: usize, size: (f64, f64), apart: f64, seed: u64) -> Self {
        let mut rng = Pcg32::new(seed, 0x4D41_5053);
        let points = (0..count).map(|_| (rng.next_f64() * size.0, rng.next_f64() * size.1)).collect();
        Self { size, apart, ties: alloc::vec![0.0; count * count], points }
    }

    /// Two different points want to be exactly this far from each other, which is more than zero.
    pub fn tie(&mut self, a: usize, b: usize, distance: f64) {
        let n = self.points.len();
        if a != b && distance > 0.0 {
            self.ties[a * n + b] = distance;
            self.ties[b * n + a] = distance;
        }
    }

    /// Puts a point somewhere, but not outside the frame.
    pub fn place(&mut self, i: usize, (x, y): (f64, f64)) {
        self.points[i] = (clamp(x, 0.0, self.size.0), clamp(y, 0.0, self.size.1));
    }

    /// Where the points are.
    #[must_use]
    pub fn points(&self) -> &[(f64, f64)] {
        &self.points
    }

    /// How far two points are from each other.
    #[must_use]
    pub fn distance(&self, a: usize, b: usize) -> f64 {
        length(self.points[a], self.points[b])
    }

    /// The distance that is wanted between two points that are `now` so far from each other.
    fn wanted(&self, a: usize, b: usize, now: f64) -> f64 {
        let tie = self.ties[a * self.points.len() + b];
        if tie > 0.0 { tie } else { now.max(self.apart) }
    }

    /// How far off the map is: the root of all squared errors, as a share of the distances that are wanted. 0 is a map
    /// that keeps every promise.
    #[must_use]
    pub fn stress(&self) -> f64 {
        let (mut off, mut all) = (0.0, 0.0);
        for a in 0..self.points.len() {
            for b in 0..a {
                let now = self.distance(a, b);
                let gap = now - self.wanted(a, b, now);
                off += gap * gap;
                // Whoever is far enough away does not make the map any better by being farther.
                let least = self.wanted(a, b, 0.0);
                all += least * least;
            }
        }
        if all > 0.0 { sqrt(off / all) } else { 0.0 }
    }

    /// Moves every point once. Returns the farthest that one went.
    pub fn step(&mut self) -> f64 {
        let (n, mut farthest) = (self.points.len(), 0.0f64);
        for i in 0..n {
            let (x, y) = self.points[i];
            let mut bottom = (0.0, 0.0);
            for j in (0..n).filter(|j| *j != i) {
                let (ox, oy) = self.points[j];
                let now = length((x, y), (ox, oy));
                // Two in the same place may part in any direction, as long as it is not the same one.
                let (dx, dy) = match now {
                    0.0 if i < j => (1.0, 0.0),
                    0.0 => (-1.0, 0.0),
                    _ => ((x - ox) / now, (y - oy) / now),
                };
                let wanted = self.wanted(i, j, now);
                bottom = (bottom.0 + ox + dx * wanted, bottom.1 + oy + dy * wanted);
            }
            if n > 1 {
                let others = (n - 1) as f64;
                let to = |from: f64, bottom: f64| from + STRIDE * (bottom / others - from);
                self.place(i, (to(x, bottom.0), to(y, bottom.1)));
                let (nx, ny) = self.points[i];
                farthest = farthest.max(sqrt((nx - x) * (nx - x) + (ny - y) * (ny - y)));
            }
        }
        farthest
    }

    /// Moves the points until they rest, or so many times. Returns how often they were moved.
    pub fn settle(&mut self, most: usize) -> usize {
        (1..=most).find(|_| self.step() <= STILL * self.apart).unwrap_or(most)
    }
}

/// How far two points are from each other. A map needs hundreds of thousands of these, but not to the last digit.
fn length((ax, ay): (f64, f64), (bx, by): (f64, f64)) -> f64 {
    let square = (ax - bx) * (ax - bx) + (ay - by) * (ay - by);
    if !(1e-300..1e300).contains(&square) {
        return sqrt(square);
    }
    square * inverse_sqrt(square)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The sum of the squares, which is what no step may raise.
    fn raw(map: &Layout) -> f64 {
        let n = map.points.len();
        let pairs = (0..n).flat_map(|a| (0..a).map(move |b| (a, b)));
        pairs.map(|(a, b)| (map.distance(a, b), a, b)).map(|(d, a, b)| (d - map.wanted(a, b, d)).powi(2)).sum()
    }

    proptest! {
        #[test]
        fn no_step_makes_it_worse_and_none_leads_out_of_the_frame(
            n in 1usize..12,
            seed in any::<u64>(),
            size in (0.1f64..5.0, 0.1f64..5.0),
            apart in 0.01f64..4.0,
            ties in proptest::collection::vec((0usize..12, 0usize..12, 0.01f64..4.0), 0..20),
            stacked in any::<bool>(),
        ) {
            let mut map = Layout::new(n, size, apart, seed);
            ties.iter().filter(|t| t.0 < n && t.1 < n).for_each(|t| map.tie(t.0, t.1, t.2));
            if stacked {
                (0..n).for_each(|i| map.place(i, (9.0, -9.0)));
            }
            let mut before = raw(&map);
            for _ in 0..40 {
                map.step();
                let now = raw(&map);
                prop_assert!(now <= before + 1e-9 * before.max(1.0), "{before} became {now}");
                prop_assert!(map.points().iter().all(|p| (0.0..=size.0).contains(&p.0) && (0.0..=size.1).contains(&p.1)));
                before = now;
            }
        }
    }

    #[test]
    fn a_map_that_can_be_right_becomes_right() {
        // The corners and the middle of a rectangle, from their distances alone.
        let there: [(f64, f64); 5] = [(0.5, 0.5), (2.5, 0.5), (0.5, 1.5), (2.5, 1.5), (1.5, 1.0)];
        let best = (0..8).map(|seed| {
            let mut map = Layout::new(there.len(), (4.0, 3.0), 9.0, seed);
            for (a, p) in there.iter().enumerate() {
                for (b, q) in there.iter().enumerate().take(a) {
                    map.tie(a, b, ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt());
                }
            }
            map.settle(5_000);
            map.stress()
        });
        assert!(best.fold(f64::INFINITY, f64::min) < 1e-3);
    }

    #[test]
    fn lengths_are_as_good_as_a_map_needs() {
        let mut rng = Pcg32::new(1, 1);
        for i in 0..10_000 {
            let scale = 10f64.powi(i % 300 - 160);
            let [ax, ay, bx, by] = [0; 4].map(|_| (rng.next_f64() - 0.5) * scale);
            let (long, exact) = (length((ax, ay), (bx, by)), ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt());
            assert!((long - exact).abs() <= 1e-11 * exact, "{long}, not {exact}");
        }
        assert_eq!(length((1.0, 2.0), (1.0, 2.0)), 0.0);
    }

    #[test]
    fn stress_is_what_is_off_as_a_share_of_what_is_wanted() {
        let mut map = Layout::new(3, (10.0, 10.0), 2.0, 0);
        [(0.0, 0.0), (3.0, 0.0), (0.0, 1.0)].into_iter().enumerate().for_each(|(i, p)| map.place(i, p));
        map.tie(0, 1, 4.0);
        // 0–1 is one short of four, 0–2 one short of two, 1–2 far enough: √(2 / (16 + 4 + 4)).
        assert!((map.stress() - (2.0f64 / 24.0).sqrt()).abs() < 1e-12);
        assert_eq!(Layout::new(1, (1.0, 1.0), 1.0, 0).stress(), 0.0);
        assert_eq!(Layout::new(0, (1.0, 1.0), 1.0, 0).settle(9), 1);
    }
}
