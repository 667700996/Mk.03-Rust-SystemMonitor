//! What the machine is about to do: forecasts, kept beside the history.
//!
//! [`Outlook`] feeds CPU and memory to one [`Forecaster`] each and files every
//! forecast under the sequence number of the sample it was made at. Travelling
//! back therefore shows the bands *as they were issued*, next to what came of
//! them. (Switching the forecast off and on again makes them anew.)
//!
//! It also answers "which processes will be running then?" from the snapshots
//! that followed the closest twins. That answer is only as good as the machine
//! is repetitive, so it is judged against the obvious one ("the same as now")
//! on every sample, and given only while it clearly wins.

use super::history::History;
use omni_collect::Snapshot;
use omni_core::forecast::{Fan, HORIZON};
use omni_core::{Forecaster, Ring, Twin};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Samples a forecast learns from, however long the history is.
const MEMORY: usize = 600;
/// Twins whose processes are compared; the median of three ignores one freak.
const WITNESSES: usize = 3;
/// Twins closer together than this saw the same episode.
const APART: u32 = 20;
/// Horizons are judged in four groups, up to and including these.
const GROUPS: [usize; 4] = [5, 15, 30, HORIZON];
/// How fast old errors are forgotten.
const DECAY: f32 = 0.95;

/// The forecasts made at one sample.
#[derive(Clone, Debug)]
pub struct Issued {
    /// CPU, whole machine.
    pub cpu: Option<Fan>,
    /// Memory in use.
    pub mem: Option<Fan>,
    /// Past moments whose CPU curve looked most like this one, closest first.
    pub twins: Vec<Twin>,
    /// Per horizon group: whether the twins were the better guide to processes.
    trusted: [bool; GROUPS.len()],
}

/// One program in the list of processes expected at a future moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Likely {
    /// Program name; processes of the same name are added up.
    pub name: Arc<str>,
    /// Its CPU when the forecast was made.
    pub now: f32,
    /// Its expected CPU.
    pub then: f32,
}

/// Forecasts of every retained sample.
#[derive(Debug)]
pub struct Outlook {
    cpu: Forecaster,
    mem: Forecaster,
    issued: Ring<Issued>,
    /// Sequence number of the first sample seen.
    base: u64,
    /// Decayed errors of the process list per group: twins, and "same as now".
    errors: [(f32, f32); GROUPS.len()],
}

/// Percent to the hundredths the forecaster counts in.
fn hundredths(pct: f64) -> u16 {
    (pct.clamp(0.0, 100.0) * 100.0).round() as u16
}

fn group_of(h: usize) -> usize {
    GROUPS.iter().position(|&last| h <= last).unwrap_or(GROUPS.len() - 1)
}

/// CPU by program name. Idle processes are left out: they cannot change a sum.
pub(super) fn by_name(s: &Snapshot) -> BTreeMap<&Arc<str>, f32> {
    let mut sums = BTreeMap::new();
    for p in s.processes.iter().filter(|p| p.cpu > 0.0) {
        *sums.entry(&p.name).or_insert(0.0) += p.cpu;
    }
    sums
}

fn median3([a, b, c]: [f32; WITNESSES]) -> f32 {
    a.max(b).min(a.min(b).max(c))
}

/// The closest twin of every episode among `twins`, closest first.
#[must_use]
pub fn episodes(twins: &[Twin]) -> Vec<Twin> {
    let mut out: Vec<Twin> = Vec::new();
    for twin in twins {
        if out.iter().all(|seen| seen.lag.abs_diff(twin.lag) >= APART) {
            out.push(*twin);
        }
    }
    out
}

/// The CPU per program that the closest twins of `origin` saw `h` samples later.
fn testimony<'a>(history: &'a History, twins: &[Twin], origin: u64, h: usize) -> Option<BTreeMap<&'a Arc<str>, f32>> {
    let mut after = [const { BTreeMap::new() }; WITNESSES];
    for (sums, twin) in after.iter_mut().zip(episodes(twins).get(..WITNESSES)?) {
        *sums = by_name(history.snapshot(origin.checked_sub(u64::from(twin.lag))? + h as u64)?);
    }
    let mut out = BTreeMap::new();
    for name in after.iter().flat_map(BTreeMap::keys) {
        out.entry(*name).or_insert_with(|| median3([0, 1, 2].map(|i| after[i].get(*name).copied().unwrap_or(0.0))));
    }
    Some(out)
}

/// Sum of absolute differences.
fn distance(a: &BTreeMap<&Arc<str>, f32>, b: &BTreeMap<&Arc<str>, f32>) -> f32 {
    let missing: f32 = b.iter().filter(|(name, _)| !a.contains_key(*name)).map(|(_, v)| v).sum();
    a.iter().map(|(name, v)| (v - b.get(name).unwrap_or(&0.0)).abs()).sum::<f32>() + missing
}

impl Outlook {
    /// An outlook for `history`, caught up with the samples it already holds.
    #[must_use]
    pub fn new(history: &History) -> Self {
        let memory = history.capacity().min(MEMORY);
        let len = history.len().min(memory + HORIZON) as u64;
        let end = history.latest_seq().map_or(0, |s| s + 1);
        let mut outlook = Self {
            cpu: Forecaster::new(memory),
            mem: Forecaster::new(memory),
            issued: Ring::with_capacity(history.capacity()),
            base: end - len,
            errors: [(0.0, 0.0); GROUPS.len()],
        };
        (end - len..end).for_each(|seq| outlook.observe(seq, history));
        outlook
    }

    /// Takes in sample `seq` of `history` and forecasts from it.
    pub fn observe(&mut self, seq: u64, history: &History) {
        let Some(now) = history.snapshot(seq) else { return };
        debug_assert_eq!(seq, self.base + self.seen(), "every sample, in order");
        self.cpu.push(hundredths(f64::from(now.cpu.total)));
        self.mem.push(hundredths(now.memory.used_pct()));
        self.judge(seq, history, now);
        self.issued.push(Issued {
            cpu: self.cpu.fan().copied(),
            mem: self.mem.fan().copied(),
            twins: self.cpu.twins().to_vec(),
            // A third better, not merely better: close calls go to "now".
            trusted: self.errors.map(|(twins, same)| 3.0 * twins < 2.0 * same),
        });
    }

    /// Checks one earlier process forecast against `now`. The groups take turns,
    /// and so do the horizons inside a group.
    fn judge(&mut self, seq: u64, history: &History, now: &Snapshot) {
        let turn = (seq - self.base) as usize;
        let group = turn % GROUPS.len();
        let first = if group == 0 { 1 } else { GROUPS[group - 1] + 1 };
        let h = first + turn / GROUPS.len() % (GROUPS[group] - first + 1);
        let Some(origin) = seq.checked_sub(h as u64) else { return };
        let (Some(issued), Some(then)) = (self.at(origin), history.snapshot(origin)) else { return };
        let Some(expected) = testimony(history, &issued.twins, origin, h) else { return };
        let actual = by_name(now);
        let (twins, same) = (distance(&expected, &actual), distance(&by_name(then), &actual));
        let error = &mut self.errors[group];
        *error = (DECAY * error.0 + twins, DECAY * error.1 + same);
    }

    /// The forecasts made at sample `seq`, while it is retained.
    #[must_use]
    pub fn at(&self, seq: u64) -> Option<&Issued> {
        self.issued.get_seq(seq.checked_sub(self.base)?)
    }

    /// Samples taken in so far.
    #[must_use]
    pub fn seen(&self) -> u64 {
        self.issued.total_pushed()
    }

    /// The CPU forecaster, for its weights and its score.
    #[must_use]
    pub fn cpu(&self) -> &Forecaster {
        &self.cpu
    }

    /// The share of outcomes that fell inside their 90 % CPU band, and how many
    /// were judged, over all horizons.
    #[must_use]
    pub fn held(&self) -> Option<(f64, u64)> {
        let guards = (1..=HORIZON).filter_map(|h| self.cpu.guards(h));
        let (scored, missed) = guards.fold((0, 0), |(s, m), (g, _)| (s + g.scored(), m + g.missed()));
        (scored > 0).then(|| (1.0 - missed as f64 / scored as f64, scored))
    }

    /// Programs expected `h` samples after `origin`, busiest first, and whether the
    /// twins vouch for them. If not, or once the history has forgotten what the
    /// twins saw, the list is simply what ran at `origin`.
    #[must_use]
    pub fn likely(&self, history: &History, origin: u64, h: usize) -> Option<(Vec<Likely>, bool)> {
        let issued = self.at(origin)?;
        let now = by_name(history.snapshot(origin)?);
        let testimony = if issued.trusted[group_of(h)] { testimony(history, &issued.twins, origin, h) } else { None };
        let vouched = testimony.is_some();
        let then = testimony.unwrap_or_else(|| now.clone());
        let names = then.keys().chain(now.keys().filter(|name| !then.contains_key(*name)));
        let mut list: Vec<Likely> = names
            .map(|&name| Likely {
                name: Arc::clone(name),
                now: now.get(name).copied().unwrap_or(0.0),
                then: then.get(name).copied().unwrap_or(0.0),
            })
            .collect();
        list.sort_by(|a, b| b.then.total_cmp(&a.then).then(b.now.total_cmp(&a.now)));
        Some((list, vouched))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::{Source, SyntheticSource};

    fn demo(samples: usize, capacity: usize) -> (History, Outlook) {
        let mut source = SyntheticSource::new(42);
        let mut history = History::new(capacity);
        let mut outlook = Outlook::new(&history);
        for _ in 0..samples {
            let seq = history.push(Arc::new(source.sample().unwrap()));
            outlook.observe(seq, &history);
        }
        (history, outlook)
    }

    #[test]
    fn catching_up_gives_the_forecast_of_having_been_there() {
        let (history, live) = demo(300, 600);
        let late = Outlook::new(&history);
        for seq in [29, 150, 299] {
            let (a, b) = (live.at(seq).unwrap(), late.at(seq).unwrap());
            assert!(a.cpu.is_some() && a.cpu == b.cpu && a.mem == b.mem && a.twins == b.twins, "sample {seq}");
        }
        assert!(live.at(28).unwrap().cpu.is_none());
        assert_eq!(live.held(), late.held());
        // On a history that has begun to forget, sequence numbers still agree.
        let (history, _) = demo(300, 64);
        let late = Outlook::new(&history);
        assert!(late.at(299).unwrap().cpu.is_some() && late.at(300).is_none() && late.at(200).is_none());
    }

    #[test]
    fn the_twins_name_the_programs_of_the_next_build() {
        // The demo compiles for twenty-two samples in every seventy-five.
        let (history, outlook) = demo(442, 600);
        let (list, vouched) = outlook.likely(&history, 441, 42).unwrap();
        let rustc = list.iter().find(|p| &*p.name == "rustc").expect("a build is due");
        assert!(vouched && rustc.now == 0.0 && rustc.then > 100.0, "{rustc:?}");
        assert!(list.windows(2).all(|w| w[0].then >= w[1].then), "busiest first");
    }

    #[test]
    fn an_unproven_list_is_the_present_one() {
        // Too short a past for any twin to have been put to the test.
        let (history, outlook) = demo(120, 600);
        let (list, vouched) = outlook.likely(&history, 119, 30).unwrap();
        assert!(!vouched && !list.is_empty() && list.iter().all(|p| p.now == p.then));
    }

    #[test]
    fn horizons_fall_into_their_groups() {
        assert_eq!([1, 5, 6, 15, 16, 30, 31, 60].map(group_of), [0, 0, 1, 1, 2, 2, 3, 3]);
        assert_eq!(median3([1.0, 9.0, 4.0]), 4.0);
    }
}
