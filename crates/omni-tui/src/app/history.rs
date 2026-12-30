//! Bounded history: every chart series and the snapshot timeline behind
//! time travel.
//!
//! All rings are pushed in lock-step, so a snapshot's lifetime sequence
//! number addresses the same instant in every series. That is what lets the
//! time-travel cursor be a single `u64` instead of a per-chart index that
//! would have to be kept in sync as history scrolls.

use omni_collect::{ProcessKey, Snapshot};
use omni_core::pyramid::{Extent, Merge};
use omni_core::{Ewma, P2Quantile, Pyramid, Ring, SlidingMax, Welford};
use std::collections::HashMap;
use std::sync::Arc;

/// Per-process CPU history depth (samples), shown in the inspector.
pub const PROCESS_HISTORY: usize = 90;

/// Dots of a chart kept at every zoom level: two to a cell, so enough for 256 columns.
pub(crate) const DOTS: usize = 512;

/// Whole snapshots kept at every zoom level, as a share of the newest ones: they are what takes up memory.
const MOMENTS: std::ops::RangeInclusive<usize> = 8..=256;

/// One metric over time, with streaming summary statistics.
#[derive(Clone, Debug)]
pub struct Series {
    values: Ring<f32>,
    deep: Pyramid<Extent>,
    window_peak: SlidingMax,
    lifetime: Welford,
    p95: P2Quantile,
    smooth: Ewma,
}

impl Series {
    /// An empty series retaining `capacity` samples.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            values: Ring::with_capacity(capacity),
            deep: Pyramid::new(DOTS),
            window_peak: SlidingMax::new(capacity),
            lifetime: Welford::new(),
            p95: P2Quantile::new(0.95),
            smooth: Ewma::with_span(8),
        }
    }

    /// Appends one observation.
    pub fn push(&mut self, v: f64) {
        let v = if v.is_finite() { v } else { 0.0 };
        self.values.push(v as f32);
        self.deep.push(Extent::from(v as f32));
        self.window_peak.push(v);
        self.lifetime.push(v);
        self.p95.push(v);
        self.smooth.push(v);
    }

    /// The retained samples, oldest first.
    #[must_use]
    pub fn values(&self) -> &Ring<f32> {
        &self.values
    }

    /// Most recent sample.
    #[must_use]
    pub fn latest(&self) -> Option<f64> {
        self.values.latest().map(|&v| f64::from(v))
    }

    /// Sample with lifetime sequence number `seq`.
    #[must_use]
    pub fn at(&self, seq: u64) -> Option<f64> {
        self.values.get_seq(seq).map(|&v| f64::from(v))
    }

    /// What the samples `index · 2^zoom ..` (as many as `2^zoom`, but none from `end` on) came to; where that is no
    /// longer known, what the shortest stretch around them did.
    #[must_use]
    pub fn dot(&self, zoom: u32, index: u64, end: u64) -> Option<Extent> {
        let single = |seq| self.values.get_seq(seq).map(|&v| Extent::from(v));
        let sample = if zoom == 0 { single(index) } else { None };
        sample.or_else(|| self.deep.until(zoom, index, end, single))
    }

    /// Peak over the retained window (amortised O(1), monotonic deque).
    #[must_use]
    pub fn peak(&self) -> Option<f64> {
        self.window_peak.get()
    }

    /// Mean since launch (Welford).
    #[must_use]
    pub fn mean(&self) -> Option<f64> {
        self.lifetime.mean()
    }

    /// Standard deviation since launch.
    #[must_use]
    pub fn std_dev(&self) -> Option<f64> {
        self.lifetime.sample_std_dev()
    }

    /// 95th percentile since launch (P², constant memory).
    #[must_use]
    pub fn p95(&self) -> Option<f64> {
        self.p95.estimate()
    }

    /// Exponentially smoothed recent level.
    #[must_use]
    pub fn smoothed(&self) -> Option<f64> {
        self.smooth.get()
    }
}

/// A process's recent CPU usage, tagged with the last sequence it was seen.
#[derive(Clone, Debug)]
struct ProcessTrace {
    last_seen: u64,
    cpu: Ring<f32>,
}

/// The busiest sample of a stretch, whole.
#[derive(Clone, Debug)]
struct Busiest(u64, Arc<Snapshot>);

impl Merge for Busiest {
    fn merge(&mut self, newer: &Self) {
        if newer.1.cpu.total > self.1.cpu.total {
            self.clone_from(newer);
        }
    }
}

/// The utilisation of every core, added up over this many samples.
#[derive(Clone, Debug)]
struct Loads(Box<[f32]>, u32);

impl Merge for Loads {
    fn merge(&mut self, newer: &Self) {
        if self.0.len() == newer.0.len() {
            self.0.iter_mut().zip(&newer.0).for_each(|(a, &b)| *a += b);
            self.1 += newer.1;
        } else {
            // Another number of cores: what is newer counts.
            self.clone_from(newer);
        }
    }
}

/// When a stretch began.
#[derive(Clone, Copy, Debug)]
struct Start(u64);

impl Merge for Start {
    fn merge(&mut self, _: &Self) {}
}

/// Everything the UI remembers.
#[derive(Debug)]
pub struct History {
    snapshots: Ring<Arc<Snapshot>>,
    /// The same at every scale: the further back, the fewer.
    moments: Pyramid<Busiest>,
    /// Milliseconds from the first sample to each, by steps, so that a clock that is set back costs one of them.
    elapsed: Ring<u64>,
    starts: Pyramid<Start>,
    loads: Pyramid<Loads>,
    /// Whole-machine CPU, percent.
    pub cpu: Series,
    /// Memory used, percent.
    pub mem: Series,
    /// Swap used, percent.
    pub swap: Series,
    /// Receive rate, bytes/s.
    pub rx: Series,
    /// Transmit rate, bytes/s.
    pub tx: Series,
    /// Hottest sensor, °C.
    pub temp: Series,
    /// Collector cost, microseconds.
    pub collect: Series,
    cores: Vec<Ring<f32>>,
    /// Global sequence number corresponding to the core rings' sequence 0
    /// (the rings restart when the core count changes).
    core_base: u64,
    traces: HashMap<ProcessKey, ProcessTrace>,
    /// Stands in for the trace of a process we have no history for.
    no_trace: Ring<f32>,
}

impl History {
    /// History retaining `capacity` samples.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(2);
        Self {
            snapshots: Ring::with_capacity(capacity),
            moments: Pyramid::new((capacity / 8).clamp(*MOMENTS.start(), *MOMENTS.end())),
            elapsed: Ring::with_capacity(capacity),
            starts: Pyramid::new(DOTS),
            loads: Pyramid::new(DOTS),
            cpu: Series::new(capacity),
            mem: Series::new(capacity),
            swap: Series::new(capacity),
            rx: Series::new(capacity),
            tx: Series::new(capacity),
            temp: Series::new(capacity),
            collect: Series::new(capacity),
            cores: Vec::new(),
            core_base: 0,
            traces: HashMap::new(),
            no_trace: Ring::with_capacity(1),
        }
    }

    /// Samples retained per series.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.snapshots.capacity()
    }

    /// Records a snapshot and returns its sequence number.
    pub fn push(&mut self, snapshot: Arc<Snapshot>) -> u64 {
        let seq = self.snapshots.total_pushed();
        let s = &*snapshot;
        self.cpu.push(f64::from(s.cpu.total));
        self.mem.push(s.memory.used_pct());
        self.swap.push(s.memory.swap_pct());
        self.rx.push(s.network.rx_rate as f64);
        self.tx.push(s.network.tx_rate as f64);
        self.temp.push(s.max_temperature().map_or(f64::NAN, f64::from));
        self.collect.push(f64::from(s.collect_us));
        let step = self.latest().map_or(0, |last| s.timestamp_ms.saturating_sub(last.timestamp_ms));
        let elapsed = self.elapsed.latest().map_or(0, |before| before + step);
        self.elapsed.push(elapsed);
        self.starts.push(Start(elapsed));
        self.loads.push(Loads(s.cpu.per_core.clone().into(), 1));
        self.moments.push(Busiest(seq, Arc::clone(&snapshot)));

        if self.cores.len() != s.cpu.per_core.len() {
            // Hot-plugged CPUs (or a different recording): restart the heatmap.
            self.cores = vec![Ring::with_capacity(self.capacity()); s.cpu.per_core.len()];
            // Back-fill with zeros so the heatmap's time axis stays aligned.
            self.core_base = self.snapshots.first_seq();
            for ring in &mut self.cores {
                for _ in 0..self.snapshots.len() {
                    ring.push(0.0);
                }
            }
        }
        for (ring, &v) in self.cores.iter_mut().zip(&s.cpu.per_core) {
            ring.push(v);
        }

        for p in &s.processes {
            let trace = self
                .traces
                .entry(p.key())
                .or_insert_with(|| ProcessTrace { last_seen: seq, cpu: Ring::with_capacity(PROCESS_HISTORY) });
            trace.last_seen = seq;
            trace.cpu.push(p.cpu);
        }
        // Forget processes that have been gone longer than the history window.
        let horizon = seq.saturating_sub(self.capacity() as u64);
        self.traces.retain(|_, t| t.last_seen >= horizon);

        self.snapshots.push(snapshot);
        seq
    }

    /// Number of retained snapshots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.snapshots.len()
    }

    /// `true` before the first snapshot.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.snapshots.is_empty()
    }

    /// Sequence number of the oldest retained snapshot.
    #[must_use]
    pub fn first_seq(&self) -> u64 {
        self.snapshots.first_seq()
    }

    /// Sequence number of the newest snapshot.
    #[must_use]
    pub fn latest_seq(&self) -> Option<u64> {
        self.snapshots.total_pushed().checked_sub(1)
    }

    /// The kept moment that stands for `seq`: itself among the newest samples, and further back the busiest one of
    /// a short stretch around it.
    #[must_use]
    pub fn clamp_seq(&self, seq: u64) -> Option<u64> {
        Some(self.moment(0, seq.min(self.latest_seq()?))?.0)
    }

    /// The kept moment of dot `index`, the busiest of its `2^zoom` samples, and the stretch it stands for.
    fn moment(&self, zoom: u32, index: u64) -> Option<(u64, std::ops::Range<u64>)> {
        let (first, end) = (index << zoom, ((index + 1) << zoom).min(self.snapshots.total_pushed()));
        if first >= self.first_seq() && first < end {
            let busy = |&seq: &u64| self.snapshots.get_seq(seq).map_or(0.0, |s| s.cpu.total);
            // The first of equals, as in a merge.
            let best = (first..end).rev().max_by(|a, b| busy(a).total_cmp(&busy(b)))?;
            return Some((best, first..end));
        }
        let (level, busiest) = self.moments.finest(zoom, index)?;
        let bucket = first >> level;
        Some((busiest.0, bucket << level..(bucket + 1) << level))
    }

    /// The busiest kept moment among the `2^zoom` samples of dot `index`, or the one that stands for them.
    #[must_use]
    pub fn busiest(&self, zoom: u32, index: u64) -> Option<u64> {
        self.moment(zoom, index).map(|(seq, _)| seq)
    }

    /// The kept moment `dots` dots of `2^zoom` samples from `seq`, or the next one beyond where there are fewer
    /// moments than dots. Forwards that ends at the newest sample.
    #[must_use]
    pub fn step(&self, seq: u64, zoom: u32, dots: i64) -> Option<u64> {
        let latest = self.latest_seq()?;
        let mut index = (seq >> zoom).saturating_add_signed(dots);
        while index < latest >> zoom {
            let (moment, stretch) = self.moment(zoom, index)?;
            index = if dots < 0 {
                if moment < seq {
                    return Some(moment);
                }
                match (stretch.start >> zoom).checked_sub(1) {
                    Some(before) => before,
                    None => return Some(seq),
                }
            } else {
                if moment > seq {
                    return Some(moment);
                }
                stretch.end >> zoom
            };
        }
        // Within the newest dot, which is as close to the present as a dot gets. Where it is the only one, the way
        // back leads through its samples.
        match (dots < 0, zoom) {
            (false, _) => Some(latest),
            (true, 0) => Some(seq),
            (true, _) => self.step(seq, 0, -1),
        }
    }

    /// The snapshot with sequence number `seq`.
    #[must_use]
    pub fn snapshot(&self, seq: u64) -> Option<&Arc<Snapshot>> {
        self.snapshots.get_seq(seq).or_else(|| {
            // Not among the newest: then it is one that a stretch is remembered by, or it is gone.
            self.moments.around(seq).find(|m| m.0 == seq).map(|m| &m.1)
        })
    }

    /// The newest snapshot.
    #[must_use]
    pub fn latest(&self) -> Option<&Arc<Snapshot>> {
        self.snapshots.latest()
    }

    /// Average time between the newest samples, in milliseconds. Measured, not
    /// configured: a replay runs at the pace of its recording.
    #[must_use]
    pub fn pace_ms(&self) -> Option<u64> {
        let steps = self.len().checked_sub(1)?.min(60) as u64;
        let (from, to) = (self.snapshot(self.latest_seq()? - steps)?, self.latest()?);
        to.timestamp_ms.checked_sub(from.timestamp_ms)?.checked_div(steps)
    }

    /// Milliseconds from the first sample to `seq`, by the samples' own clock: a replay runs at the pace of its
    /// recording, and the interval may have changed. Where only the start of a stretch is known, its samples are
    /// taken to be evenly spread.
    #[must_use]
    pub fn elapsed_ms(&self, seq: u64) -> Option<u64> {
        let known = |seq| {
            let (level, start) = self.starts.finest(0, seq)?;
            Some((seq >> level << level, 1u64 << level, start.0))
        };
        if let Some(&exact) = self.elapsed.get_seq(seq) {
            return Some(exact);
        }
        let (first, length, start) = known(seq)?;
        let next = first + length;
        let end = self.elapsed.get_seq(next).copied().or_else(|| known(next).map(|(_, _, start)| start));
        Some(start + end.map_or(0, |end| (end - start) * (seq - first) / length))
    }

    /// The least zoom at which the dot of sample `seq` is still known as it was: `0` for the newest samples.
    #[must_use]
    pub fn resolution(&self, seq: u64) -> u32 {
        let Some(latest) = self.latest_seq().filter(|_| seq < self.first_seq()) else { return 0 };
        (1..u64::BITS).find(|&k| (latest >> k) - (seq >> k) < DOTS as u64).unwrap_or(0)
    }

    /// The average utilisation of every core over the `2^zoom` samples of dot `index` that come before `end`.
    #[must_use]
    pub fn core_loads(&self, zoom: u32, index: u64, end: u64) -> Option<Box<[f32]>> {
        let single = || (0..self.cores.len()).map(|core| self.core_at(core, index)).collect();
        let single: Option<Box<[f32]>> = if zoom == 0 { single() } else { None };
        single.or_else(|| {
            let last =
                |seq| Some(Loads((0..self.cores.len()).map(|c| self.core_at(c, seq)).collect::<Option<_>>()?, 1));
            let Loads(mut sums, count) = self.loads.until(zoom, index, end, last)?;
            sums.iter_mut().for_each(|v| *v /= count as f32);
            Some(sums)
        })
    }

    /// Per-core utilisation history.
    #[must_use]
    pub fn cores(&self) -> &[Ring<f32>] {
        &self.cores
    }

    /// Utilisation of `core` at global sequence `seq`.
    #[must_use]
    pub fn core_at(&self, core: usize, seq: u64) -> Option<f32> {
        self.cores.get(core)?.get_seq(seq.checked_sub(self.core_base)?).copied()
    }

    /// Up to [`PROCESS_HISTORY`] CPU samples of `key`, ending at sequence `upto`.
    pub fn process_trace(
        &self,
        key: ProcessKey,
        upto: u64,
    ) -> impl DoubleEndedIterator<Item = f32> + ExactSizeIterator + Clone + '_ {
        let (ring, len) = self.traces.get(&key).map_or((&self.no_trace, 0), |t| {
            // Samples newer than `upto` are hidden when time travelling.
            let newer = t.last_seen.saturating_sub(upto) as usize;
            (&t.cpu, t.cpu.len().saturating_sub(newer))
        });
        ring.iter().take(len).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::model::{CpuSample, ProcState, ProcessSample};
    use proptest::prelude::*;

    fn snap(cpu: f32, pids: &[u32]) -> Arc<Snapshot> {
        Arc::new(Snapshot {
            cpu: CpuSample { per_core: vec![cpu; 2], total: cpu, load: [0.0; 3] },
            processes: pids
                .iter()
                .map(|&pid| ProcessSample {
                    pid,
                    parent: None,
                    name: "p".into(),
                    cpu,
                    memory: 0,
                    start_time: 0,
                    state: ProcState::Running,
                })
                .collect(),
            ..Snapshot::default()
        })
    }

    #[test]
    fn sequences_address_every_series_consistently() {
        let mut h = History::new(4);
        for i in 0..10 {
            assert_eq!(h.push(snap(i as f32, &[1])), i);
        }
        assert_eq!(h.first_seq(), 6);
        assert_eq!(h.cpu.at(7), Some(7.0));
        assert_eq!(h.snapshot(7).unwrap().cpu.total, 7.0);
        assert_eq!(h.core_at(1, 7), Some(7.0));
        // Samples 0 and 1 have left the ring; the busier one stands for both.
        assert_eq!((h.clamp_seq(0), h.clamp_seq(1), h.clamp_seq(99)), (Some(1), Some(1), Some(9)));
        assert_eq!((h.snapshot(1).unwrap().cpu.total, h.snapshot(0).is_none()), (1.0, true));
        assert_eq!(h.cpu.peak(), Some(9.0));
    }

    proptest! {
        #[test]
        fn the_whole_past_stays_within_reach(
            capacity in 2usize..40,
            cpu in prop::collection::vec(0u8..=100, 2..1_500),
            zoom in 0u32..6,
            dots in 1i64..12,
        ) {
            let mut h = History::new(capacity);
            let start = |i: u64| 1_000 + i * 250;
            for (i, &v) in cpu.iter().enumerate() {
                let timestamp_ms = start(i as u64);
                h.push(Arc::new(Snapshot { timestamp_ms, ..(*snap(f32::from(v), &[])).clone() }));
            }
            let latest = h.latest_seq().unwrap();
            for seq in 0..=latest {
                let near = h.clamp_seq(seq).unwrap();
                prop_assert!(h.snapshot(near).is_some_and(|s| s.timestamp_ms == start(near)));
                prop_assert_eq!(h.clamp_seq(near), Some(near), "what stands for a stretch stands for itself");
                prop_assert!(near == seq || seq < h.first_seq());
            }
            // One by one, no kept moment is passed over.
            let mut kept: Vec<u64> = (0..=latest).filter_map(|seq| h.clamp_seq(seq)).collect();
            // A stretch that reaches into the newest samples may be known by one of those.
            kept.sort_unstable();
            kept.dedup();
            let walk = std::iter::successors(Some(latest), |&at| h.step(at, 0, -1).filter(|&next| next < at));
            let mut walk: Vec<u64> = walk.collect();
            walk.reverse();
            prop_assert_eq!(walk, kept);
            // A dot's peak is the moment it leads to.
            for index in 0..=latest >> zoom {
                let samples = (index << zoom) as usize..(((index + 1) << zoom) as usize).min(cpu.len());
                let peak = f32::from(*cpu[samples.clone()].iter().max().unwrap());
                let dot = h.cpu.dot(zoom, index, u64::MAX).unwrap();
                let moment = h.snapshot(h.busiest(zoom, index).unwrap()).unwrap().cpu.total;
                prop_assert!(dot.max >= peak && moment >= peak, "nothing is hidden");
                let recent = zoom > 0 && index + *MOMENTS.start() as u64 >= (latest + 1) >> zoom;
                if recent || samples.start as u64 >= h.first_seq() {
                    prop_assert_eq!((dot.max, moment), (peak, peak));
                    let loads = h.core_loads(zoom, index, u64::MAX).unwrap();
                    prop_assert!(loads.len() == 2 && loads.iter().all(|v| (v - dot.mean()).abs() < 0.01));
                }
                // Every sample was a quarter of a second after the last, so spreading them evenly is exact.
                prop_assert_eq!(h.elapsed_ms(samples.start as u64), Some(start(samples.start as u64) - start(0)));
                let resolution = h.resolution(samples.start as u64);
                let exact = h.cpu.deep.get(resolution, samples.start as u64 >> resolution);
                prop_assert!(resolution == 0 || exact.is_some());
            }
            // Walking back ends at the beginning, walking forward at the end, without a step in place.
            let mut at = latest;
            loop {
                let next = h.step(at, zoom, -dots).unwrap();
                prop_assert!(next <= at && h.snapshot(next).is_some());
                if next == at { break; }
                at = next;
            }
            prop_assert_eq!(Some(at), h.busiest(zoom, 0).map(|first| first.min(at)));
            while at < latest {
                let next = h.step(at, zoom, dots).unwrap();
                prop_assert!(next > at && h.snapshot(next).is_some());
                at = next;
            }
        }
    }

    #[test]
    fn the_first_sample_is_reached_even_if_everything_is_one_dot() {
        let mut h = History::new(2);
        [85.0, 0.0, 0.0].map(|v| h.push(snap(v, &[])));
        assert_eq!((h.step(2, 2, -1), h.step(1, 2, -1), h.step(0, 2, -1)), (Some(1), Some(0), Some(0)));
    }

    #[test]
    fn the_pace_is_measured() {
        let mut h = History::new(8);
        assert_eq!(h.pace_ms(), None);
        for i in 0..12u64 {
            h.push(Arc::new(Snapshot { timestamp_ms: 5_000 + i * 250, ..Snapshot::default() }));
        }
        assert_eq!(h.pace_ms(), Some(250));
    }

    #[test]
    fn process_traces_respect_the_cursor_and_expire() {
        let mut h = History::new(3);
        for i in 0..5 {
            h.push(snap(i as f32, &[1, 2]));
        }
        let key = ProcessKey { pid: 1, start_time: 0 };
        assert_eq!(h.process_trace(key, 4).collect::<Vec<_>>(), [0.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(h.process_trace(key, 2).collect::<Vec<_>>(), [0.0, 1.0, 2.0]);
        for i in 5..10 {
            h.push(snap(i as f32, &[1]));
        }
        assert!(h.process_trace(ProcessKey { pid: 2, start_time: 0 }, 9).next().is_none());
    }

    #[test]
    fn core_count_change_keeps_alignment() {
        let mut h = History::new(8);
        h.push(snap(1.0, &[]));
        let mut s = (*snap(2.0, &[])).clone();
        s.cpu.per_core = vec![5.0; 4];
        h.push(Arc::new(s));
        assert_eq!(h.cores().len(), 4);
        assert_eq!(h.core_at(3, 1), Some(5.0));
        assert_eq!(h.core_at(3, 0), Some(0.0));
        // Alignment must also hold after eviction has begun.
        let mut h = History::new(2);
        for _ in 0..5 {
            h.push(snap(1.0, &[]));
        }
        let mut s = (*snap(2.0, &[])).clone();
        s.cpu.per_core = vec![9.0; 3];
        h.push(Arc::new(s));
        assert_eq!(h.core_at(2, 5), Some(9.0));
        assert_eq!(h.core_at(2, 4), Some(0.0));
    }
}
