//! The event journal: anomalies the observatory noticed on its own.
//!
//! Each metric gets a detector tuned to its statistics:
//!
//! * **CPU** (machine and per core) — EWMA z-score with a noise floor, so an
//!   idle machine's 0.5 % jitter is not a "20σ event";
//! * **network** — scored in log space, because throughput is heavy-tailed
//!   and a doubling matters equally at 10 KiB/s and 10 MiB/s;
//! * **temperature** — z-score with a 1.5 °C floor;
//! * **memory** — not a z-score at all but a threshold with hysteresis:
//!   memory *should* be used, and what matters is running out.

use omni_collect::Snapshot;
use omni_core::fmt::{Bytes, Rate};
use omni_core::{Ring, SpikeDetector};
use std::fmt::Write;

/// How alarming an event is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Informational.
    Info,
    /// Worth a look.
    Warn,
    /// Needs attention.
    Crit,
}

/// One journal entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Snapshot sequence the event belongs to.
    pub seq: u64,
    /// Sample time.
    pub timestamp_ms: u64,
    /// Severity.
    pub severity: Severity,
    /// Short headline.
    pub title: String,
    /// Supporting detail.
    pub detail: String,
}

/// Memory alarm thresholds (percent), with hysteresis between them.
const MEM_HIGH: f64 = 90.0;
const MEM_CLEAR: f64 = 85.0;

/// Detectors plus the bounded journal they write to.
#[derive(Debug)]
pub struct EventLog {
    events: Ring<Event>,
    cpu: SpikeDetector,
    cores: Vec<SpikeDetector>,
    rx: SpikeDetector,
    temp: SpikeDetector,
    mem_alarm: bool,
    /// Sequences flagged as CPU anomalies, for chart markers.
    cpu_marks: Ring<u64>,
}

impl Default for EventLog {
    fn default() -> Self {
        Self::new()
    }
}

impl EventLog {
    /// An empty journal.
    #[must_use]
    pub fn new() -> Self {
        Self {
            events: Ring::with_capacity(256),
            cpu: SpikeDetector::new(45, 3.5).with_noise_floor(4.0).with_refractory(20),
            cores: Vec::new(),
            rx: SpikeDetector::new(45, 4.0).with_noise_floor(0.9).with_refractory(15),
            temp: SpikeDetector::new(60, 4.0).with_noise_floor(1.5).with_refractory(30),
            mem_alarm: false,
            cpu_marks: Ring::with_capacity(64),
        }
    }

    /// Records a free-form event.
    pub fn push(
        &mut self,
        seq: u64,
        timestamp_ms: u64,
        severity: Severity,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        self.events.push(Event { seq, timestamp_ms, severity, title: title.into(), detail: detail.into() });
    }

    /// Entries, oldest first.
    #[must_use]
    pub fn events(&self) -> &Ring<Event> {
        &self.events
    }

    /// Sequences flagged as CPU anomalies.
    #[must_use]
    pub fn cpu_marks(&self) -> &Ring<u64> {
        &self.cpu_marks
    }

    /// Runs every detector over a new snapshot.
    pub fn observe(&mut self, seq: u64, s: &Snapshot) {
        let ts = s.timestamp_ms;
        let top = s.processes.iter().max_by(|a, b| a.cpu.total_cmp(&b.cpu));
        let mut detail = String::new();

        if let Some(a) = self.cpu.observe(f64::from(s.cpu.total)) {
            if let Some(p) = top {
                let _ = write!(detail, "top: {} ({:.0}%) · ", p.name, p.cpu);
            }
            let _ = write!(detail, "baseline {:.0}%", a.baseline);
            let severity = if a.value > 90.0 { Severity::Crit } else { Severity::Warn };
            self.push(
                seq,
                ts,
                severity,
                format!("CPU surge {:.0}% (+{:.1}σ)", a.value, a.z),
                std::mem::take(&mut detail),
            );
            self.cpu_marks.push(seq);
        }

        if self.cores.len() != s.cpu.per_core.len() {
            self.cores = (0..s.cpu.per_core.len())
                .map(|_| SpikeDetector::new(30, 4.5).with_noise_floor(9.0).with_refractory(25))
                .collect();
        }
        // Per-core spikes are only interesting when the machine as a whole is
        // calm: one pegged core hiding behind a low average is a runaway thread.
        let mut flagged = Vec::new();
        for (i, (d, &v)) in self.cores.iter_mut().zip(&s.cpu.per_core).enumerate() {
            if d.observe(f64::from(v)).is_some() && s.cpu.total < 60.0 {
                flagged.push((i, v));
            }
        }
        if let Some(&(core, v)) = flagged.first() {
            let title = if flagged.len() == 1 {
                format!("Core {core} pinned at {v:.0}%")
            } else {
                format!("{} cores spiked (core {core}: {v:.0}%)", flagged.len())
            };
            let detail = top.map_or_else(String::new, |p| format!("likely {} (pid {}, {:.0}%)", p.name, p.pid, p.cpu));
            self.push(seq, ts, Severity::Warn, title, detail);
        }

        if let Some(a) = self.rx.observe((s.network.rx_rate as f64).ln_1p()) {
            let baseline = a.baseline.exp_m1().max(0.0) as u64;
            self.push(
                seq,
                ts,
                Severity::Info,
                format!("Download burst {}", Rate(s.network.rx_rate)),
                format!(
                    "{:.0}× baseline of {}",
                    (s.network.rx_rate as f64 / baseline.max(1) as f64).min(9999.0),
                    Rate(baseline)
                ),
            );
        }

        if let Some(t) = s.max_temperature() {
            if let Some(a) = self.temp.observe(f64::from(t)) {
                self.push(
                    seq,
                    ts,
                    Severity::Warn,
                    format!("Thermal rise {t:.1}°C"),
                    format!("+{:.1}°C over baseline", a.value - a.baseline),
                );
            }
        }

        let mem = s.memory.used_pct();
        if !self.mem_alarm && mem >= MEM_HIGH {
            self.mem_alarm = true;
            let detail = format!("{} of {} in use", Bytes(s.memory.used), Bytes(s.memory.total));
            self.push(seq, ts, Severity::Crit, format!("Memory pressure {mem:.0}%"), detail);
        } else if self.mem_alarm && mem <= MEM_CLEAR {
            self.mem_alarm = false;
            self.push(seq, ts, Severity::Info, format!("Memory recovered {mem:.0}%"), "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::model::{CpuSample, MemorySample};

    fn snap(total: f32, mem_used: u64) -> Snapshot {
        Snapshot {
            cpu: CpuSample { per_core: vec![total; 4], total, load: [0.0; 3] },
            memory: MemorySample { used: mem_used, total: 100, ..Default::default() },
            ..Default::default()
        }
    }

    #[test]
    fn detects_cpu_surge_once_and_marks_chart() {
        let mut log = EventLog::new();
        for i in 0..100 {
            log.observe(i, &snap(10.0 + (i % 5) as f32, 50));
        }
        assert!(log.events().is_empty());
        for i in 100..110 {
            log.observe(i, &snap(97.0, 50));
        }
        let surges: Vec<_> = log.events().iter().filter(|e| e.title.starts_with("CPU surge")).collect();
        assert_eq!(surges.len(), 1);
        assert_eq!(surges[0].severity, Severity::Crit);
        assert_eq!(log.cpu_marks().latest(), Some(&100));
    }

    #[test]
    fn memory_alarm_has_hysteresis() {
        let mut log = EventLog::new();
        for (i, used) in [80, 91, 89, 92, 86, 84, 91].into_iter().enumerate() {
            log.observe(i as u64, &snap(5.0, used));
        }
        let titles: Vec<_> = log.events().iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Memory pressure 91%", "Memory recovered 84%", "Memory pressure 91%"]);
    }
}
