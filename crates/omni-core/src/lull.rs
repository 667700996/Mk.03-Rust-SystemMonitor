//! When to run a job that can wait, so that it is least in the way.
//!
//! The job takes so many steps of time, and there are more steps than that until it has to be done. In every step it
//! can run or rest. While it runs it is in the way of whatever else the machine does, and that costs as much as the
//! others use. So it should run in the lulls. Whether *this* is a lull worth taking depends on what
//! is still to come, and nobody knows that. But a machine has habits. A [`Chain`] learns how likely every level
//! of load follows every other, and under that chain the question has an exact answer: Bellman's dynamic programming[^b],
//! from the deadline backwards. A [`Plan`] is the answer for every moment, every amount of work left and every level at
//! once.
//!
//! What it promises does not rest on the habits: if the job takes no longer than was said it is done in time, for with
//! as many steps left as there is work it runs, whatever the load.
//!
//! [^b]: R. Bellman, *Dynamic Programming*, 1957.
//!
//! ```
//! use omni_core::lull::{Chain, Plan};
//!
//! // A machine that is busy for ten steps and quiet for ten, over and over.
//! let mut chain = Chain::new();
//! for t in 0..400 {
//!     chain.learn(if t / 10 % 2 == 0 { 0.9 } else { 0.03 });
//! }
//! let plan = Plan::solve(&chain, 100, 10, 0.5, false);
//! assert!(!plan.runs(100, 10, 0.9, false), "there will be a lull");
//! assert!(plan.runs(100, 10, 0.03, false), "here it is");
//! assert!(plan.runs(10, 10, 0.9, false), "now or never");
//! ```

use alloc::vec;
use alloc::vec::Vec;

/// How many levels of load are told apart.
pub const LEVELS: usize = 12;
/// Where each of them ends, as a share of the whole machine: finer where it is quiet, for there the choice is.
const EDGES: [f64; LEVELS] = [0.02, 0.05, 0.08, 0.12, 0.17, 0.23, 0.31, 0.42, 0.55, 0.70, 0.85, 1.0];
/// How many steps of experience the belief before all experience is worth, at every level…
const PRIOR: f64 = 2.0;
/// …which is that the load most likely stays, and otherwise may go anywhere.
const STAY: f64 = 0.8;
/// What it has to save to wait until the last moment, as a share of the whole machine while the job runs: of two ways that
/// are nearly as good the one that is done sooner is better, and a hope that nothing speaks for is not worth hours.
const PATIENCE: f64 = 0.02;

/// The level that a share of the machine belongs to.
#[must_use]
pub fn level(share: f64) -> usize {
    EDGES.iter().position(|edge| share < *edge).unwrap_or(LEVELS - 1)
}

/// The shares of the machine that belong to a level.
#[must_use]
pub fn bounds(level: usize) -> (f64, f64) {
    (if level == 0 { 0.0 } else { EDGES[level - 1] }, EDGES[level])
}

/// Below this share of the machine nobody notices the job, nor is there anything better worth waiting for.
const CALM: f64 = 0.05;

/// What it costs to run while others use `share`.
fn toll(share: f64) -> f64 {
    share.max(CALM)
}

/// The price of a step of rest: that of all there can be adds up to [`PATIENCE`].
fn wait(steps: usize, work: usize) -> f64 {
    PATIENCE * work as f64 / steps.saturating_sub(work).max(1) as f64
}

/// How often each level of load has followed each other, and what it was like.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    seen: [[f64; LEVELS]; LEVELS],
    /// The loads of every level added up, and their number.
    loads: [(f64, f64); LEVELS],
    last: Option<usize>,
}

impl Default for Chain {
    fn default() -> Self {
        Self::new()
    }
}

impl Chain {
    /// One that has seen nothing.
    #[must_use]
    pub const fn new() -> Self {
        Self { seen: [[0.0; LEVELS]; LEVELS], loads: [(0.0, 0.0); LEVELS], last: None }
    }

    /// Learns the load of the next step.
    pub fn learn(&mut self, share: f64) {
        let now = level(share);
        let (sum, count) = &mut self.loads[now];
        (*sum, *count) = (*sum + share.clamp(0.0, 1.0), *count + 1.0);
        if let Some(last) = self.last {
            self.seen[last][now] += 1.0;
        }
        self.last = Some(now);
    }

    /// Says that what comes next does not follow on what came last.
    pub const fn pause(&mut self) {
        self.last = None;
    }

    /// How many steps it has learned from.
    #[must_use]
    pub fn steps(&self) -> f64 {
        self.seen.iter().flatten().sum()
    }

    /// What a level costs a job that runs through it for one step: the mean of the loads that were seen at it, and of its
    /// middle. The middle alone would promise that the load is a little lower later, or higher, than it is now, where it
    /// never changes.
    #[must_use]
    pub fn cost(&self, level: usize) -> f64 {
        let ((low, high), (sum, count)) = (bounds(level), self.loads[level]);
        toll((sum + f64::midpoint(low, high)) / (count + 1.0))
    }

    /// How likely each level is to come after `from`.
    #[must_use]
    pub fn after(&self, from: usize) -> [f64; LEVELS] {
        let all: f64 = self.seen[from].iter().sum();
        core::array::from_fn(|to| {
            let before = if to == from { STAY } else { 0.0 } + (1.0 - STAY) / LEVELS as f64;
            (self.seen[from][to] + PRIOR * before) / (all + PRIOR)
        })
    }
}

/// What to do at every step, for every amount of work left and every level of load.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    steps: usize,
    work: usize,
    switch: f32,
    wait: f32,
    whole: bool,
    next: [[f32; LEVELS]; LEVELS],
    /// The load to be expected in a step, by the level of the one before.
    toll: [f32; LEVELS],
    /// What is to be expected in all, by steps left, work left, whether it ran in the step before, and the level then.
    worth: Vec<[[f32; LEVELS]; 2]>,
}

impl Plan {
    /// Solves for `steps` until the deadline, `work` steps of work, and `switch` as the price of every beginning and of
    /// every interruption, in steps on a machine that is all in use. A job that is `whole` is not interrupted.
    ///
    /// The time and the memory this takes grow with `steps * work`.
    #[must_use]
    pub fn solve(chain: &Chain, steps: usize, work: usize, switch: f64, whole: bool) -> Self {
        let work = work.min(steps);
        let next: [[f32; LEVELS]; LEVELS] = core::array::from_fn(|from| chain.after(from).map(|p| p as f32));
        // The load of the step to be decided on is not known yet, only that of the one before.
        let toll = next.map(|next| next.iter().enumerate().map(|(to, p)| p * chain.cost(to) as f32).sum::<f32>());
        let worth = vec![[[f32::INFINITY; LEVELS]; 2]; (steps + 1) * (work + 1)];
        let mut plan =
            Self { steps, work, switch: switch as f32, wait: wait(steps, work) as f32, whole, next, toll, worth };
        // The same one step later, before its level is known.
        let mut ahead = vec![[[f32::INFINITY; LEVELS]; 2]; work + 1];
        for left in 0..=steps {
            let row = left * (work + 1);
            plan.worth[row] = [[0.0; LEVELS]; 2];
            for work_left in 1..=work.min(left) {
                let (after_run, after_rest) = (ahead[work_left - 1][1], ahead[work_left][0]);
                let mut worth = [[0.0; LEVELS]; 2];
                for (on, worth) in worth.iter_mut().enumerate() {
                    for (level, value) in worth.iter_mut().enumerate() {
                        let run = toll[level] + after_run[level];
                        *value = plan.choose(run, after_rest[level], on == 1).0;
                    }
                }
                plan.worth[row + work_left] = worth;
            }
            for (ahead, worth) in ahead.iter_mut().zip(&plan.worth[row..]) {
                for (ahead, worth) in ahead.iter_mut().zip(worth) {
                    for (ahead, next) in ahead.iter_mut().zip(&next) {
                        *ahead = next.iter().zip(worth).map(|(p, v)| p * v).sum();
                    }
                }
            }
        }
        plan
    }

    /// Whether the job should run in the next step, with `left` steps to the deadline, that one among them, and `work` steps
    /// of work. In the step before, others used `share` of the machine, and `running` is whether the job ran in it.
    #[must_use]
    pub fn runs(&self, left: usize, work: usize, share: f64, running: bool) -> bool {
        if work == 0 || work >= left {
            // With no step to spare there is nothing to be decided.
            return work > 0;
        }
        let (left, work, level) = (left.min(self.steps), work.min(self.work), level(share));
        let ahead = |work: usize, on: usize| -> f32 {
            let worth = &self.worth[(left - 1) * (self.work + 1) + work][on];
            self.next[level].iter().zip(worth).map(|(p, v)| p * v).sum()
        };
        self.choose(self.toll[level] + ahead(work - 1, 1), ahead(work, 0), running).1
    }

    /// The better of the two things to do, and whether that is to run.
    fn choose(&self, run: f32, rest: f32, running: bool) -> (f32, bool) {
        let rest = rest + self.wait;
        let (run, rest) = match (running, self.whole) {
            (true, true) => (run, f32::INFINITY),
            (true, false) => (run, rest + self.switch),
            (false, _) => (run + self.switch, rest),
        };
        (run.min(rest), run <= rest)
    }

    /// What is to be expected from here on, after a step in which others used `share` of the machine: their load in all while
    /// the job runs, in steps on a machine that is all in use, the price of its interruptions, and of every step of
    /// rest. Between whole steps it is as far between.
    #[must_use]
    pub fn expects(&self, left: f64, work: f64, share: f64, running: bool) -> f64 {
        if work <= 0.0 {
            return 0.0;
        }
        if work > left {
            return f64::INFINITY;
        }
        let (left, work) = (left.min(self.steps as f64), work.min(self.work as f64));
        let (l, w) = ((left as usize).min(self.steps.max(1) - 1), (work as usize).min(self.work.max(1) - 1));
        let (dl, dw) = (left - l as f64, work - w as f64);
        let at = |l: usize, w: usize| {
            let row = &self.worth[l.min(self.steps) * (self.work + 1) + w.min(self.work)];
            f64::from(row[usize::from(running)][level(share)])
        };
        let (here, later, more) = (at(l, w), at(l + 1, w), at(l + 1, w + 1));
        // With as much work as time one corner of the square lies beyond the deadline: there the plane goes on.
        let hurried = at(l, w + 1);
        let hurried = if hurried.is_finite() { hurried } else { here + more - later };
        (here * (1.0 - dl) + later * dl) * (1.0 - dw) + (hurried * (1.0 - dl) + more * dl) * dw
    }

    /// Whether to run now, given what is known of the near future on top of the habits: the load to be expected in each of
    /// the next few moments, every one of them `part` of a step long, and some loads that are as likely as each other at the
    /// end of them.
    ///
    /// `left` and `work` are the time to the deadline and the work left, in steps. Everything that can be done until then is
    /// weighed, with what the plan expects of the rest.
    #[must_use]
    pub fn decide(&self, left: f64, work: f64, part: f64, near: &[f64], then: &[f64], running: bool) -> bool {
        // Whoever rests now has to do all the work after this moment, and rounding must not cost the deadline.
        if work <= 0.0 || work + part + 1e-9 > left || (self.whole && running) {
            return work > 0.0;
        }
        let near = &near[..near.len().min((left / part) as usize)];
        let end = left - near.len() as f64 * part;
        // By the moments it has run by then.
        let mut worth: Vec<[f64; 2]> = (0..=near.len())
            .map(|done| {
                let work = work - done as f64 * part;
                [false, true].map(|on| {
                    then.iter().map(|share| self.expects(end, work, *share, on)).sum::<f64>() / then.len().max(1) as f64
                })
            })
            .collect();
        let (switch, wait) = (f64::from(self.switch), f64::from(self.wait) * part);
        let mut first = running;
        for (at, share) in near.iter().enumerate().rev() {
            for done in 0..=at {
                let over = work - done as f64 * part <= 0.0;
                let (run, rest) = (toll(*share) * part + worth[done + 1][1], worth[done][0] + wait);
                let pause = if self.whole { f64::INFINITY } else { switch };
                let choices = [(run + switch, rest), (run, rest + pause)];
                if at == 0 {
                    let (run, rest) = choices[usize::from(running)];
                    first = run <= rest;
                }
                worth[done] = if over { [0.0; 2] } else { choices.map(|(run, rest)| run.min(rest)) };
            }
        }
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::{Pcg32, mix64};
    use proptest::prelude::*;

    /// What a way of deciding costs under a chain, worked out from its definition: for every level of the first step.
    fn worth(
        chain: &Chain,
        (steps, work, switch): (usize, usize, f64),
        decide: &impl Fn(usize, usize, usize, bool) -> bool,
    ) -> [f64; LEVELS] {
        // The prices of a change and of a rest. By steps left, work left and whether it ran: the load to be expected from there on.
        fn from(
            chain: &Chain,
            (left, work, on): (usize, usize, bool),
            (switch, rest): (f64, f64),
            decide: &impl Fn(usize, usize, usize, bool) -> bool,
        ) -> [f64; LEVELS] {
            if work == 0 {
                return [0.0; LEVELS];
            }
            assert!(work <= left, "the deadline is missed");
            let after = [false, true].map(|run| {
                let work = work - usize::from(run);
                if work >= left {
                    [f64::INFINITY; LEVELS]
                } else {
                    from(chain, (left - 1, work, run), (switch, rest), decide)
                }
            });
            core::array::from_fn(|level| {
                let run = decide(left, work, level, on);
                let ahead: f64 = (0..LEVELS).map(|to| chain.after(level)[to] * after[usize::from(run)][to]).sum();
                let toll: f64 = (0..LEVELS).map(|to| chain.after(level)[to] * chain.cost(to)).sum();
                let now = if run { toll } else { rest };
                now + switch * f64::from(u8::from(run != on)) + ahead
            })
        }
        from(chain, (steps, work, false), (switch, wait(steps, work)), decide)
    }

    fn chains() -> impl Strategy<Value = Chain> {
        // Loads that stay for a while and then jump.
        prop::collection::vec((0.0..1.0f64, 1usize..8), 0..30).prop_map(|stretches| {
            let mut chain = Chain::new();
            stretches.iter().for_each(|(share, long)| (0..*long).for_each(|_| chain.learn(*share)));
            chain
        })
    }

    proptest! {
        /// No way of deciding is better, and the plan is worth what it says.
        #[test]
        fn nobody_plans_better(
            chain in chains(), steps in 1usize..7, work in 1usize..5, switch in 0.0..1.0f64, seed: u64, eager in 0u64..101,
        ) {
            let work = work.min(steps);
            let plan = Plan::solve(&chain, steps, work, switch, false);
            let middle = |level| { let (low, high) = bounds(level); f64::midpoint(low, high) };
            let own = worth(&chain, (steps, work, switch), &|left, work, level, on| plan.runs(left, work, middle(level), on));
            let any = worth(&chain, (steps, work, switch), &|left, work, level, on| {
                let dice = mix64(seed ^ (left * 1_000 + work * 100 + level * 2 + usize::from(on)) as u64);
                work >= left || dice % 100 < eager
            });
            for level in 0..LEVELS {
                let expected = plan.expects(steps as f64, work as f64, middle(level), false);
                prop_assert!((own[level] - expected).abs() < 1e-4, "{} is worth {}", expected, own[level]);
                prop_assert!(expected <= any[level] + 1e-4, "{} is better than {}", any[level], expected);
            }
        }

        /// Whatever the load does and whatever was learned: the job is done in time, and a whole one runs in one go.
        #[test]
        fn the_deadline_is_kept(
            chain in chains(), steps in 1usize..60, work in 1usize..60, switch in 0.0..3.0f64, whole: bool,
            loads in prop::collection::vec(0.0..1.2f64, 60),
        ) {
            let work = work.min(steps);
            let plan = Plan::solve(&chain, steps, work, switch, whole);
            let (mut left, mut on, mut starts) = (work, false, 0);
            for (t, load) in loads.iter().enumerate().take(steps) {
                let run = plan.runs(steps - t, left, *load, on);
                starts += usize::from(run && !on);
                (left, on) = (left - usize::from(run), run);
            }
            prop_assert_eq!(left, 0);
            prop_assert!(!whole || starts == 1);
        }

        /// So it is with moments that are shorter than a step, whatever is said of the future.
        #[test]
        fn the_deadline_is_kept_in_moments(
            chain in chains(), steps in 2usize..20, share in 0.1..1.0f64, part in 0.05..1.0f64, whole: bool,
            loads in prop::collection::vec(0.0..1.2f64, 12), then in 0.0..1.0f64,
        ) {
            let work = steps as f64 * share;
            let plan = Plan::solve(&chain, steps, work.ceil() as usize, 0.1, whole);
            let (mut left, mut todo, mut on) = (steps as f64, work, false);
            // As with samples: the last piece of the work may be shorter than a moment.
            while todo > 1e-9 {
                on = plan.decide(left, todo, part, &loads, &[then, 0.0], on);
                let long = if on { part.min(todo) } else { part };
                (left, todo) = (left - long, if on { todo - long } else { todo });
            }
            prop_assert!(left > -1e-6, "{left}");
        }
    }

    #[test]
    fn it_waits_for_as_long_as_lulls_are_likely() {
        // Busy, half quiet or quiet, for ten steps on average.
        let (mut chain, mut rng, mut load) = (Chain::new(), Pcg32::new(3, 4), 0.6);
        for _ in 0..20_000 {
            if rng.below(10) == 0 {
                load = [0.6, 0.2, 0.01][rng.below(3) as usize];
            }
            chain.learn(load);
        }
        let plan = Plan::solve(&chain, 200, 10, 0.02, false);
        let first = |busy: f64| (10..=200).rev().find(|left| plan.runs(*left, 10, busy, false)).unwrap();
        assert_eq!((first(0.6), first(0.01)), (10, 200), "never as long as there is a choice, and always");
        assert!((12..60).contains(&first(0.2)), "with {} steps left", first(0.2));
        // A job that must not be interrupted has less to wait for: every start leads through a busy stretch.
        let whole = Plan::solve(&chain, 200, 10, 0.02, true);
        let above = |plan: &Plan| plan.expects(200.0, 10.0, 0.6, false) - 10.0 * CALM;
        assert!(above(&whole) > 2.0 * above(&plan), "{} {}", above(&whole), above(&plan));
    }

    #[test]
    fn what_it_expects_is_what_happens() {
        // A machine that keeps to a chain, and a plan by somebody who has watched it for long.
        let mut rng = Pcg32::new(1, 2);
        let mut load = 0.02;
        let mut walk = || {
            if rng.next_f64() < 0.1 {
                load = rng.next_f64();
            }
            load
        };
        let mut chain = Chain::new();
        (0..100_000).for_each(|_| chain.learn(walk()));
        let plan = Plan::solve(&chain, 120, 30, 0.3, false);
        let (mut said, mut came, mut last) = (0.0, 0.0, walk());
        for _ in 0..2_000 {
            let (mut left, mut on) = (30, false);
            for t in 0..120 {
                said += if t == 0 { plan.expects(120.0, 30.0, last, false) } else { 0.0 };
                let run = plan.runs(120 - t, left, last, on);
                last = walk();
                came += if run { last } else { wait(120, 30) } + if run == on { 0.0 } else { 0.3 };
                (left, on) = (left - usize::from(run), run);
                if left == 0 {
                    break;
                }
            }
        }
        assert!((came / said - 1.0).abs() < 0.03, "{came} instead of {said}");
    }

    #[test]
    fn a_vain_hope_is_not_waited_for() {
        // The load never changes. That it might is never ruled out, but it is not worth waiting for.
        let mut chain = Chain::new();
        (0..2_000).for_each(|_| chain.learn(0.5));
        let plan = Plan::solve(&chain, 256, 43, 0.07, false);
        assert!((50..=256).all(|left| plan.runs(left, 43, 0.5, false)));
        assert!((50..=256).all(|left| plan.decide(f64::from(left), 42.7, 0.14, &[0.5; 60], &[0.5; 3], false)));
    }

    #[test]
    fn what_is_known_to_come_soon_counts() {
        // By the habits the load goes up and down every few steps, half of the time each.
        let mut chain = Chain::new();
        (0..2_000).for_each(|t| chain.learn(if t / 4 % 2 == 0 { 0.8 } else { 0.1 }));
        let plan = Plan::solve(&chain, 100, 10, 0.05, false);
        let decide = |near: &[f64], work, on| plan.decide(80.0, work, 0.25, near, &[0.8, 0.1], on);
        let soon = [[0.4; 8], [0.01; 8]].concat();
        // Two steps of a lull that is better than any other are on the way; without them this one would do.
        assert!(!decide(&soon, 2.0, false) && decide(&[0.1; 16], 2.0, false));
        // Whoever is running stops for a long busy stretch, and not for a moment of it.
        let blink = [&[0.3][..], &[0.05; 15]].concat();
        assert!(!decide(&[0.9; 16], 2.0, true) && decide(&blink, 2.0, true));
        // The deadline is kept, whatever is coming, also where the steps are cut in pieces.
        assert!(plan.decide(2.2, 2.0, 0.25, &[1.0; 8], &[0.0], false) && !decide(&soon, 0.0, true));
    }

    #[test]
    fn whoever_has_seen_nothing_expects_things_to_stay() {
        let mut chain = Chain::new();
        for from in 0..LEVELS {
            let after = chain.after(from);
            assert!((after.iter().sum::<f64>() - 1.0).abs() < 1e-12 && after[from] > 0.8);
        }
        chain.learn(0.9);
        chain.pause();
        chain.learn(0.01);
        assert_eq!(chain.steps(), 0.0);
        chain.learn(0.9);
        assert_eq!(chain.steps(), 1.0);
        assert!(chain.after(0)[11] > 0.3);
    }

    #[test]
    fn every_share_has_its_level() {
        for level in 0..LEVELS {
            let (low, high) = bounds(level);
            assert!(low < high && super::level(low) == level && super::level(f64::midpoint(low, high)) == level);
        }
        assert_eq!((super::level(-1.0), super::level(7.0), super::level(f64::NAN)), (0, LEVELS - 1, LEVELS - 1));
    }
}
