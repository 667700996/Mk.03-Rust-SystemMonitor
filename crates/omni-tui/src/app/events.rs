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

use super::cause::Suspects;
use omni_collect::Snapshot;
use omni_core::fmt::{Bytes, Rate};
use omni_core::{Ring, SpikeDetector};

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

/// Samples behind the CPU baseline, of the machine and of each program.
const CPU_SPAN: u32 = 45;

/// Detectors plus the bounded journal they write to.
#[derive(Debug)]
pub struct EventLog {
    events: Ring<Event>,
    cpu: SpikeDetector,
    suspects: Suspects,
    /// The newest CPU surge: its number in the journal, and the CPU before it.
    surge: (u64, f64),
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
            cpu: SpikeDetector::new(CPU_SPAN, 3.5).with_noise_floor(4.0).with_refractory(20),
            suspects: Suspects::new(CPU_SPAN as u16),
            surge: (0, 0.0),
            cores: Vec::new(),
            rx: SpikeDetector::new(45, 4.0).with_noise_floor(0.9).with_refractory(15),
            temp: SpikeDetector::new(60, 4.0).with_noise_floor(1.5).with_refractory(30),
            mem_alarm: false,
            cpu_marks: Ring::with_capacity(4096),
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

        // The machine counts all its cores as 100 %, a process counts one.
        let cores = s.cpu.per_core.len() as f32;
        self.suspects.observe(s);
        if let Some(a) = self.cpu.observe(f64::from(s.cpu.total)) {
            let severity = if a.value > 90.0 { Severity::Crit } else { Severity::Warn };
            self.suspects.accuse(a.baseline as f32 * cores);
            self.surge = (self.events.total_pushed(), a.baseline);
            self.push(seq, ts, severity, format!("CPU surge {:.0}% (+{:.1}σ)", a.value, a.z), "");
            self.cpu_marks.push(seq);
        }
        // The cause is settled over the next few samples.
        if let Some(verdict) = self.suspects.verdict(s.cpu.total * cores) {
            let cause = verdict.map_or_else(|| "no visible program rose".to_owned(), ToString::to_string);
            if let Some(event) = self.events.get_seq_mut(self.surge.0) {
                event.detail = format!("{cause} · baseline {:.0}%", self.surge.1);
            }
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
    fn every_surge_of_the_demo_is_traced_to_the_compiler() {
        use omni_collect::{Source, SyntheticSource};
        for seed in 1..=8 {
            let (mut log, mut source) = (EventLog::new(), SyntheticSource::new(seed));
            (0..600).for_each(|i| log.observe(i, &source.sample().unwrap()));
            let surges = log.events().iter().filter(|e| e.title.starts_with("CPU surge"));
            let named: Vec<bool> = surges.map(|e| e.detail.starts_with("rustc ×")).collect();
            assert!(named.len() >= 5 && named.iter().all(|&n| n), "seed {seed}: {:?}", log.events());
        }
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
