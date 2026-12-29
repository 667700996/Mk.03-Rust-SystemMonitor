//! Bounded history: every chart series and the snapshot timeline behind
//! time travel.
//!
//! All rings are pushed in lock-step, so a snapshot's lifetime sequence
//! number addresses the same instant in every series. That is what lets the
//! time-travel cursor be a single `u64` instead of a per-chart index that
//! would have to be kept in sync as history scrolls.

use omni_collect::{ProcessKey, Snapshot};
use omni_core::{Ewma, P2Quantile, Ring, SlidingMax, Welford};
use std::collections::HashMap;
use std::sync::Arc;

/// Per-process CPU history depth (samples), shown in the inspector.
pub const PROCESS_HISTORY: usize = 90;

/// One metric over time, with streaming summary statistics.
#[derive(Clone, Debug)]
pub struct Series {
    values: Ring<f32>,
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

/// Everything the UI remembers.
#[derive(Debug)]
pub struct History {
    snapshots: Ring<Arc<Snapshot>>,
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

    /// Clamps `seq` into the retained range.
    #[must_use]
    pub fn clamp_seq(&self, seq: u64) -> Option<u64> {
        Some(seq.clamp(self.first_seq(), self.latest_seq()?))
    }

    /// The snapshot with sequence number `seq`.
    #[must_use]
    pub fn snapshot(&self, seq: u64) -> Option<&Arc<Snapshot>> {
        self.snapshots.get_seq(seq)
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
        assert_eq!(h.clamp_seq(0), Some(6));
        assert_eq!(h.clamp_seq(99), Some(9));
        assert_eq!(h.cpu.peak(), Some(9.0));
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
