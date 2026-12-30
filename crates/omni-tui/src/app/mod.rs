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
pub mod experiment;
pub mod history;
pub mod laws;
pub mod outlook;
pub mod procs;
pub mod reference;

use events::{EventLog, Severity};
use experiment::{Experiment, Hold, SLOWEST, State, Subject};
use history::History;
use laws::Laws;
use omni_collect::hold::HoldError;
use omni_collect::signal::{Outcome, Termination};
use omni_collect::{HostInfo, ProcessKey, RecordingStats, Snapshot, SourceKind};
use omni_core::{P2Quantile, Pcg32};
use omni_core::forecast::HORIZON;
use omni_core::law::Law;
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
    /// Awaiting confirmation to experiment on a process.
    Try(Subject),
    /// The help overlay.
    Help,
    /// Writing a law.
    Law(LawPrompt),
}

/// A law while it is being written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LawPrompt {
    /// The text so far.
    pub text: String,
    /// What it would mean, or what is wrong with it.
    pub answer: String,
    /// How it was read, where that takes parentheses to say.
    pub reading: Option<String>,
    /// Whether it can be laid down as it stands.
    pub ready: bool,
}

impl LawPrompt {
    /// Tries the text on the past.
    fn consider(&mut self, history: &History, laws: usize) {
        self.ready = false;
        self.reading = None;
        self.answer = if let Some(which) = repealed(&self.text, laws) {
            self.ready = !which.is_empty();
            if which.is_empty() { "there is no such law" } else { "repeals it" }.to_owned()
        } else {
            match laws::read(&self.text) {
                Ok(law) => {
                    self.ready = true;
                    let whole = law.to_string();
                    self.reading = whole.contains('(').then_some(whole);
                    let past = laws::watch(law, history);
                    let ((tested, broken), times) = (past.score(), past.times_broken());
                    match (tested, broken) {
                        _ if !past.remarks().is_empty() => past.remarks().join("; "),
                        (0, _) => "never tested in the samples kept".to_owned(),
                        (_, 0) => format!("held at all {tested} samples it was tested at"),
                        _ => format!("held at {} of {tested} samples, broken {times}×", tested - broken),
                    }
                }
                Err(_) if self.text.trim().is_empty() => {
                    "for example: cpu > 80 for 5s -> cpu < 50 within 30s".to_owned()
                }
                Err(e) => e,
            }
        };
    }
}

/// "drop 2" and "drop all" repeal laws, which are none if there is no such law.
fn repealed(text: &str, laws: usize) -> Option<std::ops::Range<usize>> {
    let which = text.trim().strip_prefix("drop ")?.trim();
    if which == "all" {
        return Some(0..laws);
    }
    let n: usize = which.parse().ok()?;
    Some(if (1..=laws).contains(&n) { n - 1..n } else { 0..0 })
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
    /// The sampler's answer to an [`Effect::Hold`].
    Held(Result<usize, HoldError>),
    /// The user clicked a process row.
    SelectRow(usize),
    /// The user scrolled the process table.
    Scroll(isize),
    /// The user clicked a chart at this sequence number.
    Seek(u64),
    /// The user scrolled a chart by this many dots.
    Step(i64),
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
    /// Pause processes for a moment, or let them go.
    Hold(Hold),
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
    /// Laws to hold the machine to from the start.
    pub laws: Vec<Law>,
    /// Start with charts of `2^zoom` samples a dot.
    pub zoom: u32,
    /// Experiment on the program of this name or PID as soon as it runs.
    pub attempt: Option<String>,
    /// Decides which half of a pair comes first in experiments.
    pub coin: u64,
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
            laws: Vec::new(),
            zoom: 0,
            attempt: None,
            coin: 0,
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
    /// Charts show `2^zoom` samples a dot.
    pub zoom: u32,
    /// The newest sample the charts show: it stands still while paused.
    edge: u64,
    /// Forecasts, unless they are switched off.
    pub outlook: Option<Outlook>,
    /// The recording a replay is compared with.
    pub reference: Option<Arc<Reference>>,
    /// The laws in force.
    pub laws: Laws,
    /// The experiment that is being made, or the last one.
    pub experiment: Option<Experiment>,
    /// Show the experiment.
    pub card: bool,
    attempt: Option<String>,
    coin: Pcg32,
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
        let mut laws = Laws::default();
        config.laws.iter().for_each(|law| laws.add(law.clone(), &history));
        Self {
            laws,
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
            zoom: config.zoom,
            edge: 0,
            experiment: None,
            card: false,
            attempt: config.attempt.clone(),
            coin: Pcg32::new(config.coin, 0xC014),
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

    /// Moves by dots of the charts: to the busiest moment of the one that is `dots` away.
    fn step_cursor(&mut self, dots: i64) {
        let Some(latest) = self.history.latest_seq() else { return };
        let from = self.cursor.unwrap_or(latest);
        if from < latest || (dots < 0 && self.ahead() == 0 && latest > 0) {
            // Long strides stop at the present, whichever side they come from.
            self.seek(self.history.step(from, self.scale(), dots));
            return;
        }
        let delta = dots << self.zoom;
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

    /// The zoom of the charts: the one chosen or, back where samples are only remembered in larger groups, theirs.
    #[must_use]
    pub fn scale(&self) -> u32 {
        let past = self.cursor.and_then(|_| self.shown_seq());
        past.map_or(self.zoom, |seq| self.history.resolution(seq).max(self.zoom))
    }

    /// Doubles or halves how many samples a dot of the charts stands for.
    fn set_zoom(&mut self, zoom: u32) {
        // Any further, and all there is would be a few dots.
        let most = (self.history.latest_seq().unwrap_or(0) / 48).checked_ilog2().map_or(0, |z| z + 1);
        if zoom > self.zoom && zoom > most {
            self.flash(Severity::Info, "that is everything since the first sample");
        } else {
            self.zoom = zoom;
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
        if self.experimenting() {
            self.flash(Severity::Info, "the interval stays as it is during an experiment");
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

    /// Whether an experiment is being made.
    #[must_use]
    pub fn experimenting(&self) -> bool {
        self.experiment.as_ref().is_some_and(Experiment::is_running)
    }

    /// The process that an experiment would be about, or why there can be none now.
    fn subject(&self) -> Result<Subject, String> {
        if self.source == SourceKind::Replay {
            return Err("what is past cannot be experimented on".into());
        }
        if self.experimenting() {
            return Err("one experiment at a time — E ends this one".into());
        }
        if self.paused() || self.ahead() > 0 {
            return Err("resume live view (space) before an experiment".into());
        }
        if self.interval > SLOWEST {
            return Err(format!("experiments need a sample every {} or faster (press -)", fmt_interval(SLOWEST)));
        }
        let (Some(key), Some(shot)) = (self.procs.selected(), self.shown()) else {
            return Err("select a process first".into());
        };
        Subject::choose(shot, key, self.host.observer_pid)
    }

    fn begin_experiment(&mut self, subject: Subject) -> Option<Effect> {
        let (seq, shot) = (self.history.latest_seq()?, Arc::clone(self.history.latest()?));
        self.note(Severity::Info, "Experiment begun", format!("what does {} cause?", subject.name));
        let (experiment, hold) = Experiment::begin(subject, seq, &shot, self.interval, &mut self.coin);
        self.experiment = Some(experiment);
        self.card = true;
        hold.map(Effect::Hold)
    }

    /// Tells how the experiment ended, if `hold` is what it left behind.
    fn conclude(&mut self, hold: Option<Hold>) -> Option<Effect> {
        let name = self.experiment.as_ref().map(|e| Arc::clone(&e.subject().name))?;
        match self.experiment.as_ref()?.state() {
            State::Running => {}
            State::Done(found) => {
                let verdict = found.verdict();
                self.note(Severity::Info, "Experiment made", format!("{name} {verdict}"));
            }
            State::Ended(why) => {
                let why = why.clone();
                self.flash(Severity::Warn, format!("experiment given up — {why}"));
                self.note(Severity::Warn, "Experiment given up", why);
            }
        }
        hold.map(Effect::Hold)
    }

    /// Writes an event of omni's own into the journal.
    fn note(&mut self, severity: Severity, title: &str, detail: String) {
        let at = self.history.latest().map_or(0, |s| s.timestamp_ms);
        self.events.push(self.history.latest_seq().unwrap_or(0), at, severity, title, detail);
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
                for (i, found) in self.laws.observe(&snapshot) {
                    let watched = &self.laws.list()[i];
                    let detail = format!("{} · {}", watched.explain(&found.worst), watched.law().text());
                    let title = format!("Law {} broken", i + 1);
                    self.events.push(seq, snapshot.timestamp_ms, Severity::Crit, title, detail);
                }
                self.recording = recording;
                if self.cursor.is_none() {
                    self.procs.rebuild(&snapshot);
                } else if let Some(c) = self.cursor {
                    // The cursor's snapshot may just have been evicted.
                    if c < self.history.first_seq() {
                        self.seek(Some(c));
                    }
                }
                self.experiment_on(seq, &snapshot)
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
            Msg::Held(answer) => {
                let hold = self.experiment.as_mut()?.held(&answer)?;
                self.conclude(Some(hold))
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
                let (latest, zoom) = (self.history.latest_seq().unwrap_or(0), self.scale());
                // A dot of many samples leads to its busiest one. The last dot of a paused chart may have grown since.
                let whole = zoom > 0 && seq < latest && seq >> zoom != self.edge >> zoom;
                self.seek(if whole { self.history.busiest(zoom, seq >> zoom) } else { Some(seq) });
                if whole && self.shown_seq().is_some_and(|shown| shown >> zoom != seq >> zoom) {
                    self.flash(Severity::Info, "the nearest moment that is kept whole");
                }
                None
            }
            Msg::Step(dots) => {
                self.step_cursor(dots);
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

    /// Lets the experiment have a new sample, or begins the one asked for at the start.
    fn experiment_on(&mut self, seq: u64, shot: &Snapshot) -> Option<Effect> {
        if let Some(experiment) = self.experiment.as_mut().filter(|e| e.is_running()) {
            let hold = experiment.observe(seq, shot, self.interval);
            return if experiment.is_running() { hold.map(Effect::Hold) } else { self.conclude(hold) };
        }
        let text = self.attempt.take()?;
        let Some(key) = Subject::find(shot, &text) else {
            self.flash(Severity::Info, format!("the experiment waits for {text}"));
            self.attempt = Some(text);
            return None;
        };
        match Subject::choose(shot, key, self.host.observer_pid) {
            Ok(subject) => self.begin_experiment(subject),
            Err(why) => {
                self.flash(Severity::Warn, why);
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
            Mode::Try(subject) => match key.code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => {
                    self.mode = Mode::Normal;
                    self.begin_experiment(subject)
                }
                KeyCode::Esc | KeyCode::Char('n' | 'N' | 'q') => {
                    self.mode = Mode::Normal;
                    None
                }
                _ => None,
            },
            Mode::Help => {
                self.mode = Mode::Normal;
                matches!(key.code, KeyCode::Char('q')).then_some(Effect::Quit)
            }
            Mode::Law(prompt) => {
                self.on_law_key(key, prompt);
                None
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
            KeyCode::Down => self.move_selection(1),
            KeyCode::Up => self.move_selection(-1),
            _ => {
                if !edit_line(&mut query, key) {
                    return None;
                }
            }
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

    fn on_law_key(&mut self, key: KeyEvent, mut prompt: LawPrompt) {
        match key.code {
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                return;
            }
            KeyCode::Enter if prompt.text.trim().is_empty() => {
                self.mode = Mode::Normal;
                return;
            }
            KeyCode::Enter if prompt.ready => {
                self.mode = Mode::Normal;
                if let Some(which) = repealed(&prompt.text, self.laws.list().len()) {
                    which.rev().for_each(|i| drop(self.laws.remove(i)));
                } else if let Ok(law) = laws::read(&prompt.text) {
                    self.laws.add(law, &self.history);
                }
                return;
            }
            _ => {
                if !edit_line(&mut prompt.text, key) {
                    return;
                }
            }
        }
        prompt.consider(&self.history, self.laws.list().len());
        self.mode = Mode::Law(prompt);
    }

    /// Goes to the last break of law `i` before the moment on display, or else to its newest. Of a break from long ago
    /// there may be no whole moment left; then it is the nearest one.
    fn visit_break(&mut self, i: usize) {
        let Some(law) = self.laws.list().get(i) else {
            let text = if i == 0 {
                "no laws yet — press : to write one".to_owned()
            } else {
                format!("there is no law {}", i + 1)
            };
            return self.flash(Severity::Info, text);
        };
        let shown = self.shown_seq().unwrap_or(0);
        let moment = |b: &laws::Break| {
            let tries = [b.seq, b.seq + b.samples / 2, b.seq + b.samples - 1].map(|seq| self.history.clamp_seq(seq));
            let within = |seq: &u64| (b.seq..b.seq + b.samples).contains(seq);
            tries.into_iter().flatten().find(within).map(|seq| (seq, true)).or(tries[0].map(|seq| (seq, false)))
        };
        let mut moments = law.breaks().iter().rev().filter_map(moment);
        let newest = moments.clone().next();
        match moments.find(|&(seq, _)| self.cursor.is_some() && seq < shown).or(newest) {
            Some((seq, within)) => {
                self.seek(Some(seq));
                if !within {
                    self.flash(Severity::Info, "the nearest moment that is kept whole");
                }
            }
            None => self.flash(Severity::Info, format!("law {} has not been broken", i + 1)),
        }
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
            KeyCode::Char(':') => {
                let mut prompt = LawPrompt::default();
                prompt.consider(&self.history, self.laws.list().len());
                self.mode = Mode::Law(prompt);
            }
            KeyCode::Char(n @ '1'..='9') => self.visit_break(n as usize - '1' as usize),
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
            KeyCode::Char('z') => self.set_zoom(self.zoom + 1),
            KeyCode::Char('Z') => self.set_zoom(self.zoom.saturating_sub(1)),
            KeyCode::Char('0') => self.set_zoom(0),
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
            KeyCode::Char('e') => match self.subject() {
                Ok(subject) => self.mode = Mode::Try(subject),
                Err(why) => self.flash(Severity::Warn, why),
            },
            KeyCode::Char('E') => {
                if self.experimenting() {
                    let hold = self.experiment.as_mut()?.end("you ended it".to_owned());
                    return self.conclude(hold);
                }
                if self.experiment.is_some() {
                    self.card = !self.card;
                } else {
                    self.flash(Severity::Info, "no experiment yet — e makes one with the selected process");
                }
            }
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

/// Applies a key to a line of text. Returns whether it was one for editing.
fn edit_line(line: &mut String, key: KeyEvent) -> bool {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Backspace => {
            line.pop();
        }
        KeyCode::Char('u') if control => line.clear(),
        KeyCode::Char('w') if control => {
            let trimmed = line.trim_end().len();
            line.truncate(line[..trimmed].rfind(' ').map_or(0, |i| i + 1));
        }
        KeyCode::Char(c) if !control => line.push(c),
        _ => return false,
    }
    true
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
    fn a_spike_from_long_ago_is_seen_when_zoomed_out_and_can_be_visited() {
        let mut m = Model::new(HostInfo::default(), SourceKind::Live, &Config::default());
        for i in 0..3_000 {
            m.update(sample(if i == 700 { 99.0 } else { 5.0 }, vec![]));
        }
        assert!(m.history.first_seq() > 700);
        for _ in 0..12 {
            key(&mut m, KeyCode::Char('z'));
        }
        assert_eq!(m.zoom, 6, "64 samples a dot, 47 dots");
        assert!(m.flash.as_ref().unwrap().text.contains("everything"));
        assert_eq!(m.history.cpu.dot(6, 700 >> 6, u64::MAX).unwrap().max, 99.0);
        m.update(Msg::Seek((700 >> 6) * 64 + 63));
        assert_eq!((m.cursor, m.shown().unwrap().cpu.total), (Some(700), 99.0));
        // Each step is a dot, to either side, and there is an end to both.
        key(&mut m, KeyCode::Left);
        assert!(m.cursor.unwrap() < 640);
        for code in [KeyCode::Right, KeyCode::Right] {
            key(&mut m, code);
        }
        assert!((704..768).contains(&m.cursor.unwrap()), "{:?}", m.cursor);
        key(&mut m, KeyCode::Char('0'));
        assert_eq!((m.zoom, m.paused()), (0, true));
        let steps = (0..400).take_while(|_| key(&mut m, KeyCode::Char('L')).is_none() && m.paused()).count();
        assert!(!m.paused() && steps < 240, "and back in the present, ten samples or more at a time: {steps}");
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
        // Samples 0 and 1 are no longer kept one by one: the busier one stands for both.
        assert_eq!(m.cursor, Some(1));
        assert_eq!(m.shown().unwrap().cpu.total, 1.0);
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

    fn type_line(m: &mut Model, text: &str) {
        text.chars().for_each(|c| assert_eq!(key(m, KeyCode::Char(c)), None));
    }

    #[test]
    fn a_law_is_tried_on_the_past_while_it_is_written() {
        let mut m = model(SourceKind::Live);
        for i in 0..40 {
            m.update(sample(if (10..15).contains(&i) { 95.0 } else { 20.0 }, vec![proc(1, "cc", 5.0)]));
        }
        key(&mut m, KeyCode::Char(':'));
        type_line(&mut m, "cpu < 9");
        let answer = |m: &Model| match &m.mode {
            Mode::Law(prompt) => (prompt.ready, prompt.answer.clone()),
            other => panic!("{other:?}"),
        };
        assert_eq!(answer(&m), (true, "held at 0 of 40 samples, broken 1×".to_owned()));
        type_line(&mut m, "0");
        assert_eq!(answer(&m), (true, "held at 35 of 40 samples, broken 1×".to_owned()));
        type_line(&mut m, " fro");
        assert!(!answer(&m).0);
        // An unfinished law cannot be laid down, and q is a letter here.
        assert_eq!((key(&mut m, KeyCode::Enter), key(&mut m, KeyCode::Char('q'))), (None, None));
        assert!(matches!(m.mode, Mode::Law(_)));
        m.update(Msg::Key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL)));
        key(&mut m, KeyCode::Enter);
        assert_eq!((m.mode.clone(), m.laws.list().len()), (Mode::Normal, 1));

        // The next break is news.
        let events = m.events.events().len();
        m.update(sample(97.0, vec![]));
        m.update(sample(98.0, vec![]));
        let news: Vec<_> = m.events.events().iter().skip(events).filter(|e| e.title == "Law 1 broken").collect();
        assert_eq!((news.len(), news[0].severity, news[0].seq), (1, Severity::Crit, 40));
        assert!(news[0].detail.starts_with("cpu was 97, not < 90"), "{}", news[0].detail);

        for (text, answer_now, left) in [("drop 2", "there is no such law", 1), ("drop 1", "repeals it", 0)] {
            key(&mut m, KeyCode::Char(':'));
            type_line(&mut m, text);
            assert_eq!(answer(&m).1, answer_now);
            key(&mut m, KeyCode::Enter);
            key(&mut m, KeyCode::Esc);
            assert_eq!(m.laws.list().len(), left, "{text}");
        }
    }

    #[test]
    fn a_digit_walks_back_through_the_breaks_of_a_law() {
        let mut m = model(SourceKind::Live);
        m.laws.add(Law::parse("cpu < 50").unwrap(), &m.history);
        m.laws.add(Law::parse("mem < 50").unwrap(), &m.history);
        for i in 0..60 {
            m.update(sample(if i % 20 >= 17 { 95.0 } else { 20.0 }, vec![]));
        }
        let mut visits = Vec::new();
        for _ in 0..4 {
            key(&mut m, KeyCode::Char('1'));
            visits.push(m.cursor);
        }
        assert_eq!(visits, [Some(57), Some(37), Some(17), Some(57)]);
        let kept = m.history.capacity() as u64;
        for _ in 0..kept - 60 + 38 {
            m.update(sample(20.0, vec![]));
        }
        assert_eq!(m.history.first_seq(), 38);
        let mut visits = Vec::new();
        for _ in 0..3 {
            key(&mut m, KeyCode::Char('1'));
            visits.push(m.cursor);
        }
        assert_eq!(visits, [Some(37), Some(17), Some(57)], "seen or forgotten, a break can be visited");
        for _ in 0..400 {
            m.update(sample(20.0, vec![]));
        }
        // By now not every sample is kept whole, but the busiest ones are.
        let mut visits = Vec::new();
        for _ in 0..3 {
            key(&mut m, KeyCode::Char('1'));
            visits.push(m.cursor.unwrap());
        }
        visits.sort_unstable();
        assert!(visits.iter().zip([17..20, 37..40, 57..60]).all(|(seq, broken)| broken.contains(seq)), "{visits:?}");
        assert_eq!(m.shown().unwrap().cpu.total, 95.0);
        key(&mut m, KeyCode::Char('2'));
        assert!(m.flash.as_ref().unwrap().text.contains("law 2 has not been broken"));
        key(&mut m, KeyCode::Char('3'));
        assert!(m.flash.as_ref().unwrap().text.contains("no law 3"));
    }
}
