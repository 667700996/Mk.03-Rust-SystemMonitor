//! `omni --backtest`: how good would the forecasts have been?
//!
//! Replays a recording through the forecaster exactly as the live screen would
//! and scores every 90 % band against what followed, next to three simple
//! forecasters that learn from the same samples:
//!
//! * *smoothed ±1.645σ* — the mean and deviation the anomaly detector uses,
//!   as if the load were normally distributed;
//! * *usual range* — the middle 90 % of the retained values;
//! * *usual change* — now, plus the middle 90 % of the retained changes over
//!   the same horizon.
//!
//! The last two also run *guarded*: under the same [`Guard`] as omni, which widens
//! and narrows their bands until nine in ten hold. What is left between those
//! rows and omni's is the forecast itself.
//!
//! The score is the interval score of Winkler (1972): the width of the band plus
//! twenty times the distance by which it was missed. Lower is better, and neither
//! a careless narrow band nor a timid wide one can win it.

use crate::app::history::History;
use crate::app::outlook::Outlook;
use crate::headless;
use anyhow::Result;
use omni_core::forecast::{Guard, HORIZON};
use omni_core::stats::EwmStats;
use omni_core::{Forecaster, Ring};
use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::sync_channel;

/// Samples every forecaster learns from.
const MEMORY: usize = 600;
/// Forecasts made earlier than this are not scored: nobody has seen enough.
const FROM: u64 = 120;
/// Horizons are reported in groups, up to and including these.
const GROUPS: [usize; 4] = [1, 5, 15, HORIZON];
const METHODS: [&str; 6] =
    ["omni", "usual range, guarded", "usual change, guarded", "usual range", "usual change", "smoothed ±1.645σ"];
/// The whole scale: what a method answers while it knows nothing.
const ANYTHING: Interval = (0.0, 10_000.0);
/// The process list is scored at these horizons.
const PROCESS_HORIZONS: [usize; 4] = [5, 15, 30, HORIZON];

/// A band, in hundredths of a percent.
type Interval = (f64, f64);

/// Scores of one method over one group of horizons.
#[derive(Clone, Copy, Default)]
struct Tally {
    scored: u64,
    held: u64,
    score: f64,
}

impl Tally {
    fn add(&mut self, (lo, hi): Interval, x: f64) {
        self.scored += 1;
        self.held += u64::from(lo <= x && x <= hi);
        self.score += (hi - lo) + 20.0 * ((lo - x).max(0.0) + (x - hi).max(0.0));
    }

    fn merge(self, other: Self) -> Self {
        Self { scored: self.scored + other.scored, held: self.held + other.held, score: self.score + other.score }
    }
}

/// The middle of `values`, which are reordered, with the share `outside` left out.
fn middle(values: &mut [f64], outside: f64) -> Interval {
    if values.len() < 12 || outside <= 0.0 {
        return ANYTHING;
    }
    let last = values.len() - 1;
    let mut pick =
        |share: f64| *values.select_nth_unstable_by((last as f64 * share).round() as usize, f64::total_cmp).1;
    (pick(outside / 2.0), pick(1.0 - outside / 2.0))
}

/// One percentage, forecast by every method.
struct Contest {
    omni: Forecaster,
    smooth: EwmStats,
    values: Ring<f64>,
    /// Bands of the last [`HORIZON`] origins, newest first: per horizon, per method.
    waiting: VecDeque<Option<Vec<[Interval; METHODS.len()]>>>,
    /// Per horizon: the guards of the two guarded methods.
    guards: Vec<[Guard; 2]>,
    tallies: [[Tally; GROUPS.len()]; METHODS.len()],
    seen: u64,
}

impl Contest {
    fn new() -> Self {
        Self {
            omni: Forecaster::new(MEMORY),
            smooth: EwmStats::with_span(45),
            values: Ring::with_capacity(MEMORY),
            waiting: VecDeque::with_capacity(HORIZON + 1),
            guards: vec![[Guard::new(10, 200); 2]; HORIZON],
            tallies: Default::default(),
            seen: 0,
        }
    }

    fn push(&mut self, pct: f64) {
        let x = (pct.clamp(0.0, 100.0) * 100.0).round();
        for (h, bands) in (1..=HORIZON).zip(&self.waiting) {
            let Some(bands) = bands else { continue };
            for (guard, (lo, hi)) in self.guards[h - 1].iter_mut().zip([bands[h - 1][1], bands[h - 1][2]]) {
                guard.score(lo <= x && x <= hi);
            }
            if self.seen < FROM + h as u64 {
                continue;
            }
            let group = GROUPS.iter().position(|&last| h <= last).unwrap_or(0);
            for (tallies, &band) in self.tallies.iter_mut().zip(&bands[h - 1]) {
                tallies[group].add(band, x);
            }
        }
        self.omni.push(x as u16);
        self.smooth.push(x);
        self.values.push(x);
        self.seen += 1;
        self.waiting.truncate(HORIZON - 1);
        self.waiting.push_front(self.issue(x));
    }

    fn issue(&self, x: f64) -> Option<Vec<[Interval; METHODS.len()]>> {
        let fan = self.omni.fan()?;
        let (mean, sd) = (self.smooth.mean()?, self.smooth.std_dev()?);
        let inside = |(lo, hi): Interval| (lo.clamp(0.0, 10_000.0), hi.clamp(0.0, 10_000.0));
        let smoothed = inside((mean - 1.645 * sd, mean + 1.645 * sd));
        let mut values: Vec<f64> = self.values.iter().copied().collect();
        let mut changes = Vec::with_capacity(values.len());
        let bands = fan.bands().iter().zip(1..).map(|(band, h)| {
            changes.clear();
            changes.extend(values.iter().zip(values.iter().skip(h)).map(|(from, to)| to - from));
            let mut change = |outside| {
                let (down, up) = middle(&mut changes, outside);
                // "Anything" is a range of values, not of changes.
                if (down, up) == ANYTHING { ANYTHING } else { inside((x + down, x + up)) }
            };
            let [_, guard] = &self.guards[h - 1];
            let change = (change(guard.outside()), change(0.1));
            let omni = (f64::from(band.outer.0), f64::from(band.outer.1));
            [omni, ANYTHING, change.0, ANYTHING, change.1, smoothed]
        });
        let mut bands: Vec<_> = bands.collect();
        let usual = middle(&mut values, 0.1);
        for (b, [guard, _]) in bands.iter_mut().zip(&self.guards) {
            (b[1], b[3]) = (middle(&mut values, guard.outside()), usual);
        }
        Some(bands)
    }

    fn report(&self, out: &mut String, name: &str) {
        let _ = writeln!(out, "  {name}");
        for (method, tallies) in METHODS.iter().zip(&self.tallies) {
            let _ = write!(out, "    {method:<21}");
            let all = tallies.iter().fold(Tally::default(), |sum, &t| sum.merge(t));
            for t in tallies.iter().chain([&all]) {
                let n = t.scored.max(1) as f64;
                let _ = write!(out, "  {:>5.1}% {:>6.1}", t.held as f64 / n * 100.0, t.score / n / 100.0);
            }
            out.push('\n');
        }
        let guards = (1..=HORIZON).filter_map(|h| self.omni.guards(h).map(|(g, _)| (g, g.bound(h))));
        let (missed, bound) = guards.fold((0, 0), |(m, b), (g, bound)| (m + g.missed(), b + bound));
        let _ = writeln!(out, "    missed {missed} bands in all; the proof allows {bound} on any data\n");
    }
}

/// Scores the process list against "the same as now", at a few horizons.
struct Lists {
    history: History,
    outlook: Outlook,
    /// Per horizon: error of the list, error of "the same as now", and frames.
    errors: [(f64, f64, u64); PROCESS_HORIZONS.len()],
}

impl Lists {
    fn new() -> Self {
        let history = History::new(MEMORY);
        Self { outlook: Outlook::new(&history), history, errors: Default::default() }
    }

    fn push(&mut self, snapshot: omni_collect::Snapshot) {
        let seq = self.history.push(Arc::new(snapshot));
        self.outlook.observe(seq, &self.history);
        let Some(now) = self.history.latest() else { return };
        let mut actual: HashMap<&str, f32> = HashMap::new();
        now.processes.iter().for_each(|p| *actual.entry(&*p.name).or_default() += p.cpu);
        for (&h, sum) in PROCESS_HORIZONS.iter().zip(&mut self.errors) {
            let Some(origin) = seq.checked_sub(h as u64).filter(|&o| o >= FROM) else { continue };
            // The list as it was issued at the origin: trust in the twins was
            // settled then, and their snapshots are still retained.
            let Some((list, _)) = self.outlook.likely(&self.history, origin, h) else { continue };
            let listed: f32 = list.iter().map(|p| actual.get(&*p.name).copied().unwrap_or(0.0)).sum();
            let unlisted = actual.values().sum::<f32>() - listed;
            let error = |guess: &dyn Fn(&crate::app::outlook::Likely) -> f32| {
                let off = |p| (guess(p) - actual.get(&*p.name).copied().unwrap_or(0.0)).abs();
                f64::from(list.iter().map(off).sum::<f32>() + unlisted)
            };
            sum.0 += error(&|p| p.then);
            sum.1 += error(&|p| p.now);
            sum.2 += 1;
        }
    }

    fn report(&self, out: &mut String) {
        let _ = writeln!(out, "  processes, CPU % put on the wrong program");
        for (name, pick) in [("omni", 0), ("same as now", 1)] {
            let _ = write!(out, "    {name:<21}");
            for (h, e) in PROCESS_HORIZONS.iter().zip(&self.errors) {
                let error = if pick == 0 { e.0 } else { e.1 } / e.2.max(1) as f64;
                let _ = write!(out, "  +{h:<4} {error:>7.1}");
            }
            out.push('\n');
        }
    }
}

/// Replays the recording at `path` and reports how the forecasts would have done.
pub fn backtest(path: &Path) -> Result<String> {
    let (mut reader, _) = headless::open(path)?;
    let (mut cpu, mut mem, mut lists) = (Contest::new(), Contest::new(), Lists::new());
    // The three have nothing to do with each other, and each takes much longer than the reading.
    std::thread::scope(|scope| {
        let ((to_cpu, cpus), (to_mem, mems)) = (sync_channel(64), sync_channel(64));
        scope.spawn(|| cpus.into_iter().for_each(|pct| cpu.push(pct)));
        scope.spawn(|| mems.into_iter().for_each(|pct| mem.push(pct)));
        for s in reader.by_ref() {
            let _ = to_cpu.send(f64::from(s.cpu.total));
            let _ = to_mem.send(s.memory.used_pct());
            lists.push(s);
        }
        // Nobody would end before that is over.
        drop((to_cpu, to_mem));
    });
    let needed = FROM + HORIZON as u64;
    let damaged = reader.damage().map_or_else(String::new, |damage| format!(" ({damage})"));
    if cpu.seen <= needed {
        anyhow::bail!("{}: {} samples{damaged}; a backtest needs more than {needed}", path.display(), cpu.seen);
    }

    let mut out = String::new();
    let _ = writeln!(out, "{}", path.display());
    let _ = writeln!(
        out,
        "  {} samples{damaged} · every forecast after the first {FROM} · 1 to {HORIZON} samples ahead",
        cpu.seen
    );
    let _ = writeln!(out, "  held: outcomes inside the 90 % band · score: width + 20 × miss, lower is better\n");
    let _ = write!(out, "  {:<23}", "samples ahead");
    let mut first = 1;
    for last in GROUPS {
        let range = if first == last { format!("{first}") } else { format!("{first}–{last}") };
        let _ = write!(out, "  {range:>13}");
        first = last + 1;
    }
    let _ = writeln!(out, "  {:>13}", "all");
    let _ = writeln!(out, "  {:<23}{}", "", "    held  score".repeat(GROUPS.len() + 1));
    cpu.report(&mut out, "cpu");
    mem.report(&mut out, "memory");
    lists.report(&mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tally_charges_for_width_and_twenty_times_for_misses() {
        let mut t = Tally::default();
        t.add((1_000.0, 3_000.0), 2_000.0);
        assert_eq!((t.held, t.score), (1, 2_000.0));
        t.add((1_000.0, 3_000.0), 3_100.0);
        assert_eq!((t.scored, t.held, t.score), (2, 1, 2_000.0 + 2_000.0 + 20.0 * 100.0));
    }

    #[test]
    fn every_method_is_scored_on_the_same_outcomes() {
        let mut c = Contest::new();
        for i in 0..200u32 {
            c.push(f64::from(i % 50) + 20.0);
        }
        // Origins 121 to 199 have an outcome one ahead, 121 to 198 two ahead...
        let expected: u64 = (1..=HORIZON as u64).map(|h| (200 - FROM).saturating_sub(h)).sum();
        for tallies in &c.tallies {
            assert_eq!(tallies.iter().map(|t| t.scored).sum::<u64>(), expected);
        }
        // Twenty to seventy, uniformly: the usual range is known by then.
        let bands = c.issue(20.0).unwrap();
        assert_eq!(bands[0][3], (2_200.0, 6_700.0));
    }
}
