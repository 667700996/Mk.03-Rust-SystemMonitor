//! Real measurements of the local machine via [`sysinfo`].

use crate::hold::{HoldError, Warden};
use crate::model::{
    CpuSample, DiskSample, HostInfo, MemorySample, NetworkSample, ProcState, ProcessKey, ProcessSample, SensorSample,
    Snapshot, quantize_celsius, quantize_load, quantize_pct,
};
use crate::source::{Interner, Source, SourceKind};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{Components, Disks, Networks, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System};

/// Process tables, disks and sensors are expensive to enumerate (hundreds of
/// syscalls); they are refreshed at most this often, while CPU, memory and
/// network — which are cheap — follow the requested interval exactly. A
/// sample may come a sixteenth early, to make up for one that came late.
const SLOW_REFRESH: Duration = Duration::from_millis(900);

/// The CPU time of a process as `sysinfo` reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spent {
    total_ms: u64,
    cpu: f32,
}

impl Spent {
    /// The usage since `before`. On macOS `sysinfo` leaves the old figure standing when a process
    /// has not run at all in the meantime; it is known by the time spent, which stands still too.
    fn since(self, before: Option<&Self>) -> f32 {
        if before == Some(&self) { 0.0 } else { self.cpu }
    }
}

/// Samples the machine omni runs on.
pub struct LiveSource {
    host: HostInfo,
    sys: System,
    networks: Networks,
    disks: Disks,
    components: Components,
    interner: Interner,
    last_net: Instant,
    last_slow: Option<Instant>,
    samples: u64,
    /// The program that can be a warden, and the one that is.
    guard: Option<PathBuf>,
    warden: Option<Warden>,
    /// What every process had spent at the last slow refresh.
    spent: HashMap<ProcessKey, Spent>,
    // Cached outputs of the slow refreshes.
    processes: Vec<ProcessSample>,
    disk_samples: Vec<DiskSample>,
    sensor_samples: Vec<SensorSample>,
}

impl LiveSource {
    /// Initialises every subsystem.
    ///
    /// CPU usage is a difference of two counters, so the first
    /// [`sample`](Source::sample) should come at least
    /// [`sysinfo::MINIMUM_CPU_UPDATE_INTERVAL`] after construction; the
    /// [`Sampler`](crate::Sampler) takes care of that.
    #[must_use]
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        let cpu_brand = sys.cpus().first().map(|c| c.brand().trim().to_owned()).unwrap_or_default();
        let host = HostInfo {
            hostname: System::host_name().unwrap_or_else(|| "localhost".into()),
            os: System::long_os_version().unwrap_or_else(|| std::env::consts::OS.into()),
            kernel: System::kernel_version().unwrap_or_default(),
            cpu_brand,
            logical_cores: sys.cpus().len() as u32,
            physical_cores: System::physical_core_count().map(|n| n as u32),
            total_memory: sys.total_memory(),
            observer_pid: sysinfo::get_current_pid().ok().map(sysinfo::Pid::as_u32),
        };
        Self {
            host,
            sys,
            networks: Networks::new_with_refreshed_list(),
            disks: Disks::new_with_refreshed_list(),
            components: Components::new_with_refreshed_list(),
            interner: Interner::new(),
            last_net: Instant::now(),
            last_slow: None,
            samples: 0,
            guard: None,
            warden: None,
            spent: HashMap::new(),
            processes: Vec::new(),
            disk_samples: Vec::new(),
            sensor_samples: Vec::new(),
        }
    }

    /// Lets processes be paused, by `program` as their [`warden`](crate::hold::warden).
    #[must_use]
    pub fn guarded_by(mut self, program: PathBuf) -> Self {
        self.guard = Some(program);
        self
    }

    fn refresh_slow(&mut self) {
        // Counted from its beginning: it takes a tenth of a second itself, which would make the next one late.
        self.last_slow = Some(Instant::now());
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        self.disks.refresh(true);
        self.components.refresh(true);

        let interner = &mut self.interner;
        let held = self.warden.as_ref().map_or(&[][..], Warden::held);
        let before = std::mem::take(&mut self.spent);
        self.processes.clear();
        self.processes.extend(
            self.sys
                .processes()
                .values()
                // On Linux, threads are listed as tasks; they would double count.
                .filter(|p| p.thread_kind().is_none())
                .map(|p| {
                    let key = ProcessKey { pid: p.pid().as_u32(), start_time: p.start_time() };
                    let spent = Spent { total_ms: p.accumulated_cpu_time(), cpu: p.cpu_usage() };
                    let cpu = spent.since(before.get(&key));
                    self.spent.insert(key, spent);
                    ProcessSample {
                        pid: key.pid,
                        parent: p.parent().map(sysinfo::Pid::as_u32),
                        name: interner.intern(&p.name().to_string_lossy()),
                        cpu: quantize_pct(cpu),
                        memory: p.memory(),
                        start_time: key.start_time,
                        // sysinfo does not see on every platform that a process was stopped.
                        state: if held.contains(&key) { ProcState::Stopped } else { map_state(p.status()) },
                    }
                }),
        );
        self.processes.sort_unstable_by_key(|p| p.pid);

        self.disk_samples.clear();
        self.disk_samples.extend(
            self.disks
                .iter()
                // macOS mounts its sealed system volumes under /System/Volumes;
                // they share the APFS container with "/" and would show twice.
                .filter(|d| !d.mount_point().starts_with("/System/Volumes") && d.total_space() > 0)
                .map(|d| DiskSample {
                    name: interner.intern(&d.name().to_string_lossy()),
                    mount: interner.intern(&d.mount_point().to_string_lossy()),
                    used: d.total_space().saturating_sub(d.available_space()),
                    total: d.total_space(),
                }),
        );

        self.sensor_samples.clear();
        self.sensor_samples.extend(self.components.iter().filter_map(|c| {
            let t = c.temperature().filter(|t| t.is_finite() && *t > 0.0)?;
            Some(SensorSample { label: interner.intern(c.label()), celsius: quantize_celsius(t) })
        }));
        self.sensor_samples.sort_by(|a, b| a.label.cmp(&b.label));

        // Keep the interner proportional to what is alive.
        if self.interner.len() > 4 * (self.processes.len() + 64) {
            self.interner.collect_garbage();
        }
    }
}

impl Default for LiveSource {
    fn default() -> Self {
        Self::new()
    }
}

fn map_state(status: ProcessStatus) -> ProcState {
    match status {
        ProcessStatus::Run => ProcState::Running,
        ProcessStatus::Sleep => ProcState::Sleeping,
        ProcessStatus::Idle | ProcessStatus::UninterruptibleDiskSleep | ProcessStatus::Waking => ProcState::Idle,
        ProcessStatus::Stop | ProcessStatus::Tracing => ProcState::Stopped,
        ProcessStatus::Zombie | ProcessStatus::Dead => ProcState::Zombie,
        _ => ProcState::Unknown,
    }
}

fn per_second(bytes: u64, elapsed: Duration) -> u64 {
    let secs = elapsed.as_secs_f64();
    if secs > 0.0 { (bytes as f64 / secs).round() as u64 } else { 0 }
}

impl Source for LiveSource {
    fn host(&self) -> &HostInfo {
        &self.host
    }

    fn sample(&mut self) -> Option<Snapshot> {
        let started = Instant::now();
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.networks.refresh(true);
        let net_elapsed = self.last_net.elapsed();
        self.last_net = Instant::now();

        if self.last_slow.is_none_or(|t| t.elapsed() >= SLOW_REFRESH - SLOW_REFRESH / 16) {
            self.refresh_slow();
        }

        // `received()` is the delta since the previous refresh, so a vanished
        // interface or a reset counter can never produce a negative rate.
        let (rx, tx, rx_total, tx_total) = self.networks.values().fold((0, 0, 0, 0), |acc, n| {
            (acc.0 + n.received(), acc.1 + n.transmitted(), acc.2 + n.total_received(), acc.3 + n.total_transmitted())
        });
        let load = System::load_average();
        // Both at once: whoever asked for this from afar can tell from them when it was begun.
        let collect_us = started.elapsed().as_micros().min(u128::from(u32::MAX)) as u32;
        let timestamp_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        self.samples += 1;

        Some(Snapshot {
            timestamp_ms,
            uptime: System::uptime(),
            cpu: CpuSample {
                per_core: self.sys.cpus().iter().map(|c| quantize_pct(c.cpu_usage())).collect(),
                total: quantize_pct(self.sys.global_cpu_usage()),
                load: [quantize_load(load.one), quantize_load(load.five), quantize_load(load.fifteen)],
            },
            memory: MemorySample {
                used: self.sys.used_memory(),
                total: self.sys.total_memory(),
                swap_used: self.sys.used_swap(),
                swap_total: self.sys.total_swap(),
            },
            network: NetworkSample {
                // The very first refresh has no baseline to diff against.
                rx_rate: if self.samples > 1 { per_second(rx, net_elapsed) } else { 0 },
                tx_rate: if self.samples > 1 { per_second(tx, net_elapsed) } else { 0 },
                rx_total,
                tx_total,
            },
            disks: self.disk_samples.clone(),
            sensors: self.sensor_samples.clone(),
            processes: self.processes.clone(),
            collect_us,
        })
    }

    fn warmup(&self) -> Duration {
        sysinfo::MINIMUM_CPU_UPDATE_INTERVAL
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Live
    }

    fn hold(&mut self, keys: &[ProcessKey], limit: Duration) -> Result<usize, HoldError> {
        if self.warden.is_none() {
            if keys.is_empty() {
                return Ok(0);
            }
            let program = self.guard.as_ref().ok_or(HoldError::Unsupported)?;
            self.warden = Some(Warden::spawn(program).map_err(|e| HoldError::Warden(e.to_string()))?);
        }
        let Some(warden) = &mut self.warden else { return Err(HoldError::Unsupported) };
        let answer = warden.hold(keys, limit);
        if matches!(answer, Err(HoldError::Warden(_))) {
            self.warden = None;
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_has_not_run_uses_nothing() {
        let busy = Spent { total_ms: 1_200, cpu: 31.5 };
        assert_eq!(busy.since(None), 31.5);
        assert_eq!(busy.since(Some(&Spent { total_ms: 900, cpu: 31.5 })), 31.5, "steady work is work");
        assert_eq!(busy.since(Some(&busy)), 0.0);
        let hardly = Spent { cpu: 0.02, ..busy };
        assert_eq!(hardly.since(Some(&busy)), 0.02, "less than a millisecond");
    }

    #[test]
    fn rates_use_elapsed_time() {
        assert_eq!(per_second(1000, Duration::from_secs(2)), 500);
        assert_eq!(per_second(1000, Duration::from_millis(500)), 2000);
        assert_eq!(per_second(1000, Duration::ZERO), 0);
    }

    #[test]
    fn live_snapshot_is_plausible() {
        let mut source = LiveSource::new();
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let s = source.sample().unwrap();
        assert!(s.memory.total > 0);
        assert_ne!(s.cpu.per_core.len(), 0);
        assert!(s.processes.windows(2).all(|w| w[0].pid < w[1].pid), "processes must be PID-sorted");
        let me = source.host().observer_pid.unwrap();
        assert!(s.process(me).is_some(), "the observer must see itself");
    }
}
