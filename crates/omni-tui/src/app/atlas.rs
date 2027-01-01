//! The atlas: which programs move together, as a map to look at.
//!
//! Every program that worked is a summit. Two whose work rises and falls together, more than their work moved against
//! each other in time does, are *tied*: they lie near each other, and a ridge runs between them. All others only have
//! to keep their distance, because "nothing to do with each other" does not say how far. How well a flat map can keep
//! all of that is part of the answer: [`Atlas::off`].

use super::chapters::length;
use super::customs::Ledger;
use omni_core::accord::{Accord, Accords};
use omni_core::atlas::Layout;
use omni_core::mine::discoveries;
use omni_maths::real::ln_1p;
use std::sync::Arc;

/// Programs on the map: those that worked the most.
const PROGRAMS: usize = 24;
/// Fewest pieces of time a map is drawn from.
pub const SAMPLES: usize = 120;
/// Bearable share of flukes among the ties.
const FLUKES: f64 = 0.1;
/// How likely luck may be between two of which one starts the other.
const KIN: f64 = 0.5;
/// A tie weaker than this is too weak to be drawn, though it may be no fluke: it explains less than a tenth.
const WEAK: f64 = 0.3;
/// What is slower than this share of the past is not compared: that two had the same busy hour makes no friends.
const SLOW: usize = 8;
/// A friendship has to rest on more than so many moments. With fewer, the jobs of a slow timer would pass for friends.
const MOMENTS: usize = 3;
/// The CPU of a live process is measured anew after so many milliseconds. A shorter piece of time would repeat it, and
/// what is repeated ten times is not ten times the evidence.
const REFRESH_MS: u64 = 900;
/// The map is so much wider than it is high, as most windows are.
pub const SIZE: (f64, f64) = (2.6, 1.0);
/// How near two that always move together are, as a share of what is apart. They still need room for their names.
const NEAR: f64 = 0.35;
/// Maps begun from chance, and how often their points are moved before the best of them is chosen.
const TRIES: u64 = 6;
const FIRST: usize = 60;
/// How often the points of that one, or of a map that goes on from an earlier one, may be moved.
const ROUNDS: usize = 300;

/// What one program did, in pieces of time.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// Its name.
    pub name: Arc<str>,
    /// The names of the programs that started one of its processes.
    pub parents: Vec<Arc<str>>,
    /// Its CPU in percent of a core, on average over each piece.
    pub values: Vec<f64>,
    /// The most in any sample, and the mean of those in which it was at work.
    pub high: f64,
    /// See `high`.
    pub usual: f64,
}

/// A program on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Summit {
    /// Its name.
    pub name: Arc<str>,
    /// Where it lies, inside of [`SIZE`].
    pub at: (f64, f64),
    /// Which range it belongs to.
    pub range: usize,
    /// The most CPU it ever used, and the mean while it was at work, in percent of a core.
    pub high: f64,
    /// See `high`.
    pub usual: f64,
    /// What it did in every piece of time, on average.
    pub values: Vec<f32>,
}

/// Two programs that move together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tie {
    /// The two, by their places among the summits.
    pub ends: (usize, usize),
    /// How well they agree, how far one is behind, and how likely that is by luck.
    pub accord: Accord,
    /// One of them starts the other.
    pub kin: bool,
}

/// The map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atlas {
    /// The programs, those of the busiest range first.
    pub summits: Vec<Summit>,
    /// Those that move together, the closest first.
    pub ties: Vec<Tie>,
    /// How many ranges there are, programs that stand alone among them.
    pub ranges: usize,
    /// How far those should be from each other that do not move together.
    pub apart: f64,
    /// How far off the map is, as a share of the distances it should show.
    pub off: f64,
    /// Pairs that were compared.
    pub pairs: usize,
    /// Programs that worked at all; the map has only the busiest of them.
    pub programs: usize,
    /// Samples it rests on, how many of them went into one piece of time, and the milliseconds from first to last.
    /// Without a map `piece` says how many it will take: [`Atlas::needed`].
    pub samples: usize,
    /// See `samples`.
    pub piece: usize,
    /// See `samples`.
    pub span_ms: u64,
    /// Milliseconds between two samples, as a rule.
    pub step_ms: u64,
    /// The number that the next sample had when the map was made.
    pub until: u64,
}

impl Atlas {
    /// Surveys the past that `ledger` remembers, in at most `pieces` pieces of time. What was on the map `before`
    /// stays about where it is.
    #[must_use]
    pub fn survey(ledger: &Ledger, pieces: usize, before: Option<&Self>) -> Self {
        let samples = ledger.len();
        let (span_ms, step_ms) = ledger.span_and_step_ms();
        // Without any clock there is nothing to be said about its steps.
        let held = REFRESH_MS.div_ceil(step_ms.clamp(1, REFRESH_MS)) as usize;
        let held = if step_ms == 0 { 1 } else { held };
        let piece = samples.div_ceil(pieces.max(1)).max(held).next_power_of_two();
        if samples < SAMPLES * piece {
            return Self { samples, piece, ..Self::default() };
        }
        let (columns, programs) = ledger.columns(PROGRAMS, piece);
        let until = ledger.seen();
        Self { programs, samples, piece, span_ms, step_ms, until, ..Self::draw(&columns, before) }
    }

    /// How many samples it takes to draw a map.
    #[must_use]
    pub fn needed(&self) -> usize {
        SAMPLES * self.piece.max(1)
    }

    fn draw(columns: &[Column], before: Option<&Self>) -> Self {
        let (pairs, mut ties) = ties(columns);
        let n = columns.len();
        // The one with the lowest number speaks for its range.
        let mut head: Vec<usize> = (0..n).collect();
        for tie in &ties {
            let (a, b) = (head[tie.ends.0], head[tie.ends.1]);
            head.iter_mut().filter(|h| **h == a.max(b)).for_each(|h| *h = a.min(b));
        }
        let mut heads: Vec<usize> = head.clone();
        heads.sort_unstable();
        heads.dedup();
        let map = lay_out(columns, &ties, before);
        let range = |i: usize| heads.partition_point(|h| *h < head[i]);
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|i| (range(*i), *i));
        for tie in &mut ties {
            let place = |i: usize| order.iter().position(|o| *o == i).unwrap_or(0);
            tie.ends = (place(tie.ends.0), place(tie.ends.1));
        }
        let summit = |&i: &usize| Summit {
            name: Arc::clone(&columns[i].name),
            at: map.points()[i],
            range: range(i),
            high: columns[i].high,
            usual: columns[i].usual,
            values: columns[i].values.iter().map(|v| *v as f32).collect(),
        };
        Self {
            summits: order.iter().map(summit).collect(),
            ties,
            ranges: heads.len(),
            apart: apart(n),
            off: map.stress(),
            pairs,
            ..Self::default()
        }
    }

    /// How many programs there are in a range.
    #[must_use]
    pub fn members(&self, range: usize) -> usize {
        self.summits.iter().filter(|s| s.range == range).count()
    }

    /// Where a program lies.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<usize> {
        self.summits.iter().position(|s| *s.name == *name)
    }

    /// The names of those in a range, the busiest first.
    pub fn names(&self, range: usize) -> impl Iterator<Item = &str> {
        self.summits.iter().filter(move |s| s.range == range).map(|s| &*s.name)
    }

    /// What a program did up to the sample `seq`, that one included, or to the end of the map.
    #[must_use]
    pub fn past(&self, i: usize, seq: Option<u64>) -> &[f32] {
        let values = &self.summits[i].values;
        let later = seq.map_or(0, |seq| (self.until.saturating_sub(seq + 1) / self.piece.max(1) as u64) as usize);
        &values[..values.len().saturating_sub(later)]
    }

    /// How long `lag` pieces of time are, in words: "3s", or "300ms".
    #[must_use]
    pub fn delay(&self, lag: isize) -> String {
        let ms = (lag.unsigned_abs() as u64).saturating_mul(self.piece as u64).saturating_mul(self.step_ms);
        if ms < 1_000 { format!("{ms}ms") } else { length(ms as f64 / 1e3) }
    }

    /// Everybody that a program moves with, the closest first: who, and how many samples behind it.
    pub fn friends(&self, i: usize) -> impl Iterator<Item = (usize, &Tie, isize)> {
        self.ties.iter().filter_map(move |tie| match tie.ends {
            (a, b) if a == i => Some((b, tie, tie.accord.lag)),
            (a, b) if b == i => Some((a, tie, -tie.accord.lag)),
            _ => None,
        })
    }
}

/// Which programs move together. Returns also how many pairs were compared.
fn ties(columns: &[Column]) -> (usize, Vec<Tie>) {
    let shapes: Vec<Vec<f64>> = columns.iter().map(|c| quick(&c.values)).collect();
    let kin = |i: usize, j: usize| {
        let (a, b) = (&columns[i], &columns[j]);
        a.name != b.name && (a.parents.contains(&b.name) || b.parents.contains(&a.name))
    };
    let mut found = Vec::new();
    Accords::new(&shapes).each(|i, j, accord| found.push(Tie { ends: (i, j), accord, kin: kin(i, j) }));
    let pairs = found.len();
    // Strangers have to stand out from all that luck does among so many. Relatives need no second reason to work at the
    // same time, for one starts the other: it is enough that most other places would do worse. Without that, two
    // that keep to a clock would never be believed, for they agree at every turn of it, and their chance is never small.
    let strangers = found.iter().filter(|t| !t.kin).map(|t| t.accord.chance);
    let stranger = discoveries(&strangers.collect::<Vec<f64>>(), FLUKES);
    found.retain(|t| {
        t.accord.chance <= if t.kin { KIN } else { stranger }
            && t.accord.best >= WEAK
            && lasting(&shapes[t.ends.0], &shapes[t.ends.1], t.accord.lag)
    });
    found.sort_by(|a, b| b.accord.best.total_cmp(&a.accord.best).then(a.ends.cmp(&b.ends)));
    (pairs, found)
}

/// What is left of a series without its slow part, on a scale on which twice as much is a step. The first and the last
/// have no surroundings on both sides to be compared with, and are left out.
fn quick(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    let logs: Vec<f64> = values.iter().map(|v| ln_1p(v.max(0.0))).collect();
    let mut sums = vec![0.0; n + 1];
    for (i, v) in logs.iter().enumerate() {
        sums[i + 1] = sums[i] + v;
    }
    let reach = n / SLOW / 2;
    let around = |i: usize| (sums[i + reach + 1] - sums[i - reach]) / (2 * reach + 1) as f64;
    (reach..n - reach).map(|i| logs[i] - around(i)).collect()
}

/// Whether there is still something to see without the [`MOMENTS`] at which two agree the best, each as long as the slow
/// part. Two that were started in the same minute and stopped in the same minute have only met twice, and four turns of
/// a slow timer are no more than four. `b` is `lag`
/// behind.
fn lasting(a: &[f64], b: &[f64], lag: isize) -> bool {
    let (a, b) = (&a[lag.min(0).unsigned_abs()..], &b[lag.max(0).unsigned_abs()..]);
    let length = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>();
    let both = (length(a) * length(b)).sqrt();
    let mut agreed: Vec<f64> = a.iter().zip(b).map(|(a, b)| a * b / both).collect();
    let long = (agreed.len() / SLOW).max(1);
    for _ in 0..MOMENTS {
        let mut sum: f64 = agreed[..long].iter().sum();
        let mut best = (sum, 0);
        for i in long..agreed.len() {
            sum += agreed[i] - agreed[i - long];
            if sum > best.0 {
                best = (sum, i + 1 - long);
            }
        }
        agreed[best.1..best.1 + long].fill(0.0);
    }
    agreed.iter().sum::<f64>() >= WEAK / 3.0
}

/// About as far as so many can be from each other in the frame.
fn apart(count: usize) -> f64 {
    (SIZE.0 * SIZE.1 / count.max(1) as f64).sqrt().min(SIZE.1)
}

/// Places the programs. Whoever was there before begins where it was; without a map from before, chance has a few
/// tries.
fn lay_out(columns: &[Column], ties: &[Tie], before: Option<&Atlas>) -> Layout {
    let n = columns.len();
    let apart = apart(n);
    let begin = |seed: u64| {
        let mut map = Layout::new(n, SIZE, apart, seed);
        for t in ties {
            map.tie(t.ends.0, t.ends.1, apart * (NEAR + (1.0 - NEAR) * (1.0 - t.accord.best)));
        }
        map
    };
    let known = |c: &Column| before.and_then(|b| Some(b.summits[b.find(&c.name)?].at));
    if columns.iter().any(|c| known(c).is_some()) {
        let mut map = begin(0);
        columns.iter().enumerate().filter_map(|(i, c)| Some((i, known(c)?))).for_each(|(i, at)| map.place(i, at));
        map.settle(ROUNDS);
        return map;
    }
    let maps = (0..TRIES).map(|seed| {
        let mut map = begin(seed);
        map.settle(FIRST);
        (map.stress(), map)
    });
    let mut best = maps.min_by(|a, b| a.0.total_cmp(&b.0)).map_or_else(|| begin(0), |(_, map)| map);
    best.settle(ROUNDS);
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::{Source, SyntheticSource};
    use omni_core::Pcg32;
    use omni_core::rng::{fbm, value_noise};

    /// A world whose friendships are known: groups that share what they do, and strangers that are as restless, some of
    /// them slow, some with the same busy half hour.
    fn world(seed: u64, n: usize) -> (Vec<Column>, Vec<usize>) {
        let mut rng = Pcg32::new(seed, 5);
        let mut columns = Vec::new();
        let mut group = Vec::new();
        for g in 0..12usize {
            let members = [4, 3, 3, 2, 2, 1, 1, 1, 1, 1, 1, 1][g];
            let (common, pace) = (rng.next_u64(), 4.0 + 40.0 * rng.next_f64());
            let hour = g >= 9;
            for _ in 0..members {
                let (own, strength) = (rng.next_u64(), 5.0 + 200.0 * rng.next_f64());
                let mine = 0.1 + 0.35 * rng.next_f64();
                let value = |t: usize| {
                    let t = t as f64;
                    let shared = fbm(common, t / pace, 3);
                    let v = (1.0 - mine) * shared + mine * fbm(own, t / 5.0, 3);
                    let busy = if hour { f64::from(u8::from((0.3..0.55).contains(&(t / n as f64)))) } else { 1.0 };
                    let v = busy * strength * (2.0 * v - 0.7).max(0.0) + value_noise(own ^ 1, t);
                    if v < 2.0 { 0.0 } else { v }
                };
                let values: Vec<f64> = (0..n).map(value).collect();
                let name = format!("p{}", columns.len()).into();
                columns.push(Column { name, parents: Vec::new(), values, high: 100.0, usual: 50.0 });
                group.push(g);
            }
        }
        (columns, group)
    }

    /// How many of the ties are right and wrong, and how many there should be.
    fn score(seeds: std::ops::Range<u64>, n: usize, piece: usize) -> [usize; 3] {
        let mut score = [0; 3];
        for seed in seeds {
            let (mut columns, group) = world(seed, n);
            for c in &mut columns {
                c.values = c.values.chunks_exact(piece).map(|p| p.iter().sum::<f64>() / piece as f64).collect();
            }
            let atlas = Atlas::draw(&columns, None);
            let of = |i: usize| group[atlas.summits[i].name[1..].parse::<usize>().unwrap()];
            for t in &atlas.ties {
                score[usize::from(of(t.ends.0) != of(t.ends.1))] += 1;
            }
            // Four, three, three, two and two friends make so many pairs.
            score[2] += 6 + 3 + 3 + 1 + 1;
            assert!(atlas.off < 0.05, "a map like this can be drawn: {}", atlas.off);
        }
        score
    }

    #[test]
    fn friends_are_found_and_strangers_are_not() {
        let [right, wrong, all] = score(0..8, 1_800, 1);
        assert!(right * 100 >= all * 95, "{right} of {all}");
        assert!(wrong * 10 <= right + wrong, "{wrong} of {} are none", right + wrong);
    }

    /// `OMNI_WORLDS=1 cargo test --release -p omni-tui --lib -- worlds --nocapture`: the figures of the README. The rules
    /// were made while looking at the worlds up to 40, so these are others.
    #[test]
    fn many_worlds() {
        if std::env::var_os("OMNI_WORLDS").is_none() {
            return;
        }
        for (n, piece) in [(300, 1), (600, 1), (1_800, 2), (3_600, 4), (7_200, 8)] {
            let [right, wrong, all] = score(100..120, n, piece);
            let columns = world(0, n).0;
            let mut columns = columns;
            for c in &mut columns {
                c.values = c.values.chunks_exact(piece).map(|p| p.iter().sum::<f64>() / piece as f64).collect();
            }
            let took = (0..40).map(|_| {
                let began = std::time::Instant::now();
                std::hint::black_box(Atlas::draw(&columns, None));
                began.elapsed()
            });
            let took = took.min().unwrap();
            println!("{n} samples in pieces of {piece}: {right} of {all} pairs, {wrong} false, {took:.1?}");
        }
    }

    fn column(name: &str, values: Vec<f64>) -> Column {
        Column { name: name.into(), parents: Vec::new(), values, high: 0.0, usual: 0.0 }
    }

    #[test]
    fn whoever_keeps_to_the_same_clock_needs_to_be_related() {
        // Both work every 60 samples. That they do so at the same time is as likely as one in 60, and no less.
        let mut rng = Pcg32::new(3, 3);
        let mut columns: Vec<Column> =
            (0..12).map(|i| column(&format!("noise {i}"), (0..900).map(|_| 50.0 * rng.next_f64()).collect())).collect();
        for name in ["make", "cc"] {
            let mut on = |t: usize| if t % 60 < 9 { 60.0 + 40.0 * rng.next_f64() } else { 0.0 };
            columns.push(column(name, (0..900).map(&mut on).collect()));
        }
        assert_eq!(ties(&columns).1, [], "it may be a coincidence");
        columns[13].parents.push("make".into());
        let (pairs, found) = ties(&columns);
        assert_eq!((pairs, found.len()), (91, 1));
        assert!(found[0].ends == (12, 13) && found[0].kin && found[0].accord.chance > 0.01, "{found:?}");
    }

    #[test]
    fn the_slow_part_is_taken_out_and_the_quick_one_stays() {
        // On the scale on which twice as much is a step, this one climbs in a straight line.
        let climb = |t: usize| (t as f64 / 200.0).exp_m1();
        let left = quick(&(0..800).map(climb).collect::<Vec<f64>>());
        assert_eq!(left.len(), 800 - 2 * (800 / SLOW / 2));
        assert!(left.iter().all(|v| v.abs() < 1e-9));
        let beat = |t: usize| ((t as f64 / 200.0) + if t % 10 == 0 { 1.0 } else { 0.0 }).exp_m1();
        let left = quick(&(0..800).map(beat).collect::<Vec<f64>>());
        let first = 800 / SLOW / 2;
        for (i, v) in left.iter().enumerate() {
            let wanted = if (i + first) % 10 == 0 { 0.9 } else { -0.1 };
            assert!((v - wanted).abs() < 0.01, "{i}: {v}, not {wanted}");
        }
    }

    #[test]
    fn whoever_follows_is_said_to_be_behind() {
        let work = |t: usize| 100.0 * fbm(7, t as f64 / 9.0, 3);
        let leader = column("leader", (0..900).map(|t| work(t + 3)).collect());
        let follower = column("follower", (0..900).map(work).collect());
        for columns in [[leader.clone(), follower.clone()], [follower, leader]] {
            let atlas = Atlas::draw(&columns, None);
            let [first, second] = ["leader", "follower"].map(|name| atlas.find(name).unwrap());
            let behind = |i: usize| atlas.friends(i).map(|(other, _, lag)| (other, lag)).collect::<Vec<_>>();
            assert_eq!((behind(first), behind(second)), (vec![(second, 3)], vec![(first, -3)]));
        }
    }

    #[test]
    fn a_single_pair_stands_out_among_hundreds() {
        // Twenty-four programs of all kinds, and only two of them have to do with each other: at once, or two samples
        // apart. As long as the past is as a new map needs it, and as long as the pieces of a live one.
        for (n, late) in [(SAMPLES, 0), (300, 0), (300, 1), (1_024, 0), (1_024, 2), (1_024, 7)] {
            let mut found = [0, 0];
            for world in 0..10u64 {
                let value = |own: u64, pace: f64, t: usize| 100.0 * fbm(own, t as f64 / pace, 3).max(0.3) - 30.0;
                let mut columns: Vec<Column> = (0..24u64)
                    .map(|i| {
                        let (own, pace) = (world * 100 + i, 2.0 + i as f64);
                        column(&format!("p{i}"), (0..n).map(|t| value(own, pace, t + 50)).collect())
                    })
                    .collect();
                let twin = (0..n).map(|t| value(world * 100 + 3, 5.0, t + 50 - late)).collect();
                columns[20] = column("twin", twin);
                for t in ties(&columns).1 {
                    found[usize::from(t.ends != (3, 20))] += 1;
                    assert!(t.ends != (3, 20) || t.accord.lag == late as isize, "{t:?}");
                }
            }
            assert!(found[0] == 10 && found[1] <= 1, "{n} samples, {late} apart: {found:?}");
        }
    }

    #[test]
    fn the_jobs_of_a_slow_timer_are_no_friends() {
        // Four of 24 programs are started at the same four moments and work for as long as it takes.
        let mut maps = 0;
        for world in 0..40u64 {
            let mut rng = Pcg32::new(world, 9);
            let mut left = 0;
            let job = |t: usize, rng: &mut Pcg32| {
                left = if t % 150 == 20 { 5 + rng.below(42) } else { left.max(1) - 1 };
                if left > 0 { 60.0 + 30.0 * rng.next_f64() } else { 0.0 }
            };
            let mut job = job;
            let mut columns: Vec<Column> =
                (0..4).map(|i| column(&format!("job {i}"), (0..600).map(|t| job(t, &mut rng)).collect())).collect();
            columns.extend((4..24u64).map(|i| {
                let value = |t: usize| 100.0 * fbm(world * 100 + i, t as f64 / (2.0 + i as f64), 3).max(0.3) - 30.0;
                column(&format!("p{i}"), (0..600).map(value).collect())
            }));
            maps += usize::from(!ties(&columns).1.is_empty());
        }
        assert!(maps <= 1, "{maps} of 40 maps");
    }

    #[test]
    fn what_is_measured_once_a_second_is_not_believed_ten_times() {
        // Ten samples a second, of values that change once a second.
        let blank = SyntheticSource::new(1).sample().unwrap();
        let mut ledger = Ledger::new(None);
        let feed = |ledger: &mut Ledger, range: std::ops::Range<u64>| {
            for t in range {
                let mut s = blank.clone();
                s.timestamp_ms += t * 100;
                let program = |i: u64| omni_collect::ProcessSample {
                    pid: i as u32 + 10,
                    name: format!("p{i}").into(),
                    cpu: Pcg32::new(omni_core::rng::mix64(t / 9 * 100 + i), 1).next_f64() as f32 * 100.0,
                    ..blank.processes[0].clone()
                };
                s.processes = (0..24).map(program).collect();
                ledger.observe(&s);
            }
        };
        feed(&mut ledger, 0..1_900);
        let early = Atlas::survey(&ledger, 1_024, None);
        assert_eq!((early.summits.len(), early.samples, early.needed()), (0, 1_900, 1_920));
        feed(&mut ledger, 1_900..2_000);
        let atlas = Atlas::survey(&ledger, 1_024, None);
        assert_eq!((atlas.piece, atlas.summits.len(), atlas.ties.len()), (16, 24, 0));
    }

    #[test]
    fn two_that_met_twice_are_no_friends() {
        // Started in the same second, stopped in the same second, and nothing to do with each other in between.
        let one = |seed: u64| -> Vec<f64> {
            let noise = |t: usize| 60.0 + 80.0 * fbm(seed, t as f64 / 4.0, 3);
            (0..1_600).map(|t| if (500..900).contains(&t) { noise(t) } else { 0.0 }).collect()
        };
        let often = |seed: u64| -> Vec<f64> {
            let noise = |t: usize| 60.0 + 80.0 * fbm(seed, t as f64 / 4.0, 3);
            [90, 300, 470, 800, 1_150, 1_390].iter().fold(vec![0.0; 1_600], |mut all, from| {
                (*from..from + 70).for_each(|t| all[t] = noise(t));
                all
            })
        };
        let columns = [column("a", one(1)), column("b", one(2))];
        let shapes = columns.each_ref().map(|c| quick(&c.values));
        Accords::new(&shapes).each(|_, _, a| assert!(a.best > WEAK && a.chance < 0.01, "they look like it: {a:?}"));
        assert_eq!(ties(&columns), (1, Vec::new()));
        // Six times is another matter.
        assert_eq!(ties(&[column("a", often(1)), column("b", often(2))]).1.len(), 1);
    }

    #[test]
    fn the_map_stays_where_it_was() {
        let (columns, _) = world(1, 1_800);
        let first = Atlas::draw(&columns, None);
        let mut later = columns.clone();
        later.remove(3);
        later.push(column("new", (0..1_800).map(|t| f64::from(t % 7) * 9.0).collect()));
        let second = Atlas::draw(&later, Some(&first));
        let mut moved: Vec<f64> = Vec::new();
        for s in &first.summits {
            let Some(i) = second.find(&s.name) else { continue };
            let at = second.summits[i].at;
            moved.push((at.0 - s.at.0).hypot(at.1 - s.at.1));
        }
        moved.sort_by(f64::total_cmp);
        assert_eq!(moved.len(), 20);
        assert!(moved[10] < first.apart / 10.0 && moved[19] < first.apart, "{moved:?}");
        let afresh = Atlas::draw(&columns, None);
        assert_eq!(afresh, first, "the same past makes the same map");
    }

    #[test]
    fn the_demo_has_one_pair() {
        let mut source = SyntheticSource::new(42);
        let mut ledger = Ledger::new(source.host().observer_pid);
        for i in 0..600 {
            ledger.observe(&source.sample().unwrap());
            if i == SAMPLES - 2 {
                let early = Atlas::survey(&ledger, 2_048, None);
                assert!(early.summits.is_empty() && early.samples == SAMPLES - 1);
            }
        }
        let atlas = Atlas::survey(&ledger, 2_048, None);
        // rust-analyzer works at the same time as well, but every build begins on the same second of a clock, and nobody
        // starts it for that: it may be a coincidence.
        let [a, b, c] = ["cargo", "rustc", "rust-analyzer"].map(|name| atlas.find(name).unwrap());
        assert_eq!(atlas.names(atlas.summits[a].range).collect::<Vec<_>>(), ["rustc", "cargo"]);
        assert!(atlas.summits[b].range == atlas.summits[a].range && atlas.members(atlas.summits[c].range) == 1);
        assert!(atlas.ties.len() == 1 && atlas.ties[0].kin && atlas.ties[0].ends == (b.min(a), a.max(b)));
        assert_eq!(atlas.friends(a).map(|(other, ..)| other).collect::<Vec<_>>(), [b]);
        assert_eq!(atlas.ranges, atlas.summits.len() - 1);
        assert!(atlas.find("omni").is_none(), "the observer is not part of it");
        assert_eq!((atlas.piece, atlas.samples, atlas.span_ms, atlas.step_ms), (1, 600, 599_000, 1_000));
        assert_eq!((atlas.programs, atlas.delay(-3).as_str()), (14, "3s"));
        assert_eq!(Atlas::survey(&ledger, 100, None).piece, 8);
        let summit = &atlas.summits[b];
        assert!(summit.values.len() == 600 && summit.high > summit.usual && summit.usual > 100.0);
    }

    #[test]
    fn columns_are_the_same_past_in_pieces() {
        let mut source = SyntheticSource::new(7);
        let mut ledger = Ledger::new(None);
        let samples: Vec<_> = (0..300).map(|_| source.sample().unwrap()).collect();
        samples.iter().for_each(|s| ledger.observe(s));
        let (columns, all) = ledger.columns(4, 8);
        assert!(columns.len() == 4 && all > 10, "{all}");
        for c in &columns {
            // 300 samples are 37 pieces of 8, and the first four samples belong to none.
            assert_eq!(c.values.len(), 37);
            let used = |t: usize| {
                let cpu: f64 = samples[t].processes.iter().filter(|p| p.name == c.name).map(|p| f64::from(p.cpu)).sum();
                if cpu < 2.0 { 0.0 } else { cpu }
            };
            for (i, v) in c.values.iter().enumerate() {
                let mean = (0..8).map(|k| used(4 + i * 8 + k)).sum::<f64>() / 8.0;
                assert!((v - mean).abs() < 1e-3, "{} piece {i}: {v}, not {mean}", c.name);
            }
        }
        let rustc = ledger.columns(99, 1).0.into_iter().find(|c| &*c.name == "rustc").unwrap();
        assert_eq!(rustc.parents, ["cargo".into()]);
    }
}
