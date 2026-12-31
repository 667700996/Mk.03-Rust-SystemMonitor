//! The telemetry data model.
//!
//! A [`Snapshot`] is one instant of machine state. Every source — live,
//! synthetic or replayed — produces the same type, which is what lets the
//! UI stay oblivious to where its data comes from.
//!
//! Measurements are stored at a **fixed resolution** (0.01 % for CPU, 0.1 °C
//! for temperatures, 0.01 for load averages). Sources quantise on the way in
//! via [`quantize_pct`] and friends, which is what makes the `.omni` session
//! format *exactly* lossless: decoding a recording reproduces bit-identical
//! snapshots, not approximations of them.

use std::sync::Arc;

/// Static facts about the observed machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostInfo {
    /// Network host name.
    pub hostname: String,
    /// Human-readable OS name and version.
    pub os: String,
    /// Kernel version string.
    pub kernel: String,
    /// CPU model.
    pub cpu_brand: String,
    /// Number of logical CPUs.
    pub logical_cores: u32,
    /// Number of physical cores, if known.
    pub physical_cores: Option<u32>,
    /// Total physical memory in bytes.
    pub total_memory: u64,
    /// PID of the observing process, so the UI can show its own cost.
    pub observer_pid: Option<u32>,
}

/// Scheduler state of a process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ProcState {
    /// On CPU or runnable.
    Running = 0,
    /// Interruptible sleep.
    Sleeping = 1,
    /// Idle / uninterruptible wait.
    Idle = 2,
    /// Stopped or traced.
    Stopped = 3,
    /// Exited but not yet reaped.
    Zombie = 4,
    /// Anything the platform reports that does not fit the above.
    #[default]
    Unknown = 5,
}

impl ProcState {
    /// Decodes the `repr(u8)` value.
    #[must_use]
    pub const fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => Self::Running,
            1 => Self::Sleeping,
            2 => Self::Idle,
            3 => Self::Stopped,
            4 => Self::Zombie,
            5 => Self::Unknown,
            _ => return None,
        })
    }

    /// One-letter code in the tradition of `ps(1)`.
    #[must_use]
    pub const fn code(self) -> char {
        match self {
            Self::Running => 'R',
            Self::Sleeping => 'S',
            Self::Idle => 'I',
            Self::Stopped => 'T',
            Self::Zombie => 'Z',
            Self::Unknown => '?',
        }
    }
}

/// One process at one instant.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessSample {
    /// Process ID.
    pub pid: u32,
    /// Parent process ID.
    pub parent: Option<u32>,
    /// Executable name, interned so thousands of snapshots share one allocation.
    pub name: Arc<str>,
    /// CPU usage in percent of one core (may exceed 100 on multi-core).
    pub cpu: f32,
    /// Resident memory in bytes.
    pub memory: u64,
    /// Start time in seconds since the Unix epoch; with `pid`, a unique identity.
    pub start_time: u64,
    /// Scheduler state.
    pub state: ProcState,
}

impl ProcessSample {
    /// A stable identity that survives PID reuse.
    #[must_use]
    pub const fn key(&self) -> ProcessKey {
        ProcessKey { pid: self.pid, start_time: self.start_time }
    }
}

/// `(pid, start_time)`: PIDs are recycled, but never within the same second
/// *and* for the same PID, so this pair identifies a process uniquely.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProcessKey {
    /// Process ID.
    pub pid: u32,
    /// Start time in seconds since the Unix epoch.
    pub start_time: u64,
}

impl std::fmt::Display for ProcessKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.pid, self.start_time)
    }
}

impl std::str::FromStr for ProcessKey {
    type Err = std::num::ParseIntError;

    /// Reads back what `Display` writes.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (pid, start_time) = text.split_once(':').unwrap_or((text, ""));
        Ok(Self { pid: pid.parse()?, start_time: start_time.parse()? })
    }
}

/// A mounted volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskSample {
    /// Device or volume name.
    pub name: Arc<str>,
    /// Mount point.
    pub mount: Arc<str>,
    /// Used bytes.
    pub used: u64,
    /// Capacity in bytes.
    pub total: u64,
}

/// A temperature sensor reading.
#[derive(Clone, Debug, PartialEq)]
pub struct SensorSample {
    /// Sensor label.
    pub label: Arc<str>,
    /// Degrees Celsius, at 0.1 °C resolution.
    pub celsius: f32,
}

/// CPU utilisation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CpuSample {
    /// Per logical core, percent.
    pub per_core: Vec<f32>,
    /// Whole machine, percent.
    pub total: f32,
    /// 1, 5 and 15 minute load averages.
    pub load: [f32; 3],
}

/// Memory usage in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemorySample {
    /// Used physical memory.
    pub used: u64,
    /// Total physical memory.
    pub total: u64,
    /// Used swap.
    pub swap_used: u64,
    /// Total swap.
    pub swap_total: u64,
}

impl MemorySample {
    /// Used physical memory as a percentage.
    #[must_use]
    pub fn used_pct(&self) -> f64 {
        pct(self.used, self.total)
    }

    /// Used swap as a percentage.
    #[must_use]
    pub fn swap_pct(&self) -> f64 {
        pct(self.swap_used, self.swap_total)
    }
}

/// Network throughput summed over every interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkSample {
    /// Received bytes per second.
    pub rx_rate: u64,
    /// Transmitted bytes per second.
    pub tx_rate: u64,
    /// Total bytes received since boot.
    pub rx_total: u64,
    /// Total bytes transmitted since boot.
    pub tx_total: u64,
}

/// One instant of machine state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// Wall-clock time of the sample, in milliseconds since the Unix epoch.
    pub timestamp_ms: u64,
    /// Seconds since boot.
    pub uptime: u64,
    /// CPU utilisation.
    pub cpu: CpuSample,
    /// Memory usage.
    pub memory: MemorySample,
    /// Network throughput.
    pub network: NetworkSample,
    /// Mounted volumes.
    pub disks: Vec<DiskSample>,
    /// Temperature sensors.
    pub sensors: Vec<SensorSample>,
    /// Every process, **sorted by PID**.
    pub processes: Vec<ProcessSample>,
    /// How long the source took to produce this snapshot, in microseconds.
    pub collect_us: u32,
}

impl Snapshot {
    /// Hottest sensor reading.
    #[must_use]
    pub fn max_temperature(&self) -> Option<f32> {
        self.sensors.iter().map(|s| s.celsius).reduce(f32::max)
    }

    /// Looks a process up by PID (binary search; processes are PID-sorted).
    #[must_use]
    pub fn process(&self, pid: u32) -> Option<&ProcessSample> {
        self.processes.binary_search_by_key(&pid, |p| p.pid).ok().map(|i| &self.processes[i])
    }
}

fn pct(part: u64, whole: u64) -> f64 {
    if whole == 0 { 0.0 } else { part as f64 / whole as f64 * 100.0 }
}

/// Rounds a percentage to the model's 0.01 % resolution.
#[must_use]
pub fn quantize_pct(v: f32) -> f32 {
    // Plus nothing: that makes a negative zero, which no recording knows, an ordinary one.
    if v.is_finite() { (v.clamp(0.0, 1e7) * 100.0).round() / 100.0 + 0.0 } else { 0.0 }
}

/// Rounds a temperature to the model's 0.1 °C resolution.
#[must_use]
pub fn quantize_celsius(v: f32) -> f32 {
    if v.is_finite() { (v * 10.0).round() / 10.0 + 0.0 } else { 0.0 }
}

/// Rounds a load average to 0.01.
#[must_use]
pub fn quantize_load(v: f64) -> f32 {
    // Computed in f32 so that decoding (`n as f32 / 100.0`) is bit-identical.
    let v = v as f32;
    if v.is_finite() { (v.clamp(0.0, 1e6) * 100.0).round() / 100.0 + 0.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_kept_as_finely_as_promised() {
        assert_eq!([12.346, 1234.56, 99.994, 1e9].map(quantize_pct), [12.35, 1234.56, 99.99, 1e7]);
        assert_eq!([45.67, -3.21, 0.04].map(quantize_celsius), [45.7, -3.2, 0.0]);
        assert_eq!([1.234, 0.006, 2e6].map(quantize_load), [1.23, 0.01, 1e6]);
        // Nothing is nothing, with or without a sign.
        for zero in [quantize_pct(-0.0), quantize_celsius(-0.04), quantize_load(-0.0)] {
            assert_eq!(zero.to_bits(), 0);
        }
    }

    #[test]
    fn quantisation_is_idempotent() {
        for v in [0.0f32, 0.004, 12.345, 99.999, 1234.5, -3.0, f32::NAN] {
            let q = quantize_pct(v);
            assert_eq!(quantize_pct(q), q);
            let c = quantize_celsius(v);
            assert_eq!(quantize_celsius(c), c);
        }
    }

    #[test]
    fn state_codes_roundtrip() {
        for v in 0..=5 {
            assert_eq!(ProcState::from_u8(v).unwrap() as u8, v);
        }
        assert!(ProcState::from_u8(6).is_none());
    }

    #[test]
    fn process_lookup_uses_pid_order() {
        let p = |pid| ProcessSample {
            pid,
            parent: None,
            name: "x".into(),
            cpu: 0.0,
            memory: 0,
            start_time: 0,
            state: ProcState::Running,
        };
        let s = Snapshot { processes: vec![p(1), p(5), p(9)], ..Default::default() };
        assert_eq!(s.process(5).map(|p| p.pid), Some(5));
        assert!(s.process(6).is_none());
    }
}
