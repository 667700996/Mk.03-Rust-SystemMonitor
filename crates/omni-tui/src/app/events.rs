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
use omni_maths::real::{exp_m1, ln_1p};
use std::sync::Arc;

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
    /// The program that omni itself kept paused at the time, for an experiment.
    pub paused: Option<Arc<str>>,
    /// For how many samples before this one it may have been so already without being told. `None`: for any number.
    pub unseen: Option<u32>,
}

/// Memory alarm thresholds (percent), with hysteresis between them.
const MEM_HIGH: f64 = 90.0;
const MEM_CLEAR: f64 = 85.0;

/// Samples for which a surge is held to be behind what else happens.
const AFTERMATH: u64 = 20;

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
    /// The program behind it, once that is settled: empty if there is none that explains most of it.
    cause: Option<String>,
    /// Entries that wait to be told.
    heirs: Vec<u64>,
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
            cause: None,
            heirs: Vec::new(),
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
        self.events.push(Event {
            seq,
            timestamp_ms,
            severity,
            title: title.into(),
            detail: detail.into(),
            paused: None,
            unseen: None,
        });
    }

    /// Notes for the newest entry how late it may come.
    fn late_by(&mut self, unseen: u32) {
        if let Some(event) = self.events.total_pushed().checked_sub(1).and_then(|n| self.events.get_seq_mut(n)) {
            event.unseen = Some(unseen);
        }
    }

    /// Notes that `program` was kept paused when everything from entry `first` on was found.
    pub fn excuse(&mut self, first: u64, program: &Arc<str>) {
        for n in first..self.events.total_pushed() {
            if let Some(event) = self.events.get_seq_mut(n) {
                event.paused = Some(Arc::clone(program));
            }
        }
    }

    /// The newest entry shares the cause of the last CPU surge, if that is not long ago.
    pub fn share_cause(&mut self) {
        let Some(newest) = self.events.total_pushed().checked_sub(1) else { return };
        let (Some(surge), Some(event)) = (self.events.get_seq(self.surge.0), self.events.get_seq(newest)) else {
            return;
        };
        if !surge.title.starts_with("CPU surge") || event.seq > surge.seq + AFTERMATH {
            return;
        }
        match self.cause.clone() {
            // The case is still open: it will be told with the verdict.
            None => self.heirs.push(newest),
            Some(name) => self.inherit(newest, &name),
        }
    }

    fn inherit(&mut self, entry: u64, name: &str) {
        if let Some(event) = self.events.get_seq_mut(entry).filter(|_| !name.is_empty()) {
            // Right after what was measured: the rest may not fit.
            let (measured, rest) = event.detail.split_at(event.detail.find(" · ").unwrap_or(event.detail.len()));
            event.detail = format!("{measured} · likely {name}{rest}");
        }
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
            self.cause = None;
            self.heirs.clear();
            self.push(seq, ts, severity, format!("CPU surge {:.0}% (+{:.1}σ)", a.value, a.z), "");
            self.late_by(a.unseen);
            self.cpu_marks.push(seq);
        }
        // The cause is settled over the next few samples.
        if let Some(verdict) = self.suspects.verdict(s.cpu.total * cores) {
            let cause = verdict.map_or_else(|| "no visible program rose".to_owned(), ToString::to_string);
            let name = verdict.filter(|v| v.share >= 0.5).map_or_else(String::new, |v| v.name.to_string());
            if let Some(event) = self.events.get_seq_mut(self.surge.0) {
                event.detail = format!("{cause} · baseline {:.0}%", self.surge.1);
            }
            if self.suspects.settled() {
                for entry in std::mem::take(&mut self.heirs) {
                    self.inherit(entry, &name);
                }
                self.cause = Some(name);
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
            // Who uses less than half a core does not fill one.
            let detail = top.filter(|p| p.cpu >= v / 2.0).map_or_else(
                || "no single process accounts for it".to_owned(),
                |p| format!("likely {} (pid {}, {:.0}%)", p.name, p.pid, p.cpu),
            );
            self.push(seq, ts, Severity::Warn, title, detail);
        }

        if let Some(a) = self.rx.observe(ln_1p(s.network.rx_rate as f64)) {
            let baseline = exp_m1(a.baseline).max(0.0) as u64;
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
            self.late_by(a.unseen);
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
                self.late_by(a.unseen);
            }
        }

        let mem = s.memory.used_pct();
        if !self.mem_alarm && mem >= MEM_HIGH {
            self.mem_alarm = true;
            let detail = format!("{} of {} in use", Bytes(s.memory.used), Bytes(s.memory.total));
            self.push(seq, ts, Severity::Crit, format!("Memory pressure {mem:.0}%"), detail);
            self.late_by(0);
        } else if self.mem_alarm && mem <= MEM_CLEAR {
            self.mem_alarm = false;
            self.push(seq, ts, Severity::Info, format!("Memory recovered {mem:.0}%"), "");
            self.late_by(0);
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
    fn who_is_behind_a_surge_is_behind_what_follows() {
        use omni_collect::model::{ProcState, ProcessSample};
        let process = |pid, name: &str, cpu| ProcessSample {
            pid,
            parent: None,
            name: name.into(),
            cpu,
            memory: 0,
            start_time: 1,
            state: ProcState::Running,
        };
        // On four cores: one program takes them all, or many take a little each.
        for alone in [true, false] {
            let mut log = EventLog::new();
            let mut told = Vec::new();
            for i in 0..90u64 {
                let busy = i >= 60;
                let mut s = snap(if busy { 97.0 } else { 10.0 + (i % 5) as f32 }, 50);
                s.processes = if alone {
                    vec![process(7, "cc", if busy { 380.0 } else { 1.0 })]
                } else {
                    (0..40).map(|p| process(100 + p, &format!("p{p}"), if busy { 9.0 } else { 0.5 })).collect()
                };
                log.observe(i, &s);
                if [61, 70, 85].contains(&i) {
                    told.push(log.events().total_pushed());
                    log.push(i, 0, Severity::Crit, "Law 1 broken", "cpu was 97 · cpu < 80");
                    log.share_cause();
                }
            }
            let detail = |n: &u64| &*log.events().get_seq(*n).unwrap().detail;
            let details: Vec<&str> = told.iter().map(detail).collect();
            let blamed = if alone { "cpu was 97 · likely cc · cpu < 80" } else { "cpu was 97 · cpu < 80" };
            assert_eq!(
                details,
                [blamed, blamed, "cpu was 97 · cpu < 80"],
                "before the verdict, after it, and long after it"
            );
            // One core alone at its limit is told apart, and blamed only on who could fill it.
            let mut s = snap(30.0, 50);
            s.cpu.per_core = vec![5.0; 4];
            s.processes = vec![process(7, "cc", if alone { 98.0 } else { 20.0 })];
            (200..600).for_each(|i| log.observe(i, &s));
            s.cpu.per_core[2] = 100.0;
            log.observe(600, &s);
            let pinned = log.events().latest().unwrap();
            assert_eq!(pinned.title, "Core 2 pinned at 100%");
            let who = if alone { "likely cc (pid 7, 98%)" } else { "no single process accounts for it" };
            assert_eq!(pinned.detail, who);
        }
    }

    fn titles(log: &EventLog) -> Vec<&str> {
        log.events().iter().map(|e| e.title.as_str()).collect()
    }

    #[test]
    fn a_surge_is_as_bad_as_it_is_high_and_a_new_level_is_soon_the_usual_one() {
        for (level, severity) in [(70.0, Severity::Warn), (90.0, Severity::Warn), (91.0, Severity::Crit)] {
            let mut log = EventLog::new();
            // As long as nothing is known, nothing is odd.
            (0..44).for_each(|i| log.observe(i, &snap(if i == 40 { level } else { 10.0 + (i % 5) as f32 }, 50)));
            assert!(log.events().is_empty());
            (44..200).for_each(|i| log.observe(i, &snap(10.0 + (i % 5) as f32, 50)));
            assert!(log.events().is_empty(), "{:?}", titles(&log));
            (200..800).for_each(|i| log.observe(i, &snap(level, 50)));
            assert_eq!(titles(&log).len(), 1, "{:?}", titles(&log));
            assert_eq!(log.events().latest().unwrap().severity, severity, "{level}");
        }
    }

    #[test]
    fn a_core_that_runs_away_is_told_while_the_machine_is_calm() {
        let calm = |i: u64, cores: usize| {
            let mut s = snap(8.0 + (i % 4) as f32, 50);
            s.cpu.per_core = vec![8.0 + (i % 4) as f32; cores];
            s
        };
        let after = |cores: usize, change: &dyn Fn(&mut Snapshot)| {
            let mut log = EventLog::new();
            (0..100).for_each(|i| log.observe(i, &calm(i, 4)));
            // Cores can come and go: they have to be learnt anew.
            (100..200).for_each(|i| log.observe(i, &calm(i, cores)));
            for i in 200..206 {
                let mut s = calm(i, cores);
                change(&mut s);
                log.observe(i, &s);
            }
            log
        };
        let log = after(4, &|s| s.cpu.per_core[1] = 97.0);
        assert_eq!(titles(&log), ["Core 1 pinned at 97%"], "once, not six times");
        assert_eq!(log.events().latest().unwrap().severity, Severity::Warn);
        assert_eq!(titles(&after(6, &|s| s.cpu.per_core[5] = 97.0)), ["Core 5 pinned at 97%"]);
        assert_eq!(titles(&after(4, &|s| s.cpu.per_core[2..].fill(90.0))), ["2 cores spiked (core 2: 90%)"]);
        // The rest of the machine is busy too: that is a surge.
        let busy = after(4, &|s| (s.cpu.total, s.cpu.per_core[1]) = (60.0, 97.0));
        assert!(titles(&busy).iter().all(|t| t.starts_with("CPU surge")), "{:?}", titles(&busy));
    }

    #[test]
    fn a_download_is_told_against_what_is_usual() {
        let with = |rx_rate: u64| {
            let mut s = snap(5.0, 50);
            s.network.rx_rate = rx_rate;
            s
        };
        let mut log = EventLog::new();
        (0..100).for_each(|i| log.observe(i, &with(9_000 + i % 7 * 300)));
        // Twice as much is nothing, a thousand times is.
        log.observe(100, &with(20_000));
        assert!(log.events().is_empty());
        (101..110).for_each(|i| log.observe(i, &with(10 << 20)));
        assert_eq!(titles(&log), ["Download burst 10.0 MiB/s"]);
        let event = log.events().latest().unwrap();
        assert_eq!((event.seq, event.severity), (101, Severity::Info));
        assert!(event.detail.contains("× baseline of 9.") && event.detail.ends_with("KiB/s"), "{}", event.detail);
    }

    #[test]
    fn heat_is_told_when_it_is_sudden_however_far_from_too_hot() {
        let with = |celsius: f32| {
            let mut s = snap(5.0, 50);
            s.sensors = [("ssd", 31.0), ("cpu", celsius)]
                .map(|(label, celsius)| omni_collect::model::SensorSample { label: label.into(), celsius })
                .into();
            s
        };
        let mut log = EventLog::new();
        (0..120).for_each(|i| log.observe(i, &with(45.0 + (i % 3) as f32 / 2.0)));
        // No limit that would do for a machine is anywhere near.
        (120..125).for_each(|i| log.observe(i, &with(58.0)));
        assert_eq!(titles(&log), ["Thermal rise 58.0°C"]);
        assert_eq!(log.events().latest().unwrap().detail, "+12.5°C over baseline");
        // As far, but within ten minutes: that is the weather.
        let mut log = EventLog::new();
        (0..720u16).for_each(|i| log.observe(i.into(), &with(45.0 + f32::from(i.saturating_sub(120)) / 48.0)));
        assert!(log.events().is_empty(), "{:?}", titles(&log));
    }

    /// Whoever changes a detector learns here what that does to the ones that are hard to see.
    #[test]
    fn a_third_of_the_lone_cores_of_the_demo_are_found_and_no_others() {
        use omni_collect::{Source, SyntheticSource};
        for (seed, planted) in [(1, 51), (42, 56)] {
            let (mut log, mut source) = (EventLog::new(), SyntheticSource::new(seed));
            let (mut alone, mut there, mut found) = (0, None, 0);
            for i in 0..3_600 {
                let s = source.sample().unwrap();
                let before = log.events().total_pushed();
                log.observe(i, &s);
                // No storm lets a core come this far while the machine is calm: somebody put it there.
                let now = s.cpu.per_core.iter().position(|&v| v >= 97.0).filter(|_| s.cpu.total < 60.0);
                alone += u32::from(now.is_some() && now != there);
                there = now;
                let told = (before..log.events().total_pushed()).filter_map(|n| log.events().get_seq(n));
                let cores = told.filter(|e| e.title.starts_with("Core ")).count();
                assert!(now.is_some() || cores == 0, "sample {i} of seed {seed}");
                found += cores;
            }
            assert_eq!((alone, found), (planted, 17), "seed {seed}");
        }
    }

    #[test]
    fn memory_is_pressed_from_ninety_per_cent_on() {
        let with = |used: u64| {
            let mut s = snap(5.0, used);
            s.memory.total = 1_000;
            s
        };
        let mut log = EventLog::new();
        [899, 900, 851, 850].into_iter().zip(0..).for_each(|(used, i)| log.observe(i, &with(used)));
        let told: Vec<_> = log.events().iter().map(|e| (e.seq, e.severity)).collect();
        assert_eq!(told, [(1, Severity::Crit), (3, Severity::Info)]);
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
