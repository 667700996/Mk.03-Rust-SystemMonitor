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

pub mod atlas;
pub mod beats;
pub mod cause;
pub mod chapters;
pub mod constellation;
pub mod customs;
pub mod events;
pub mod experiment;
pub mod history;
pub mod laws;
pub mod lull;
pub mod outlook;
pub mod overlook;
mod pace;
pub mod procs;
pub mod reference;
pub mod story;
pub mod surprise;
pub mod without;

use atlas::Atlas;
use beats::Clockwork;
use chapters::Book;
use customs::{Customs, Ledger};
use events::{EventLog, Severity};
use experiment::{Experiment, Hold, SLOWEST, State, Subject, usual};
use history::History;
use laws::{Laws, Watched};
use lull::{Lull, News};
use omni_collect::hold::HoldError;
use omni_collect::signal::{Outcome, Termination};
use omni_collect::{HostInfo, ProcessKey, RecordingStats, Snapshot, SourceKind};
use omni_core::forecast::{Band, HORIZON};
use omni_core::law::Law;
use omni_core::{P2Quantile, Pcg32};
use outlook::Outlook;
use overlook::{Expected, Fold, Overlook, Reading, Tide};
use procs::{ProcessView, SortKey};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use reference::Reference;
use std::collections::HashMap;
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;
use std::time::Duration;
use story::{Breaking, Proof};
use surprise::Surprise;
use without::{Causes, Program, Without};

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

/// Samples between two searches for unwritten laws, while they are on display: so many, or a sixtieth of the past.
const LOOK_AGAIN: u64 = 60;
/// Pieces of time that the past is divided into for the map, at most.
const PIECES: usize = 1_024;

/// What the keyboard is currently talking to.
#[derive(Clone, Debug, PartialEq)]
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

/// What stands beside the process table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The selected process.
    Inspector,
    /// How the programs differ from the reference.
    Versus,
    /// What would be different without a program.
    Without,
    /// The experiment that is being made, or the last one.
    Experiment,
    /// The chapters and what comes back in them.
    Chapters,
    /// The laws that the machine keeps without being told.
    Customs,
    /// The job that is done in the lulls.
    Lull,
    /// The shortest stretch that shows why a law was broken.
    Proof,
}

/// A law while it is being written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LawPrompt {
    /// The text so far.
    pub text: String,
    /// What it would mean, or what is wrong with it.
    pub answer: String,
    /// How it was read, where that takes parentheses to say.
    pub reading: Option<String>,
    /// Whether it can be laid down as it stands.
    pub ready: bool,
    /// What it would take to break it.
    pub breaking: Option<Breaking>,
    /// The numbers it holds readings against, with the names of those.
    pub limits: Vec<(String, f64)>,
    /// The samples that would have broken it.
    pub broken: Vec<Range<u64>>,
    /// The first sample it was tried on, once there is a law to be tried.
    pub since: Option<u64>,
}

/// How a machine is looked at: how many cores it has, and how many milliseconds pass between two samples.
#[derive(Clone, Copy, Debug)]
struct Looks {
    cores: usize,
    pace: u64,
}

impl LawPrompt {
    /// Says what would break the law and what its numbers are.
    fn dwell_on(&mut self, law: &Law, looks: Looks) {
        self.breaking = Some(story::imagine(law, looks.cores, looks.pace));
        self.limits = limits(law).map(|(signal, limit)| (signal.to_owned(), limit)).collect();
        // Whoever leaves the number to omni gets one that nothing has broken.
        self.broken.clear();
    }

    /// Tries the text on the past.
    fn consider(&mut self, history: &History, laws: &Laws, customs: Option<&Customs>, looks: Looks) {
        self.ready = false;
        self.reading = None;
        self.breaking = None;
        // Half a law says nothing new about the numbers in it.
        if self.text.trim().is_empty() {
            (self.limits, self.broken, self.since) = Default::default();
        }
        self.answer = if let Some(which) = repealed(&self.text, laws) {
            self.ready = !which.is_empty();
            if which.is_empty() { "there is no such law" } else { "repeals it" }.to_owned()
        } else if let Some(which) = adopted(&self.text, laws, customs) {
            self.ready = !which.is_empty();
            match (which.as_slice(), customs) {
                ([], None) => "u shows the laws there are to keep".to_owned(),
                ([], _) => "there is no such unwritten law, or it is in force already".to_owned(),
                ([one], _) => {
                    let like = laws.list().iter().find(|w| w.law().resembles(one));
                    let like = like.map_or(String::new(), |w| format!(", much like law {}", w.number()));
                    format!("lays down {}{like}", one.text())
                }
                (all, Some(customs)) if all.len() < customs.list.len() => {
                    format!("lays down the {} that are not in force", all.len())
                }
                (all, _) => format!("lays down all {}", all.len()),
            }
        } else if self.text.contains('?') {
            let past =
                (history.first_seq()..=history.latest_seq().unwrap_or(0)).filter_map(|seq| history.snapshot(seq));
            match laws::fill(&self.text, past.map(|s| &**s)) {
                Ok(law) => {
                    self.ready = true;
                    self.dwell_on(&law, looks);
                    self.since = Some(history.first_seq());
                    self.reading = Some(law.text().to_owned());
                    let count = history.latest_seq().map_or(0, |last| last + 1 - history.first_seq());
                    format!("the tightest that the last {count} samples have kept:")
                }
                Err(e) => e,
            }
        } else {
            match laws::read(&self.text) {
                Ok(law) => {
                    self.ready = true;
                    self.dwell_on(&law, looks);
                    let whole = law.to_string();
                    self.reading = whole.contains('(').then_some(whole);
                    let past = laws::watch(law, history);
                    self.broken = broken_by(&past).collect();
                    self.since = Some(past.since());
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

/// The numbers that a law holds readings against, with the names of those.
fn limits(law: &Law) -> impl Iterator<Item = (&str, f64)> {
    let finite = law.limits().into_iter().filter(|(_, limit)| limit.is_finite());
    finite.map(|(signal, limit)| (&*law.signals()[signal], limit))
}

/// The samples that broke a law, as far as the breaks are remembered.
fn broken_by(law: &Watched) -> impl Iterator<Item = Range<u64>> + '_ {
    law.breaks().iter().map(|found| found.seq..found.seq + found.samples)
}

/// The program that was kept paused at sample `seq`.
fn paused_by(held: &[(RangeInclusive<u64>, Arc<str>)], seq: u64) -> Option<&Arc<str>> {
    let after = held.partition_point(|(samples, _)| *samples.start() <= seq);
    held[..after].last().filter(|(samples, _)| samples.contains(&seq)).map(|(_, name)| name)
}

/// "drop 2" and "drop all" repeal laws, which are none if there is no such law.
fn repealed(text: &str, laws: &Laws) -> Option<Vec<usize>> {
    let which = text.trim().strip_prefix("drop ")?.trim();
    let numbers = laws.list().iter().map(Watched::number);
    if which == "all" {
        return Some(numbers.collect());
    }
    let n: usize = which.parse().ok()?;
    Some(numbers.filter(|number| *number == n).collect())
}

/// "keep 2" and "keep all" lay down laws that the machine has kept unasked, unless they are in force. For all of them,
/// one with other numbers in it will do.
fn adopted(text: &str, laws: &Laws, customs: Option<&Customs>) -> Option<Vec<Law>> {
    let which = text.trim().strip_prefix("keep ")?.trim();
    let list = customs.map_or(&[][..], |customs| &customs.list);
    let picked = match which.parse::<usize>() {
        Ok(n) => n.checked_sub(1).and_then(|i| list.get(i)).map_or(&[][..], std::slice::from_ref),
        Err(_) if which == "all" => list,
        Err(_) => return None,
    };
    let all = which == "all";
    let same = |a: &Law, b: &Law| if all { a.resembles(b) } else { a.text() == b.text() };
    let known = |law: &Law| laws.list().iter().any(|w| same(w.law(), law));
    Some(picked.iter().map(|c| &c.law).filter(|law| !known(law)).cloned().collect())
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
    /// What became of the job that is done in the lulls, and when, in milliseconds since the Unix epoch.
    Job(News, u64),
    /// The user clicked a process row.
    SelectRow(usize),
    /// The user clicked a program on the map.
    SelectSummit(usize),
    /// The user clicked one of the hidden clocks.
    SelectClock(usize),
    /// The user clicked a moment, in seconds since the first one that is remembered.
    Moment(f64),
    /// The user scrolled the process table.
    Scroll(isize),
    /// The user clicked a chart at this sequence number.
    Seek(u64),
    /// The user scrolled a chart by this many dots.
    Step(i64),
    /// The user dragged the land: by so many radians round, and up.
    Orbit(f64, f64),
    /// So many seconds have passed since the last picture, and something is still moving.
    Frame(f64),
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
    /// Median frame time, estimated with P².
    pub p50: P2Quantile,
    /// 99th-percentile frame time, estimated with P².
    pub p99: P2Quantile,
}

impl Perf {
    fn push(&mut self, d: Duration) {
        self.frames += 1;
        let us = d.as_secs_f64() * 1e6;
        self.p50.push(us);
        self.p99.push(us);
    }
}

impl Default for Perf {
    fn default() -> Self {
        Self { frames: 0, p50: P2Quantile::new(0.5), p99: P2Quantile::new(0.99) }
    }
}

/// Startup options that shape the model.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools)] // every one is a switch of its own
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
    /// What cannot be read of the recording that is being replayed.
    pub damage: Option<String>,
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
    /// A program to do without from the start.
    pub without: Option<String>,
    /// How many programs an omni that was killed had left stopped, and this one has let go.
    pub released: usize,
    /// Decides which half of a pair comes first in experiments.
    pub coin: u64,
    /// A job to be done in the lulls of the machine.
    pub lull: Option<Lull>,
    /// Begin with the past as land.
    pub overlook: bool,
    /// Begin with the hidden clocks.
    pub beats: bool,
    /// Where the sea around it stands: at the number of this law.
    pub sea: Option<usize>,
    /// Nothing moves on the screen but what has happened.
    pub still: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(1),
            history: 600,
            theme: 0,
            theme_count: 1,
            recording_to: None,
            damage: None,
            tree: false,
            sort: SortKey::Cpu,
            forecast: true,
            ahead: 0,
            reference: None,
            laws: Vec::new(),
            zoom: 0,
            attempt: None,
            without: None,
            released: 0,
            coin: 0,
            lull: None,
            overlook: false,
            beats: false,
            sea: None,
            still: false,
        }
    }
}

/// The whole application state.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // each is about something else
pub struct Model {
    /// What it is called among others. Then it is only watched: nothing is done to it from here.
    pub name: Option<Arc<str>>,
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
    /// How surprising every moment was.
    pub surprise: Surprise,
    /// What the machine has been doing, chapter by chapter.
    pub book: Book,
    /// The past in columns, and the laws that were last found in it.
    ledger: Ledger,
    customs: Option<Customs>,
    /// How many of them come after all the others in the list, because it was turned.
    customs_from: usize,
    /// The map of the programs, as it was last drawn, whether it is on display, and who is selected on it.
    atlas: Option<Atlas>,
    mapped: bool,
    summit: Option<Arc<str>>,
    /// The past as land, while that is on display.
    overlook: Option<Overlook>,
    /// The land as it was when it was put away.
    land: Option<Overlook>,
    /// The hidden clocks, while they are on display.
    clockwork: Option<Clockwork>,
    /// Samples of the past are coming in, more of them than anybody could look at.
    busy: bool,
    still: bool,
    /// Keyboard focus.
    pub mode: Mode,
    /// Time-travel cursor (a sequence number); `None` follows live data.
    pub cursor: Option<u64>,
    /// Charts show `2^zoom` samples a dot.
    pub zoom: u32,
    /// The newest sample the charts show: it stands still while paused.
    edge: u64,
    /// Forecasts, unless they are switched off or hidden.
    pub outlook: Option<Outlook>,
    /// Those that are hidden. They go on, so that they can be shown as they were issued.
    hidden: Option<Outlook>,
    /// The recording a replay is compared with.
    pub reference: Option<Arc<Reference>>,
    /// The laws in force.
    pub laws: Laws,
    /// The experiment that is being made, or the last one.
    pub experiment: Option<Experiment>,
    /// The job that is done in the lulls of the machine.
    pub lull: Option<Lull>,
    /// Why a law was broken, once that was asked.
    pub proof: Option<Proof>,
    /// The same past without one program, if that is asked for.
    pub without: Option<Without>,
    /// What experiments have shown programs to cause.
    learned: HashMap<Arc<str>, Causes>,
    attempt: Option<String>,
    released: usize,
    coin: Pcg32,
    /// The panels that were called up beside the table, the last one on top, and whether they may cover it where
    /// there is no room beside it: not if they were only there from the start.
    sides: Vec<(Side, bool)>,
    /// The samples taken while an experiment kept a program paused, and which one.
    held: Vec<(RangeInclusive<u64>, Arc<str>)>,
    /// What was known of a program before the last experiment with it.
    unlearn: Option<(Arc<str>, Option<Causes>)>,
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
        if let Some(damage) = &config.damage {
            events.push(0, 0, Severity::Warn, "Recording damaged", damage.clone());
        }
        let procs = ProcessView::new(config.tree, config.sort);
        let history = History::new(config.history);
        let mut laws = Laws::default();
        config.laws.iter().for_each(|law| laws.add(law.clone(), &history));
        let without = config.without.as_deref().map(|name| Program::new(name.into(), None));
        let mut model = Self {
            without: without.map(|program| Without::new(program, &history, laws.list())),
            learned: HashMap::new(),
            laws,
            book: Book::new(host.observer_pid),
            ledger: Ledger::new(host.observer_pid),
            customs: None,
            customs_from: 0,
            overlook: config.overlook.then(|| Overlook::new(config.still)),
            land: None,
            clockwork: config.beats.then(|| Clockwork::new(config.still)),
            busy: false,
            still: config.still,
            atlas: None,
            mapped: false,
            summit: None,
            name: None,
            host,
            source,
            interval: config.interval,
            outlook: config.forecast.then(|| Outlook::new(&history)),
            ahead: config.ahead.min(HORIZON as u16),
            hidden: None,
            sides: [
                config.reference.is_some().then_some((Side::Versus, false)),
                config.without.is_some().then_some((Side::Without, true)),
                config.lull.is_some().then_some((Side::Lull, true)),
            ]
            .into_iter()
            .flatten()
            .collect(),
            held: Vec::new(),
            unlearn: None,
            reference: config.reference.clone(),
            surprise: Surprise::new(history.capacity()),
            history,
            procs,
            events,
            mode: Mode::Normal,
            cursor: None,
            zoom: config.zoom,
            edge: 0,
            experiment: None,
            lull: config.lull.clone(),
            proof: None,
            attempt: config.attempt.clone(),
            released: config.released,
            coin: Pcg32::new(config.coin, 0xC014),
            theme: config.theme,
            theme_count: config.theme_count.max(1),
            flash: None,
            perf: Perf::default(),
            recording: None,
            recording_to: config.recording_to.clone(),
            finished: false,
        };
        if let Some(number) = config.sea {
            model.raise(number);
        }
        model
    }

    /// Lets the sea stand at the number of a law, and the land be of the reading that this is about.
    fn raise(&mut self, number: usize) {
        let about =
            |reading: Reading| Some((reading, self.tides(reading).into_iter().find(|tide| tide.law == Some(number))?));
        match [Reading::Cpu, Reading::Memory].into_iter().find_map(about) {
            Some((reading, tide)) => {
                self.overlook.iter_mut().for_each(|overlook| {
                    overlook.reading = reading;
                    overlook.kept = Some(tide.clone());
                });
            }
            None => self.flash(Severity::Warn, format!("there is no law {number} with a number for CPU or memory")),
        }
    }

    /// Whether there is nothing that Esc would put away.
    fn at_rest(&self) -> bool {
        self.mode == Mode::Normal
            && !self.paused()
            && self.ahead() == 0
            && !self.mapped
            && self.sides.is_empty()
            && self.procs.query().is_empty()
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

    /// The panel beside the table.
    #[must_use]
    pub fn side(&self) -> Side {
        self.sides.last().map_or(Side::Inspector, |(side, _)| *side)
    }

    /// Whether that panel may cover the table where there is no room for both: not while you look for a process.
    #[must_use]
    pub fn side_covers(&self) -> bool {
        let looking = self.mode == Mode::Search || !self.procs.query().is_empty();
        self.sides.last().is_some_and(|(_, covers)| *covers) && !looking
    }

    /// Lays `side` on top of the others.
    pub fn call_up(&mut self, side: Side) {
        self.mapped = false;
        self.put_away(side);
        self.sides.push((side, true));
    }

    fn put_away(&mut self, side: Side) {
        self.sides.retain(|(s, _)| *s != side);
    }

    /// The map of the programs, while it is on display.
    #[must_use]
    pub fn atlas(&self) -> Option<&Atlas> {
        self.atlas.as_ref().filter(|_| self.mapped)
    }

    /// The program that is selected on it.
    #[must_use]
    pub fn summit(&self) -> Option<usize> {
        self.atlas()?.find(self.summit.as_ref()?)
    }

    /// Unfolds the map, with whoever is selected in the table selected on it, if it is there.
    pub fn unfold(&mut self) {
        if self.ahead() > 0 {
            self.seek(None);
        }
        let key = self.procs.selected();
        let name = key.and_then(|key| Some(Arc::clone(&self.shown()?.processes.iter().find(|p| p.key() == key)?.name)));
        self.summit = name.or(self.summit.take());
        self.mapped = true;
        self.survey();
    }

    fn survey(&mut self) {
        self.atlas = Some(Atlas::survey(&self.ledger, PIECES, self.atlas.as_ref()));
        // Whoever was selected may have dropped out of those that work the most. The table is not asked to follow:
        // nobody chose that.
        if self.summit().is_none() {
            self.summit = self.name_on_map(0);
        }
    }

    fn name_on_map(&self, i: usize) -> Option<Arc<str>> {
        Some(Arc::clone(&self.atlas()?.summits.get(i)?.name))
    }

    /// The largest process of a program at the moment on display.
    fn largest(&self, name: &str) -> Option<ProcessKey> {
        let all = self.shown()?.processes.iter().filter(|p| *p.name == *name);
        all.max_by(|a, b| a.cpu.total_cmp(&b.cpu)).map(omni_collect::ProcessSample::key)
    }

    /// Selects a program on the map, and in the table the largest of its processes, if it has any there.
    fn climb(&mut self, i: usize) {
        let Some(name) = self.name_on_map(i) else { return };
        if let Some(key) = self.largest(&name) {
            self.procs.select(key);
            self.rebuild_rows();
        }
        self.summit = Some(name);
    }

    /// Leaves the map for the table, to do something with the program that is selected on the map. Without a process at
    /// the moment on display there is nothing to be done with, and nobody else is taken for it.
    fn descend(&mut self) -> bool {
        let Some(name) = self.summit().and_then(|i| self.name_on_map(i)) else {
            self.mapped = false;
            return true;
        };
        let Some(key) = self.largest(&name) else {
            self.flash(Severity::Info, format!("{name} is not running at this moment"));
            return false;
        };
        self.mapped = false;
        self.procs.select(key);
        self.rebuild_rows();
        if self.procs.selected() != Some(key) {
            // A search hides it.
            self.procs.set_query(String::new());
            self.procs.select(key);
            self.rebuild_rows();
        }
        true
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
        if let Some(last) = self.atlas().map(|a| a.summits.len().saturating_sub(1)) {
            return self.climb(self.summit().map_or(0, |i| i.saturating_add_signed(delta).min(last)));
        }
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
            None if self.hidden.is_some() => {
                self.flash(Severity::Info, "similar moments come with the forecast — press f");
            }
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

    /// Why there can be no experiment now, if there is a reason.
    fn ready(&self) -> Result<(), String> {
        if self.name.is_some() {
            return Err("other machines are only watched, not experimented on".into());
        }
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
        Ok(())
    }

    /// The process that an experiment would be about, or why there can be none now.
    fn subject(&self) -> Result<Subject, String> {
        self.ready()?;
        let (Some(key), Some(shot)) = (self.procs.selected(), self.shown()) else {
            return Err("select a process first".into());
        };
        // Who is paused with it could not keep its time.
        if self.lull.as_ref().is_some_and(|lull| without::family(shot, [key]).iter().any(|k| lull.family().contains(k)))
        {
            return Err("that is the job of --lull, which is paused already whenever others need the machine".into());
        }
        Subject::choose(shot, key, self.host.observer_pid)
    }

    fn begin_experiment(&mut self, subject: Subject) -> Option<Effect> {
        if let Err(why) = self.ready() {
            self.flash(Severity::Warn, why);
            return None;
        }
        let (seq, shot) = (self.history.latest_seq()?, Arc::clone(self.history.latest()?));
        // Whatever the last experiment has stirred up is not usual.
        let first = self.experiment.as_ref().map_or(0, |e| e.span().1 + 5);
        let usual = usual(subject.key, first, seq, |seq| self.history.snapshot(seq).map(|shot| &**shot));
        self.note(Severity::Info, "Experiment begun", format!("what does {} cause?", subject.name));
        let (experiment, hold) = Experiment::begin(subject, seq, &shot, self.interval, usual, &mut self.coin);
        self.experiment = Some(experiment);
        self.unlearn = None;
        self.call_up(Side::Experiment);
        hold.map(Effect::Hold)
    }

    /// Tells how the experiment ended, if `hold` is what it left behind.
    fn conclude(&mut self, hold: Option<Hold>) -> Option<Effect> {
        let name = self.experiment.as_ref().map(|e| Arc::clone(&e.subject().name))?;
        match self.experiment.as_ref()?.state() {
            State::Running => {}
            State::Done(found) => {
                let (verdict, causes) = (found.verdict(), Causes::of(found));
                self.note(Severity::Info, "Experiment made", format!("{name} {verdict}"));
                let before = match causes {
                    Some(causes) => self.learned.insert(Arc::clone(&name), causes),
                    None => self.learned.remove(&name),
                };
                self.unlearn = Some((Arc::clone(&name), before));
                if self.without.as_ref().is_some_and(|w| w.program().name == name) {
                    self.think_away(&name);
                }
            }
            State::Ended(why) => {
                let mut why = why.clone();
                // The last pause went wrong after all, so what was found is void.
                if let Some((name, before)) = self.unlearn.take() {
                    why.push_str("; what it found is void");
                    match before {
                        Some(causes) => self.learned.insert(Arc::clone(&name), causes),
                        None => self.learned.remove(&name),
                    };
                    if self.without.as_ref().is_some_and(|w| w.program().name == name) {
                        self.think_away(&name);
                    }
                }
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
        self.move_edge();
        self.look_over();
        self.listen();
        effect
    }

    /// Keeps the hidden clocks at the moment on display.
    fn listen(&mut self) {
        let ahead = self.ahead() as f64 * self.history.pace_ms().unwrap_or(1_000) as f64 / 1_000.0;
        let shown = self.shown_seq();
        let live = !self.paused() && !self.finished;
        if let (Some(works), Some(shown), false) = (&mut self.clockwork, shown, self.busy) {
            works.follow(&self.ledger, shown, ahead, live);
        }
    }

    /// As long as many samples come at once, and nobody looks, nobody listens for hidden clocks either.
    pub fn hurry(&mut self, busy: bool) {
        self.busy = busy;
        self.listen();
    }

    /// Keeps the land as things are: the samples there have been and, once somebody walks beyond them, those that are
    /// expected; and the water where the law puts it that is being written, or that was chosen.
    fn look_over(&mut self) {
        let Some(overlook) = &self.overlook else { return };
        let ahead = if self.ahead() > 0 { self.expected(overlook.reading) } else { Vec::new() };
        let written = match &self.mode {
            Mode::Law(prompt) => prompt.limits.iter().find(|(name, _)| overlook.reading.is_called(name)),
            _ => None,
        };
        let tide = match written {
            Some(&(_, limit)) => Some(Tide { limit, law: None }),
            None => overlook.kept.clone().filter(|tide| self.tides(overlook.reading).contains(tide)),
        };
        let Some(overlook) = &mut self.overlook else { return };
        overlook.follow(&self.history, &ahead);
        // Without land there is nothing yet that it could be as high as.
        if overlook.tide != tide && overlook.field().is_some() {
            overlook.flood(tide);
        }
    }

    /// The band that a reading is expected to be in some samples from now, if it is one that is foretold.
    #[must_use]
    pub fn foretold(&self, reading: Reading, samples: usize) -> Option<&Band> {
        let issued = self.outlook.as_ref()?.at(self.history.latest_seq()?)?;
        match reading {
            Reading::Cpu => issued.cpu.as_ref(),
            Reading::Memory => issued.mem.as_ref(),
            Reading::Network => None,
        }?
        .at(samples)
    }

    /// What the forecast says about a reading, sample by sample, if it says anything about that.
    fn expected(&self, reading: Reading) -> Vec<Expected> {
        let percent = |hundredths: u16| f64::from(hundredths) / 100.0;
        let bands = (1..=HORIZON).map_while(|samples| self.foretold(reading, samples));
        let expect = |band: &Band| Expected {
            value: percent(band.median),
            sure: 1.0 - percent(band.outer.1 - band.outer.0) / 100.0,
        };
        bands.map(expect).collect()
    }

    /// The numbers that the laws in force hold a reading against, in the order of the laws.
    fn tides(&self, reading: Reading) -> Vec<Tide> {
        let of = |watched: &Watched| {
            let limits = limits(watched.law()).filter(|(signal, _)| reading.is_called(signal));
            limits.map(|(_, limit)| Tide { limit, law: Some(watched.number()) }).collect::<Vec<_>>()
        };
        self.laws.list().iter().flat_map(of).collect()
    }

    /// The samples that broke the law the water stands for, or else the one that is being written, or else any in force.
    #[must_use]
    pub fn broken(&self) -> Vec<Range<u64>> {
        let one = self.overlook.as_ref().and_then(|overlook| overlook.tide.as_ref()?.law);
        if let Mode::Law(prompt) = &self.mode {
            if one.is_none() && prompt.since.is_some() {
                return prompt.broken.clone();
            }
        }
        let laws = self.laws.list().iter().filter(|law| one.is_none_or(|number| law.number() == number));
        laws.flat_map(broken_by).collect()
    }

    /// Shows this sample, or the newest and all that follow.
    fn visit(&mut self, seq: Option<u64>) {
        self.seek(seq);
        // Unlike whoever scrubs there, a visitor stays at the newest sample, too.
        self.cursor = self.cursor.or_else(|| self.history.clamp_seq(seq?));
        self.move_edge();
    }

    fn move_edge(&mut self) {
        self.edge = match self.cursor {
            None => self.history.latest_seq().unwrap_or(0),
            Some(cursor) => self.edge.max(cursor),
        };
    }

    fn apply(&mut self, msg: Msg) -> Option<Effect> {
        match msg {
            Msg::Key(key) => self.on_key(key),
            Msg::Sample { snapshot, recording } => {
                let snapshot: Arc<Snapshot> = Arc::from(snapshot);
                let seq = self.history.push(Arc::clone(&snapshot));
                if let Some(outlook) = self.outlook.as_mut().or(self.hidden.as_mut()) {
                    outlook.observe(seq, &self.history);
                }
                let news = self.events.events().total_pushed();
                self.events.observe(seq, &snapshot);
                if let Some((severity, title, detail)) = self.surprise.observe(&snapshot) {
                    self.events.push(seq, snapshot.timestamp_ms, severity, title, detail);
                }
                if let Some((severity, title, detail)) = self.book.observe(&snapshot) {
                    self.events.push(seq, snapshot.timestamp_ms, severity, title, detail);
                }
                self.ledger.observe(&snapshot);
                if let Some(lull) = &mut self.lull {
                    lull.observe(seq, &snapshot, self.interval);
                }
                // Nobody changes the numbers under the hands of somebody who is typing one.
                let pause = LOOK_AGAIN.max(self.ledger.len() as u64 / LOOK_AGAIN);
                let due = self.ledger.seen() % pause == 0 && !matches!(self.mode, Mode::Law(_));
                if due && self.side() == Side::Customs {
                    self.customs = Some(self.ledger.mine());
                }
                // As long as there is no map yet, whoever waits for it sees how far it is.
                // And while time stands still, so does the land.
                let early = self.atlas().is_some_and(|a| a.samples < a.needed());
                if self.mapped && !self.paused() && (due || early) {
                    self.survey();
                }
                if let Some(without) = &mut self.without {
                    without.take(&snapshot);
                }
                // What happens during a pause is omni's own doing.
                if let Some(e) = self.experiment.as_ref().filter(|e| e.is_pausing()) {
                    let name = &e.subject().name;
                    self.events.excuse(news, name);
                    match self.held.last_mut().filter(|(samples, _)| samples.end() + 1 == seq) {
                        Some((samples, _)) => *samples = *samples.start()..=seq,
                        None => self.held.push((seq..=seq, Arc::clone(name))),
                    }
                }
                for (i, found) in self.laws.observe(&snapshot) {
                    let watched = &self.laws.list()[i];
                    let detail = format!("{} · {}", watched.explain(&found.worst), watched.law().text());
                    let (title, load) = (format!("Law {} broken", watched.number()), watched.blames_load(&found));
                    let held = |samples: [u64; 2]| samples.into_iter().find_map(|at| paused_by(&self.held, at));
                    let pause = held(watched.samples_behind(&found)).cloned();
                    self.events.push(seq, snapshot.timestamp_ms, Severity::Crit, title, detail);
                    if let Some(name) = pause {
                        self.events.excuse(self.events.events().total_pushed() - 1, &name);
                        self.laws.excuse(i, |b| b.seq == found.seq, |at| paused_by(&self.held, at).is_some());
                    } else if load {
                        self.events.share_cause();
                    }
                }
                if let n @ 1.. = std::mem::take(&mut self.released) {
                    let detail = format!("{n} still stopped from an experiment whose omni was killed");
                    self.note(Severity::Warn, "Programs let go", detail);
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
                self.perf.push(d);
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
            Msg::Job(news, now_ms) => {
                self.hear(news, now_ms);
                None
            }
            Msg::SelectRow(i) => {
                if let Some(s) = self.shown().cloned() {
                    self.procs.select_index(i, &s);
                }
                None
            }
            Msg::SelectSummit(i) => {
                self.climb(i);
                None
            }
            Msg::SelectClock(i) => {
                if let Some(works) = &mut self.clockwork {
                    works.pick(i as isize - works.picked as isize);
                }
                None
            }
            Msg::Moment(secs) => {
                self.seek(self.ledger.sample_at(secs));
                if self.ahead() == HORIZON {
                    self.flash(Severity::Info, "as far ahead as the forecast reaches");
                }
                None
            }
            Msg::Scroll(delta) => {
                let away = if delta > 0 { 1.1 } else { 1.0 / 1.1 };
                match (&mut self.clockwork, &mut self.overlook) {
                    (Some(works), _) => works.send(0.0, 0.0, away),
                    (_, Some(overlook)) => overlook.send(0.0, 0.0, away),
                    _ => self.move_selection(delta),
                }
                None
            }
            Msg::Orbit(turn, lift) => {
                if let Some(works) = &mut self.clockwork {
                    works.send(turn, lift, 1.0);
                } else if let Some(overlook) = &mut self.overlook {
                    overlook.send(turn, lift, 1.0);
                }
                None
            }
            Msg::Frame(secs) => {
                if let Some(overlook) = &mut self.overlook {
                    overlook.pass(secs);
                }
                if let Some(works) = &mut self.clockwork {
                    works.pass(secs, &self.ledger);
                }
                None
            }
            Msg::Seek(seq) => {
                let (latest, zoom) = (self.history.latest_seq().unwrap_or(0), self.scale());
                // A dot of many samples leads to its busiest one. The last dot of a paused chart may have grown since.
                // On the land there are no dots.
                let whole = zoom > 0 && self.overlook.is_none() && seq < latest && seq >> zoom != self.edge >> zoom;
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

    /// Lets the experiment have a new sample, or asks about the one that the command line is for.
    fn experiment_on(&mut self, seq: u64, shot: &Snapshot) -> Option<Effect> {
        if let Some(experiment) = self.experiment.as_mut().filter(|e| e.is_running()) {
            let hold = experiment.observe(seq, shot, self.interval);
            return if experiment.is_running() { hold.map(Effect::Hold) } else { self.conclude(hold) };
        }
        if self.mode != Mode::Normal {
            return None;
        }
        let text = self.attempt.take()?;
        if let Err(why) = self.ready() {
            self.flash(Severity::Info, format!("the experiment waits: {why}"));
            self.attempt = Some(text);
            return None;
        }
        let Some(key) = Subject::find(shot, &text) else {
            // A number is somebody's now or nobody's: whoever gets it later is a stranger.
            if text.parse::<u32>().is_ok() {
                self.flash(Severity::Warn, format!("no experiment: there is no process {text}"));
            } else {
                self.flash(Severity::Info, format!("the experiment waits for {text}"));
                self.attempt = Some(text);
            }
            return None;
        };
        match Subject::choose(shot, key, self.host.observer_pid) {
            Ok(subject) => {
                self.procs.select(key);
                self.procs.rebuild(shot);
                self.mode = Mode::Try(subject);
            }
            Err(why) => self.flash(Severity::Warn, why),
        }
        None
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
                // While it was read, the past went on. Only what was read is laid down.
                if prompt.text.contains('?') {
                    let read = prompt.reading.clone();
                    prompt.consider(&self.history, &self.laws, self.customs(), self.looks());
                    if prompt.reading != read {
                        prompt.answer.insert_str(0, if prompt.ready { "just moved: " } else { "" });
                        self.mode = Mode::Law(prompt);
                        return;
                    }
                }
                self.mode = Mode::Normal;
                if let Some(which) = repealed(&prompt.text, &self.laws) {
                    which.into_iter().for_each(|n| drop(self.laws.remove(n)));
                } else if let Some(which) = adopted(&prompt.text, &self.laws, self.customs()) {
                    which.into_iter().for_each(|law| self.lay_down(law));
                } else {
                    // With a blank, what was read is what the past has made of it.
                    let text = prompt.reading.as_ref().filter(|_| prompt.text.contains('?')).unwrap_or(&prompt.text);
                    if let Ok(law) = laws::read(text) {
                        self.lay_down(law);
                    }
                }
                self.without = self.without.take().map(|w| w.judge(&self.history, self.laws.list()));
                return;
            }
            _ => {
                if !edit_line(&mut prompt.text, key) {
                    return;
                }
            }
        }
        prompt.consider(&self.history, &self.laws, self.customs(), self.looks());
        self.mode = Mode::Law(prompt);
    }

    fn looks(&self) -> Looks {
        Looks { cores: self.host.logical_cores as usize, pace: self.interval.as_millis() as u64 }
    }

    /// Shows why a law was broken: the break at the shown moment, or else the last one before it.
    fn ask_why(&mut self) {
        let shown = self.shown_seq().unwrap_or(0);
        let broken = self.laws.list().iter().flat_map(|w| w.breaks().iter().map(move |b| (w, b)));
        let Some((law, b)) = broken.filter(|(_, b)| b.seq <= shown).max_by_key(|(_, b)| b.seq + b.samples) else {
            let none =
                if self.laws.list().is_empty() { "no laws yet — press : to write one" } else { "no law was broken" };
            let text = if self.paused() { format!("{none} up to here") } else { none.to_owned() };
            return self.flash(Severity::Info, text);
        };
        match story::prove(law.law(), law.number(), &self.history, b.seq, b.samples) {
            Ok(proof) => {
                self.proof = Some(proof);
                self.call_up(Side::Proof);
            }
            Err(why) => self.flash(Severity::Info, why),
        }
    }

    fn lay_down(&mut self, law: Law) {
        self.laws.add(law, &self.history);
        // It has not seen the pauses there were.
        let newest = self.laws.list().len() - 1;
        self.laws.excuse(newest, |_| true, |at| paused_by(&self.held, at).is_some());
        // Where the water rose with every key of it, it stays.
        let number = self.laws.list().get(newest).map(Watched::number);
        if let Some(reading) = self.overlook.as_ref().map(|overlook| overlook.reading) {
            let tide = self.tides(reading).into_iter().find(|tide| tide.law == number);
            self.overlook.iter_mut().filter(|_| tide.is_some()).for_each(|overlook| overlook.kept.clone_from(&tide));
        }
    }

    /// The laws that the machine keeps without being told, as of the last time they were looked for.
    #[must_use]
    pub const fn customs(&self) -> Option<&Customs> {
        self.customs.as_ref()
    }

    /// How many of them the list has been turned by: it begins with the one after.
    #[must_use]
    pub const fn customs_from(&self) -> usize {
        self.customs_from
    }

    /// Shows the same past without the program `name`, and without what an experiment has shown it to cause.
    fn think_away(&mut self, name: &Arc<str>) {
        let program = Program::new(Arc::clone(name), self.learned.get(name).cloned());
        self.without = Some(Without::new(program, &self.history, self.laws.list()));
    }

    /// Without the selected program, or with every one again.
    fn toggle_without(&mut self) {
        if self.without.is_some() {
            // Out of sight it is shown first.
            if self.side() != Side::Without {
                return self.call_up(Side::Without);
            }
            self.without = None;
            return self.put_away(Side::Without);
        }
        // A program can be thought away also when it does not run: it is chosen by name on the map.
        let summit = self.summit().and_then(|i| self.name_on_map(i));
        let key = summit.as_ref().map_or_else(|| self.procs.selected(), |name| self.largest(name));
        let p = self.shown().and_then(|s| s.processes.iter().find(|p| Some(p.key()) == key));
        match p.map(|p| (Arc::clone(&p.name), p.pid)).or_else(|| Some((summit?, u32::MAX))) {
            None => self.flash(Severity::Info, "select a process first"),
            Some((name, 0 | 1)) => {
                self.flash(Severity::Info, format!("everything runs below {name}: nothing is left without it"));
            }
            Some((name, _)) => {
                self.think_away(&name);
                self.call_up(Side::Without);
            }
        }
    }

    /// Goes to where the next chapter begins, or to where this one began; if one is there already, to the one before.
    fn turn_page(&mut self, forward: bool) {
        let Some(shown) = self.shown_seq() else { return };
        // Far back only some moments are kept: the first of them that is in the chapter.
        let begins = |c: &chapters::Chapter| {
            (c.start..c.end).filter_map(|seq| self.history.clamp_seq(seq)).find(|seq| (c.start..c.end).contains(seq))
        };
        let to = if forward {
            self.book.chapters().filter_map(begins).find(|&seq| seq > shown)
        } else {
            self.book.chapters().rev().filter_map(begins).find(|&seq| seq < shown)
        };
        match to {
            Some(seq) => self.seek(Some(seq)),
            None if forward => self.seek(None),
            None => self.flash(Severity::Info, "nothing before this is remembered"),
        }
    }

    /// Goes to the last break of law `number` before the moment on display, or else to its newest. Of a break from long ago
    /// there may be no whole moment left; then it is the nearest one.
    fn visit_break(&mut self, number: usize) {
        let Some(law) = self.laws.get(number) else {
            let text = if self.laws.list().is_empty() {
                "no laws yet — press : to write one".to_owned()
            } else {
                format!("there is no law {number}")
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
            None => self.flash(Severity::Info, format!("law {number} has not been broken")),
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

    /// Passes on what became of the job, and tells it to whoever looks elsewhere.
    fn hear(&mut self, news: News, now_ms: u64) {
        let Some(lull) = &mut self.lull else { return };
        let (severity, title) = match &news {
            News::Said(_) | News::Halted(false) => {
                lull.hear(news, now_ms);
                return;
            }
            News::Began(_) => (Severity::Info, "Job begun".to_owned()),
            News::Halted(true) => (Severity::Warn, "Job is stopped: perhaps it asks something".to_owned()),
            News::Hurried => (Severity::Warn, "Job runs: no time to spare".to_owned()),
            News::Ended(0) => (Severity::Info, "Job done".to_owned()),
            News::Ended(status) => (Severity::Warn, format!("Job ended with status {status}")),
            News::Killed(signal) => (Severity::Warn, format!("Job ended by signal {signal}")),
            News::Unstoppable(why) => (Severity::Warn, format!("Job cannot be paused: {why}")),
            News::Failed(why) => (Severity::Crit, format!("Job not begun: {why}")),
        };
        lull.hear(news, now_ms);
        let name = lull.name.clone();
        self.note(severity, &title, name);
    }

    /// Puts the map away if `key` is about what lies under it. Returns whether there is something left to do for it.
    fn look_under(&mut self, key: KeyCode) -> bool {
        let side = match key {
            // If it cannot be done now, that is said, and nobody has to find the way back.
            KeyCode::Char('e') if self.ready().is_err() => return true,
            KeyCode::Delete | KeyCode::Char('x' | 'X' | 'K') if self.source != SourceKind::Live || self.paused() => {
                return true;
            }
            KeyCode::Delete | KeyCode::Char('x' | 'X' | 'K' | 'e') => return self.descend(),
            KeyCode::Char('/' | 's' | 'c' | 'm' | 'p' | 'n' | 't') => {
                self.mapped = false;
                return true;
            }
            KeyCode::Char('u' | 'U') => Side::Customs,
            KeyCode::Char('C') => Side::Chapters,
            KeyCode::Char('v') => Side::Versus,
            KeyCode::Char('E') => Side::Experiment,
            KeyCode::Char('r') if self.lull.is_some() => Side::Lull,
            KeyCode::Char('y') if self.proof.is_some() => Side::Proof,
            KeyCode::Char('w') if self.without.is_some() => Side::Without,
            _ => return true,
        };
        // The panel is there already, unseen: a second press would put it away, but this is the first.
        let there = self.side() == side;
        self.mapped = self.mapped && !there;
        !there
    }

    /// The past as land, while it is on display.
    #[must_use]
    pub fn overlook(&self) -> Option<&Overlook> {
        self.overlook.as_ref()
    }

    /// The hidden clocks, while they are on display.
    #[must_use]
    pub fn clockwork(&self) -> Option<&Clockwork> {
        self.clockwork.as_ref()
    }

    /// How long the picture stays as it is, even if nothing happens; `None` if that is for good.
    #[must_use]
    pub fn rest(&self) -> Option<Duration> {
        let land = || self.overlook().is_some_and(Overlook::moves).then_some(Duration::ZERO);
        self.clockwork.as_ref().map_or_else(land, Clockwork::rest)
    }

    /// Does what `key` means before the clocks. What is about something that lies under them puts them away, and is left
    /// to do.
    fn tend(&mut self, key: KeyCode) -> bool {
        let Some(works) = &mut self.clockwork else { return true };
        match key {
            KeyCode::Char('b') => self.clockwork = None,
            KeyCode::Esc if self.cursor.is_none() && self.ahead == 0 => self.clockwork = None,
            KeyCode::Up | KeyCode::Char('k') => works.pick(-1),
            KeyCode::Down | KeyCode::Char('j') => works.pick(1),
            KeyCode::Char('<') => works.send(-0.35, 0.0, 1.0),
            KeyCode::Char('>') => works.send(0.35, 0.0, 1.0),
            KeyCode::PageUp => works.send(0.0, 0.2, 1.0),
            KeyCode::PageDown => works.send(0.0, -0.2, 1.0),
            KeyCode::Char('+' | '=') => works.send(0.0, 0.0, 0.85),
            KeyCode::Char('-' | '_') => works.send(0.0, 0.0, 1.0 / 0.85),
            // The law that says that it goes on: to be read, changed and laid down.
            KeyCode::Enter => match works.asked().map(beats::Clock::law) {
                Some(Some(text)) => {
                    let mut prompt = LawPrompt { text, ..LawPrompt::default() };
                    prompt.consider(&self.history, &self.laws, self.customs(), self.looks());
                    self.mode = Mode::Law(prompt);
                }
                Some(None) => self.flash(Severity::Info, "no law can name what this clock was heard by"),
                None => {}
            },
            // What strikes at this pace stands behind itself on land that is folded at it.
            KeyCode::Char('o') => {
                let fold = works.asked().map(|clock| (clock.pace() / works.beats.step).round() as usize);
                self.clockwork = None;
                let mut land = self.land.take().unwrap_or_else(|| Overlook::new(self.still));
                if let Some(samples) = fold {
                    land.refold(&self.history, land.reading, Fold::Every(samples));
                }
                self.overlook = Some(land);
            }
            KeyCode::Char(' ' | 'h' | 'l' | 'H' | 'L' | 'd' | 'f' | '[' | ']' | '1'..='9' | ':' | '?' | 'T' | 'q')
            | KeyCode::F(1)
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::Esc => return true,
            _ => {
                self.clockwork = None;
                return true;
            }
        }
        false
    }

    /// Does what `key` means on the land. What is about something that lies under it leaves the land, and is left to do.
    fn wander(&mut self, key: KeyCode) -> bool {
        let Some(overlook) = &mut self.overlook else { return true };
        let (reading, fold) = (overlook.reading, overlook.field().map_or(0, |field| field.fold));
        match key {
            KeyCode::Char('o') => self.look_away(),
            KeyCode::Esc if self.cursor.is_none() && self.ahead == 0 => self.look_away(),
            KeyCode::Char('<') => overlook.send(-0.35, 0.0, 1.0),
            KeyCode::Char('>') => overlook.send(0.35, 0.0, 1.0),
            KeyCode::PageUp => overlook.send(0.0, 0.2, 1.0),
            KeyCode::PageDown => overlook.send(0.0, -0.2, 1.0),
            KeyCode::Char('+' | '=') => overlook.send(0.0, 0.0, 0.85),
            KeyCode::Char('-' | '_') => overlook.send(0.0, 0.0, 1.0 / 0.85),
            KeyCode::Char(c @ ('z' | 'Z' | '.' | ',')) => {
                let samples = match c {
                    'z' => fold * 2,
                    'Z' => fold / 2,
                    '.' => fold + fold.div_ceil(100),
                    _ => fold - fold.div_ceil(100),
                };
                overlook.refold(&self.history, reading, Fold::Every(samples));
                if samples > fold && overlook.field().is_some_and(|field| field.fold == fold) {
                    self.flash(Severity::Info, "a longer row would have nothing behind it yet");
                }
            }
            KeyCode::Char('0') => overlook.refold(&self.history, reading, Fold::Fitting),
            KeyCode::Char(c @ ('c' | 'm' | 'n')) => {
                let reading = match c {
                    'c' => Reading::Cpu,
                    'm' => Reading::Memory,
                    _ => Reading::Network,
                };
                overlook.refold(&self.history, reading, overlook.fold);
            }
            KeyCode::Char('s') => {
                let kept = overlook.kept.take();
                let tides = self.tides(reading);
                let next = kept.and_then(|kept| tides.iter().position(|tide| *tide == kept)).map_or(0, |i| i + 1);
                if tides.is_empty() {
                    self.flash(
                        Severity::Info,
                        match reading {
                            Reading::Network => "received and sent lie here as one height, and no law is about both",
                            _ => "no law has a number for this yet: write one with :",
                        },
                    );
                }
                self.overlook.iter_mut().for_each(|overlook| overlook.kept = tides.get(next).cloned());
            }
            KeyCode::Up | KeyCode::Down => {
                let latest = self.history.latest_seq().unwrap_or(0);
                let (ahead, fold) = (self.ahead() as u64, fold as u64);
                // The cursor of a source that has ended stays at its last sample.
                let from = if ahead > 0 { latest + ahead } else { self.cursor.unwrap_or(latest) };
                let to = if key == KeyCode::Up { from.saturating_sub(fold) } else { from + fold };
                self.seek(Some(to.min(latest + if ahead > 0 { HORIZON as u64 } else { 0 })));
            }
            // Moments, laws, help and themes are the same everywhere.
            KeyCode::Char(' ' | 'h' | 'l' | 'H' | 'L' | 'd' | 'f' | '[' | ']' | '1'..='9' | ':' | '?' | 'T' | 'q')
            | KeyCode::F(1)
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::Esc => return true,
            _ => {
                self.look_away();
                return true;
            }
        }
        false
    }

    /// Puts the land away as it is. Whoever returns to it finds it so.
    fn look_away(&mut self) {
        self.land = self.overlook.take();
    }

    fn on_normal_key(&mut self, key: KeyEvent) -> Option<Effect> {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if !self.tend(key.code) || !self.wander(key.code) || (self.mapped && !self.look_under(key.code)) {
            return None;
        }
        match key.code {
            KeyCode::Char('q') => return Some(Effect::Quit),
            KeyCode::Char('o') => {
                self.overlook = self.land.take().or_else(|| Some(Overlook::new(self.still)));
            }
            KeyCode::Char('b') => self.clockwork = Some(Clockwork::new(self.still)),
            KeyCode::Char('a') if self.mapped => self.mapped = false,
            KeyCode::Char('a') => self.unfold(),
            KeyCode::Esc => {
                if self.paused() || self.ahead() > 0 {
                    self.seek(None);
                } else if self.mapped {
                    self.mapped = false;
                } else if !self.procs.query().is_empty() {
                    self.procs.set_query(String::new());
                    self.rebuild_rows();
                } else if !(self.experimenting() && self.side() == Side::Experiment) {
                    self.sides.pop();
                }
            }
            KeyCode::Char('?') | KeyCode::F(1) => self.mode = Mode::Help,
            KeyCode::Char(':') => {
                let mut prompt = LawPrompt::default();
                prompt.consider(&self.history, &self.laws, self.customs(), self.looks());
                self.mode = Mode::Law(prompt);
            }
            KeyCode::Char('r') if self.lull.is_none() => {
                self.flash(Severity::Info, "no job — omni --lull 20m --within 2h -- COMMAND does one in the lulls");
            }
            KeyCode::Char('y') if self.side() == Side::Proof => self.put_away(Side::Proof),
            KeyCode::Char('y') => self.ask_why(),
            KeyCode::Char('r') if self.side() == Side::Lull => self.put_away(Side::Lull),
            KeyCode::Char('r') => self.call_up(Side::Lull),
            KeyCode::Char('u') if self.side() == Side::Customs => self.put_away(Side::Customs),
            KeyCode::Char('u') => {
                if self.ahead() > 0 {
                    self.seek(None);
                }
                self.customs = Some(self.ledger.mine());
                self.customs_from = 0;
                self.call_up(Side::Customs);
            }
            // The list of them is turned by one, so that all come by where there is no room for all.
            KeyCode::Char('U') if self.side() == Side::Customs => {
                let count = self.customs().map_or(0, |customs| customs.list.len());
                self.customs_from = (self.customs_from + 1) % count.max(1);
            }
            KeyCode::Char(n @ '1'..='9') => self.visit_break(n as usize - '0' as usize),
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
                std::mem::swap(&mut self.outlook, &mut self.hidden);
                if self.outlook.is_none() && self.hidden.is_none() {
                    self.outlook = Some(Outlook::new(&self.history));
                }
                self.ahead = 0;
                self.flash(Severity::Info, if self.outlook.is_some() { "forecast on" } else { "forecast off" });
            }
            KeyCode::Char('z') => self.set_zoom(self.zoom + 1),
            KeyCode::Char('Z') => self.set_zoom(self.zoom.saturating_sub(1)),
            KeyCode::Char('0') => self.set_zoom(0),
            KeyCode::Char('d') => self.visit_twin(),
            KeyCode::Char('v') if self.reference.is_some() => {
                if self.side() == Side::Versus {
                    self.put_away(Side::Versus);
                } else {
                    self.call_up(Side::Versus);
                }
            }
            KeyCode::Char('v') => self.flash(Severity::Info, "nothing to compare with — see --against"),
            KeyCode::Left | KeyCode::Char('h') => self.step_cursor(if shift { -10 } else { -1 }),
            KeyCode::Right | KeyCode::Char('l') => self.step_cursor(if shift { 10 } else { 1 }),
            KeyCode::Char('H') => self.step_cursor(-10),
            KeyCode::Char('L') => self.step_cursor(10),
            KeyCode::Home => self.seek(Some(0)),
            KeyCode::End => self.seek(None),
            KeyCode::Char('+' | '=') => return self.adjust_interval(true),
            KeyCode::Char('-' | '_') => return self.adjust_interval(false),
            KeyCode::Char('w') => self.toggle_without(),
            KeyCode::Char('C') => {
                if self.ahead() > 0 {
                    // The future has none yet.
                    self.seek(None);
                    self.call_up(Side::Chapters);
                } else if self.side() == Side::Chapters {
                    self.put_away(Side::Chapters);
                } else {
                    self.call_up(Side::Chapters);
                }
            }
            KeyCode::Char('[') => self.turn_page(false),
            KeyCode::Char(']') => self.turn_page(true),
            KeyCode::Char('e') => match self.subject() {
                Ok(subject) => self.mode = Mode::Try(subject),
                Err(why) => self.flash(Severity::Warn, why),
            },
            KeyCode::Char('E') => match self.side() {
                Side::Experiment if self.experimenting() => {
                    let hold = self.experiment.as_mut()?.end("you ended it".to_owned());
                    return self.conclude(hold);
                }
                Side::Experiment => self.put_away(Side::Experiment),
                _ if self.experiment.is_some() => self.call_up(Side::Experiment),
                _ => self.flash(Severity::Info, "no experiment yet — e makes one with the selected process"),
            },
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
    use omni_collect::Source;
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

    /// The demo after so many samples, and where the next ones come from.
    fn fed(samples: usize) -> (Model, omni_collect::SyntheticSource) {
        let mut source = omni_collect::SyntheticSource::new(42);
        let mut m = Model::new(source.host().clone(), source.kind(), &Config { theme_count: 4, ..Config::default() });
        for _ in 0..samples {
            m.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
        }
        (m, source)
    }

    fn selected_pid(m: &Model) -> Option<u32> {
        m.procs.selected().map(|k| k.pid)
    }

    #[test]
    fn the_map_opens_and_closes_and_leads_to_the_table() {
        let mut m = fed(300).0;
        let table = m.procs.selected();
        key(&mut m, KeyCode::Char('a'));
        assert!(m.atlas().is_some() && m.summit().is_some());
        assert_eq!(m.procs.selected(), table, "the map begins with who was selected");
        // Up and down go through the programs, and take the table along.
        key(&mut m, KeyCode::Char('G'));
        assert_eq!(m.summit(), Some(m.atlas().unwrap().summits.len() - 1));
        key(&mut m, KeyCode::Char('g'));
        let first = m.procs.selected();
        key(&mut m, KeyCode::Down);
        key(&mut m, KeyCode::Down);
        assert_eq!(m.summit(), Some(2));
        let name = Arc::clone(&m.atlas().unwrap().summits[2].name);
        let is = |p: &ProcessSample| p.name == name && Some(p.key()) == m.procs.selected();
        assert!(m.shown().unwrap().processes.iter().any(is) && m.procs.selected() != first);
        // First out of the past, then off the screen.
        key(&mut m, KeyCode::Left);
        assert!(m.paused() && m.atlas().is_some());
        key(&mut m, KeyCode::Esc);
        assert!(!m.paused() && m.atlas().is_some());
        key(&mut m, KeyCode::Esc);
        assert!(m.atlas().is_none() && m.summit().is_none());
        // Whoever speaks of the table, or calls up a panel beside it, wants to see that.
        for c in ['a', '/', 's', 'e', 'u', 'C', 'w'] {
            m.mode = Mode::Normal;
            m.mapped = false;
            key(&mut m, KeyCode::Char('a'));
            assert!(m.atlas().is_some(), "{c}");
            key(&mut m, KeyCode::Char(c));
            assert!(m.atlas().is_none(), "{c}");
        }
        // There is no map of the future.
        m.mode = Mode::Normal;
        key(&mut m, KeyCode::Right);
        assert!(m.ahead() > 0);
        key(&mut m, KeyCode::Char('a'));
        assert!(m.ahead() == 0 && m.atlas().is_some());
    }

    /// Four samples in which cc, the largest of the programs, ends, and a long enough past for a map.
    fn on_the_map() -> Model {
        let mut m = model(SourceKind::Live);
        for t in 0..200u16 {
            let on = |every: u16| f32::from(u8::from(t % every < every / 2)) * 50.0;
            let mut all = vec![proc(5, "editor", on(7)), proc(6, "postgres", 5.0 + on(11)), proc(8, "idle", 0.0)];
            if t < 190 {
                all.push(proc(7, "cc", 30.0 + on(9)));
            }
            m.update(sample(10.0, all));
        }
        m
    }

    #[test]
    fn what_is_done_on_the_map_is_done_to_who_is_selected_there() {
        let choose = |m: &mut Model, name: &str| {
            let i = m.atlas().unwrap().find(name).unwrap();
            m.update(Msg::SelectSummit(i));
        };
        // One that has ended can be thought away, and nobody is taken for it.
        let mut m = on_the_map();
        key(&mut m, KeyCode::Char('a'));
        choose(&mut m, "cc");
        for c in ['e', 'x'] {
            assert_eq!(key(&mut m, KeyCode::Char(c)), None);
            assert!(m.mode == Mode::Normal && m.atlas().is_some(), "{c}: {:?}", m.mode);
            assert_eq!(m.flash.as_ref().unwrap().text, "cc is not running at this moment");
        }
        key(&mut m, KeyCode::Char('w'));
        assert_eq!(&*m.without.as_ref().unwrap().program().name, "cc");
        assert!(m.atlas().is_none() && m.side() == Side::Without);
        // What cannot be done changes nothing.
        let mut m = fed(300).0;
        m.procs.set_query("rust".into());
        m.rebuild_rows();
        key(&mut m, KeyCode::Char('a'));
        key(&mut m, KeyCode::Char('x'));
        assert!(m.atlas().is_some() && m.procs.query() == "rust" && m.flash.is_some());
        key(&mut m, KeyCode::Char(' '));
        key(&mut m, KeyCode::Char('e'));
        assert!(m.atlas().is_some() && m.procs.query() == "rust", "no experiment while paused");
        // A search hides the one that is selected on the map, but not from it.
        let mut m = on_the_map();
        m.procs.set_query("edit".into());
        m.rebuild_rows();
        key(&mut m, KeyCode::Char('a'));
        choose(&mut m, "postgres");
        key(&mut m, KeyCode::Char('x'));
        assert!(matches!(&m.mode, Mode::Confirm(target) if &*target.name == "postgres"), "{:?}", m.mode);
        assert_eq!(selected_pid(&m), Some(6), "and what is asked about can be seen");
    }

    #[test]
    fn nobody_experiments_on_the_job_or_on_whoever_began_it() {
        let mut m = on_the_map();
        let errand = lull::Errand { takes_ms: 60_000, within_ms: 600_000, whole: false };
        m.lull = Some(Lull::new(errand, lull::Habits::new(&errand), Some("cc".into())));
        let key_of = |m: &Model, pid: u32| m.shown().unwrap().processes.iter().find(|p| p.pid == pid).unwrap().key();
        let job = key_of(&m, 5);
        m.update(Msg::Job(News::Began(job), 0));
        for (pid, able) in [(5, false), (6, true)] {
            m.procs.select(key_of(&m, pid));
            m.rebuild_rows();
            key(&mut m, KeyCode::Char('e'));
            assert_eq!(matches!(m.mode, Mode::Try(_)), able, "{pid}");
            assert_eq!(m.flash.as_ref().is_some_and(|f| f.text.contains("--lull")), !able);
            key(&mut m, KeyCode::Esc);
            m.flash = None;
        }
        // It is said when the job had to run without being asked.
        m.update(Msg::Job(News::Hurried, 0));
        assert!(m.lull.as_ref().unwrap().pilot.running);
        assert_eq!(&*m.events.events().latest().unwrap().title, "Job runs: no time to spare");
    }

    #[test]
    fn looking_at_the_map_changes_nothing_in_the_table() {
        let mut m = on_the_map();
        m.procs.select(m.shown().unwrap().processes.iter().find(|p| p.pid == 8).unwrap().key());
        m.rebuild_rows();
        key(&mut m, KeyCode::Char('a'));
        assert_eq!((m.summit(), selected_pid(&m)), (Some(0), Some(8)), "idle is not on the map");
        key(&mut m, KeyCode::Char('a'));
        assert_eq!(selected_pid(&m), Some(8));
    }

    #[test]
    fn a_panel_under_the_map_is_shown_and_not_put_away_unseen() {
        for (c, side) in [('u', Side::Customs), ('C', Side::Chapters), ('w', Side::Without)] {
            let mut m = fed(300).0;
            key(&mut m, KeyCode::Char(c));
            assert_eq!(m.side(), side);
            key(&mut m, KeyCode::Char('a'));
            key(&mut m, KeyCode::Char(c));
            assert!(m.atlas().is_none() && m.side() == side, "{c}");
            assert!(c != 'w' || m.without.is_some());
            key(&mut m, KeyCode::Char(c));
            assert_ne!(m.side(), side, "{c}: the second time it is meant");
        }
    }

    #[test]
    fn the_land_stands_still_while_time_does() {
        let (mut m, mut source) = fed(300);
        key(&mut m, KeyCode::Char('a'));
        key(&mut m, KeyCode::Char(' '));
        for _ in 0..90 {
            m.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
        }
        assert_eq!(m.atlas().unwrap().samples, 300);
        // What somebody did is told up to the moment on display.
        assert_eq!(
            (m.atlas().unwrap().past(0, Some(299)).len(), m.atlas().unwrap().past(0, Some(99)).len()),
            (300, 100)
        );
    }

    #[test]
    fn an_open_map_is_surveyed_again_and_a_closed_one_is_not() {
        let (mut m, mut source) = fed(100);
        let mut feed = |m: &mut Model, n: usize| {
            for _ in 0..n {
                m.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
            }
        };
        key(&mut m, KeyCode::Char('a'));
        assert_eq!((m.atlas().unwrap().samples, m.summit()), (100, None), "too early for a map");
        feed(&mut m, 7);
        assert_eq!(m.atlas().unwrap().samples, 107, "whoever waits sees it coming");
        feed(&mut m, 13);
        assert!(m.atlas().unwrap().samples == 120 && m.summit().is_some());
        key(&mut m, KeyCode::Char('g'));
        let name = |m: &Model| Arc::clone(&m.atlas().unwrap().summits[m.summit().unwrap()].name);
        let before = name(&m);
        feed(&mut m, 60);
        assert_eq!((m.atlas().unwrap().samples, name(&m)), (180, before));
        key(&mut m, KeyCode::Char('a'));
        feed(&mut m, 60);
        assert_eq!(m.atlas.as_ref().unwrap().samples, 180);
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
    fn an_experiment_is_asked_for_made_and_told() {
        let mut m = model(SourceKind::Live);
        let shot = |m: &mut Model, b: f32| {
            let init = ProcessSample { memory: m.history.len() as u64, ..proc(1, "init", 0.0) };
            m.update(sample(10.0, vec![init, proc(2, "a", 9.0), proc(3, "b", b)]))
        };
        shot(&mut m, 5.0);
        assert_eq!(selected_pid(&m), Some(2));
        assert_eq!(key(&mut m, KeyCode::Char('e')), None);
        assert!(matches!(&m.mode, Mode::Try(subject) if &*subject.name == "a"));
        assert_eq!(key(&mut m, KeyCode::Char('?')), None, "only a yes is a yes");
        key(&mut m, KeyCode::Esc);
        assert!(m.mode == Mode::Normal && m.experiment.is_none());

        key(&mut m, KeyCode::Char('e'));
        let mut effect = key(&mut m, KeyCode::Char('y'));
        let (mut held, mut pauses) = (false, 0);
        while m.experimenting() {
            if let Some(Effect::Hold(hold)) = effect {
                assert!(hold.keys.iter().all(|k| k.pid == 2));
                held = !hold.keys.is_empty();
                pauses += usize::from(held);
                assert_eq!(m.update(Msg::Held(Ok(1))), None);
            }
            assert_eq!(key(&mut m, KeyCode::Char('+')), None, "the interval stays");
            effect = shot(&mut m, if held { 1.0 } else { 5.0 });
        }
        assert_eq!((pauses, effect), (experiment::PAIRS, Some(Effect::Hold(Hold::free()))));
        assert_eq!(m.interval, Duration::from_secs(1));
        let last = m.events.events().latest().unwrap();
        assert_eq!(
            (&*last.title, &*last.detail),
            ("Experiment made", "a uses 0.0% of a core and makes the others use 4.0%")
        );
        assert_eq!(m.side(), Side::Experiment);
        key(&mut m, KeyCode::Char('E'));
        assert!(m.side() == Side::Inspector && m.experiment.is_some());

        // Another one, given up while the program is paused or not.
        key(&mut m, KeyCode::Char('e'));
        key(&mut m, KeyCode::Enter);
        assert!(m.experimenting() && m.side() == Side::Experiment);
        key(&mut m, KeyCode::Esc);
        assert_eq!(m.side(), Side::Experiment, "what is going on is not put away");
        key(&mut m, KeyCode::Char('e'));
        assert!(m.flash.as_ref().unwrap().text.contains("one experiment at a time"));
        assert_eq!(key(&mut m, KeyCode::Char('E')), Some(Effect::Hold(Hold::free())));
        assert_eq!(&*m.events.events().latest().unwrap().title, "Experiment given up");
    }

    #[test]
    fn what_happens_in_a_pause_is_not_held_against_the_machine() {
        let mut m = model(SourceKind::Live);
        // Without a, b runs wild.
        let shot = |m: &mut Model, held: bool| {
            let init = ProcessSample { memory: m.history.len() as u64, ..proc(1, "init", 0.0) };
            let (a, b) = if held { (0.0, 99.0) } else { (9.0, 1.0) };
            let mut msg = sample(a + b, vec![init, proc(2, "a", a), proc(3, "b", b)]);
            let Msg::Sample { snapshot, .. } = &mut msg else { unreachable!() };
            snapshot.timestamp_ms = 1_000 * m.history.latest_seq().map_or(0, |seq| seq + 1);
            m.update(msg)
        };
        for _ in 0..40 {
            shot(&mut m, false);
        }
        shot(&mut m, true);
        shot(&mut m, false);
        m.laws.add(Law::parse("cpu < 50").unwrap(), &m.history);
        shot(&mut m, false);
        shot(&mut m, false);
        m.laws.add(Law::parse("cpu < 50 for next 2s").unwrap(), &m.history);
        key(&mut m, KeyCode::Char('e'));
        let mut effect = key(&mut m, KeyCode::Char('y'));
        let mut held = false;
        while m.experimenting() {
            if let Some(Effect::Hold(hold)) = effect {
                held = !hold.keys.is_empty();
                m.update(Msg::Held(Ok(1)));
            }
            effect = shot(&mut m, held);
        }
        let law = &m.laws.list()[0];
        assert!(law.times_paused() > 3, "{}", law.times_paused());
        assert_eq!(law.times_broken() - law.times_paused(), 1, "one was there before");
        let told = |e: &&events::Event| e.title.starts_with("Law 1") || e.title.starts_with("CPU surge");
        let since = m.experiment.as_ref().unwrap().span().0;
        let log: Vec<_> = m.events.events().iter().filter(told).filter(|e| e.seq >= since).collect();
        assert!(log.len() > 3 && log.iter().all(|e| e.paused.as_deref() == Some("a")), "{log:?}");
        assert!(m.events.events().iter().filter(|e| e.seq < since).all(|e| e.paused.is_none()));
        // What breaks later is the machine's again.
        shot(&mut m, false);
        shot(&mut m, true);
        assert_eq!(m.laws.list()[0].times_broken() - m.laws.list()[0].times_paused(), 2);
        assert_eq!(m.events.events().latest().unwrap().paused, None);
        // A law that looks ahead breaks before the pause that breaks it, and one that is laid down now knows no pause.
        assert_eq!(m.laws.list()[1].times_broken() - m.laws.list()[1].times_paused(), 1);
        key(&mut m, KeyCode::Char(':'));
        type_line(&mut m, "cpu < 50");
        key(&mut m, KeyCode::Enter);
        let [first, .., late] = m.laws.list() else { panic!() };
        assert_eq!((late.times_broken(), late.times_paused()), (first.times_broken(), first.times_paused()));
        // Forgotten breaks stay on the side they were on.
        let before = m.laws.list()[0].times_paused();
        for i in 0..700 {
            shot(&mut m, i % 2 == 0);
        }
        let law = &m.laws.list()[0];
        assert!(law.breaks().iter().all(|b| !b.paused) && law.times_paused() == before);
    }

    #[test]
    fn what_was_called_last_lies_on_top() {
        let mut m = model(SourceKind::Live);
        let shot = |m: &mut Model| {
            let init = ProcessSample { memory: m.history.len() as u64, ..proc(1, "init", 0.0) };
            m.update(sample(10.0, vec![init, proc(2, "a", 9.0), proc(3, "b", 1.0)]))
        };
        shot(&mut m);
        assert!(m.side() == Side::Inspector && !m.side_covers());
        key(&mut m, KeyCode::Char('w'));
        assert!(m.side() == Side::Without && m.side_covers());
        key(&mut m, KeyCode::Char('e'));
        key(&mut m, KeyCode::Char('y'));
        while m.experimenting() {
            shot(&mut m);
        }
        assert_eq!(m.side(), Side::Experiment);
        // The other one is still there, and whichever process is selected, w means its end.
        key(&mut m, KeyCode::Esc);
        assert_eq!(m.side(), Side::Without);
        key(&mut m, KeyCode::Char('/'));
        assert!(!m.side_covers(), "the table is needed");
        key(&mut m, KeyCode::Esc);
        key(&mut m, KeyCode::Down);
        key(&mut m, KeyCode::Char('w'));
        assert!(m.without.is_none() && m.side() == Side::Inspector);
        key(&mut m, KeyCode::Char('w'));
        key(&mut m, KeyCode::Esc);
        assert!(m.without.is_some() && m.side() == Side::Inspector, "put away, not undone");
        // What is out of sight comes back before it can be ended.
        key(&mut m, KeyCode::Char('w'));
        assert!(m.without.is_some() && m.side() == Side::Without);
        key(&mut m, KeyCode::Esc);
        key(&mut m, KeyCode::Char('e'));
        key(&mut m, KeyCode::Char('y'));
        key(&mut m, KeyCode::Char('w'));
        key(&mut m, KeyCode::Char('E'));
        assert!(m.experimenting() && m.side() == Side::Experiment);
        key(&mut m, KeyCode::Char('E'));
        assert!(!m.experimenting());
        key(&mut m, KeyCode::Esc);
        key(&mut m, KeyCode::Esc);
        assert_eq!(m.side(), Side::Inspector);
        key(&mut m, KeyCode::Char('E'));
        assert_eq!(m.side(), Side::Experiment);
        key(&mut m, KeyCode::Char('E'));
        assert_eq!(m.side(), Side::Inspector);
    }

    #[test]
    fn what_was_there_from_the_start_never_covers_the_table() {
        let mut m = model(SourceKind::Live);
        m.sides = vec![(Side::Versus, false)];
        m.update(sample(10.0, vec![proc(2, "a", 9.0)]));
        assert!(m.side() == Side::Versus && !m.side_covers());
        key(&mut m, KeyCode::Char('w'));
        assert!(m.side() == Side::Without && m.side_covers());
        key(&mut m, KeyCode::Char('w'));
        assert!(m.side() == Side::Versus && !m.side_covers());
    }

    #[test]
    fn what_a_failed_release_leaves_behind_is_forgotten() {
        let mut m = model(SourceKind::Live);
        let shot = |m: &mut Model, a: f32, b: f32| {
            let init = ProcessSample { memory: m.history.len() as u64, ..proc(1, "init", 0.0) };
            m.update(sample(a + b, vec![init, proc(2, "a", a), proc(3, "b", b)]))
        };
        shot(&mut m, 9.0, 5.0);
        key(&mut m, KeyCode::Char('w'));
        key(&mut m, KeyCode::Char('e'));
        let mut effect = key(&mut m, KeyCode::Char('y'));
        let mut held = false;
        while m.experimenting() {
            if let Some(Effect::Hold(hold)) = effect {
                held = !hold.keys.is_empty();
                m.update(Msg::Held(Ok(1)));
            }
            effect = if held { shot(&mut m, 0.0, 1.0) } else { shot(&mut m, 9.0, 5.0) };
        }
        assert!(m.without.as_ref().unwrap().program().knows_causes());
        m.update(Msg::Held(Err(HoldError::Expired)));
        assert!(!m.without.as_ref().unwrap().program().knows_causes() && m.learned.is_empty());
        assert!(m.events.events().latest().unwrap().detail.ends_with("what it found is void"));
    }

    #[test]
    fn a_law_keeps_its_number_for_life() {
        let mut m = model(SourceKind::Live);
        for text in ["cpu < 90", "mem < 90", "cpu < 50"] {
            m.laws.add(Law::parse(text).unwrap(), &m.history);
        }
        m.update(sample(70.0, vec![]));
        m.update(sample(10.0, vec![]));
        for (text, left) in [("drop 2", vec![1, 3]), ("drop 2", vec![1, 3])] {
            key(&mut m, KeyCode::Char(':'));
            type_line(&mut m, text);
            key(&mut m, KeyCode::Enter);
            key(&mut m, KeyCode::Esc);
            assert_eq!(m.laws.list().iter().map(Watched::number).collect::<Vec<_>>(), left);
        }
        key(&mut m, KeyCode::Char('3'));
        assert_eq!(m.cursor, Some(0));
        m.update(sample(80.0, vec![]));
        assert_eq!(m.events.events().latest().unwrap().title, "Law 3 broken");
        m.laws.add(Law::parse("mem < 80").unwrap(), &m.history);
        assert_eq!(m.laws.list()[2].number(), 4, "no number is given twice");
        // Beyond the digits it is better to have a key.
        for n in 5..=9 {
            m.laws.add(Law::parse("mem < 80").unwrap(), &m.history);
            assert_eq!(m.laws.list().last().unwrap().number(), n);
        }
        m.laws.add(Law::parse("mem < 80").unwrap(), &m.history);
        assert_eq!(m.laws.list().last().unwrap().number(), 2);
    }

    #[test]
    fn a_law_about_the_load_is_told_who_broke_it() {
        let cases = [
            ("cpu < 80", true),
            ("80 > cpu", true),
            ("mem < 80", false),
            ("temp < 90 and mem < 80", false),
            // It was idle before, and nobody is to blame for that.
            ("cpu > 95 or mem < 80", false),
        ];
        for (text, told) in cases {
            let mut m = model(SourceKind::Live);
            m.laws.add(Law::parse(text).unwrap(), &m.history);
            for i in 0..80 {
                let busy = i >= 60;
                let mut msg = sample(if busy { 95.0 } else { 5.0 }, vec![proc(2, "cc", if busy { 94.0 } else { 1.0 })]);
                let Msg::Sample { snapshot, .. } = &mut msg else { unreachable!() };
                (snapshot.memory.used, snapshot.memory.total) = (if busy { 90 } else { 10 }, 100);
                m.update(msg);
            }
            let broken = m.events.events().iter().find(|e| e.title == "Law 1 broken").unwrap();
            assert_eq!(broken.detail.contains(" · likely cc · "), told, "{}", broken.detail);
        }
    }

    #[test]
    fn a_hidden_forecast_goes_on() {
        // The history forgets what the first forecasts were made of.
        let config = Config { theme_count: 4, history: 50, ..Config::default() };
        let mut shown = Model::new(HostInfo::default(), SourceKind::Live, &config);
        let mut hidden = Model::new(HostInfo::default(), SourceKind::Live, &config);
        for i in 0..90u8 {
            if i == 40 || i == 80 {
                key(&mut hidden, KeyCode::Char('f'));
                assert_eq!(hidden.outlook.is_some(), i == 80);
            }
            for m in [&mut shown, &mut hidden] {
                m.update(sample(f32::from(i % 13), vec![]));
            }
        }
        let bands = |m: &Model, seq| format!("{:?}", m.outlook.as_ref().unwrap().at(seq));
        assert!((40..90).all(|seq| bands(&shown, seq) == bands(&hidden, seq)), "as they were issued");
    }

    #[test]
    fn what_an_experiment_shows_is_thought_away_too() {
        let mut m = model(SourceKind::Live);
        let shot = |m: &mut Model, a: f32, b: f32| {
            let init = ProcessSample { memory: m.history.len() as u64, ..proc(1, "init", 0.0) };
            m.update(sample(
                (a + b) / m.shown().map_or(1, |s| s.cpu.per_core.len()) as f32,
                vec![init, proc(2, "a", a), proc(3, "b", b)],
            ))
        };
        key(&mut m, KeyCode::Char('w'));
        assert!(m.without.is_none() && m.flash.is_some(), "there is nothing yet");
        shot(&mut m, 9.0, 5.0);
        key(&mut m, KeyCode::Char('w'));
        assert!(!m.without.as_ref().unwrap().program().knows_causes());
        key(&mut m, KeyCode::Char('e'));
        let mut effect = key(&mut m, KeyCode::Char('y'));
        let mut held = false;
        while m.experimenting() {
            if let Some(Effect::Hold(hold)) = effect {
                held = !hold.keys.is_empty();
                m.update(Msg::Held(Ok(1)));
            }
            effect = if held { shot(&mut m, 0.0, 1.0) } else { shot(&mut m, 9.0, 5.0) };
        }
        shot(&mut m, 9.0, 5.0);
        let without = m.without.as_ref().unwrap();
        assert!(without.program().knows_causes(), "it is heeded as soon as it is made");
        // Of 14 percent, 9 were its own, and 4 of the other 5 because of it.
        let cores = m.shown().unwrap().cpu.per_core.len() as f32;
        let [low, high] = without.at(m.shown_seq().unwrap()).unwrap().cpu;
        assert!((low * cores - 1.0).abs() < 0.1 && (high * cores - 1.0).abs() < 0.1, "{low} {high}");
        // A law that comes later is judged from the start.
        key(&mut m, KeyCode::Char(':'));
        "b < 3".chars().for_each(|c| drop(key(&mut m, KeyCode::Char(c))));
        key(&mut m, KeyCode::Enter);
        let answer = m.without.as_ref().unwrap().laws()[0].answer().unwrap();
        assert!(answer.samples == m.history.len() as u64 && answer.was > answer.most, "{answer:?}");
        // Init cannot be thought away, and the same key again brings everything back, once its panel is in sight.
        key(&mut m, KeyCode::Char('w'));
        assert_eq!(m.side(), Side::Without);
        key(&mut m, KeyCode::Char('w'));
        assert!(m.without.is_none());
    }

    #[test]
    fn there_is_no_experiment_where_none_can_be() {
        let refusal = |m: &mut Model| {
            assert_eq!(key(m, KeyCode::Char('e')), None);
            assert_eq!(m.mode, Mode::Normal);
            m.flash.as_ref().unwrap().text.clone()
        };
        let mut m = model(SourceKind::Replay);
        m.update(sample(10.0, vec![proc(2, "a", 9.0)]));
        assert!(refusal(&mut m).contains("past"));
        let mut m = model(SourceKind::Live);
        assert!(refusal(&mut m).contains("select"));
        m.update(sample(10.0, vec![proc(2, "a", 9.0)]));
        m.update(sample(10.0, vec![proc(2, "a", 9.0)]));
        key(&mut m, KeyCode::Left);
        assert!(refusal(&mut m).contains("resume"));
        key(&mut m, KeyCode::End);
        (0..2).for_each(|_| drop(key(&mut m, KeyCode::Char('+'))));
        assert!(refusal(&mut m).contains("every 2s"));
        key(&mut m, KeyCode::Char('-'));
        key(&mut m, KeyCode::Char('e'));
        assert!(matches!(m.mode, Mode::Try(_)));
    }

    #[test]
    fn an_experiment_asked_for_at_the_start_waits_for_its_program() {
        let config = Config { attempt: Some("late".into()), ..Config::default() };
        let mut m = Model::new(HostInfo::default(), SourceKind::Live, &config);
        m.update(sample(10.0, vec![proc(2, "a", 9.0)]));
        assert!(m.experiment.is_none() && m.flash.as_ref().unwrap().text.contains("waits for late"));
        // Not while something else is asked, and not with a pause that would take too long.
        let late_comes = |m: &mut Model| m.update(sample(10.0, vec![proc(2, "a", 9.0), proc(3, "late", 1.0)]));
        key(&mut m, KeyCode::Char('e'));
        assert_eq!(late_comes(&mut m), None);
        assert!(matches!(&m.mode, Mode::Try(subject) if &*subject.name == "a"));
        key(&mut m, KeyCode::Esc);
        (0..2).for_each(|_| drop(key(&mut m, KeyCode::Char('+'))));
        assert_eq!(late_comes(&mut m), None);
        assert!(m.mode == Mode::Normal && m.flash.as_ref().unwrap().text.contains("every 2s"));
        key(&mut m, KeyCode::Char('-'));
        assert_eq!(late_comes(&mut m), None);
        assert!(m.experiment.is_none(), "it asks first");
        assert!(matches!(&m.mode, Mode::Try(subject) if &*subject.name == "late"));
        key(&mut m, KeyCode::Char('y'));
        assert_eq!(m.experiment.as_ref().unwrap().subject().key.pid, 3);
        assert_eq!(selected_pid(&m), Some(3));

        // While one is made there is no other.
        let begun = m.experiment.clone().unwrap().span();
        let shot = Arc::clone(m.shown().unwrap());
        m.mode = Mode::Try(Subject::choose(&shot, Subject::find(&shot, "a").unwrap(), None).unwrap());
        assert_eq!(key(&mut m, KeyCode::Char('y')), None);
        assert_eq!(m.experiment.as_ref().unwrap().subject().key.pid, 3);
        assert_eq!(m.experiment.as_ref().unwrap().span(), begun);
    }

    #[test]
    fn a_number_that_is_nobodys_is_not_waited_for() {
        let config = Config { attempt: Some("4321".into()), released: 2, ..Config::default() };
        let mut m = Model::new(HostInfo::default(), SourceKind::Live, &config);
        m.update(sample(10.0, vec![proc(2, "a", 9.0)]));
        assert!(m.flash.as_ref().unwrap().text.contains("no process 4321"));
        assert_eq!(&*m.events.events().latest().unwrap().title, "Programs let go");
        m.update(sample(10.0, vec![proc(2, "a", 9.0), proc(4321, "stranger", 1.0)]));
        assert!(m.mode == Mode::Normal && m.experiment.is_none());
        assert_eq!(m.events.events().iter().filter(|e| &*e.title == "Programs let go").count(), 1);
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

    fn over(samples: usize) -> Model {
        let mut m = Model::new(HostInfo::default(), SourceKind::Synthetic, &Config::default());
        let mut source = omni_collect::SyntheticSource::new(3);
        for _ in 0..samples {
            let snapshot = Box::new(omni_collect::Source::sample(&mut source).unwrap());
            m.update(Msg::Sample { snapshot, recording: None });
        }
        key(&mut m, KeyCode::Char('o'));
        m
    }

    #[test]
    fn the_sea_follows_the_law_that_is_written_and_stays_with_the_one_laid_down() {
        let mut m = over(400);
        let level = |m: &Model| m.overlook().unwrap().sea.to;
        let low = m.overlook().unwrap().eye.lift.to;
        let write = |m: &mut Model, text: &str| text.chars().for_each(|c| drop(key(m, KeyCode::Char(c))));
        write(&mut m, ":cpu < 8");
        assert!((level(&m) - 0.08).abs() < 1e-12);
        let samples = |m: &Model| m.broken().into_iter().map(Iterator::count).sum::<usize>();
        let some = samples(&m);
        write(&mut m, "0");
        assert!((level(&m) - 0.8).abs() < 1e-12, "every key moves it");
        assert!(m.overlook().unwrap().eye.lift.to > low, "the eye looks into it");
        assert!(some > samples(&m) && samples(&m) > 0, "it glows where that law was broken");
        key(&mut m, KeyCode::Esc);
        assert!(level(&m) == 0.0 && m.overlook().unwrap().tide.is_none(), "nothing was laid down");
        assert_eq!((m.overlook().unwrap().eye.lift.to, m.broken().len()), (low, 0));

        for law in [":cpu < 60\n", ":mem < 70 and cpu > 5\n"] {
            law.chars().for_each(|c| drop(key(&mut m, if c == '\n' { KeyCode::Enter } else { KeyCode::Char(c) })));
        }
        let tide = |m: &Model| m.overlook().unwrap().tide.as_ref().map(|tide| (tide.limit, tide.law));
        assert_eq!(tide(&m), Some((5.0, Some(2))), "the last one laid down");
        // Every law's number in turn, and then none.
        for expected in [None, Some((60.0, Some(1))), Some((5.0, Some(2))), None] {
            key(&mut m, KeyCode::Char('s'));
            assert_eq!(tide(&m), expected);
        }
        key(&mut m, KeyCode::Char('m'));
        key(&mut m, KeyCode::Char('s'));
        assert_eq!(tide(&m), Some((70.0, Some(2))));
        key(&mut m, KeyCode::Char('c'));
        assert_eq!(tide(&m), None, "memory's number says nothing about the CPU");
        key(&mut m, KeyCode::Char('n'));
        key(&mut m, KeyCode::Char('s'));
        assert!(tide(&m).is_none() && m.flash.as_ref().unwrap().text.contains("no law is about both"));
        // A repealed law takes its water with it.
        key(&mut m, KeyCode::Char('c'));
        key(&mut m, KeyCode::Char('s'));
        assert_eq!(tide(&m), Some((60.0, Some(1))));
        write(&mut m, ":drop 1");
        key(&mut m, KeyCode::Enter);
        assert!(tide(&m).is_none() && level(&m) == 0.0);
    }

    #[test]
    fn the_sea_is_calm_while_somebody_types_and_only_heeds_what_the_land_shows() {
        let mut m = over(400);
        let write = |m: &mut Model, text: &str| text.chars().for_each(|c| drop(key(m, KeyCode::Char(c))));
        write(&mut m, ":cpu < 60");
        for c in " for 5s -> cpu < 90".chars() {
            key(&mut m, KeyCode::Char(c));
            assert_eq!(m.overlook().unwrap().sea.to, 0.6, "after {c:?}");
        }
        (0..40).for_each(|_| drop(key(&mut m, KeyCode::Backspace)));
        assert_eq!(m.overlook().unwrap().sea.to, 0.0, "nothing is written any more");
        write(&mut m, "mem < 47");
        assert_eq!(m.overlook().unwrap().sea.to, 0.0, "that is about another reading");
        key(&mut m, KeyCode::Esc);

        // However the eye stands, water that rises is motion.
        write(&mut m, ":cpu < 60");
        key(&mut m, KeyCode::Enter);
        (0..4).for_each(|_| drop(key(&mut m, KeyCode::PageUp)));
        m.update(Msg::Frame(9.0));
        assert!(!m.overlook().unwrap().moves());
        key(&mut m, KeyCode::Char('s'));
        assert!(m.overlook().unwrap().moves());
        m.update(Msg::Frame(0.1));
        let on_the_way = m.overlook().unwrap().sea.at;
        assert!(0.0 < on_the_way && on_the_way < 0.6, "{on_the_way}");
        m.update(Msg::Frame(9.0));
        assert!(!m.overlook().unwrap().moves() && m.overlook().unwrap().sea.at == 0.0);
    }

    #[test]
    fn a_law_that_is_written_glows_by_itself_even_without_a_number() {
        let mut m = over(400);
        let write = |m: &mut Model, text: &str| text.chars().for_each(|c| drop(key(m, KeyCode::Char(c))));
        write(&mut m, ":cpu < 60");
        key(&mut m, KeyCode::Enter);
        // The sea stays at it, and what glows is about that, until it is sent away.
        assert_eq!(m.overlook().unwrap().tide.as_ref().unwrap().law, Some(1));
        key(&mut m, KeyCode::Char('s'));
        let of_the_first = m.broken();
        assert!(!of_the_first.is_empty() && m.overlook().unwrap().tide.is_none());
        // Until there is a law to be judged, what is in force counts.
        write(&mut m, ":mem <");
        assert_eq!(m.broken(), of_the_first);
        write(&mut m, " cpu");
        let written = m.broken();
        assert!(!written.is_empty() && written != of_the_first, "{written:?}");
        assert!(m.overlook().unwrap().tide.is_none(), "no number, no shore");
        key(&mut m, KeyCode::Enter);
        assert_eq!(broken_by(&m.laws.list()[1]).collect::<Vec<_>>(), written, "as it is once it is in force");
        // Nothing has broken the tightest law there is.
        write(&mut m, ":cpu < 60");
        assert!(!m.broken().is_empty());
        (0..2).for_each(|_| drop(key(&mut m, KeyCode::Backspace)));
        write(&mut m, "?");
        assert_eq!(m.broken(), []);
        assert!(m.overlook().unwrap().sea.to > 0.8, "{}", m.overlook().unwrap().sea.to);
        let Mode::Law(prompt) = &m.mode else { panic!() };
        assert_eq!(prompt.since, Some(0));
    }

    #[test]
    fn the_land_waits_as_it_was_left() {
        let mut m = over(400);
        for code in ['m', '.', '>'] {
            key(&mut m, KeyCode::Char(code));
        }
        let seen = |m: &Model| {
            let land = m.overlook().unwrap();
            (land.reading, land.fold, land.eye.turn.to.to_bits())
        };
        let before = seen(&m);
        for close in [KeyCode::Char('o'), KeyCode::Esc, KeyCode::Char('t')] {
            key(&mut m, close);
            assert!(m.overlook().is_none(), "{close:?}");
            key(&mut m, KeyCode::Char('o'));
            assert_eq!(seen(&m), before);
        }
        // From the future one comes back to the present first, and the land stays.
        key(&mut m, KeyCode::Right);
        assert_eq!(m.ahead(), 1);
        key(&mut m, KeyCode::Esc);
        assert!(m.ahead() == 0 && m.overlook().is_some());
        key(&mut m, KeyCode::Char('f'));
        assert!(m.overlook().is_some() && m.outlook.is_none(), "the forecast goes, the land stays");
    }

    #[test]
    fn a_row_back_is_a_row_back_wherever_one_is() {
        for finished in [false, true] {
            let mut m = over(1_500);
            if finished {
                m.update(Msg::SourceFinished);
            }
            let fold = m.overlook().unwrap().field().unwrap().fold as u64;
            (0..25).for_each(|_| drop(key(&mut m, KeyCode::Right)));
            assert_eq!(m.ahead(), 25);
            key(&mut m, KeyCode::Up);
            assert_eq!((m.ahead(), m.shown_seq()), (0, Some(1_499 + 25 - fold)), "finished: {finished}");
        }
    }

    #[test]
    fn the_sea_can_stand_at_a_law_from_the_start() {
        let begin = |sea: usize| {
            let laws = ["temp < 90", "cpu < 60", "mem < 47 or cpu < 1000"].map(|law| Law::parse(law).unwrap());
            let config =
                Config { overlook: true, laws: laws.to_vec(), sea: Some(sea), still: true, ..Config::default() };
            let mut m = Model::new(HostInfo::default(), SourceKind::Synthetic, &config);
            let mut source = omni_collect::SyntheticSource::new(3);
            for _ in 0..100 {
                let snapshot = Box::new(omni_collect::Source::sample(&mut source).unwrap());
                m.update(Msg::Sample { snapshot, recording: None });
            }
            let overlook = m.overlook().unwrap();
            (overlook.reading, overlook.sea.at, m.flash.is_some())
        };
        assert_eq!(begin(2), (Reading::Cpu, 0.6, false));
        assert_eq!(begin(3), (Reading::Cpu, 1.05, false), "over the highest land there is water enough");
        assert_eq!(begin(1), (Reading::Cpu, 0.0, true), "the temperature is no land");
        assert_eq!(begin(4), (Reading::Cpu, 0.0, true));
    }

    #[test]
    fn whoever_walks_beyond_the_present_finds_land_there() {
        let mut m = over(400);
        let size = |m: &Model| m.overlook().unwrap().field().unwrap().size;
        let past = size(&m);
        key(&mut m, KeyCode::Right);
        let field = m.overlook().unwrap().field().unwrap().clone();
        assert!(m.ahead() == 1 && field.size.1 > past.1, "{:?} after {past:?}", field.size);
        let (row, column) = field.place(400).unwrap();
        // As the forecast itself has it, issued with the newest sample.
        let issued = m.outlook.as_ref().unwrap().at(399).unwrap();
        for (reading, fan) in [(Reading::Cpu, issued.cpu), (Reading::Memory, issued.mem)] {
            for samples in [1, 7, HORIZON] {
                assert_eq!(m.foretold(reading, samples), fan.unwrap().at(samples));
            }
            assert_eq!((m.foretold(reading, 0), m.foretold(reading, HORIZON + 1)), (None, None));
        }
        let median = f64::from(issued.cpu.unwrap().at(1).unwrap().median) / 1e4;
        assert!((field.heights[row * field.size.0 + column as usize] - median).abs() < 1e-12);
        // A row onwards and back again, as in the past.
        key(&mut m, KeyCode::Down);
        assert_eq!(m.ahead(), (1 + field.fold).min(HORIZON));
        key(&mut m, KeyCode::Up);
        assert!(m.ahead() == 0 || m.ahead() < HORIZON);
        m.update(Msg::Seek(399 + 30));
        assert_eq!(m.ahead(), 30);
        key(&mut m, KeyCode::Char(' '));
        assert_eq!((m.ahead(), size(&m)), (0, past));
        // About the network nothing is foretold, and none is made up.
        key(&mut m, KeyCode::Char('n'));
        key(&mut m, KeyCode::Right);
        assert_eq!((m.ahead(), size(&m).1 * size(&m).0 >= 1, m.foretold(Reading::Network, 1)), (1, true, None));
        assert_eq!(m.overlook().unwrap().field().unwrap().newest() + 1, size(&m).1);
    }

    #[test]
    fn keys_do_what_the_help_says_whatever_is_open() {
        let press = |m: &mut Model, code, modifiers| m.update(Msg::Key(KeyEvent::new(code, modifiers)));
        for open in [None, Some('?'), Some('/'), Some(':'), Some('x')] {
            let mut m = model(SourceKind::Live);
            m.update(sample(1.0, vec![proc(1, "zsh", 1.0)]));
            open.map(|c| key(&mut m, KeyCode::Char(c)));
            assert_eq!(press(&mut m, KeyCode::Char('c'), KeyModifiers::CONTROL), Some(Effect::Quit), "{open:?}");
        }
        let mut m = model(SourceKind::Live);
        key(&mut m, KeyCode::Char('?'));
        assert_eq!(key(&mut m, KeyCode::Char('q')), Some(Effect::Quit));
        let mut m = model(SourceKind::Live);
        m.update(sample(1.0, vec![proc(1, "web server", 1.0), proc(2, "web", 2.0), proc(3, "rustc", 3.0)]));
        key(&mut m, KeyCode::Char('/'));
        "web serv".chars().for_each(|c| drop(key(&mut m, KeyCode::Char(c))));
        assert_eq!(m.procs.rows().len(), 1);
        press(&mut m, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!((m.procs.query(), m.procs.rows().len()), ("web ", 2), "one word, not the line");
        key(&mut m, KeyCode::Backspace);
        key(&mut m, KeyCode::Enter);
        assert_eq!((m.procs.query(), m.procs.rows().len()), ("web", 2), "what was found stays");
        assert!(matches!(m.mode, Mode::Normal));
    }

    #[test]
    fn a_process_that_only_has_the_number_of_the_chosen_one_is_not_chosen() {
        let mut m = model(SourceKind::Live);
        m.update(sample(1.0, vec![proc(1, "a", 1.0), proc(2, "b", 9.0)]));
        assert_eq!(selected_pid(&m), Some(2));
        let old = m.procs.selected();
        let mut other = proc(2, "c", 0.5);
        other.start_time = 99;
        m.update(sample(1.0, vec![proc(1, "a", 1.0), other]));
        assert_ne!(m.procs.selected(), old);
        // Nor is anybody asked to be ended while an old moment is on display.
        key(&mut m, KeyCode::Left);
        key(&mut m, KeyCode::Char('x'));
        assert!(m.paused() && matches!(m.mode, Mode::Normal));
        // To look for something does not lead back to the present.
        key(&mut m, KeyCode::Char('/'));
        key(&mut m, KeyCode::Char('a'));
        assert!(m.paused());
    }

    #[test]
    fn what_is_said_at_the_bottom_can_be_read() {
        let mut m = model(SourceKind::Synthetic);
        key(&mut m, KeyCode::Char('x'));
        for _ in 0..7 {
            m.update(Msg::Tick);
            assert!(m.flash.is_some());
        }
        m.update(Msg::Tick);
        assert!(m.flash.is_none());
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
