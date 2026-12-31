//! Cutting a stream into chapters: the best division of the past, and how much of it is certain.
//!
//! A sample is a point: what each program used, say. A *chapter* is a stretch in which the points stay
//! around one centre. Any stream can be cut in many ways; the best one makes the smallest sum of
//!
//! * the squared distances of all points from the centre of their chapter, each times its weight (how long
//!   that sample stands for), and
//! * a fixed `penalty` for every chapter, so that a new one has to be worth it.
//!
//! That sum has one optimum, and [`Chapters`] finds it by dynamic programming over the last cut:
//! F(e) = min over s of F(s) + cost(s, e) + penalty. Most beginnings s can be ruled out for good on the way
//! (Killick, Fearnhead and Eckley, "Optimal Detection of Changepoints With a Linear Computational Cost",
//! 2012), and as soon as all that are left agree about a cut, no future sample can move it: it is
//! *certain*, and what lies before it is handed out and forgotten.
//!
//! Where nothing changes, nothing can be ruled out. Then only [`MOST`] beginnings are kept, the older the
//! sparser, and the division is the best one that uses those.

use alloc::vec::Vec;

/// Beginnings of the present chapter that are kept in mind at most.
pub const MOST: usize = 512;

/// A place where one chapter may end and the next begin.
#[derive(Clone, Debug)]
struct Cut {
    at: u64,
    /// The smallest sum for everything before it, and the cut before it that this takes.
    before: f64,
    from: u64,
    /// Once there is this much weight, the present chapter cannot have begun here any more.
    until: f64,
    /// The weight before it, and the weighted sums of the points and of their squared lengths.
    weight: f64,
    sums: Vec<f64>,
    squares: f64,
}

/// A stretch of a stream that stays around one centre.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    /// Its first sample.
    pub start: u64,
    /// The first one after it.
    pub end: u64,
    /// What its samples weigh together.
    pub weight: f64,
    /// The weighted sum of its points; coordinates that are missing at the end are zero.
    pub sums: Vec<f64>,
}

/// Divides a stream of points into chapters. See the [module docs](self).
#[derive(Clone, Debug)]
pub struct Chapters {
    least: f64,
    penalty: f64,
    len: u64,
    weight: f64,
    sums: Vec<f64>,
    squares: f64,
    /// In the order of time. The first is certain; the others are where the present chapter may have begun,
    /// and the cuts that would come before.
    cuts: Vec<Cut>,
}

impl Chapters {
    /// Chapters that weigh at least `least`, and are worth `penalty` each.
    #[must_use]
    pub fn new(least: f64, penalty: f64) -> Self {
        let (sums, cuts) = (Vec::new(), Vec::new());
        let mut new = Self { least, penalty, len: 0, weight: 0.0, sums, squares: 0.0, cuts };
        new.begin(0.0, 0);
        new
    }

    /// Notes that a chapter may begin with the next sample.
    fn begin(&mut self, before: f64, from: u64) {
        let (sums, squares) = (self.sums.clone(), self.squares);
        self.cuts.push(Cut { at: self.len, before, from, until: f64::INFINITY, weight: self.weight, sums, squares });
    }

    /// Takes the next point, given by its `weight` (more than 0) and its coordinates that are not zero, and
    /// returns the chapters that have become certain by it.
    pub fn push(&mut self, weight: f64, point: &[(usize, f32)]) -> Vec<Stretch> {
        for &(i, v) in point {
            if self.sums.len() <= i {
                self.sums.resize(i + 1, 0.0);
            }
            self.sums[i] += weight * f64::from(v);
            self.squares += weight * f64::from(v) * f64::from(v);
        }
        self.len += 1;
        self.weight += weight;
        let now = self.weight;
        let long_enough = now - self.least;
        let possible = |cut: &Cut| cut.weight <= long_enough && now < cut.until;
        let costs: Vec<Option<f64>> =
            self.cuts.iter().map(|cut| possible(cut).then(|| cut.before + self.cost(cut))).collect();
        let best = self.cuts.iter().zip(&costs).filter_map(|(cut, cost)| Some((cut.at, (*cost)?)));
        let Some((from, least_cost)) = best.min_by(|a, b| a.1.total_cmp(&b.1)) else { return Vec::new() };
        let total = least_cost + self.penalty;
        // Whoever costs as much even without paying for a new chapter can never catch up with one that begins
        // now, as soon as that can be a chapter.
        for (cut, _) in self.cuts.iter_mut().zip(&costs).filter(|(_, cost)| cost.is_some_and(|cost| cost >= total)) {
            cut.until = cut.until.min(now + self.least);
        }
        self.begin(total, from);
        self.thin_out(from);
        self.settle()
    }

    /// What the present chapter costs if it began at `cut`.
    fn cost(&self, cut: &Cut) -> f64 {
        let (known, new) = self.sums.split_at(cut.sums.len());
        let known: f64 = known.iter().zip(&cut.sums).map(|(now, then)| (now - then) * (now - then)).sum();
        let new: f64 = new.iter().map(|now| now * now).sum();
        // Rounding must not make a perfect chapter better than perfect.
        (self.squares - cut.squares - (known + new) / (self.weight - cut.weight)).max(0.0)
    }

    /// If there are too many beginnings, rules out every other one of the older half.
    fn thin_out(&mut self, best: u64) {
        let open = self.cuts.iter().filter(|cut| self.weight < cut.until).count();
        if open > MOST {
            let now = self.weight;
            let old = self.cuts.iter_mut().filter(|cut| now < cut.until).take(open / 2);
            old.skip(1).step_by(2).filter(|cut| cut.at != best).for_each(|cut| cut.until = now);
        }
    }

    /// Hands out the chapters that every possible beginning agrees about.
    fn settle(&mut self) -> Vec<Stretch> {
        // Go back from all of them at once, always from the latest, until all ways have met.
        let mut needed: Vec<bool> = self.cuts.iter().map(|cut| self.weight < cut.until).collect();
        let mut ways = needed.iter().filter(|&&n| n).count();
        let mut meeting = 0;
        for i in (0..self.cuts.len()).rev().filter(|&i| i > 0) {
            if !needed[i] {
                continue;
            }
            if ways == 1 {
                meeting = i;
                break;
            }
            let from = self.index(self.cuts[i].from);
            if needed[from] {
                ways -= 1;
            }
            needed[from] = true;
        }
        let certain = self.way_to(meeting);
        let mut i = 0;
        self.cuts.retain(|_| {
            i += 1;
            needed[i - 1] && i > meeting
        });
        certain
    }

    fn index(&self, at: u64) -> usize {
        self.cuts.partition_point(|cut| cut.at < at)
    }

    /// The chapters of the best division up to the `i`-th cut.
    fn way_to(&self, mut i: usize) -> Vec<Stretch> {
        let mut way = Vec::new();
        while i > 0 {
            let from = self.index(self.cuts[i].from);
            way.push(Self::stretch(&self.cuts[from], &self.cuts[i]));
            i = from;
        }
        way.reverse();
        way
    }

    fn stretch(from: &Cut, to: &Cut) -> Stretch {
        let then = from.sums.iter().copied().chain(core::iter::repeat(0.0));
        let sums = to.sums.iter().zip(then).map(|(to, from)| to - from).collect();
        Stretch { start: from.at, end: to.at, weight: to.weight - from.weight, sums }
    }

    /// The best division of what is not certain yet, up to now. The last chapter is still going on.
    #[must_use]
    pub fn open(&self) -> Vec<Stretch> {
        let last = &self.cuts[self.cuts.len() - 1];
        if last.at == self.len {
            return self.way_to(self.cuts.len() - 1);
        }
        // Too short for a chapter so far.
        let (weight, sums) = (self.weight, self.sums.clone());
        let now = Cut { at: self.len, before: 0.0, from: 0, until: 0.0, weight, sums, squares: 0.0 };
        alloc::vec![Self::stretch(last, &now)]
    }

    /// Ends the present chapter here, whatever comes next, and hands out all that was open.
    pub fn end(&mut self) -> Vec<Stretch> {
        let mut open = self.open();
        open.retain(|c| c.end > c.start);
        self.cuts.clear();
        self.begin(0.0, 0);
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use proptest::prelude::*;

    /// A weight, a point.
    type Sample = (f64, [f32; 2]);

    fn weight(samples: &[Sample]) -> f64 {
        samples.iter().map(|(w, _)| w).sum()
    }

    fn cost(samples: &[Sample]) -> f64 {
        (0..2)
            .map(|d| {
                let mean = samples.iter().map(|(w, p)| w * f64::from(p[d])).sum::<f64>() / weight(samples);
                samples.iter().map(|(w, p)| w * (f64::from(p[d]) - mean).powi(2)).sum::<f64>()
            })
            .sum()
    }

    /// The smallest sum there is, by trying every cut.
    fn smallest(samples: &[Sample], least: f64, penalty: f64) -> f64 {
        let mut f = vec![f64::INFINITY; samples.len() + 1];
        f[0] = 0.0;
        for e in 1..=samples.len() {
            f[e] = (0..e)
                .filter(|&s| weight(&samples[s..e]) >= least)
                .map(|s| f[s] + cost(&samples[s..e]) + penalty)
                .fold(f64::INFINITY, f64::min);
        }
        f[samples.len()]
    }

    fn sparse(p: [f32; 2]) -> Vec<(usize, f32)> {
        p.into_iter().enumerate().filter(|&(_, v)| v != 0.0).collect()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]

        #[test]
        fn no_division_is_better(
            levels in prop::collection::vec((prop_oneof![1usize..5, 1usize..25], prop::array::uniform2(0f32..4.0), 0f32..1.0), 1..12),
            seed in any::<u64>(),
            least in 1u32..7,
            uneven in any::<bool>(),
            penalty in 0.01f64..20.0,
        ) {
            let mut rng = crate::rng::Pcg32::new(seed, 1);
            let mut noise = move |scale: f32| (rng.next_u32() >> 16) as f32 / 65536.0 * scale;
            let samples: Vec<Sample> = levels
                .iter()
                .flat_map(|&(n, level, scale)| (0..n).map(move |_| (level, scale)))
                .map(|(level, scale)| {
                    let point = level.map(|l| if l < 1.0 { 0.0 } else { l + noise(scale) });
                    // Weights are sums of powers of two, so that adding them up in any order is exact.
                    (if uneven { f64::from((noise(4.0) * 4.0) as u8 + 1) / 4.0 } else { 1.0 }, point)
                })
                .collect();
            let least = f64::from(least);
            let mut chapters = Chapters::new(least, penalty);
            let mut certain: Vec<Stretch> = Vec::new();
            for (i, &(w, p)) in samples.iter().enumerate() {
                certain.extend(chapters.push(w, &sparse(p)));
                let all: Vec<Stretch> = certain.iter().cloned().chain(chapters.open()).collect();
                // Without a gap from the first sample to the last,
                prop_assert_eq!(all[0].start, 0);
                prop_assert_eq!(all[all.len() - 1].end, i as u64 + 1);
                prop_assert!(all.windows(2).all(|w| w[0].end == w[1].start));
                if weight(&samples[..=i]) < least {
                    continue;
                }
                // of the right length, about the right points, and as good as can be.
                let mut sum = 0.0;
                for c in &all {
                    let part = &samples[c.start as usize..c.end as usize];
                    prop_assert!(weight(part) >= least && weight(part) == c.weight);
                    for d in 0..2 {
                        let exact: f64 = part.iter().map(|(w, p)| w * f64::from(p[d])).sum();
                        prop_assert!((exact - c.sums.get(d).copied().unwrap_or(0.0)).abs() < 1e-6);
                    }
                    sum += cost(part) + penalty;
                }
                let best = smallest(&samples[..=i], least, penalty);
                prop_assert!((sum - best).abs() < 1e-6, "{sum} is not {best} at {i}");
            }
        }
    }

    #[test]
    fn a_long_silence_is_one_chapter_in_little_memory() {
        let mut chapters = Chapters::new(5.0, 3.0);
        let mut rng = crate::rng::Pcg32::new(1, 1);
        let mut certain = Vec::new();
        for i in 0..30_000u32 {
            let level = if (20_000..20_040).contains(&i) { 2.0 } else { 0.0 };
            let v = level + (rng.next_u32() >> 16) as f32 / 65536.0 * 0.2;
            certain.extend(chapters.push(1.0, &[(0, v), (3, 1.0)]));
            assert!(chapters.cuts.len() <= MOST + 8, "{} cuts at {i}", chapters.cuts.len());
        }
        certain.extend(chapters.open());
        let cuts: Vec<(u64, u64)> = certain.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!(cuts, [(0, 20_000), (20_000, 20_040), (20_040, 30_000)]);
        assert!(certain[0].end == 20_000 && (certain[1].sums[3] - 40.0).abs() < 1e-9);
    }

    #[test]
    fn it_can_be_ended_at_any_time() {
        let mut chapters = Chapters::new(4.0, 1.0);
        assert!(chapters.end().is_empty() && chapters.open().iter().all(|c| c.start == c.end));
        chapters.push(0.5, &[(1, 2.0)]);
        assert_eq!(chapters.end(), [Stretch { start: 0, end: 1, weight: 0.5, sums: vec![0.0, 1.0] }]);
        for _ in 0..9 {
            assert!(chapters.push(1.0, &[]).is_empty(), "one chapter so far, and nothing is certain about its end");
        }
        assert_eq!(chapters.end(), [Stretch { start: 1, end: 10, weight: 9.0, sums: vec![0.0, 0.0] }]);
        assert!(chapters.end().is_empty());
    }
}
