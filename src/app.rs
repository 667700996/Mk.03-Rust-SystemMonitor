use std::collections::VecDeque;
use ratatui::layout::Rect;
use ratatui::crossterm;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use crate::monitor::{ProcessInfo, SystemStats};

pub struct App {
    pub should_quit: bool,
    pub tick_ms: u64,
    
    // Charts History (Global)
    pub cpu_history_total: VecDeque<(f64, f64)>, 
    pub ram_history: VecDeque<(f64, f64)>,
    pub net_rx_history: VecDeque<(f64, f64)>,
    pub net_tx_history: VecDeque<(f64, f64)>,
    pub temp_history: VecDeque<(f64, f64)>, // Max Temp History
    
    // HEATMAP DATA: Per-core history [CoreIndex][TimeStep]
    // Storing as u8 (0-100) to save memory
    pub cpu_core_history: Vec<VecDeque<u8>>, 

    // Snapshot Data
    pub processes: Vec<ProcessInfo>,
    pub disks: Vec<(String, u64, u64)>,
    pub last_stats: Option<SystemStats>,

    pub max_history_len: usize,
    
    pub chart_tick_count: f64,

    // Interaction
    pub process_scroll_state: usize, // Selected row index
    pub process_sort_by_cpu: bool,   // Toggle sort mode
    pub search_query: String,
    pub search_active: bool,
    pub search_bar_area: Option<Rect>,
    /// 종료 확인을 기다리는 프로세스. 확인 중에 목록이 재정렬되어도
    /// 대상이 바뀌지 않도록 선택 시점의 정보를 그대로 보관한다.
    pub kill_target: Option<ProcessInfo>,
    /// 상태 표시줄에 보여줄 마지막 작업 결과 (다음 키 입력 때 지워짐)
    pub status_message: Option<String>,
    pub hostname: String,
}

impl App {
    pub fn new(max_history: usize) -> Self {
        Self {
            should_quit: false,
            tick_ms: 2000,
            cpu_history_total: VecDeque::with_capacity(max_history),
            ram_history: VecDeque::with_capacity(max_history),
            net_rx_history: VecDeque::with_capacity(max_history),
            net_tx_history: VecDeque::with_capacity(max_history),
            temp_history: VecDeque::with_capacity(max_history),
            cpu_core_history: Vec::new(), // Init dynamically
            processes: Vec::new(),
            disks: Vec::new(),
            last_stats: None,
            max_history_len: max_history,
            
            chart_tick_count: 0.0,

            process_scroll_state: 0,
            process_sort_by_cpu: true,
            search_query: String::new(),
            search_active: false,
            search_bar_area: None,
            kill_target: None,
            status_message: None,
            hostname: System::host_name().unwrap_or_else(|| "Unknown".to_string()),
        }
    }

    pub fn on_tick(&mut self, mut stats: SystemStats) {
        self.processes = std::mem::take(&mut stats.processes);
        self.disks = std::mem::take(&mut stats.disks);
        self.sort_processes();
        self.clamp_process_selection();

        self.update_charts(&stats);
        self.last_stats = Some(stats);
    }

    fn sort_processes(&mut self) {
        if self.process_sort_by_cpu {
            self.processes.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        } else {
            self.processes.sort_by(|a, b| b.mem.cmp(&a.mem));
        }
    }

    fn update_charts(&mut self, stats: &SystemStats) {
        self.chart_tick_count += 1.0;
        let core_count = stats.cpu_usage.len();
        if self.cpu_core_history.len() != core_count {
            self.cpu_core_history = vec![VecDeque::with_capacity(100); core_count]; // 100 cols wide
        }

        for i in 0..core_count {
            if self.cpu_core_history[i].len() >= 100 { // Heatmap width
                self.cpu_core_history[i].pop_front();
            }
            self.cpu_core_history[i].push_back(stats.cpu_usage.get(i).cloned().unwrap_or(0.0) as u8);
        }

        // Global Charts
        if self.cpu_history_total.len() >= self.max_history_len { self.cpu_history_total.pop_front(); }
        self.cpu_history_total.push_back((self.chart_tick_count, stats.total_cpu_usage as f64));
        
        // RAM
        let total = stats.ram_total.max(1) as f64;
        if self.ram_history.len() >= self.max_history_len { self.ram_history.pop_front(); }
        self.ram_history.push_back((self.chart_tick_count, (stats.ram_used as f64 / total) * 100.0));

        // Net
        if self.net_rx_history.len() >= self.max_history_len { self.net_rx_history.pop_front(); self.net_tx_history.pop_front(); }
        self.net_rx_history.push_back((self.chart_tick_count, stats.rx_speed as f64));
        self.net_tx_history.push_back((self.chart_tick_count, stats.tx_speed as f64));

        // Temp (Max observed in this interval)
        if self.temp_history.len() >= self.max_history_len { self.temp_history.pop_front(); }
        let max_temp = stats.temperatures.iter().map(|(_, t)| *t).fold(0.0_f32, f32::max);
        self.temp_history.push_back((self.chart_tick_count, max_temp as f64));
    }

    pub fn on_key_event(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
        if key.kind != KeyEventKind::Press {
            return;
        }
        self.status_message = None;
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C'))
        {
            self.should_quit = true;
            return;
        }
        if self.search_active {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    self.search_active = false;
                }
                KeyCode::Backspace => {
                    self.search_query.pop();
                    self.process_scroll_state = 0;
                }
                KeyCode::Char(c) => {
                    if !key.modifiers.contains(KeyModifiers::CONTROL) {
                        self.search_query.push(c);
                        self.process_scroll_state = 0;
                    }
                }
                _ => {}
            }
            return;
        }
        if self.kill_target.is_some() {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    if let Some(target) = self.kill_target.take() {
                        self.status_message = Some(kill_process(&target));
                    }
                }
                KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                    self.kill_target = None;
                }
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => self.should_quit = true,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Char('J') => {
                self.process_scroll_state += 1;
                self.clamp_process_selection();
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Char('K') => {
                if self.process_scroll_state > 0 {
                    self.process_scroll_state -= 1;
                }
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                self.process_sort_by_cpu = !self.process_sort_by_cpu;
                self.sort_processes();
                self.process_scroll_state = 0;
            }
            KeyCode::Char('/') => {
                self.search_active = true;
                self.process_scroll_state = 0;
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.adjust_tick_ms(100);
            }
            KeyCode::Char('-') | KeyCode::Char('_') => {
                self.adjust_tick_ms(-100);
            }
            KeyCode::Char('x') | KeyCode::Char('X') => {
                self.kill_target = self
                    .filtered_processes()
                    .get(self.process_scroll_state)
                    .map(|p| (*p).clone());
            }
            _ => {}
        }
    }

    /// 화면을 다시 그려야 하면 `true`를 반환한다.
    pub fn on_mouse_event(&mut self, mouse: crossterm::event::MouseEvent) -> bool {
        use crossterm::event::{MouseButton, MouseEventKind};
        // 종료 확인 중에는 검색창으로 포커스가 넘어가지 않게 한다.
        if mouse.kind != MouseEventKind::Down(MouseButton::Left) || self.kill_target.is_some() {
            return false;
        }
        self.search_active = self
            .search_bar_area
            .is_some_and(|area| area.contains((mouse.column, mouse.row).into()));
        true
    }

    pub fn set_search_bar_area(&mut self, area: Rect) {
        self.search_bar_area = Some(area);
    }

    pub fn filtered_processes(&self) -> Vec<&ProcessInfo> {
        let query = self.search_query.trim().to_lowercase();
        if query.is_empty() {
            return self.processes.iter().collect();
        }
        self.processes
            .iter()
            .filter(|p| {
                p.name.to_lowercase().contains(&query) || p.pid.to_string().contains(&query)
            })
            .collect()
    }

    pub fn clamp_process_selection(&mut self) {
        let len = self.filtered_processes().len();
        if len == 0 {
            self.process_scroll_state = 0;
            return;
        }
        if self.process_scroll_state >= len {
            self.process_scroll_state = len - 1;
        }
    }

    fn adjust_tick_ms(&mut self, delta: i64) {
        // sysinfo는 200ms보다 짧은 간격으로는 CPU 사용률을 갱신하지 않는다.
        const MIN_MS: i64 = 200;
        const MAX_MS: i64 = 10_000;
        self.tick_ms = (self.tick_ms as i64 + delta).clamp(MIN_MS, MAX_MS) as u64;
    }
}

/// 프로세스를 강제 종료하고 사용자에게 보여줄 결과 메시지를 반환한다.
fn kill_process(target: &ProcessInfo) -> String {
    let label = format!("{} ({})", target.name, target.pid);
    let pid = Pid::from_u32(target.pid);
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing(),
    );
    match sys.process(pid) {
        // 시작 시각이 다르면 같은 PID를 물려받은 다른 프로세스다.
        Some(process) if process.start_time() == target.start_time => {
            if process.kill() {
                format!("KILLED {label}")
            } else {
                format!("KILL FAILED {label}: permission denied?")
            }
        }
        _ => format!("ALREADY EXITED {label}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    use std::process::Command;

    fn proc(pid: u32, name: &str, cpu: f32, mem: u64) -> ProcessInfo {
        ProcessInfo { pid, name: name.to_string(), cpu, mem, start_time: 0 }
    }

    fn app_with(processes: Vec<ProcessInfo>) -> App {
        let mut app = App::new(100);
        app.on_tick(SystemStats { processes, ..Default::default() });
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key_event(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn pids(app: &App) -> Vec<u32> {
        app.filtered_processes().iter().map(|p| p.pid).collect()
    }

    #[test]
    fn sort_toggle_applies_immediately() {
        let mut app = app_with(vec![proc(1, "a", 1.0, 900), proc(2, "b", 9.0, 100)]);
        assert_eq!(pids(&app), [2, 1]);
        press(&mut app, KeyCode::Char('s'));
        assert_eq!(pids(&app), [1, 2]);
    }

    #[test]
    fn selection_stays_inside_filtered_list() {
        let mut app = app_with(vec![
            proc(1, "ssh", 3.0, 0),
            proc(2, "zsh", 2.0, 0),
            proc(3, "vim", 1.0, 0),
        ]);
        press(&mut app, KeyCode::Char('/'));
        for c in "SH".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        for _ in 0..5 {
            press(&mut app, KeyCode::Down);
        }
        assert_eq!(pids(&app), [1, 2]);
        assert_eq!(app.process_scroll_state, 1);
    }

    #[test]
    fn kill_target_survives_resort_and_mouse_click() {
        let mut app = app_with(vec![proc(1, "a", 9.0, 0), proc(2, "b", 1.0, 0)]);
        app.set_search_bar_area(Rect::new(0, 0, 10, 3));
        press(&mut app, KeyCode::Char('x'));
        app.on_tick(SystemStats {
            processes: vec![proc(1, "a", 1.0, 0), proc(2, "b", 9.0, 0)],
            ..Default::default()
        });
        app.on_mouse_event(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        });
        assert!(!app.search_active);
        assert_eq!(app.kill_target.as_ref().unwrap().pid, 1);
        press(&mut app, KeyCode::Char('n'));
        assert!(app.kill_target.is_none());
    }

    #[test]
    fn kill_is_not_offered_without_selection() {
        let mut app = app_with(vec![]);
        press(&mut app, KeyCode::Char('x'));
        assert!(app.kill_target.is_none());
    }

    #[test]
    fn kill_process_only_kills_the_original_process() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = Pid::from_u32(child.id());
        let mut sys = System::new();
        sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        let start_time = sys.process(pid).unwrap().start_time();

        // 시작 시각이 다르면 PID가 재사용된 것으로 보고 건드리지 않는다.
        let mut target = proc(child.id(), "sleep", 0.0, 0);
        target.start_time = start_time + 1;
        assert!(kill_process(&target).starts_with("ALREADY EXITED"));
        assert!(child.try_wait().unwrap().is_none());

        target.start_time = start_time;
        assert!(kill_process(&target).starts_with("KILLED"));
        assert!(!child.wait().unwrap().success());
    }

    #[test]
    fn histories_are_bounded() {
        let mut app = App::new(100);
        for _ in 0..150 {
            app.on_tick(SystemStats { cpu_usage: vec![50.0; 2], ..Default::default() });
        }
        assert_eq!(app.cpu_history_total.len(), 100);
        assert_eq!(app.net_tx_history.len(), 100);
        assert_eq!(app.cpu_core_history[1].len(), 100);
        assert!(app.ram_history.iter().all(|(_, v)| v.is_finite()));
    }

    #[test]
    fn tick_is_clamped() {
        let mut app = App::new(100);
        for _ in 0..200 {
            press(&mut app, KeyCode::Char('-'));
        }
        assert_eq!(app.tick_ms, 200);
    }
}
