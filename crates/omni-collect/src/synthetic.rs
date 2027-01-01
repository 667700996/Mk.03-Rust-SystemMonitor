//! A deterministic, fictional workstation.
//!
//! [`SyntheticSource`] simulates a 12-core developer machine going about its
//! day: idle drift shaped by fractal noise, periodic compile storms that fan
//! out `rustc` processes across every core, download bursts, a memory
//! sawtooth, temperatures that follow load through a first-order thermal lag,
//! and Unix-style load averages computed with the kernel's own exponential
//! decay constants.
//!
//! Everything derives from a seed and a virtual clock — never from the wall
//! clock — so the same seed yields bit-identical telemetry on every machine.
//! That powers `omni --demo`, the README screenshot and the golden UI tests.

use crate::hold::HoldError;
use crate::model::{
    CpuSample, DiskSample, HostInfo, MemorySample, NetworkSample, ProcState, ProcessKey, ProcessSample, SensorSample,
    Snapshot, quantize_celsius, quantize_load, quantize_pct,
};
use crate::source::{Interner, Source, SourceKind};
use omni_core::Pcg32;
use omni_core::rng::{fbm, value_noise};
use std::collections::HashSet;
use std::time::Duration;

const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;
/// Virtual time starts at 2026-01-05 09:00:00 UTC, a Monday morning.
const EPOCH_MS: u64 = 1_767_603_600_000;
/// Every sample advances the virtual clock by one second.
const STEP_MS: u64 = 1_000;
/// `exp(-1/60)`, `exp(-1/300)`, `exp(-1/900)`: per-second decay of the
/// 1, 5 and 15 minute load averages, as in the Linux scheduler.
const LOAD_DECAY: [f64; 3] = [0.983_471_453_821_617, 0.996_672_213_500_223, 0.998_889_506_385_347];
/// A compile storm starts every `BUILD_PERIOD` seconds and lasts `BUILD_LEN`.
const BUILD_PERIOD: u64 = 75;
const BUILD_LEN: u64 = 22;
const BUILD_OFFSET: u64 = 28;

/// A long-lived member of the simulated process roster.
struct Resident {
    pid: u32,
    parent: Option<u32>,
    name: &'static str,
    /// Typical CPU share (percent of one core) when active.
    cpu: f64,
    /// Typical resident set size.
    memory: u64,
    /// Seconds before the virtual epoch the process was started.
    age: u64,
}

const fn r(pid: u32, parent: u32, name: &'static str, cpu: f64, memory_mib: u64, age: u64) -> Resident {
    Resident { pid, parent: if parent == 0 { None } else { Some(parent) }, name, cpu, memory: memory_mib * MIB, age }
}

#[rustfmt::skip]
const ROSTER: &[Resident] = &[
    r(1,    0,    "systemd",            0.2,   14, 260_000),
    r(212,  1,    "journald",           0.4,   48, 260_000),
    r(388,  1,    "sshd",               0.0,    9, 259_000),
    r(402,  1,    "containerd",         1.1,   61, 259_000),
    r(455,  1,    "postgres",           0.6,  182, 258_000),
    r(459,  455,  "postgres: walwriter",0.3,   24, 258_000),
    r(460,  455,  "postgres: autovacuum",0.8,  31, 258_000),
    r(463,  455,  "postgres: checkpointer",0.2, 22, 258_000),
    r(501,  1,    "redis-server",       0.9,   38, 257_000),
    r(530,  1,    "nginx",              0.1,   12, 257_000),
    r(531,  530,  "nginx: worker",      1.6,   21, 257_000),
    r(532,  530,  "nginx: worker",      1.4,   21, 257_000),
    r(900,  1,    "Xwayland",           3.5,  140, 90_000),
    r(912,  1,    "gnome-shell",        6.0,  610, 90_000),
    r(1204, 912,  "firefox",            9.0, 1_380, 40_000),
    r(1230, 1204, "Web Content",        14.0, 920, 39_000),
    r(1231, 1204, "Web Content",        4.0,  410, 39_000),
    r(1232, 1204, "WebExtensions",      0.8,  260, 39_000),
    r(1240, 1204, "GPU Process",        5.5,  330, 39_000),
    r(1500, 912,  "alacritty",          1.2,   96, 30_000),
    r(1502, 1500, "zsh",                0.0,    7, 30_000),
    r(1530, 1502, "tmux",               0.3,   11, 29_000),
    r(1531, 1530, "zsh",                0.0,    7, 29_000),
    r(1532, 1531, "nvim",               1.8,  118, 28_000),
    r(1533, 1532, "rust-analyzer",      7.0, 2_150, 28_000),
    r(1540, 1530, "zsh",                0.0,    7, 27_000),
    r(1600, 912,  "slack",              2.6,  540, 20_000),
    r(1601, 1600, "slack --type=renderer", 3.2, 470, 20_000),
    r(1700, 402,  "node",               4.5,  390, 15_000),
    r(1701, 402,  "python3",            2.0,  250, 15_000),
    r(1800, 1,    "pipewire",           1.0,   28, 90_000),
    r(1801, 1,    "NetworkManager",     0.1,   19, 260_000),
];

/// The poller: a small program that keeps larger ones busy. Its row does not show it, an experiment does.
const POLLER: u32 = 1701;
/// Which programs answer the poller, and how much of their work is for it.
const ANSWERING: &[(u32, f64)] = &[(402, 0.6), (455, 0.8), (501, 0.9), (531, 0.7), (532, 0.7), (1700, 0.85)];

/// What makes a chore come back.
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// The time of day.
    Clock,
    /// So long after it began.
    Timer,
    /// So long after it was done.
    Rest,
}

/// Small work that comes back by itself, as on every machine. Nothing on the screen says so: whoever wants to know has
/// to listen.
struct Chore {
    /// A resident, or nobody that is there in between.
    pid: Option<u32>,
    name: &'static str,
    by: By,
    /// In seconds, as are the most that it may be late, and how long it may take.
    every: f64,
    late: f64,
    takes: (f64, f64),
    /// In percent of a core.
    cpu: f64,
}

#[rustfmt::skip]
const CHORES: [Chore; 4] = [
    Chore { pid: Some(1),    name: "systemd",       by: By::Clock, every: 60.0,  late: 1.6, takes: (0.8, 1.9),  cpu: 5.0 },
    Chore { pid: Some(463),  name: "checkpointer",  by: By::Clock, every: 300.0, late: 2.0, takes: (3.0, 7.0),  cpu: 14.0 },
    Chore { pid: Some(1801), name: "NetworkManager", by: By::Timer, every: 120.0, late: 4.0, takes: (1.5, 9.0), cpu: 7.0 },
    Chore { pid: None,       name: "restic",        by: By::Rest,  every: 180.0, late: 1.0, takes: (6.0, 38.0), cpu: 42.0 },
];

/// When a chore began last and is over, when it begins next, and how often it has.
#[derive(Clone, Copy, Default)]
struct Round {
    began: f64,
    until: f64,
    next: f64,
    count: u32,
}

impl Chore {
    /// Whether it is at work at `t`, and since when.
    fn round(&self, round: &mut Round, seed: u64, t: f64) -> Option<f64> {
        if round.count == 0 {
            // The story begins on the hour. A clock on the wall strikes when it shows a whole number of its turns, and the
            // others begin whenever they do, but not in the first minute.
            let first = if matches!(self.by, By::Clock) { self.every } else { 60.0 + self.every * 0.4 };
            (round.count, round.next) = (1, first);
        }
        if t >= round.next {
            // Two numbers that nobody can foresee, and that are the same in every run.
            let chance = |which: u64| {
                value_noise(seed ^ 0xC0DE ^ (self.every as u64) << 8, f64::from(round.count * 2) + which as f64)
            };
            let (late, takes) = (self.late * chance(0), self.takes.0 + (self.takes.1 - self.takes.0) * chance(1));
            (round.began, round.until) = (round.next, round.next + takes);
            round.next = match self.by {
                By::Clock => self.every * f64::from(round.count + 1) + late,
                By::Timer => round.next + self.every + late,
                By::Rest => round.until + self.every + late,
            };
            round.count += 1;
        }
        (t < round.until).then_some(round.began)
    }
}

/// Deterministic synthetic telemetry.
pub struct SyntheticSource {
    host: HostInfo,
    seed: u64,
    rng: Pcg32,
    interner: Interner,
    tick: u64,
    next_pid: u32,
    /// PIDs and start times of the current compile storm's `rustc` children.
    build_children: Vec<(u32, u64)>,
    cargo: Option<(u32, u64)>,
    spike: Option<(usize, u32)>,
    temps: [f64; 3],
    load: [f64; 3],
    rx_total: u64,
    tx_total: u64,
    held: HashSet<u32>,
    /// If anybody does chores.
    rounds: Option<[Round; CHORES.len()]>,
}

impl SyntheticSource {
    /// A fictional 12-core workstation driven by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self::with_cores(seed, 12)
    }

    /// A fictional workstation with `cores` logical CPUs (at least one).
    #[must_use]
    pub fn with_cores(seed: u64, cores: u32) -> Self {
        let cores = cores.max(1);
        let host = HostInfo {
            hostname: "omni-demo".into(),
            os: "Linux 6.12 (synthetic)".into(),
            kernel: "6.12.0-omni".into(),
            cpu_brand: format!("Synthetic Workstation {cores}-Core @ 4.6 GHz"),
            logical_cores: cores,
            physical_cores: Some(cores.div_ceil(2)),
            total_memory: 32 * GIB,
            observer_pid: Some(1541),
        };
        Self {
            host,
            seed,
            rng: Pcg32::new(seed, 0x0DD5_EED5),
            interner: Interner::new(),
            tick: 0,
            next_pid: 20_000,
            build_children: Vec::new(),
            cargo: None,
            spike: None,
            temps: [38.0, 34.0, 31.0],
            load: [1.2, 1.0, 0.9],
            rx_total: 412 * GIB,
            tx_total: 57 * GIB,
            held: HashSet::new(),
            rounds: None,
        }
    }

    /// The same workstation, on which programs do small work that comes back by itself: every minute by a clock, two
    /// minutes after it last began, three minutes after it was done. What the machine as a whole does stays the same.
    #[must_use]
    pub fn with_chores(mut self) -> Self {
        self.rounds = Some([Round::default(); CHORES.len()]);
        self
    }

    fn now_secs(&self) -> u64 {
        (EPOCH_MS + self.tick * STEP_MS) / 1000
    }

    /// 0 when idle, ramping to 1 during a compile storm.
    fn build_intensity(t: u64) -> f64 {
        let phase = (t + BUILD_PERIOD - BUILD_OFFSET) % BUILD_PERIOD;
        if phase >= BUILD_LEN {
            return 0.0;
        }
        // Fast attack, plateau, slower release as the last crates link.
        let x = phase as f64;
        let attack = (x / 3.0).min(1.0);
        let release = ((BUILD_LEN as f64 - x) / 6.0).min(1.0);
        attack.min(release)
    }

    fn manage_build(&mut self, intensity: f64, now: u64) {
        let cores = self.host.logical_cores as usize;
        if self.cargo.is_some_and(|(pid, _)| self.held.contains(&pid)) {
            return; // It starts and reaps nobody while it is paused.
        }
        if intensity > 0.0 {
            if self.cargo.is_none() {
                self.next_pid += 1;
                self.cargo = Some((self.next_pid, now));
            }
            let wanted = ((cores as f64) * intensity).ceil() as usize;
            // Each rustc lives a few seconds; churn models crate after crate.
            self.build_children.retain(|&(_, start)| now - start < 6);
            while self.build_children.len() < wanted {
                self.next_pid += 1 + self.rng.below(3);
                self.build_children.push((self.next_pid, now));
            }
            self.build_children.truncate(wanted);
        } else {
            self.build_children.clear();
            self.cargo = None;
        }
    }

    fn processes(&mut self, t: f64, intensity: f64, now: u64, cpu_total: f64) -> Vec<ProcessSample> {
        let mut out = Vec::with_capacity(ROSTER.len() + self.build_children.len() + 3);
        let epoch = EPOCH_MS / 1000;
        let mut chores = [None; CHORES.len()];
        for ((chore, round), began) in CHORES.iter().zip(self.rounds.iter_mut().flatten()).zip(&mut chores) {
            *began = chore.round(round, self.seed, t);
        }
        let busy = |pid| CHORES.iter().zip(chores).filter(move |(chore, began)| chore.pid == pid && began.is_some());
        for (i, p) in ROSTER.iter().enumerate() {
            let activity = fbm(self.seed ^ (u64::from(p.pid) << 16), t / 9.0 + i as f64, 3);
            let mut cpu = p.cpu * (0.25 + 1.5 * activity * activity);
            if p.name == "rust-analyzer" {
                cpu += 160.0 * intensity * value_noise(self.seed + 77, t / 2.0);
            }
            cpu += busy(Some(p.pid)).map(|(chore, _)| chore.cpu).sum::<f64>();
            let wobble = 0.9 + 0.2 * value_noise(self.seed ^ u64::from(p.pid), t / 30.0);
            out.push(ProcessSample {
                pid: p.pid,
                parent: p.parent,
                name: self.interner.intern(p.name),
                cpu: quantize_pct(cpu as f32),
                memory: ((p.memory as f64) * wobble) as u64 & !0xFFF,
                start_time: epoch - p.age,
                state: if cpu > 4.0 { ProcState::Running } else { ProcState::Sleeping },
            });
        }
        for (chore, began) in busy(None) {
            let began = began.unwrap_or(t);
            out.push(ProcessSample {
                pid: 1_000_000 + began as u32,
                parent: Some(1),
                name: self.interner.intern(chore.name),
                cpu: quantize_pct((chore.cpu * (0.8 + 0.4 * value_noise(self.seed + 31, t))) as f32),
                memory: (64 + 3 * (t - began) as u64) * MIB,
                start_time: epoch + began as u64,
                state: ProcState::Running,
            });
        }
        // The observer itself: cheap, but honest about it.
        out.push(ProcessSample {
            pid: 1541,
            parent: Some(1540),
            name: self.interner.intern("omni"),
            cpu: quantize_pct((0.6 + 0.4 * value_noise(self.seed + 5, t)) as f32),
            memory: 9 * MIB + 412 * 1024,
            start_time: epoch - 120,
            state: ProcState::Running,
        });
        if let Some((pid, start)) = self.cargo {
            out.push(ProcessSample {
                pid,
                parent: Some(1540),
                name: self.interner.intern("cargo"),
                cpu: quantize_pct((3.0 + 4.0 * intensity) as f32),
                memory: 180 * MIB,
                start_time: start,
                state: ProcState::Running,
            });
            let per_child =
                (cpu_total * 100.0 * f64::from(self.host.logical_cores)) / self.build_children.len().max(1) as f64;
            for (k, &(child, start)) in self.build_children.iter().enumerate() {
                let jitter = value_noise(self.seed + u64::from(child), t);
                out.push(ProcessSample {
                    pid: child,
                    parent: Some(pid),
                    name: self.interner.intern("rustc"),
                    cpu: quantize_pct((per_child * (0.55 + 0.4 * jitter)).min(100.0) as f32),
                    memory: (220 + 90 * ((k as u64 * 7 + now) % 5)) * MIB,
                    start_time: start,
                    state: ProcState::Running,
                });
            }
        }
        out.sort_unstable_by_key(|p| p.pid);
        out
    }

    /// Takes the work out of `processes` that is not done while some are paused, by them and by
    /// those that work for them. Returns how much that was, in percent of a core.
    fn relieve(&self, processes: &mut [ProcessSample]) -> f64 {
        let mut spared = 0.0;
        for p in processes {
            let held = self.held.contains(&p.pid);
            let idle =
                ANSWERING.iter().find(|_| self.held.contains(&POLLER)).and(ANSWERING.iter().find(|a| a.0 == p.pid));
            let share = if held { 1.0 } else { idle.map_or(0.0, |a| a.1) };
            if share > 0.0 {
                let left = quantize_pct((f64::from(p.cpu) * (1.0 - share)) as f32);
                spared += f64::from(p.cpu - left);
                p.cpu = left;
                p.state = if held { ProcState::Stopped } else { ProcState::Sleeping };
            }
        }
        spared
    }
}

impl Source for SyntheticSource {
    fn host(&self) -> &HostInfo {
        &self.host
    }

    fn sample(&mut self) -> Option<Snapshot> {
        let tick = self.tick;
        let t = tick as f64;
        let now = self.now_secs();
        let cores = self.host.logical_cores as usize;
        let intensity = Self::build_intensity(tick);

        // A rare single-core runaway, to give the anomaly detector something to find.
        if self.spike.is_none() && tick > 40 && self.rng.below(53) == 0 {
            self.spike = Some((self.rng.below(cores as u32) as usize, 3 + self.rng.below(4)));
        }

        let mut per_core = Vec::with_capacity(cores);
        for core in 0..cores {
            let drift = fbm(self.seed.wrapping_add(core as u64 * 7919), t / 23.0, 4);
            let jitter = value_noise(self.seed ^ 0xA5A5 ^ core as u64, t * 0.9);
            // Even cores are "performance" cores: the scheduler favours them.
            let affinity = if core % 2 == 0 { 1.0 } else { 0.6 };
            let idle = 2.0 + affinity * (28.0 * drift * drift + 6.0 * jitter);
            let busy = 86.0 + 13.0 * jitter;
            let mut v = idle + (busy - idle) * intensity;
            if let Some((c, _)) = self.spike {
                if c == core {
                    v = 97.0 + 3.0 * jitter;
                }
            }
            per_core.push(quantize_pct(v.clamp(0.0, 100.0) as f32));
        }
        if let Some((c, left)) = self.spike {
            self.spike = left.checked_sub(1).filter(|&l| l > 0).map(|l| (c, l));
        }
        let mut total = per_core.iter().map(|&v| f64::from(v)).sum::<f64>() / cores as f64;

        self.manage_build(intensity, now);
        let mut processes = self.processes(t, intensity, now, total / 100.0);
        if !self.held.is_empty() {
            let spared = self.relieve(&mut processes) / cores as f64;
            let left = (1.0 - spared / total.max(f64::EPSILON)).max(0.0);
            per_core.iter_mut().for_each(|v| *v = quantize_pct((f64::from(*v) * left) as f32));
            total *= left;
        }

        // Load average: exponentially decayed count of runnable tasks.
        let runnable = total / 100.0 * cores as f64 + 0.4 * value_noise(self.seed + 3, t);
        for (l, decay) in self.load.iter_mut().zip(LOAD_DECAY) {
            *l = *l * decay + runnable * (1.0 - decay);
        }

        // Memory: a slow sawtooth (caches filling, then reclaimed) plus build pressure.
        let saw = ((t % 240.0) / 240.0) * 3.0;
        let used = (11.5 + 2.5 * fbm(self.seed + 11, t / 90.0, 3) + saw + 7.0 * intensity) * GIB as f64;
        let swap_used = (310.0 + 90.0 * value_noise(self.seed + 13, t / 200.0)) * MIB as f64;

        // Network: background chatter with periodic large downloads.
        let download = {
            let phase = (tick + 40) % 97;
            if phase < 9 { (1.0 - (phase as f64 - 4.0).abs() / 5.0).max(0.0) } else { 0.0 }
        };
        let rx_rate = (24.0 * 1024.0 * (0.3 + fbm(self.seed + 17, t / 5.0, 3))
            + 68.0 * MIB as f64 * download * (0.8 + 0.2 * value_noise(self.seed + 19, t * 3.0)))
            as u64;
        let tx_rate = (9.0 * 1024.0 * (0.2 + fbm(self.seed + 23, t / 4.0, 3))
            + 2.2 * MIB as f64 * intensity * value_noise(self.seed + 29, t)) as u64;
        self.rx_total += rx_rate;
        self.tx_total += tx_rate;

        // Thermals: first-order lag towards a load-dependent equilibrium.
        let targets = [36.0 + 0.55 * total, 33.0 + 0.25 * total, 31.0 + 0.12 * total + 6.0 * download];
        for (temp, target) in self.temps.iter_mut().zip(targets) {
            *temp += (target - *temp) * 0.12;
        }

        let disk_growth = (tick * 37 * MIB) % (8 * GIB);
        let sensors = [("CPU Package", 0), ("GPU Edge", 1), ("NVMe Composite", 2)]
            .into_iter()
            .map(|(label, i)| SensorSample {
                label: self.interner.intern(label),
                celsius: quantize_celsius(self.temps[i] as f32),
            })
            .collect();
        let disks = vec![
            DiskSample {
                name: self.interner.intern("nvme0n1p2"),
                mount: self.interner.intern("/"),
                used: 612 * GIB + disk_growth,
                total: 1_000 * GIB,
            },
            DiskSample {
                name: self.interner.intern("nvme1n1p1"),
                mount: self.interner.intern("/home"),
                used: 1_420 * GIB,
                total: 2_000 * GIB,
            },
            DiskSample {
                name: self.interner.intern("sda1"),
                mount: self.interner.intern("/mnt/archive"),
                used: 3_710 * GIB,
                total: 4_000 * GIB,
            },
        ];

        let snapshot = Snapshot {
            timestamp_ms: EPOCH_MS + tick * STEP_MS,
            uptime: 3 * 86_400 + 4 * 3_600 + 17 * 60 + tick,
            cpu: CpuSample { per_core, total: quantize_pct(total as f32), load: self.load.map(quantize_load) },
            memory: MemorySample {
                used: used as u64 & !0xFFFF,
                total: self.host.total_memory,
                swap_used: swap_used as u64 & !0xFFFF,
                swap_total: 4 * GIB,
            },
            network: NetworkSample { rx_rate, tx_rate, rx_total: self.rx_total, tx_total: self.tx_total },
            disks,
            sensors,
            processes,
            collect_us: 640 + self.rng.below(420),
        };
        self.tick += 1;
        Some(snapshot)
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Synthetic
    }

    /// Only a story, like the rest: nothing outside it is paused.
    fn hold(&mut self, keys: &[ProcessKey], _limit: Duration) -> Result<usize, HoldError> {
        let before = std::mem::replace(&mut self.held, keys.iter().map(|k| k.pid).collect());
        Ok(if keys.is_empty() { before.len() } else { self.held.len() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(seed: u64, n: usize) -> Vec<Snapshot> {
        let mut s = SyntheticSource::new(seed);
        (0..n).map(|_| s.sample().unwrap()).collect()
    }

    #[test]
    fn deterministic_per_seed() {
        assert_eq!(run(7, 120), run(7, 120));
        assert_ne!(run(7, 5), run(8, 5));
    }

    #[test]
    fn invariants_hold() {
        for s in run(1, 400) {
            assert!(s.cpu.per_core.iter().all(|v| (0.0..=100.0).contains(v)));
            assert!(s.memory.used < s.memory.total);
            assert!(s.processes.windows(2).all(|w| w[0].pid < w[1].pid));
            // Every parent referenced exists in the same snapshot.
            for p in &s.processes {
                if let Some(parent) = p.parent {
                    assert!(s.process(parent).is_some(), "orphan {} → {parent}", p.pid);
                }
            }
        }
    }

    #[test]
    fn compile_storms_spawn_rustc() {
        let snapshots = run(3, 200);
        let peak = snapshots.iter().map(|s| s.processes.iter().filter(|p| &*p.name == "rustc").count()).max();
        assert_eq!(peak, Some(12));
        let busiest = snapshots.iter().map(|s| s.cpu.total).fold(0.0, f32::max);
        assert!(busiest > 80.0, "storm should saturate the machine, got {busiest}");
    }
}
