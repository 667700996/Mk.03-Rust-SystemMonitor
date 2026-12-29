//! Application state and its reducer, in The Elm Architecture.
//!
//! ```text
//!         ┌──────────── Msg ────────────┐
//!         │                             │
//!   input / sampler ──▶ update(&mut Model, Msg) ──▶ Option<Effect> ──▶ runtime
//!                               │
//!                               ▼
//!                       view(&Model) ──▶ frame
//! ```
//!
//! [`Model::update`] is the *only* place state changes, and it performs no
//! I/O: anything with a side effect (changing the sampling interval, sending
//! a signal, quitting) is returned as an [`Effect`] for the runtime to carry
//! out. That makes every interaction — down to "press `x`, the process list
//! re-sorts underneath, press `y`" — a plain unit test with no terminal, no
//! threads and no clock.

pub mod cause;
pub mod events;
pub mod history;
pub mod outlook;
pub mod procs;
pub mod reference;

use events::{EventLog, Severity};
use history::History;
use omni_collect::signal::{Outcome, Termination};
use omni_collect::{HostInfo, ProcessKey, RecordingStats, Snapshot, SourceKind};
use omni_core::P2Quantile;
use omni_core::forecast::HORIZON;
use outlook::Outlook;
use procs::{ProcessView, SortKey};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use reference::Reference;
use std::sync::Arc;
use std::time::Duration;

/// Sampling interval presets reachable with `+` / `-`.
pub const INTERVALS_MS: [u64; 8] = [100, 250, 500, 1_000, 2_000, 3_000, 5_000, 10_000];

/// A process the user asked to signal, captured at selection time so a
/// re-sort between "x" and "y" cannot change the target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KillTarget {
    /// Identity (PID + start time).
    pub key: ProcessKey,
    /// Name, for the confirmation prompt.
    pub name: Arc<str>,
}

/// What the keyboard is currently talking to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Navigation.
    Normal,
    /// Typing a filter query.
    Search,
    /// Awaiting confirmation to signal a process.
    Confirm(KillTarget),
    /// The help overlay.
    Help,
}

/// Inputs to [`Model::update`].
#[derive(Debug)]
pub enum Msg {
    /// A key press.
    Key(KeyEvent),
    /// A new measurement arrived.
    Sample {
        /// The measurement.
        snapshot: Box<Snapshot>,
        /// Recorder progress.
        recording: Option<RecordingStats>,
    },
    /// A finite source ran out.
    SourceFinished,
    /// The recorder failed.
    RecorderFailed(String),
    /// The runtime finished a frame in this long.
    Rendered(Duration),
    /// The result of an [`Effect::Signal`].
    Signalled(KillTarget, Termination, Outcome),
    /// The user clicked a process row.
    SelectRow(usize),
    /// The user scrolled the process table.
    Scroll(isize),
    /// The user clicked a chart at this sequence number.
    Seek(u64),
    /// Periodic wake-up (expires transient messages).
    Tick,
}

/// Side effects requested by [`Model::update`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Ask the sampler for a new interval.
    SetInterval(Duration),
    /// Deliver a signal.
    Signal(KillTarget, Termination),
    /// Exit.
    Quit,
}

/// A transient message in the footer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flash {
    /// The message.
    pub text: String,
    /// Its tone.
    pub severity: Severity,
    /// Remaining [`Msg::Tick`]s before it disappears.
    pub ttl: u8,
}

/// Frame-time statistics for the observer's own renderer.
#[derive(Debug)]
pub struct Perf {
    /// Frames drawn.
    pub frames: u64,
    /// Most recent frame time.
    pub last: Duration,
    /// Median frame time, estimated with P².
    pub p50: P2Quantile,
    /// 99th-percentile frame time, estimated with P².
    pub p99: P2Quantile,
}

impl Default for Perf {
    fn default() -> Self {
        Self { frames: 0, last: Duration::ZERO, p50: P2Quantile::new(0.5), p99: P2Quantile::new(0.99) }
    }
}

/// Startup options that shape the model.
#[derive(Clone, Debug)]
pub struct Config {
    /// Sampling interval.
    pub interval: Duration,
    /// Samples kept for charts and time travel.
    pub history: usize,
    /// Index into the theme list.
    pub theme: usize,
    /// Number of available themes.
    pub theme_count: usize,
    /// File being recorded to, if any.
    pub recording_to: Option<String>,
    /// Start in tree view.
    pub tree: bool,
    /// Initial sort column.
    pub sort: SortKey,
    /// Forecast CPU and memory.
    pub forecast: bool,
    /// Start this many samples in the future, once there is a forecast.
    pub ahead: u16,
    /// A recording to compare a replay with.
    pub reference: Option<Arc<Reference>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(1),
            history: 600,
            theme: 0,
            theme_count: 1,
            recording_to: None,
            tree: false,
            sort: SortKey::Cpu,
            forecast: true,
            ahead: 0,
            reference: None,
        }
    }
}

/// The whole application state.
#[derive(Debug)]
pub struct Model {
    /// The observed machine.
    pub host: HostInfo,
    /// Live, synthetic or replay.
    pub source: SourceKind,
    /// Current sampling interval.
    pub interval: Duration,
    /// Every remembered sample.
    pub history: History,
    /// The process table.
    pub procs: ProcessView,
    /// Detected anomalies.
    pub events: EventLog,
    /// Keyboard focus.
    pub mode: Mode,
    /// Time-travel cursor (a sequence number); `None` follows live data.
    pub cursor: Option<u64>,
    /// The newest sample the charts show: it stands still while paused.
    edge: u64,
    /// Forecasts, unless they are switched off.
    pub outlook: Option<Outlook>,
    /// The recording a replay is compared with.
    pub reference: Option<Arc<Reference>>,
    /// Show how the programs differ from the reference, not the selected process.
    pub versus: bool,
    /// How far past the newest sample the user has scrubbed.
    ahead: u16,
    /// Active theme index.
    pub theme: usize,
    theme_count: usize,
    /// Transient footer message.
    pub flash: Option<Flash>,
    /// Renderer statistics.
    pub perf: Perf,
    /// Recorder progress.
    pub recording: Option<RecordingStats>,
    /// Path being recorded to.
    pub recording_to: Option<String>,
    /// The source has no more data.
    pub finished: bool,
}

impl Model {
    /// A model with no samples yet.
    #[must_use]
    pub fn new(host: HostInfo, source: SourceKind, config: &Config) -> Self {
        let mut events = EventLog::new();
        if let Some(path) = &config.recording_to {
            events.push(0, 0, Severity::Info, "Recording session", path.clone());
        }
        let procs = ProcessView::new(config.tree, config.sort);
        let history = History::new(config.history);
        Self {
            host,
            source,
            interval: config.interval,
            outlook: config.forecast.then(|| Outlook::new(&history)),
            ahead: config.ahead.min(HORIZON as u16),
            versus: config.reference.is_some(),
            reference: config.reference.clone(),
            history,
            procs,
            events,
            mode: Mode::Normal,
            cursor: None,
            edge: 0,
            theme: config.theme,
            theme_count: config.theme_count.max(1),
            flash: None,
            perf: Perf::default(),
            recording: None,
            recording_to: config.recording_to.clone(),
            finished: false,
        }
    }

    /// Sequence number of the snapshot on display.
    #[must_use]
    pub fn shown_seq(&self) -> Option<u64> {
        match self.cursor {
            Some(seq) => self.history.clamp_seq(seq),
            None => self.history.latest_seq(),
        }
    }

    /// The snapshot on display (the cursor's, or the newest).
    #[must_use]
    pub fn shown(&self) -> Option<&Arc<Snapshot>> {
        self.history.snapshot(self.shown_seq()?)
    }

    /// `true` while time travelling.
    #[must_use]
    pub fn paused(&self) -> bool {
        self.cursor.is_some()
    }

    /// Sequence number of the last past sample on charts `span` samples wide.
    ///
    /// Live, that is the newest one. A paused view holds still at the moment it
    /// was paused, and pans only as far as it takes to keep the cursor on it.
    #[must_use]
    pub fn edge(&self, span: usize) -> u64 {
        self.cursor.map_or(self.edge, |c| self.edge.min(c + (span as u64).saturating_sub(1)))
    }

    /// Samples between the newest measurement and the future moment on display;
    /// zero in the present, in the past and while there is no forecast.
    #[must_use]
    pub fn ahead(&self) -> usize {
        let at_now = self.cursor.is_none() || (self.finished && self.cursor == self.history.latest_seq());
        if at_now && self.foreseeable() { usize::from(self.ahead) } else { 0 }
    }

    fn foreseeable(&self) -> bool {
        let latest = self.history.latest_seq();
        latest.and_then(|seq| self.outlook.as_ref()?.at(seq)).is_some_and(|issued| issued.cpu.is_some())
    }

    fn flash(&mut self, severity: Severity, text: impl Into<String>) {
        self.flash = Some(Flash { text: text.into(), severity, ttl: 8 });
    }

    fn rebuild_rows(&mut self) {
        if let Some(s) = self.shown().cloned() {
            self.procs.rebuild(&s);
        }
    }

    fn move_selection(&mut self, delta: isize) {
        if let Some(s) = self.shown().cloned() {
            self.procs.move_selection(delta, &s);
        }
    }

    fn seek(&mut self, seq: Option<u64>) {
        let beyond = seq.zip(self.history.latest_seq()).map_or(0, |(seq, latest)| seq.saturating_sub(latest));
        self.ahead = if self.foreseeable() { beyond.min(HORIZON as u64) as u16 } else { 0 };
        self.cursor = match seq {
            None => None,
            Some(seq) => self.history.clamp_seq(seq),
        };
        // Reaching the newest sample by scrubbing resumes live mode.
        if self.cursor.is_some() && self.cursor == self.history.latest_seq() && !self.finished {
            self.cursor = None;
        }
        self.rebuild_rows();
    }

    fn step_cursor(&mut self, delta: i64) {
        let Some(latest) = self.history.latest_seq() else { return };
        let from = self.cursor.unwrap_or(latest);
        if from < latest {
            // Long strides stop at the present, whichever side they come from.
            self.seek(Some(from.saturating_add_signed(delta).min(latest)));
            return;
        }
        let ahead = self.ahead() as i64;
        if ahead == 0 && delta > 0 && self.outlook.is_some() && !self.foreseeable() {
            self.flash(Severity::Info, "no forecast yet — it needs 30 samples");
        }
        // A paused view resumes first; the next step enters the future.
        let resuming = self.paused() && !self.finished && delta > 0;
        let to = if ahead > 0 { (ahead + delta).max(0) } else { delta };
        self.seek(Some(if resuming { latest } else { latest.saturating_add_signed(to) }));
        if delta < 0 && ahead == 0 && self.cursor.is_none() {
            // Stepping back from live on a one-sample history still pauses.
            self.cursor = Some(latest);
        }
    }

    /// Travels to the past moment that looked most like the one on display.
    fn visit_twin(&mut self) {
        let shown = self.shown_seq();
        let twin = shown.and_then(|seq| Some((seq, self.outlook.as_ref()?.at(seq)?.twins.first()?.lag)));
        match twin.map(|(seq, lag)| seq.saturating_sub(u64::from(lag))) {
            Some(seq) if seq >= self.history.first_seq() => self.seek(Some(seq)),
            Some(_) => self.flash(Severity::Info, "that moment has left the history"),
            None => self.flash(Severity::Info, "no similar moment yet"),
        }
    }

    fn adjust_interval(&mut self, up: bool) -> Option<Effect> {
        if self.source == SourceKind::Replay {
            self.flash(Severity::Info, "replay runs at its recorded cadence (use --speed)");
            return None;
        }
        let ms = self.interval.as_millis() as u64;
        let next = if up {
            INTERVALS_MS.iter().copied().find(|&p| p > ms).unwrap_or(ms)
        } else {
            INTERVALS_MS.iter().rev().copied().find(|&p| p < ms).unwrap_or(ms)
        };
        if next == ms {
            return None;
        }
        self.interval = Duration::from_millis(next);
        self.flash(Severity::Info, format!("sampling every {}", fmt_interval(self.interval)));
        Some(Effect::SetInterval(self.interval))
    }

    /// The reducer: applies `msg` and returns the side effect it requires, if any.
    pub fn update(&mut self, msg: Msg) -> Option<Effect> {
        let effect = self.apply(msg);
        self.edge = match self.cursor {
            None => self.history.latest_seq().unwrap_or(0),
            Some(cursor) => self.edge.max(cursor),
        };
        effect
    }

    fn apply(&mut self, msg: Msg) -> Option<Effect> {
        match msg {
            Msg::Key(key) => self.on_key(key),
            Msg::Sample { snapshot, recording } => {
                let snapshot: Arc<Snapshot> = Arc::from(snapshot);
                let seq = self.history.push(Arc::clone(&snapshot));
                if let Some(outlook) = &mut self.outlook {
                    outlook.observe(seq, &self.history);
                }
                self.events.observe(seq, &snapshot);
                self.recording = recording;
                if self.cursor.is_none() {
                    self.procs.rebuild(&snapshot);
                } else if let Some(c) = self.cursor {
                    // The cursor's snapshot may just have been evicted.
                    if c < self.history.first_seq() {
                        self.seek(Some(c));
                    }
                }
                None
            }
            Msg::SourceFinished => {
                self.finished = true;
                if let Some(latest) = self.history.latest_seq() {
                    let ts = self.history.latest().map_or(0, |s| s.timestamp_ms);
                    self.events.push(latest, ts, Severity::Info, "Replay finished", "scrub with ← → to explore");
                }
                self.flash(Severity::Info, "end of recording — the timeline is yours");
                None
            }
            Msg::RecorderFailed(e) => {
                self.recording_to = None;
                self.flash(Severity::Crit, format!("recording stopped: {e}"));
                None
            }
            Msg::Rendered(d) => {
                self.perf.frames += 1;
                self.perf.last = d;
                let us = d.as_secs_f64() * 1e6;
                self.perf.p50.push(us);
                self.perf.p99.push(us);
                None
            }
            Msg::Signalled(target, how, outcome) => {
                let sig = match how {
                    Termination::Graceful => "SIGTERM",
                    Termination::Forceful => "SIGKILL",
                };
                let (severity, text) = match outcome {
                    Outcome::Delivered => (Severity::Info, format!("{sig} → {} ({})", target.name, target.key.pid)),
                    Outcome::Gone => {
                        (Severity::Warn, format!("{} ({}) had already exited", target.name, target.key.pid))
                    }
                    Outcome::Denied => {
                        (Severity::Crit, format!("{sig} {} ({}): permission denied", target.name, target.key.pid))
                    }
                };
                if outcome == Outcome::Delivered {
                    let (seq, ts) =
                        (self.history.latest_seq().unwrap_or(0), self.history.latest().map_or(0, |s| s.timestamp_ms));
                    self.events.push(
                        seq,
                        ts,
                        Severity::Info,
                        format!("{sig} sent"),
                        format!("{} (pid {})", target.name, target.key.pid),
                    );
                }
                self.flash(severity, text);
                None
            }
            Msg::SelectRow(i) => {
                if let Some(s) = self.shown().cloned() {
                    self.procs.select_index(i, &s);
                }
                None
            }
            Msg::Scroll(delta) => {
                self.move_selection(delta);
                None
            }
            Msg::Seek(seq) => {
                self.seek(Some(seq));
                None
            }
            Msg::Tick => {
                if let Some(f) = &mut self.flash {
                    f.ttl = f.ttl.saturating_sub(1);
                    if f.ttl == 0 {
                        self.flash = None;
                    }
                }
                None
            }
        }
    }

    fn on_key(&mut self, key: KeyEvent) -> Option<Effect> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c' | 'C')) {
            return Some(Effect::Quit);
        }
        match self.mode.clone() {
            Mode::Search => self.on_search_key(key),
            Mode::Confirm(target) => self.on_confirm_key(key, target),
            Mode::Help => {
                self.mode = Mode::Normal;
                matches!(key.code, KeyCode::Char('q')).then_some(Effect::Quit)
            }
            Mode::Normal => self.on_normal_key(key),
        }
    }

    fn on_search_key(&mut self, key: KeyEvent) -> Option<Effect> {
        let mut query = self.procs.query().to_owned();
        match key.code {
            KeyCode::Enter => self.mode = Mode::Normal,
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                query.clear();
            }
            KeyCode::Backspace => {
                query.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => query.clear(),
            KeyCode::Char('w') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                let trimmed = query.trim_end().len();
                query.truncate(query[..trimmed].rfind(' ').map_or(0, |i| i + 1));
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => query.push(c),
            KeyCode::Down => self.move_selection(1),
            KeyCode::Up => self.move_selection(-1),
            _ => return None,
        }
        if query != self.procs.query() {
            self.procs.set_query(query);
            if let Some(s) = self.shown().cloned() {
                self.procs.rebuild(&s);
                self.procs.select_index(0, &s);
            }
        }
        None
    }

    fn on_confirm_key(&mut self, key: KeyEvent, target: KillTarget) -> Option<Effect> {
        let how = match key.code {
            KeyCode::Char('y' | 'Y') | KeyCode::Enter => Termination::Graceful,
            KeyCode::Char('K') => Termination::Forceful,
            KeyCode::Esc | KeyCode::Char('n' | 'N' | 'q') => {
                self.mode = Mode::Normal;
                return None;
            }
            _ => return None,
        };
        self.mode = Mode::Normal;
        Some(Effect::Signal(target, how))
    }

    fn on_normal_key(&mut self, key: KeyEvent) -> Option<Effect> {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('q') => return Some(Effect::Quit),
            KeyCode::Esc => {
                if self.paused() || self.ahead() > 0 {
                    self.seek(None);
                } else if !self.procs.query().is_empty() {
                    self.procs.set_query(String::new());
                    self.rebuild_rows();
                }
            }
            KeyCode::Char('?') | KeyCode::F(1) => self.mode = Mode::Help,
            KeyCode::Char('/') => {
                // There is a table to search in the present and the past only.
                self.ahead = 0;
                self.mode = Mode::Search;
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::Char('g') => self.move_selection(isize::MIN / 2),
            KeyCode::Char('G') => self.move_selection(isize::MAX / 2),
            KeyCode::Char('s') => {
                self.procs.cycle_sort();
                self.rebuild_rows();
            }
            KeyCode::Char(c @ ('c' | 'm' | 'p' | 'n')) => {
                self.procs.sort_by(match c {
                    'c' => SortKey::Cpu,
                    'm' => SortKey::Memory,
                    'p' => SortKey::Pid,
                    _ => SortKey::Name,
                });
                self.rebuild_rows();
            }
            KeyCode::Char('t') => {
                self.procs.tree = !self.procs.tree;
                self.rebuild_rows();
            }
            KeyCode::Char('T') => {
                self.theme = (self.theme + 1) % self.theme_count;
            }
            KeyCode::Char(' ') => {
                let latest = self.history.latest_seq();
                self.cursor = if self.cursor.is_some() || self.ahead() > 0 { None } else { latest };
                self.ahead = 0;
                self.rebuild_rows();
            }
            KeyCode::Char('f') => {
                self.outlook = if self.outlook.is_some() { None } else { Some(Outlook::new(&self.history)) };
                self.ahead = 0;
                self.flash(Severity::Info, if self.outlook.is_some() { "forecast on" } else { "forecast off" });
            }
            KeyCode::Char('d') => self.visit_twin(),
            KeyCode::Char('v') if self.reference.is_some() => self.versus = !self.versus,
            KeyCode::Char('v') => self.flash(Severity::Info, "nothing to compare with — see --against"),
            KeyCode::Left | KeyCode::Char('h') => self.step_cursor(if shift { -10 } else { -1 }),
            KeyCode::Right | KeyCode::Char('l') => self.step_cursor(if shift { 10 } else { 1 }),
            KeyCode::Char('H') => self.step_cursor(-10),
            KeyCode::Char('L') => self.step_cursor(10),
            KeyCode::Home => self.seek(Some(0)),
            KeyCode::End => self.seek(None),
            KeyCode::Char('+' | '=') => return self.adjust_interval(true),
            KeyCode::Char('-' | '_') => return self.adjust_interval(false),
            KeyCode::Char('x' | 'X' | 'K') | KeyCode::Delete => {
                if self.source != SourceKind::Live {
                    self.flash(Severity::Warn, format!("signals are disabled in {} mode", self.source.label()));
                } else if self.paused() || self.ahead() > 0 {
                    self.flash(Severity::Warn, "resume live view (space) before signalling a process");
                } else if let (Some(key), Some(s)) = (self.procs.selected(), self.shown()) {
                    if let Some(p) = s.processes.iter().find(|p| p.key() == key) {
                        self.mode = Mode::Confirm(KillTarget { key, name: Arc::clone(&p.name) });
                    }
                }
            }
            _ => {}
        }
        None
    }
}

/// `250ms`, `1s`, `2.5s`.
#[must_use]
pub fn fmt_interval(d: Duration) -> String {
    let ms = d.as_millis();
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms.is_multiple_of(1000) {
        format!("{}s", ms / 1000)
    } else {
        format!("{:.1}s", d.as_secs_f64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::model::{CpuSample, ProcState, ProcessSample};

    fn proc(pid: u32, name: &str, cpu: f32) -> ProcessSample {
        ProcessSample { pid, parent: None, name: name.into(), cpu, memory: 0, start_time: 7, state: ProcState::Running }
    }

    fn sample(cpu: f32, processes: Vec<ProcessSample>) -> Msg {
        Msg::Sample {
            snapshot: Box::new(Snapshot {
                cpu: CpuSample { per_core: vec![cpu], total: cpu, load: [0.0; 3] },
                processes,
                ..Default::default()
            }),
            recording: None,
        }
    }

    fn model(source: SourceKind) -> Model {
        Model::new(HostInfo::default(), source, &Config { theme_count: 4, ..Config::default() })
    }

    fn key(m: &mut Model, code: KeyCode) -> Option<Effect> {
        m.update(Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)))
    }

    fn selected_pid(m: &Model) -> Option<u32> {
        m.procs.selected().map(|k| k.pid)
    }

    #[test]
    fn kill_flow_targets_the_process_chosen_before_the_resort() {
        let mut m = model(SourceKind::Live);
        m.update(sample(10.0, vec![proc(1, "a", 9.0), proc(2, "b", 1.0)]));
        assert_eq!(selected_pid(&m), Some(1));
        key(&mut m, KeyCode::Char('x'));
        // The table re-sorts while the prompt is open …
        m.update(sample(10.0, vec![proc(1, "a", 1.0), proc(2, "b", 9.0)]));
        // … but confirming still targets pid 1.
        let effect = key(&mut m, KeyCode::Char('y'));
        let Some(Effect::Signal(target, Termination::Graceful)) = effect else { panic!("{effect:?}") };
        assert_eq!(target.key.pid, 1);
        assert_eq!(m.mode, Mode::Normal);
    }

    #[test]
    fn signals_are_refused_outside_live_mode() {
        let mut m = model(SourceKind::Replay);
        m.update(sample(10.0, vec![proc(1, "a", 9.0)]));
        assert_eq!(key(&mut m, KeyCode::Char('x')), None);
        assert_eq!(m.mode, Mode::Normal);
        assert!(m.flash.as_ref().unwrap().text.contains("REPLAY"));
    }

    #[test]
    fn time_travel_pins_a_moment_while_data_keeps_flowing() {
        let mut m = model(SourceKind::Live);
        for i in 0..10 {
            m.update(sample(i as f32, vec![proc(1, "a", i as f32)]));
        }
        key(&mut m, KeyCode::Left);
        key(&mut m, KeyCode::Left);
        assert_eq!(m.cursor, Some(7));
        assert_eq!(m.shown().unwrap().cpu.total, 7.0);
        m.update(sample(99.0, vec![proc(1, "a", 99.0)]));
        assert_eq!(m.shown().unwrap().cpu.total, 7.0, "new data must not move a paused view");
        key(&mut m, KeyCode::End);
        assert_eq!(m.cursor, None);
        assert_eq!(m.shown().unwrap().cpu.total, 99.0);
        // Space toggles; scrubbing forward to the newest sample resumes live.
        key(&mut m, KeyCode::Char(' '));
        assert!(m.paused());
        key(&mut m, KeyCode::Right);
        assert!(!m.paused());
    }

    /// Forty samples of a load that is high for ten samples in every twenty.
    fn rhythmic(source: SourceKind, samples: usize) -> Model {
        let mut m = model(source);
        for i in 0..samples {
            let busy = i % 20 >= 10;
            let cpu = if busy { 80.0 } else { 10.0 };
            let name = if busy { "build" } else { "editor" };
            m.update(sample(cpu, vec![proc(1, name, cpu)]));
        }
        m
    }

    #[test]
    fn scrubbing_past_now_enters_the_future_and_comes_back() {
        let mut m = rhythmic(SourceKind::Live, 40);
        assert_eq!(m.ahead(), 0);
        key(&mut m, KeyCode::Right);
        key(&mut m, KeyCode::Char('L'));
        assert_eq!((m.ahead(), m.cursor), (11, None));
        // The future moves along with the present ...
        m.update(sample(10.0, vec![]));
        assert_eq!((m.ahead(), m.shown_seq()), (11, Some(40)));
        // ... has an end ...
        for _ in 0..9 {
            key(&mut m, KeyCode::Char('L'));
        }
        assert_eq!(m.ahead(), HORIZON);
        // ... and the way back stops at the present before it enters the past.
        for _ in 0..HORIZON {
            key(&mut m, KeyCode::Left);
        }
        assert_eq!((m.ahead(), m.cursor), (0, None));
        key(&mut m, KeyCode::Left);
        assert_eq!((m.ahead(), m.cursor), (0, Some(39)));
        for leave in [KeyCode::Esc, KeyCode::End, KeyCode::Char(' '), KeyCode::Char('/')] {
            m.update(Msg::Seek(40 + 25));
            assert_eq!((m.ahead(), m.cursor), (25, None), "a click beyond now");
            key(&mut m, leave);
            assert_eq!((m.ahead(), m.cursor), (0, None), "{leave:?}");
            key(&mut m, KeyCode::Esc);
        }
        key(&mut m, KeyCode::Char('L'));
        key(&mut m, KeyCode::Home);
        assert_eq!((m.ahead(), m.cursor), (0, Some(0)));
    }

    #[test]
    fn a_paused_view_resumes_before_it_looks_ahead_and_a_finished_one_looks_ahead_at_once() {
        let mut m = rhythmic(SourceKind::Replay, 40);
        key(&mut m, KeyCode::Char(' '));
        key(&mut m, KeyCode::Char('L'));
        assert_eq!((m.ahead(), m.cursor), (0, None));
        m.update(Msg::SourceFinished);
        key(&mut m, KeyCode::Left);
        key(&mut m, KeyCode::Char('L'));
        assert_eq!((m.ahead(), m.cursor), (0, Some(39)), "a long stride stops at the last sample");
        key(&mut m, KeyCode::Right);
        assert_eq!((m.ahead(), m.shown_seq()), (1, Some(39)));
    }

    #[test]
    fn without_a_forecast_the_future_stays_closed() {
        let mut m = rhythmic(SourceKind::Live, 29);
        key(&mut m, KeyCode::Right);
        assert_eq!(m.ahead(), 0);
        assert!(m.flash.as_ref().unwrap().text.contains("30 samples"));
        // Nothing may be killed on the evidence of a forecast.
        m = rhythmic(SourceKind::Live, 40);
        key(&mut m, KeyCode::Right);
        key(&mut m, KeyCode::Char('x'));
        assert_eq!(m.mode, Mode::Normal);
        key(&mut m, KeyCode::Char('f'));
        assert!(m.outlook.is_none() && m.ahead() == 0);
        key(&mut m, KeyCode::Right);
        assert_eq!(m.ahead(), 0);
        // Switched on again, it has caught up with the history.
        key(&mut m, KeyCode::Char('f'));
        key(&mut m, KeyCode::Right);
        assert_eq!(m.ahead(), 1);
    }

    #[test]
    fn d_travels_to_the_closest_twin() {
        let mut m = rhythmic(SourceKind::Live, 95);
        key(&mut m, KeyCode::Char('d'));
        assert!(m.flash.as_ref().unwrap().text.contains("no similar moment"), "forty samples, sixty or more ago");
        let mut m = rhythmic(SourceKind::Live, 135);
        key(&mut m, KeyCode::Char('d'));
        let seq = m.cursor.unwrap();
        assert!(seq <= 134 - 60 && (134 - seq) % 20 == 0, "{seq} is not at the same point of the rhythm");
    }

    #[test]
    fn evicted_cursor_is_clamped() {
        let mut m = Model::new(HostInfo::default(), SourceKind::Live, &Config { history: 3, ..Config::default() });
        for i in 0..3 {
            m.update(sample(i as f32, vec![]));
        }
        key(&mut m, KeyCode::Home);
        assert_eq!(m.cursor, Some(0));
        for i in 3..6 {
            m.update(sample(i as f32, vec![]));
        }
        assert_eq!(m.cursor, Some(3));
        assert_eq!(m.shown().unwrap().cpu.total, 3.0);
    }

    #[test]
    fn search_filters_and_escape_clears() {
        let mut m = model(SourceKind::Live);
        m.update(sample(1.0, vec![proc(1, "zsh", 1.0), proc(2, "cargo", 2.0), proc(3, "rustc", 3.0)]));
        key(&mut m, KeyCode::Char('/'));
        key(&mut m, KeyCode::Char('c'));
        assert_eq!(m.procs.rows().len(), 2, "cargo and rustc both contain a c");
        key(&mut m, KeyCode::Esc);
        assert_eq!(m.procs.query(), "");
        assert_eq!(m.procs.rows().len(), 3);
    }

    #[test]
    fn interval_steps_through_presets_and_emits_effects() {
        let mut m = model(SourceKind::Live);
        assert_eq!(key(&mut m, KeyCode::Char('+')), Some(Effect::SetInterval(Duration::from_secs(2))));
        for _ in 0..20 {
            key(&mut m, KeyCode::Char('-'));
        }
        assert_eq!(m.interval, Duration::from_millis(100));
        assert_eq!(key(&mut m, KeyCode::Char('-')), None);
    }

    #[test]
    fn perf_and_flash_lifecycle() {
        let mut m = model(SourceKind::Live);
        // Frame times uniformly spread over 300..800 µs.
        for i in 0..1_000u64 {
            m.update(Msg::Rendered(Duration::from_micros(300 + (i * 37) % 500)));
        }
        assert_eq!(m.perf.frames, 1_000);
        let (p50, p99) = (m.perf.p50.estimate().unwrap(), m.perf.p99.estimate().unwrap());
        assert!((p50 - 550.0).abs() < 25.0, "p50 {p50}");
        assert!((p99 - 795.0).abs() < 15.0, "p99 {p99}");
        key(&mut m, KeyCode::Char('+'));
        assert!(m.flash.is_some());
        for _ in 0..8 {
            m.update(Msg::Tick);
        }
        assert!(m.flash.is_none());
    }

    #[test]
    fn fmt_interval_is_compact() {
        assert_eq!(fmt_interval(Duration::from_millis(250)), "250ms");
        assert_eq!(fmt_interval(Duration::from_secs(2)), "2s");
        assert_eq!(fmt_interval(Duration::from_millis(2500)), "2.5s");
    }
}
