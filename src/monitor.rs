use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, bounded, unbounded};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{Components, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

/// 프로세스·디스크·온도는 수집 비용이 커서 이 간격보다 자주 갱신하지 않는다.
const SLOW_REFRESH_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub mem: u64,
    /// PID 재사용을 구분하기 위한 시작 시각 (epoch 초)
    pub start_time: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SystemStats {
    pub cpu_usage: Vec<f32>,
    pub total_cpu_usage: f32,
    pub ram_used: u64,
    pub ram_total: u64,
    /// 초당 바이트
    pub rx_speed: u64,
    pub tx_speed: u64,
    pub temperatures: Vec<(String, f32)>,
    pub processes: Vec<ProcessInfo>,
    pub disks: Vec<(String, u64, u64)>,
    pub uptime: u64,
    pub load_avg: (f64, f64, f64),
}

struct Monitor {
    sys: System,
    networks: Networks,
    disks: Disks,
    components: Components,
    last_net_refresh: Instant,
    last_slow_refresh: Instant,
}

/// 수집 스레드를 시작한다. 반환된 `Sender`로 수집 간격을 바꿀 수 있고,
/// 채널의 반대쪽이 모두 사라지면 스레드는 스스로 종료한다.
pub fn spawn(interval: Duration) -> (Receiver<SystemStats>, Sender<Duration>) {
    // UI가 멈춰도 통계가 메모리에 쌓이지 않도록 크기를 제한한다.
    let (stats_tx, stats_rx) = bounded(1);
    let (interval_tx, interval_rx) = unbounded();
    thread::spawn(move || run(interval, stats_tx, interval_rx));
    (stats_rx, interval_tx)
}

fn run(mut interval: Duration, stats_tx: Sender<SystemStats>, interval_rx: Receiver<Duration>) {
    let mut monitor = Monitor::new();
    // CPU 사용률은 두 측정값의 차이이므로 첫 수집 전에 최소 간격을 둔다.
    thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);

    loop {
        let sampled_at = Instant::now();
        if stats_tx.send(monitor.sample()).is_err() {
            return;
        }
        loop {
            match interval_rx.recv_deadline(sampled_at + interval) {
                Ok(new_interval) => interval = new_interval,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

impl Monitor {
    fn new() -> Self {
        let mut monitor = Self {
            sys: System::new(),
            networks: Networks::new_with_refreshed_list(),
            disks: Disks::new_with_refreshed_list(),
            components: Components::new_with_refreshed_list(),
            last_net_refresh: Instant::now(),
            last_slow_refresh: Instant::now(),
        };
        monitor.sys.refresh_cpu_usage();
        monitor.refresh_processes();
        monitor
    }

    fn refresh_processes(&mut self) {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
    }

    fn sample(&mut self) -> SystemStats {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        self.networks.refresh(true);
        let net_elapsed = self.last_net_refresh.elapsed();
        self.last_net_refresh = Instant::now();

        if self.last_slow_refresh.elapsed() >= SLOW_REFRESH_INTERVAL {
            self.refresh_processes();
            self.disks.refresh(true);
            self.components.refresh(true);
            self.last_slow_refresh = Instant::now();
        }

        // received()/transmitted()는 직전 refresh 이후의 증가량이라
        // 인터페이스가 사라지거나 카운터가 초기화되어도 음수가 되지 않는다.
        let (rx, tx) = self.networks.values().fold((0, 0), |(rx, tx), data| {
            (rx + data.received(), tx + data.transmitted())
        });

        let load = System::load_average();
        SystemStats {
            cpu_usage: self.sys.cpus().iter().map(|cpu| cpu.cpu_usage()).collect(),
            total_cpu_usage: self.sys.global_cpu_usage(),
            ram_used: self.sys.used_memory(),
            ram_total: self.sys.total_memory(),
            rx_speed: bytes_per_sec(rx, net_elapsed),
            tx_speed: bytes_per_sec(tx, net_elapsed),
            temperatures: self
                .components
                .iter()
                .filter_map(|c| Some((c.label().to_string(), c.temperature()?)))
                .collect(),
            processes: self
                .sys
                .processes()
                .iter()
                // Linux에서는 스레드도 목록에 포함되므로 제외한다.
                .filter(|(_, p)| p.thread_kind().is_none())
                .map(|(pid, p)| ProcessInfo {
                    pid: pid.as_u32(),
                    name: p.name().to_string_lossy().into_owned(),
                    cpu: p.cpu_usage(),
                    mem: p.memory(),
                    start_time: p.start_time(),
                })
                .collect(),
            disks: self
                .disks
                .iter()
                // macOS의 시스템 볼륨은 "/"와 같은 APFS 컨테이너라 중복 표시된다.
                .filter(|d| !d.mount_point().starts_with("/System/Volumes"))
                .map(|d| {
                    let total = d.total_space();
                    (
                        d.name().to_string_lossy().into_owned(),
                        total.saturating_sub(d.available_space()),
                        total,
                    )
                })
                .collect(),
            uptime: System::uptime(),
            load_avg: (load.one, load.five, load.fifteen),
        }
    }
}

fn bytes_per_sec(bytes: u64, elapsed: Duration) -> u64 {
    let secs = elapsed.as_secs_f64();
    if secs > 0.0 {
        (bytes as f64 / secs) as u64
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_per_sec_uses_elapsed_time() {
        assert_eq!(bytes_per_sec(1000, Duration::from_secs(2)), 500);
        assert_eq!(bytes_per_sec(1000, Duration::from_millis(500)), 2000);
        assert_eq!(bytes_per_sec(1000, Duration::ZERO), 0);
    }

    #[test]
    fn monitor_respects_interval_and_stops_when_ui_is_gone() {
        let (stats_rx, interval_tx) = spawn(Duration::from_secs(60));
        let first = stats_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(first.ram_total > 0);
        assert!(!first.processes.is_empty());
        // 간격이 60초이므로 바로 다음 샘플이 와서는 안 된다.
        assert!(stats_rx.recv_timeout(Duration::from_millis(500)).is_err());

        // 간격을 줄이면 60초를 기다리지 않고 즉시 반영된다.
        interval_tx.send(Duration::from_millis(200)).unwrap();
        stats_rx.recv_timeout(Duration::from_secs(10)).unwrap();

        // UI 쪽이 사라지면 스레드가 끝나 채널이 끊긴다.
        drop(interval_tx);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match stats_rx.recv_deadline(deadline) {
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => panic!("수집 스레드가 종료되지 않음"),
            }
        }
    }
}
