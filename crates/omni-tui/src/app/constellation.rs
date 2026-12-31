//! Several machines at once: a [`Model`] for each, and what can only be seen from above them.
//!
//! Every machine is watched exactly as if it were the only one, so everything omni knows to do with one machine it
//! does with each. What is new here is what lies *between* them:
//!
//! * **one time axis.** Machines are asked in rounds, and a round is a moment for all of them;
//! * **what came first.** What is found in an answer began before that answer came, and after an earlier question left.
//!   Both of these moments are read from our own clock, so no far clock can turn an order around. If the ranges of two
//!   events do not overlap, the order is certain, and if they do, that is what is said. How far a clock is off is
//!   shown, no more ([`Clock`]);
//! * **laws about several machines**, such as `cpu@web > 80 -> cpu@db > 50 within 5s`, judged round by round.

use super::events::{Event, Severity};
use super::laws::{self, Laws, Round, read_among, watch_among};
use super::story::imagine;
use super::{Config, Effect, Flash, INTERVALS_MS, LawPrompt, Model, Msg, Perf, edit_line, fmt_interval, repealed};
use omni_collect::fleet::News;
use omni_collect::{HostInfo, Snapshot, SourceKind};
use omni_core::Ring;
use omni_core::clock::{Clock, Range};
use omni_core::fmt::Uptime;
use omni_core::law::Law;
use omni_core::pyramid::{Extent, Merge};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

/// Rounds that may be open at a time. Whoever has not answered a round when the next one begins comes too late for its
/// laws; the news of it may still be on their way for a moment.
const OPEN: usize = 2;
/// Rounds without an answer after which a machine counts as silent.
const SILENT: u64 = 3;
/// Entries of the common journal.
const JOURNAL: usize = 256;
/// Milliseconds after which nobody would look for a connection between two events.
const RELATED: i64 = 60_000;
/// Rounds of which the charts know, at least.
const TRACK: usize = 4_096;
/// Questions that are remembered: more than the samples for which a detector keeps quiet.
const QUESTIONS: usize = 64;
/// The latest time a clock can say: some thousand years from now.
const LATEST: u64 = 1 << 47;
/// Milliseconds in which a clock that is set again is no news.
const QUIET: u64 = 600_000;

/// Where a machine stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// It has not said anything yet.
    Calling,
    /// It answers, or owes only one answer.
    Here,
    /// It cannot be reached.
    Gone {
        /// Why not.
        why: String,
        /// When that was last found out, by our clock.
        at: u64,
        /// When that is tried again.
        again: u64,
    },
}

/// What a machine answered in one round.
#[derive(Clone, Copy, Debug)]
pub struct Dot {
    /// Number of the sample in the machine's own history.
    pub seq: u64,
    /// Its CPU, in percent.
    pub cpu: f32,
    /// Whether it came after the next round had begun. Then it may be from any moment up to there.
    pub late: bool,
}

/// One of the machines.
#[derive(Debug)]
pub struct Member {
    /// What it is called.
    pub name: Arc<str>,
    /// Everything about it, once it has introduced itself.
    pub model: Option<Box<Model>>,
    /// What is known of its clock.
    pub clock: Clock,
    /// Where it stands.
    pub state: State,
    /// Bytes that came over the line, and in how many answers.
    pub traffic: (u64, u64),
    /// Milliseconds between the last question and its answer.
    pub way: Option<u64>,
    /// What it answered, round by round.
    track: Ring<Option<Dot>>,
    /// The round it answered last.
    answered: Option<u64>,
    /// When it was asked for its last answers, by our clock.
    questions: Ring<u64>,
    /// When its clock was last found to have been set, by ours.
    set: Option<u64>,
}

impl Member {
    fn new(name: &str, track: usize) -> Self {
        Self {
            name: name.into(),
            model: None,
            clock: Clock::default(),
            state: State::Calling,
            traffic: (0, 0),
            way: None,
            track: Ring::with_capacity(track),
            answered: None,
            questions: Ring::with_capacity(QUESTIONS),
            set: None,
        }
    }

    /// What it answered in `round`.
    #[must_use]
    pub fn at(&self, round: u64) -> Option<Dot> {
        *self.track.get_seq(round)?
    }

    /// Its sample of `round`, if that is retained.
    #[must_use]
    pub fn shot(&self, round: u64) -> Option<&Arc<Snapshot>> {
        self.model.as_ref()?.history.snapshot(self.at(round)?.seq)
    }

    /// Its CPU in the `2^zoom` rounds of dot `index`.
    #[must_use]
    pub fn dot(&self, zoom: u32, index: u64) -> Option<Extent> {
        let rounds = index << zoom..(index + 1) << zoom;
        rounds.fold(None, |mut all, round| {
            all.merge(&self.at(round).map(|dot| Extent::from(dot.cpu)));
            all
        })
    }

    /// The last answer it gave up to `round`, and in which one.
    fn at_or_before(&self, round: u64) -> Option<(u64, Dot)> {
        (self.track.first_seq()..=round).rev().find_map(|round| Some((round, self.at(round)?)))
    }

    /// Its sample of `round` if it was there in time to say how it was in that round.
    fn in_time(&self, round: u64) -> Option<&Arc<Snapshot>> {
        self.at(round).filter(|dot| !dot.late).and_then(|_| self.shot(round))
    }

    /// The round its sample number `seq` is from.
    fn round_of(&self, seq: u64) -> Option<u64> {
        let back = self.track.iter().rev().position(|dot| dot.is_some_and(|dot| dot.seq == seq))?;
        Some(self.track.total_pushed() - 1 - back as u64)
    }
}

/// What an entry of the common journal is about.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// An entry in the journal of a machine: which one, and its number there.
    Event(usize, u64),
    /// The line to a machine: its severity, a title, and why.
    Line(usize, Severity, &'static str, String),
    /// A law about several machines was broken: its title, and what broke it.
    Law(String, String),
}

/// An entry of the common journal.
#[derive(Clone, Debug, PartialEq)]
pub struct Happening {
    /// Between which two moments it happened, by our clock. It begins with 0 if nothing is known of the time before.
    pub when: Range,
    /// Whether it surely began in that time. If not, it may have been so before, and only be noticed then.
    pub began: bool,
    /// In which round it was noticed.
    pub round: u64,
    /// What it was.
    pub what: What,
}

impl Happening {
    /// The machine it is about, if it is about one.
    #[must_use]
    pub const fn whose(&self) -> Option<usize> {
        match self.what {
            What::Event(machine, _) | What::Line(machine, ..) => Some(machine),
            What::Law(..) => None,
        }
    }
}

/// How an entry follows the one before it that was elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// So many milliseconds after machine such-and-such, at least and at most.
    After(usize, Range),
    /// So close to that of this machine that nobody can tell which was first.
    With(usize),
}

/// Everything that can happen to a [`Constellation`].
#[derive(Debug)]
pub enum Signal {
    /// A machine has something to tell.
    News(News),
    /// A key was pressed.
    Key(KeyEvent),
    /// Something for the machine that is looked at.
    Model(Msg),
    /// A round was clicked.
    Seek(u64),
    /// A chart was scrolled by so many dots.
    Step(i64),
    /// A machine was clicked.
    Choose(usize),
    /// The runtime finished a frame in this long.
    Rendered(Duration),
    /// Periodic wake-up.
    Tick,
}

/// "2.4 s", "8h 1m 3s"
fn far(ms: u64) -> String {
    if ms < 60_000 { format!("{:.1} s", ms as f64 / 1e3) } else { Uptime(ms / 1_000).to_string() }
}

/// Several machines, and what lies between them.
#[derive(Debug)]
pub struct Constellation {
    /// The machines, in the order they were named.
    pub members: Vec<Member>,
    /// The machine that is looked at closely; none is the view from above.
    pub focus: Option<usize>,
    /// The machine that a key would open.
    pub selected: usize,
    /// The round on display; `None` follows the newest.
    pub cursor: Option<u64>,
    /// The newest round the charts show: it stands still while paused.
    edge: u64,
    /// A dot of the charts is `2^zoom` rounds.
    pub zoom: u32,
    /// The laws about several machines.
    pub laws: Laws,
    /// The law that is being written.
    pub prompt: Option<LawPrompt>,
    /// Whether the keys are explained.
    pub help: bool,
    /// A transient message.
    pub flash: Option<Flash>,
    /// Time between two rounds.
    pub interval: Duration,
    /// Active theme index.
    pub theme: usize,
    /// Renderer statistics.
    pub perf: Perf,
    /// How far the clock on the wall is behind ours, in milliseconds: it may have been set back.
    behind: i64,
    /// The last moment before our clock went elsewhere, and the first one after that. How long it took nobody knows.
    shifts: VecDeque<(i64, i64)>,
    /// The machine that was opened, in which round, and what it showed then.
    entered: Option<(u64, u64)>,
    /// When every round began.
    asked: Ring<u64>,
    /// The rounds that laws wait for, the oldest first.
    open: VecDeque<Vec<Option<Arc<Snapshot>>>>,
    journal: VecDeque<Happening>,
    config: Config,
}

impl Constellation {
    /// Machines of these `names`, watched as `config` says, and `laws` about several of them.
    #[must_use]
    pub fn new<'a>(names: impl IntoIterator<Item = &'a str>, config: Config, laws: Vec<(Law, Vec<usize>)>) -> Self {
        let track = TRACK.max(config.history);
        let mut this = Self {
            members: names.into_iter().map(|name| Member::new(name, track)).collect(),
            focus: None,
            selected: 0,
            cursor: None,
            edge: 0,
            zoom: config.zoom,
            laws: Laws::default(),
            prompt: None,
            help: false,
            flash: None,
            interval: config.interval,
            theme: config.theme,
            perf: Perf::default(),
            behind: 0,
            shifts: VecDeque::new(),
            entered: None,
            asked: Ring::with_capacity(track),
            open: VecDeque::new(),
            journal: VecDeque::new(),
            config,
        };
        for (law, places) in laws {
            this.enact(law, places);
        }
        this
    }

    /// What the machines are called.
    #[must_use]
    pub fn names(&self) -> Vec<Arc<str>> {
        self.members.iter().map(|m| Arc::clone(&m.name)).collect()
    }

    /// The newest round, if there was one.
    #[must_use]
    pub fn latest(&self) -> Option<u64> {
        self.asked.total_pushed().checked_sub(1)
    }

    /// The oldest round of which everything is known, whoever answered it. The charts reach further.
    #[must_use]
    pub fn oldest(&self) -> u64 {
        self.asked.first_seq().max(self.asked.total_pushed().saturating_sub(self.config.history as u64))
    }

    /// The round on display.
    #[must_use]
    pub fn shown(&self) -> u64 {
        self.cursor.unwrap_or_else(|| self.latest().unwrap_or(0))
    }

    /// When `round` began, by our clock.
    #[must_use]
    pub fn time_of(&self, round: u64) -> Option<u64> {
        self.asked.get_seq(round).copied()
    }

    /// What the clock on the wall said at `time` by ours.
    #[must_use]
    pub fn on_the_wall(&self, time: i64) -> u64 {
        (time - self.behind).max(0) as u64
    }

    /// The last round on charts `span` rounds wide.
    #[must_use]
    pub fn edge(&self, span: usize) -> u64 {
        self.cursor.map_or(self.edge, |c| self.edge.min(c + (span as u64).saturating_sub(1)))
    }

    /// The round whose answer machine `i` shows: that of the cursor or, live, the last one it gave.
    #[must_use]
    pub fn round_of(&self, i: usize) -> Option<u64> {
        self.cursor.or(self.members[i].answered)
    }

    /// For how many rounds a machine that is there has owed an answer, if that is worth a word.
    #[must_use]
    pub fn silent(&self, i: usize) -> Option<u64> {
        let member = &self.members[i];
        let rounds = self.latest()? - member.answered?;
        (member.state == State::Here && rounds >= SILENT).then_some(rounds)
    }

    /// How many rounds have been judged.
    #[must_use]
    pub fn judged(&self) -> u64 {
        self.asked.total_pushed() - self.open.len() as u64
    }

    /// The common journal, the oldest entry first.
    #[must_use]
    pub const fn journal(&self) -> &VecDeque<Happening> {
        &self.journal
    }

    /// The machine's own words for entry `number` of its journal, unless they are forgotten.
    #[must_use]
    pub fn event(&self, machine: usize, number: u64) -> Option<&Event> {
        self.members[machine].model.as_ref()?.events.events().get_seq(number)
    }

    /// What kind of entry it is: its title up to the first number.
    fn kind(&self, what: &What) -> Option<&str> {
        let title = match what {
            What::Event(machine, number) => self.event(*machine, *number)?.title.as_str(),
            What::Line(_, _, title, _) => title,
            What::Law(..) => return None,
        };
        title.split(|c: char| c.is_ascii_digit()).next().map(str::trim)
    }

    /// How entry `i` of the journal follows the last one of its kind before it that is about another machine.
    #[must_use]
    pub fn order(&self, i: usize) -> Option<Order> {
        let this = &self.journal[i];
        let (whose, kind) = (this.whose()?, self.kind(&this.what)?);
        let near = |h: &&Happening| this.when.from - h.when.to < RELATED;
        let mut before = self.journal.range(..i).rev().take_while(near).filter_map(|h| Some((h.whose()?, h)));
        // What may have been so for longer cannot be compared.
        let comparable = |(w, h): &(usize, &Happening)| *w != whose && h.began && self.kind(&h.what) == Some(kind);
        let (other, before) = before.find(|entry| this.began && comparable(entry))?;
        // Nor can what lies on different sides of a time of which nobody knows how long it was.
        let between = |shift: &(i64, i64)| before.when.to <= shift.1 && this.when.from >= shift.0;
        if self.shifts.iter().any(between) {
            return None;
        }
        Some(if before.when.before(&this.when) {
            Order::After(other, before.when.until(&this.when))
        } else {
            Order::With(other)
        })
    }

    /// Says something for a while.
    fn flash(&mut self, severity: Severity, text: impl Into<String>) {
        self.flash = Some(Flash { text: text.into(), severity, ttl: 8 });
    }

    fn write_down(&mut self, happening: Happening) {
        // By the middle of its range, so that whatever is certainly later comes later.
        let middle = |h: &Happening| if h.when.from > 0 { h.when.from + h.when.to } else { 2 * h.when.to };
        let at = self.journal.iter().rposition(|h| middle(h) <= middle(&happening)).map_or(0, |i| i + 1);
        self.journal.insert(at, happening);
        if self.journal.len() > JOURNAL {
            self.journal.pop_front();
        }
    }

    /// Applies `signal` and returns what the runtime has to do, if anything. What is asked for is never to be done to a
    /// machine: they are only watched.
    pub fn update(&mut self, signal: Signal) -> Option<Effect> {
        let effect = self.apply(signal);
        self.edge = match self.cursor {
            None => self.latest().unwrap_or(0),
            Some(cursor) => self.edge.max(cursor),
        };
        effect
    }

    fn apply(&mut self, signal: Signal) -> Option<Effect> {
        match signal {
            Signal::News(news) => {
                self.hear(news);
                None
            }
            Signal::Key(key) => self.on_key(key),
            Signal::Model(msg) => self.pass_on(msg),
            Signal::Seek(round) => {
                self.seek(Some(round));
                None
            }
            Signal::Step(dots) => {
                self.step(dots);
                None
            }
            Signal::Choose(i) => {
                if i == self.selected {
                    self.open(i);
                } else {
                    self.selected = i.min(self.members.len() - 1);
                }
                None
            }
            Signal::Rendered(d) => {
                self.perf.push(d);
                self.pass_on(Msg::Rendered(d))
            }
            Signal::Tick => {
                if let Some(flash) = &mut self.flash {
                    flash.ttl = flash.ttl.saturating_sub(1);
                }
                self.flash = self.flash.take().filter(|flash| flash.ttl > 0);
                self.pass_on(Msg::Tick)
            }
        }
    }

    /// Lets the machine that is looked at have `msg`.
    fn pass_on(&mut self, msg: Msg) -> Option<Effect> {
        let model = self.members[self.focus?].model.as_mut()?;
        let effect = model.update(msg);
        self.theme = model.theme;
        match effect? {
            Effect::Quit => Some(Effect::Quit),
            Effect::SetInterval(interval) => Some(self.set_interval(interval)),
            // A process here may have the number of one there.
            Effect::Signal(..) | Effect::Hold(_) => None,
        }
    }

    fn set_interval(&mut self, interval: Duration) -> Effect {
        self.interval = interval;
        self.config.interval = interval;
        self.members.iter_mut().filter_map(|m| m.model.as_mut()).for_each(|model| model.interval = interval);
        Effect::SetInterval(interval)
    }

    fn hear(&mut self, news: News) {
        match news {
            News::Round { asked, wall, .. } => {
                self.behind = asked as i64 - wall as i64;
                self.asked.push(asked);
                for member in &mut self.members {
                    member.track.push(None);
                }
                self.open.push_back(vec![None; self.members.len()]);
                self.cursor = self.cursor.map(|round| round.max(self.oldest()));
                self.close_rounds();
            }
            News::Shift { by } => {
                let last = self.latest().and_then(|round| self.time_of(round)).unwrap_or(0) as i64;
                self.shifts.push_back((last, last + by.max(0)));
                if self.shifts.len() > JOURNAL {
                    self.shifts.pop_front();
                }
                // It is ours that went elsewhere, not theirs.
                self.members.iter_mut().for_each(|m| m.clock = Clock::default());
                let (far, way) = (far(by.unsigned_abs()), if by > 0 { "later" } else { "earlier" });
                self.flash(
                    Severity::Warn,
                    format!("it is {far} {way} than it should be: this machine slept, or was set"),
                );
            }
            News::Here { machine, at, host, kind } => self.greet(machine, at, *host, kind),
            News::Answer { machine, round, between, bytes, snapshot } => {
                self.take(machine, round, between, bytes, snapshot);
                self.close_rounds();
            }
            News::Gone { machine, why, at, again } => {
                let member = &mut self.members[machine];
                let before = std::mem::replace(&mut member.state, State::Gone { why: why.clone(), at, again });
                // Every further attempt that fails is no news.
                if !matches!(before, State::Gone { .. }) {
                    let title = if member.model.is_some() { "Lost" } else { "Not reached" };
                    let last = member.questions.latest().copied();
                    let when = Range { from: last.map_or(0, |t| t as i64), to: at as i64 };
                    let what = What::Line(machine, Severity::Crit, title, why);
                    let round = self.latest().unwrap_or(0);
                    self.write_down(Happening { when, began: when.from > 0, round, what });
                }
                self.close_rounds();
            }
        }
    }

    fn greet(&mut self, machine: usize, at: u64, host: HostInfo, kind: SourceKind) {
        let latest = self.latest().unwrap_or(0);
        let member = &mut self.members[machine];
        let before = std::mem::replace(&mut member.state, State::Here);
        // Somebody else may answer there now, or the same one after its clock was set.
        member.clock = Clock::default();
        match &mut member.model {
            Some(model) => {
                if model.host != host {
                    member.questions.clear();
                    model.host = host;
                }
                if let State::Gone { at: last, .. } = before {
                    let what = What::Line(machine, Severity::Info, "Back", "it answers again".to_owned());
                    let when = Range { from: last as i64, to: at as i64 };
                    self.write_down(Happening { when, began: true, round: latest, what });
                }
            }
            none => {
                let mut model = Model::new(host, kind, &self.config);
                model.name = Some(Arc::clone(&member.name));
                *none = Some(Box::new(model));
            }
        }
    }

    fn take(&mut self, machine: usize, round: u64, between: (u64, u64), bytes: u64, mut snapshot: Box<Snapshot>) {
        let member = &mut self.members[machine];
        let Some(model) = &mut member.model else { return };
        // Whatever it says the time is, it has to be one that can be reckoned with.
        snapshot.timestamp_ms = snapshot.timestamp_ms.min(LATEST);
        let stamp = snapshot.timestamp_ms;
        // It says how long it took to look around before it noted the time. So much later the question may have left.
        let looked = u64::from(snapshot.collect_us) / 1_000;
        let set = member.clock.observe((between.0 + looked).min(between.1), stamp, between.1);
        let set = set && member.set.replace(between.1).is_none_or(|last| between.1.saturating_sub(last) > QUIET);
        member.way = Some(between.1 - between.0);
        member.traffic = (member.traffic.0 + bytes, member.traffic.1 + 1);
        // What a sample tells of happened before it was here, and after an earlier one was asked for. That holds whatever
        // the other clock says; and if there was no earlier one, nobody knows how long it has been so.
        member.questions.push(between.0);
        let questions = member.questions.clone();
        let since = |back: u64| {
            let question = questions.total_pushed().checked_sub(1 + back).and_then(|n| questions.get_seq(n));
            Range { from: question.map_or(0, |t| *t as i64), to: between.1 as i64 }
        };
        let late = self.asked.get_seq(round + 1).is_some_and(|next| between.1 > *next);
        let news = model.events.events().total_pushed();
        let cpu = snapshot.cpu.total;
        model.update(Msg::Sample { snapshot, recording: None });
        let events = news..model.events.events().total_pushed();
        let Some(seq) = model.history.latest_seq() else { return };
        if let Some(dot) = member.track.get_seq_mut(round) {
            *dot = Some(Dot { seq, cpu, late });
        }
        member.answered = Some(round);
        let shot = model.history.latest().filter(|_| !late).cloned();
        let first = self.judged();
        if let Some(open) = round.checked_sub(first).and_then(|i| self.open.get_mut(i as usize)) {
            open[machine] = shot;
        }
        if set {
            let detail = "its clock and this one's went apart: one was set, or slept".to_owned();
            let what = What::Line(machine, Severity::Warn, "Clock set", detail);
            self.write_down(Happening { when: since(1), began: true, round, what });
        }
        for number in events {
            // A reading is the mean since the last sample. So what began shortly before that one is seen in this one, and
            // later still if whoever looks for it kept quiet.
            let unseen = self.event(machine, number).and_then(|event| event.unseen).map(u64::from);
            let when = since(2 + unseen.unwrap_or(0));
            let began = unseen.is_some() && when.from > 0;
            // Without that, it is only known when it was noticed.
            let when = if began { when } else { since(1) };
            self.write_down(Happening { when, began, round, what: What::Event(machine, number) });
        }
    }

    /// Judges every round that nobody will answer any more, or not in time.
    fn close_rounds(&mut self) {
        while let Some(shots) = self.open.front() {
            let round = self.judged();
            let late = self.open.len() > OPEN;
            // Who has answered a later round was not asked in this one.
            let waits = |m: &Member| m.state == State::Here && m.answered.is_none_or(|answered| answered < round);
            if !late && self.members.iter().any(waits) {
                return;
            }
            let time = self.asked.get_seq(round).copied().unwrap_or(0);
            let broken = self.laws.observe_round(time, shots);
            self.open.pop_front();
            for (i, found) in broken {
                let watched = &self.laws.list()[i];
                let title = format!("Law {} broken", watched.number());
                let detail = format!("{} · {}", watched.explain(&found.worst), watched.law().text());
                let at = Range { from: found.time as i64, to: time as i64 };
                self.write_down(Happening { when: at, began: true, round, what: What::Law(title, detail) });
            }
        }
    }

    /// The rounds that laws have been judged at and whose answers are retained: the number of the first, and all.
    fn past(&self) -> (u64, impl Iterator<Item = Round> + '_) {
        let end = self.judged();
        // As far back as all of them remember everything.
        let first = |m: &Member| m.round_of(m.model.as_ref()?.history.first_seq());
        let first = self.members.iter().filter_map(first).max().unwrap_or(0).max(self.asked.first_seq()).min(end);
        let shots = |round| self.members.iter().map(|m| m.in_time(round).cloned()).collect();
        (first, (first..end).map(move |round| (self.time_of(round).unwrap_or(0), shots(round))))
    }

    fn enact(&mut self, law: Law, places: Vec<usize>) {
        let (base, past) = self.past();
        let watched = watch_among(law, places, base, self.config.history, past);
        self.laws.enact(watched);
    }

    // ─────────────────────────────── the keyboard ──────────────────────────

    /// Looks at machine `i` closely, at the moment on display.
    fn open(&mut self, i: usize) {
        let (member, theme) = (&mut self.members[i], self.theme);
        // If it gave no answer then, the last one before it is what was known.
        let at = self.cursor.map(|round| (round, member.at_or_before(round)));
        let model = member.model.as_mut().filter(|model| model.history.latest_seq().is_some());
        let Some(model) = model.filter(|_| at.is_none_or(|(_, dot)| dot.is_some())) else {
            let when = if at.is_some() { "had not said anything by then" } else { "has not said anything yet" };
            let text = format!("{} {when}", member.name);
            return self.flash(Severity::Info, text);
        };
        model.theme = theme;
        let at = at.and_then(|(round, dot)| Some((round, dot?)));
        model.visit(at.map(|(_, (_, dot))| dot.seq));
        self.entered = at.map(|(round, (_, dot))| (round, dot.seq));
        (self.selected, self.focus) = (i, Some(i));
        if let Some((round, (then, _))) = at.filter(|(round, (then, _))| then < round) {
            let ago = far(self.time_of(round).unwrap_or(0).saturating_sub(self.time_of(then).unwrap_or(0)));
            let text = format!("no answer at that moment; this one is {ago} older");
            if let Some(model) = &mut self.members[i].model {
                model.flash = Some(Flash { text, severity: Severity::Info, ttl: 8 });
            }
        }
    }

    /// Looks at all of them again, at the moment that was on display.
    fn rise(&mut self) {
        let entered = self.entered.take();
        let Some(member) = self.focus.take().map(|i| &self.members[i]) else { return };
        let Some(seq) = member.model.as_ref().and_then(|model| model.cursor) else {
            self.cursor = None;
            return;
        };
        // Whoever has not moved is where they were. A machine by itself remembers more than all of them together.
        let round =
            entered.filter(|(_, showed)| *showed == seq).map(|(round, _)| round).or_else(|| member.round_of(seq));
        let (first, latest) = (self.oldest(), self.latest().unwrap_or(0));
        if round.is_none_or(|round| round < first) {
            self.flash(Severity::Info, "all together do not remember that moment any more; this is their oldest");
        }
        self.cursor = Some(round.unwrap_or(first).clamp(first, latest));
    }

    fn seek(&mut self, round: Option<u64>) {
        let (first, latest) = (self.oldest(), self.latest().unwrap_or(0));
        self.cursor = round.map(|round| round.clamp(first, latest)).filter(|round| *round < latest);
    }

    fn step(&mut self, dots: i64) {
        let round = self.shown().saturating_add_signed(dots << self.zoom);
        if self.latest().is_some() {
            self.seek(Some(round));
        }
    }

    fn select(&mut self, by: isize) {
        self.selected = self.selected.saturating_add_signed(by).min(self.members.len() - 1);
    }

    fn on_key(&mut self, key: KeyEvent) -> Option<Effect> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c' | 'C')) {
            return Some(Effect::Quit);
        }
        if let Some(i) = self.focus {
            return self.on_key_below(key, i);
        }
        if let Some(prompt) = self.prompt.take() {
            self.on_law_key(key, prompt);
            return None;
        }
        if std::mem::take(&mut self.help) {
            return matches!(key.code, KeyCode::Char('q')).then_some(Effect::Quit);
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('q') => return Some(Effect::Quit),
            KeyCode::Char('?') | KeyCode::F(1) => self.help = true,
            KeyCode::Esc | KeyCode::End => self.seek(None),
            KeyCode::Home => self.seek(Some(0)),
            KeyCode::Enter => self.open(self.selected),
            KeyCode::Char(n @ '1'..='9') => {
                let i = n as usize - '1' as usize;
                if i < self.members.len() {
                    self.open(i);
                }
            }
            KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => self.select(1),
            KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => self.select(-1),
            KeyCode::Char(' ') => {
                self.cursor = if self.cursor.is_some() { None } else { self.latest() };
            }
            KeyCode::Left | KeyCode::Char('h') => self.step(if shift { -10 } else { -1 }),
            KeyCode::Right | KeyCode::Char('l') => self.step(if shift { 10 } else { 1 }),
            KeyCode::Char('H') => self.step(-10),
            KeyCode::Char('L') => self.step(10),
            KeyCode::Char('z') => self.zoom = (self.zoom + 1).min(5),
            KeyCode::Char('Z') => self.zoom = self.zoom.saturating_sub(1),
            KeyCode::Char('0') => self.zoom = 0,
            KeyCode::Char('T') => self.theme = (self.theme + 1) % self.config.theme_count.max(1),
            KeyCode::Char(':') => {
                let mut prompt = LawPrompt::default();
                self.consider(&mut prompt);
                self.prompt = Some(prompt);
            }
            KeyCode::Char('+' | '=') => return self.adjust_interval(true),
            KeyCode::Char('-' | '_') => return self.adjust_interval(false),
            _ => {}
        }
        None
    }

    /// Keys while machine `i` is looked at: those that lead elsewhere, and all others are for its own view.
    fn on_key_below(&mut self, key: KeyEvent, i: usize) -> Option<Effect> {
        let count = self.members.len();
        let (typing, at_rest) =
            self.members[i].model.as_ref().map_or((false, true), |m| (m.mode != super::Mode::Normal, m.at_rest()));
        match key.code {
            KeyCode::Char('M') | KeyCode::Backspace if !typing => self.rise(),
            KeyCode::Esc if at_rest => self.rise(),
            KeyCode::Tab | KeyCode::BackTab if !typing => {
                let step = if key.code == KeyCode::Tab { 1 } else { count - 1 };
                self.rise();
                // Past those that have nothing to show.
                for n in 1..=count {
                    self.open((i + n * step) % count);
                    if self.focus.is_some() {
                        break;
                    }
                }
            }
            _ => return self.pass_on(Msg::Key(key)),
        }
        None
    }

    fn adjust_interval(&mut self, up: bool) -> Option<Effect> {
        let ms = self.interval.as_millis() as u64;
        let next = if up {
            INTERVALS_MS.iter().copied().find(|&p| p > ms)?
        } else {
            INTERVALS_MS.iter().rev().copied().find(|&p| p < ms)?
        };
        let interval = Duration::from_millis(next);
        self.flash(Severity::Info, format!("asking every {}", fmt_interval(interval)));
        Some(self.set_interval(interval))
    }

    fn on_law_key(&mut self, key: KeyEvent, mut prompt: LawPrompt) {
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Enter if prompt.text.trim().is_empty() => return,
            KeyCode::Enter if prompt.ready => {
                if let Some(which) = repealed(&prompt.text, &self.laws) {
                    which.into_iter().for_each(|n| drop(self.laws.remove(n)));
                } else if let Ok((law, places)) = read_among(&prompt.text, &self.names()) {
                    if places.is_empty() {
                        self.config.laws.push(law.clone());
                        self.members
                            .iter_mut()
                            .filter_map(|m| m.model.as_mut())
                            .for_each(|model| model.lay_down(law.clone()));
                        self.flash(Severity::Info, format!("a law for each: {}", law.text()));
                    } else {
                        self.enact(law, places);
                    }
                }
                return;
            }
            _ => {
                edit_line(&mut prompt.text, key);
            }
        }
        self.consider(&mut prompt);
        self.prompt = Some(prompt);
    }

    /// Tries a law on the past.
    fn consider(&self, prompt: &mut LawPrompt) {
        (prompt.ready, prompt.reading, prompt.breaking) = (false, None, None);
        if let Some(which) = repealed(&prompt.text, &self.laws) {
            prompt.ready = !which.is_empty();
            prompt.answer = String::from(if which.is_empty() { "there is no such law" } else { "repeals it" });
            return;
        }
        prompt.answer = match read_among(&prompt.text, &self.names()) {
            _ if prompt.text.trim().is_empty() => match self.names().as_slice() {
                [a, b, ..] => format!("for example: cpu@{a} > 80 -> cpu@{b} > 50 within 5s"),
                _ => "for example: cpu < 90".to_owned(),
            },
            Err(e) => e,
            Ok((law, places)) => {
                prompt.ready = true;
                let hosts = self.members.iter().filter_map(|m| m.model.as_ref());
                let cores = hosts.map(|model| model.host.logical_cores as usize).max().unwrap_or(1);
                prompt.breaking = Some(imagine(&law, cores, self.interval.as_millis() as u64));
                let whole = law.to_string();
                prompt.reading = whole.contains('(').then_some(whole);
                if places.is_empty() {
                    let models = self.members.iter().filter_map(|m| Some((m, m.model.as_ref()?)));
                    let broken: Vec<String> = models
                        .map(|(m, model)| (m, laws::watch(law.clone(), &model.history).times_broken()))
                        .filter(|(_, times)| *times > 0)
                        .map(|(m, times)| format!("{} {times}×", m.name))
                        .collect();
                    let past =
                        if broken.is_empty() { "kept so far".into() } else { format!("broken: {}", broken.join(", ")) };
                    format!("a law for each machine, {past}")
                } else {
                    let (base, past) = self.past();
                    let past = watch_among(law, places, base, self.config.history, past);
                    let ((tested, broken), times) = (past.score(), past.times_broken());
                    match (tested, broken) {
                        _ if !past.remarks().is_empty() => past.remarks().join("; "),
                        (0, _) => "never tested in the rounds kept".to_owned(),
                        (_, 0) => format!("held at all {tested} rounds it was tested at"),
                        _ => format!("held at {} of {tested} rounds, broken {times}×", tested - broken),
                    }
                }
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Story;
    use omni_collect::Machine;
    use proptest::prelude::*;

    /// Fictional machines, watched for so many rounds.
    fn sky(targets: &[&str], laws: &[&str], rounds: usize) -> (Constellation, Story) {
        let machines: Vec<Machine> = targets.iter().map(|t| t.parse().unwrap()).collect();
        let names: Vec<Arc<str>> = machines.iter().map(|m| m.name.as_str().into()).collect();
        let laws = laws.iter().map(|law| read_among(law, &names).unwrap()).collect();
        let config = Config { theme_count: 4, ..Config::default() };
        let mut sky = Constellation::new(names.iter().map(|n| &**n), config, laws);
        let mut story = Story::of(&machines).unwrap();
        (0..rounds).for_each(|_| story.advance(&mut sky));
        (sky, story)
    }

    fn press(sky: &mut Constellation, code: KeyCode) -> Option<Effect> {
        sky.update(Signal::Key(code.into()))
    }

    fn write(sky: &mut Constellation, text: &str) {
        press(sky, KeyCode::Char(':'));
        text.chars().for_each(|c| drop(press(sky, KeyCode::Char(c))));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// What a story is made of is known, so it can be checked what is claimed about it: an event lies in the range
        /// that is given for it, and no order is claimed that is wrong. Also if they are out of reach now and then.
        #[test]
        fn no_order_is_claimed_that_is_not_true(
            seed in 0u64..500,
            late in prop::array::uniform3(0u32..4),
            gone in prop::collection::vec((0usize..3, 0u64..180, 1u64..30), 0..6),
        ) {
            use omni_collect::fleet::Fiction;
            let mut story: Vec<Fiction> =
                late.iter().zip(0..).map(|(late, i)| Fiction::new(i, seed + i, *late)).collect();
            let mut sky = Constellation::new(["a", "b", "c"], Config::default(), Vec::new());
            let mut there = [false; 3];
            for n in 0..200 {
                let at = 1_000_000 + n * 1_000 - 10;
                for (machine, there) in there.iter_mut().enumerate() {
                    let gone = gone.iter().any(|(who, from, long)| *who == machine && (*from..from + long).contains(&n));
                    if !gone && !*there {
                        let host = Box::new(story[machine].host().clone());
                        sky.update(Signal::News(News::Here { machine, at, host, kind: SourceKind::Remote }));
                    } else if gone && *there {
                        sky.update(Signal::News(News::Gone { machine, why: "?".into(), at, again: at }));
                    }
                    *there = !gone;
                }
                let who: Vec<usize> = (0..3).filter(|i| there[*i]).collect();
                round(&mut sky, &mut story, n, &who);
            }
            // When a machine took its last sample up to a round, by our clock.
            let truth = |machine: usize, round: u64| {
                let (then, _) = sky.members[machine].at_or_before(round)?;
                Some(sky.members[machine].shot(then)?.timestamp_ms as i64 - story[machine].ahead())
            };
            let (mut certain, mut unsure) = (0, 0);
            for (i, entry) in sky.journal().iter().enumerate() {
                let What::Event(whose, _) = entry.what else { continue };
                let after = entry.round.checked_sub(1).and_then(|before| truth(whose, before));
                prop_assert!(truth(whose, entry.round).unwrap() <= entry.when.to);
                prop_assert!(entry.when.from <= after.unwrap_or(0));
                prop_assert!(entry.began || sky.order(i).is_none());
                match sky.order(i) {
                    Some(Order::After(other, by)) => {
                        certain += 1;
                        // Everything the earlier one can have been is before everything this one can have been.
                        let earlier = sky.journal().range(..i).rev().find(|h| {
                            h.whose() == Some(other) && h.when.until(&entry.when) == by
                        });
                        let (earlier, after) = (truth(other, earlier.unwrap().round).unwrap(), after.unwrap());
                        prop_assert!(earlier < after, "{earlier} and {after}");
                        prop_assert!(by.from <= after - earlier && by.from > 0);
                    }
                    Some(Order::With(_)) => unsure += 1,
                    None => {}
                }
            }
            // Those that began less than two samples apart may all be unsure; the next test wants some to be certain.
            prop_assert!(certain + unsure > 1, "{certain} certain, {unsure} not");
        }
    }

    proptest! {
        /// What is measured is a mean, and whoever looks at it is silent now and then. Still, when the work really began is
        /// known here to the millisecond, and nothing else may be claimed.
        #[test]
        fn what_is_claimed_holds_for_the_work_and_not_only_for_its_samples(
            begin in prop::array::uniform2(60_000i64..75_000),
            blip in prop::array::uniform2(prop::option::of(5i64..30)),
            ways in prop::array::uniform2((1u64..950, 0.0f64..1.0)),
        ) {
            use omni_collect::fleet::Fiction;
            let mut sky = Constellation::new(["a", "b"], Config::default(), Vec::new());
            let mut story = [0, 1].map(|i| Fiction::new(i, i, 0));
            for (machine, fiction) in story.iter().enumerate() {
                let host = Box::new(fiction.host().clone());
                sky.update(Signal::News(News::Here { machine, at: 1_000_000, host, kind: SourceKind::Remote }));
            }
            // Milliseconds of work up to a moment: a short piece some time before, and then all that follows.
            let work = |i: usize, t: i64| {
                let short = blip[i].map_or(0, |before| (t - (begin[i] - before * 1_000)).clamp(0, 900));
                short + (t - begin[i]).max(0)
            };
            let mut last = [-1_000i64; 2];
            for n in 0..90 {
                let asked = 1_000_000 + n * 1_000;
                sky.update(Signal::News(News::Round { round: n, asked, wall: asked }));
                for (machine, fiction) in story.iter_mut().enumerate() {
                    let (way, there) = ways[machine];
                    let now = n as i64 * 1_000 + (way as f64 * there) as i64;
                    let (_, mut snapshot) = fiction.answer(asked);
                    let busy = (work(machine, now) - work(machine, last[machine])) as f64 / (now - last[machine]) as f64;
                    snapshot.cpu.total = 10.0 + 85.0 * busy as f32;
                    last[machine] = now;
                    let (between, snapshot) = ((asked, asked + way), Box::new(snapshot));
                    sky.update(Signal::News(News::Answer { machine, round: n, between, bytes: 1, snapshot }));
                }
            }
            let surges = |h: &Happening| sky.kind(&h.what) == Some("CPU surge");
            for (i, entry) in sky.journal().iter().enumerate().filter(|(_, h)| surges(h)) {
                let Some(whose) = entry.whose() else { continue };
                let truth = |machine: usize, when: Range| {
                    let short = begin[machine] - blip[machine].map_or(0, |before| before * 1_000);
                    [short, begin[machine]].into_iter().find(|t| (when.from..=when.to).contains(&(t + 1_000_000)))
                };
                prop_assert!(!entry.began || truth(whose, entry.when).is_some(), "{entry:?} for {begin:?}, {blip:?}");
                if let Some(Order::After(other, by)) = sky.order(i) {
                    let before = |h: &&Happening| h.whose() == Some(other) && h.when.until(&entry.when) == by;
                    let first = truth(other, sky.journal().iter().find(before).unwrap().when).unwrap();
                    let apart = truth(whose, entry.when).unwrap() - first;
                    prop_assert!((by.from..=by.to).contains(&apart) && apart > 0, "{by:?} for {apart}");
                }
            }
        }
    }

    #[test]
    fn what_begins_seconds_apart_is_told_in_order_and_what_does_not_is_left_open() {
        let (sky, _) = sky(&["web=demo:1", "db=demo:2+7", "twin=demo:3"], &[], 150);
        let surge = |name: &str| {
            let of = |h: &Happening| match h.what {
                What::Event(m, n) => {
                    (&*sky.members[m].name == name && sky.event(m, n)?.title.starts_with("CPU surge")).then_some(())
                }
                _ => None,
            };
            sky.journal().iter().rposition(|h| of(h).is_some()).unwrap()
        };
        let Some(Order::After(first, by)) = sky.order(surge("db")) else { panic!("{:?}", sky.order(surge("db"))) };
        assert_ne!(first, 1);
        assert!(by.from >= 4_900 && by.to <= 9_500, "seven seconds, give or take two samples: {by:?}");
        // The two that run at the same time.
        let later = surge("web").max(surge("twin"));
        assert!(matches!(sky.order(later), Some(Order::With(_))), "{:?}", sky.order(later));
    }

    #[test]
    fn all_machines_travel_together_and_one_can_be_visited_on_the_way() {
        let (mut sky, mut story) = sky(&["a=demo:1", "b=demo:2+9"], &[], 100);
        (0..20).for_each(|_| drop(press(&mut sky, KeyCode::Left)));
        assert_eq!((sky.shown(), sky.cursor), (79, Some(79)));
        story.advance(&mut sky);
        assert_eq!(sky.shown(), 79, "time goes on, the moment on display does not");
        // Down to one of them, on to its twin, two steps back, and up again: always the same moment.
        press(&mut sky, KeyCode::Char('2'));
        let at = |sky: &Constellation, i: usize| sky.members[i].model.as_ref().unwrap().shown_seq();
        assert_eq!((sky.focus, at(&sky, 1)), (Some(1), Some(79)));
        press(&mut sky, KeyCode::Tab);
        assert_eq!((sky.focus, at(&sky, 0)), (Some(0), Some(79)));
        press(&mut sky, KeyCode::Left);
        press(&mut sky, KeyCode::Left);
        press(&mut sky, KeyCode::Char('M'));
        assert_eq!((sky.focus, sky.cursor), (None, Some(77)));
        press(&mut sky, KeyCode::Char(' '));
        press(&mut sky, KeyCode::Enter);
        assert_eq!(at(&sky, 0), Some(100), "back to the present, there too");
        // Esc first puts away what is on top, and only then leads up.
        for on_top in ['C', 'a'] {
            press(&mut sky, KeyCode::Char(on_top));
            press(&mut sky, KeyCode::Esc);
            assert_eq!(sky.focus, Some(0), "{on_top}");
        }
        press(&mut sky, KeyCode::Esc);
        assert_eq!(sky.focus, None);
        // What is typed is typed, wherever it would lead otherwise.
        press(&mut sky, KeyCode::Char('1'));
        press(&mut sky, KeyCode::Char('/'));
        press(&mut sky, KeyCode::Char('M'));
        press(&mut sky, KeyCode::Backspace);
        press(&mut sky, KeyCode::Tab);
        assert_eq!(sky.focus, Some(0));
    }

    #[test]
    fn nothing_is_ever_done_to_a_machine_that_is_only_watched() {
        let (mut sky, _) = sky(&["a=demo:1", "b=demo:2"], &[], 40);
        // Even one that is real.
        sky.members.iter_mut().for_each(|m| m.model.as_mut().unwrap().source = SourceKind::Remote);
        press(&mut sky, KeyCode::Enter);
        for keys in ["xy", "xK", "K", "ey", "jey", "Xy"] {
            for c in keys.chars() {
                assert_eq!(press(&mut sky, KeyCode::Char(c)), None, "{keys}");
            }
        }
        // And should a view ever ask for it, it asks in vain.
        let below = sky.members[0].model.as_mut().unwrap();
        (below.name, below.source) = (None, SourceKind::Live);
        press(&mut sky, KeyCode::Char('x'));
        assert!(matches!(sky.members[0].model.as_ref().unwrap().mode, super::super::Mode::Confirm(_)));
        assert_eq!(press(&mut sky, KeyCode::Char('y')), None);
        let model = sky.members[0].model.as_ref().unwrap();
        assert!(model.experiment.is_none() && model.mode == super::super::Mode::Normal);
        assert_eq!(press(&mut sky, KeyCode::Char('+')), Some(Effect::SetInterval(Duration::from_secs(2))));
        assert!(sky.members.iter().all(|m| m.model.as_ref().unwrap().interval == Duration::from_secs(2)));
    }

    #[test]
    fn a_law_between_machines_is_judged_round_by_round() {
        let laws = ["cpu@web > 60 -> cpu@db > 60 within 12s", "cpu@web > 60 -> cpu@db > 60 within 3s"];
        let (mut sky, _) = sky(&["web=demo:1", "db=demo:2+7"], &laws, 200);
        let [kept, broken] = [0, 1].map(|i| &sky.laws.list()[i]);
        assert!(kept.score().0 > 20 && kept.times_broken() == 0, "{:?}", kept.score());
        assert_eq!(broken.times_broken(), 3, "at the begin of every build");
        let told = sky.journal().iter().filter(|h| matches!(&h.what, What::Law(title, _) if title == "Law 2 broken"));
        assert_eq!(told.count(), 3);
        // The same law, written later, finds the same in the past.
        write(&mut sky, laws[1]);
        assert!(sky.prompt.as_ref().unwrap().answer.contains("broken 3×"), "{:?}", sky.prompt);
        press(&mut sky, KeyCode::Enter);
        assert_eq!(sky.laws.list()[2].score(), sky.laws.list()[1].score());
        write(&mut sky, "drop 3");
        press(&mut sky, KeyCode::Enter);
        assert_eq!(sky.laws.list().len(), 2);
        // One that names nobody is for everybody, those to come included.
        write(&mut sky, "cpu < 90");
        assert!(
            sky.prompt.as_ref().unwrap().answer.starts_with("a law for each machine, broken: "),
            "{:?}",
            sky.prompt
        );
        press(&mut sky, KeyCode::Enter);
        assert!(sky.members.iter().all(|m| m.model.as_ref().unwrap().laws.list().len() == 1));
        for (wrong, why) in [
            ("cpu@wbe < 90", "there is no machine called wbe: there are web, db"),
            ("cpu@web < cpu", "whose cpu? say cpu@web"),
            ("cpu@web < 5GiB", "this holds a percentage against an amount of memory"),
        ] {
            write(&mut sky, wrong);
            let prompt = sky.prompt.clone().unwrap();
            assert_eq!((prompt.answer.as_str(), prompt.ready), (why, false));
            press(&mut sky, KeyCode::Esc);
        }
    }

    /// Lets the machines answer by hand.
    fn round(sky: &mut Constellation, story: &mut [omni_collect::fleet::Fiction], round: u64, who: &[usize]) {
        let asked = 1_000_000 + round * 1_000;
        sky.update(Signal::News(News::Round { round, asked, wall: asked }));
        for &machine in who {
            let (way, snapshot) = story[machine].answer(asked);
            let (between, snapshot) = ((asked, asked + way), Box::new(snapshot));
            sky.update(Signal::News(News::Answer { machine, round, between, bytes: 100, snapshot }));
        }
    }

    #[test]
    fn who_is_silent_breaks_no_law_and_proves_none() {
        use omni_collect::fleet::Fiction;
        let names: [Arc<str>; 2] = ["a".into(), "b".into()];
        // The first is broken whenever it can be judged, and the second always kept.
        let laws = ["cpu@a > 0 -> cpu@b > 100 within 2s", "cpu@b >= 0"].map(|l| read_among(l, &names).unwrap());
        let mut sky = Constellation::new(["a", "b"], Config::default(), laws.into());
        let mut story = [Fiction::new(0, 1, 0), Fiction::new(1, 2, 0)];
        for (machine, fiction) in story.iter().enumerate() {
            let host = Box::new(fiction.host().clone());
            sky.update(Signal::News(News::Here { machine, at: 1_000_000, host, kind: SourceKind::Remote }));
        }
        (0..10).for_each(|n| round(&mut sky, &mut story, n, &[0, 1]));
        assert_eq!(sky.judged(), 10);
        let before = [0, 1].map(|i| sky.laws.list()[i].score());
        assert!(before[0].1 >= 7 && before[1] == (10, 0), "{before:?}");
        // It owes an answer: a round waits for it, but not for long.
        (10..12).for_each(|n| round(&mut sky, &mut story, n, &[0]));
        assert_eq!(sky.judged(), 10);
        round(&mut sky, &mut story, 12, &[0]);
        assert_eq!((sky.judged(), sky.silent(1)), (11, Some(3)));
        (13..40).for_each(|n| round(&mut sky, &mut story, n, &[0]));
        assert_eq!(sky.judged(), 40 - OPEN as u64);
        let after = [0, 1].map(|i| sky.laws.list()[i].score());
        assert_eq!(after[1], (10, 0), "nobody has measured it since");
        assert!(after[0].1 <= 10, "only what had its answers in time may be broken: {after:?}");
        // It is given up, and nobody waits for it any more; every further attempt is no news.
        for at in [1_039_500, 1_039_600, 1_039_700] {
            sky.update(Signal::News(News::Gone { machine: 1, why: "no answer for 20 s".into(), at, again: at + 1 }));
        }
        assert_eq!(sky.judged(), 40);
        let lines = |sky: &Constellation| {
            let title = |h: &Happening| if let What::Line(1, _, title, _) = h.what { Some(title) } else { None };
            sky.journal().iter().filter_map(title).collect::<Vec<_>>()
        };
        assert_eq!(lines(&sky), ["Lost"]);
        let lost = sky.journal().iter().find(|h| matches!(h.what, What::Line(..))).unwrap();
        assert_eq!(
            lost.when,
            Range { from: 1_009_000, to: 1_039_500 },
            "some time after it was last asked with success"
        );
        let host = Box::new(story[1].host().clone());
        sky.update(Signal::News(News::Here { machine: 1, at: 1_040_000, host, kind: SourceKind::Remote }));
        (40..45).for_each(|n| round(&mut sky, &mut story, n, &[0, 1]));
        assert_eq!((lines(&sky), sky.judged(), sky.silent(1)), (vec!["Lost", "Back"], 45, None));
        // Its past is the same, with a hole in it.
        let member = &sky.members[1];
        assert!(member.at(9).is_some() && member.at(20).is_none() && member.at(44).is_some());
        assert_eq!(member.model.as_ref().unwrap().history.len(), 15);
        assert!(member.dot(3, 2).is_none(), "nothing is known of rounds 16 to 23");
    }

    #[test]
    fn a_clock_that_is_set_is_told_once_and_whoever_comes_back_may_have_another() {
        use omni_collect::fleet::Fiction;
        let mut sky = Constellation::new(["a"], Config::default(), Vec::new());
        // The same story, told by three machines whose clocks differ by seconds.
        let mut tellers = [0, 1, 2].map(|n| Fiction::new(n, 1, 0));
        assert!((0..2).all(|i| (tellers[i].ahead() - tellers[i + 1].ahead()).abs() > 200));
        let host = Box::new(tellers[0].host().clone());
        let greeting = || News::Here { machine: 0, at: 1_060_000, host: host.clone(), kind: SourceKind::Remote };
        sky.update(Signal::News(greeting()));
        let told = |sky: &Constellation| {
            sky.journal().iter().filter(|h| matches!(h.what, What::Line(_, _, "Clock set", _))).count()
        };
        let true_ahead = |sky: &Constellation, teller: &Fiction| {
            let ahead = sky.members[0].clock.ahead().unwrap();
            ahead.from <= teller.ahead() && teller.ahead() <= ahead.to
        };
        (0..30).for_each(|n| round(&mut sky, &mut tellers[..1], n, &[0]));
        assert!(told(&sky) == 0 && true_ahead(&sky, &tellers[0]));
        (30..60).for_each(|n| round(&mut sky, &mut tellers[1..2], n, &[0]));
        assert!(told(&sky) == 1 && true_ahead(&sky, &tellers[1]));
        let entry = sky.journal().iter().find(|h| matches!(h.what, What::Line(..))).unwrap();
        assert!(entry.when.from == 1_029_000 && entry.when.width() < 1_200, "{entry:?}");
        // One that says whatever it likes is not listened to all the time, and nothing it tells of is dated by it.
        for (n, said) in (60..90).zip([0, u64::MAX].into_iter().cycle()) {
            let (_, mut snapshot) = tellers[1].answer(0);
            snapshot.timestamp_ms = said;
            let asked = 1_000_000 + n * 1_000;
            sky.update(Signal::News(News::Round { round: n, asked, wall: asked }));
            let (between, snapshot) = ((asked, asked + 9), Box::new(snapshot));
            sky.update(Signal::News(News::Answer { machine: 0, round: n, between, bytes: 1, snapshot }));
        }
        assert_eq!(told(&sky), 1);
        assert_eq!(sky.members[0].model.as_ref().unwrap().history.latest().unwrap().timestamp_ms, LATEST);
        assert!(sky.journal().iter().all(|h| h.when.to < 1_090_000));
        sky.update(Signal::News(News::Gone { machine: 0, why: String::new(), at: 1_059_900, again: 0 }));
        sky.update(Signal::News(greeting()));
        (90..120).for_each(|n| round(&mut sky, &mut tellers[2..], n, &[0]));
        assert!(told(&sky) == 1 && true_ahead(&sky, &tellers[2]));
    }

    #[test]
    fn whatever_moment_is_on_display_it_is_the_same_for_all() {
        use omni_collect::fleet::Fiction;
        let config = Config { history: 32, ..Config::default() };
        let mut sky = Constellation::new(["a", "b", "new"], config, Vec::new());
        let mut story = [0, 1, 2].map(|i| Fiction::new(i, i, 0));
        let here = |machine: usize, story: &[Fiction]| {
            let host = Box::new(story[machine].host().clone());
            Signal::News(News::Here { machine, at: 1_000_000, host, kind: SourceKind::Remote })
        };
        (0..2).for_each(|i| drop(sky.update(here(i, &story))));
        (0..90).for_each(|n| round(&mut sky, &mut story, n, if n % 5 == 0 { &[0] } else { &[0, 1] }));
        sky.update(here(2, &story));
        (90..100).for_each(|n| round(&mut sky, &mut story, n, &[0, 1, 2]));
        // As far back as everything is known, and the charts go on from there.
        press(&mut sky, KeyCode::Home);
        assert_eq!((sky.shown(), sky.oldest()), (68, 68));
        assert!(sky.members[0].shot(68).is_some() && sky.members[0].at(20).is_some());
        let at = |sky: &Constellation, i: usize| {
            let model = sky.members[i].model.as_ref().unwrap();
            sky.members[i].round_of(model.shown_seq().unwrap())
        };
        // One that gave no answer then shows the last one before, says so, and all are where they were.
        sky.update(Signal::Seek(75));
        press(&mut sky, KeyCode::Char('2'));
        assert_eq!((sky.focus, at(&sky, 1)), (Some(1), Some(74)));
        assert!(sky.members[1].model.as_ref().unwrap().flash.as_ref().unwrap().text.contains("1.0 s older"));
        press(&mut sky, KeyCode::Char('M'));
        assert_eq!(sky.shown(), 75);
        // The next one had not said anything by then, so it is passed.
        press(&mut sky, KeyCode::Char('3'));
        assert_eq!((sky.focus, sky.shown()), (None, 75));
        press(&mut sky, KeyCode::Char('2'));
        press(&mut sky, KeyCode::Tab);
        assert_eq!((sky.focus, at(&sky, 0)), (Some(0), Some(75)));
        // By itself a machine remembers what all of them together do not.
        press(&mut sky, KeyCode::Home);
        assert!(at(&sky, 0).unwrap() < 60);
        press(&mut sky, KeyCode::Char('M'));
        assert_eq!(sky.shown(), 68);
        // Time goes on, and takes the oldest moments with it.
        (100..110).for_each(|n| round(&mut sky, &mut story, n, &[0, 1, 2]));
        assert_eq!((sky.shown(), sky.cursor), (78, Some(78)));
        assert!(sky.members[0].shot(78).is_some());
        // The newest answer is a moment like any other: of one that has been silent since, and of one that has not.
        (110..113).for_each(|n| round(&mut sky, &mut story, n, &[0]));
        for (cursor, key) in [(111, '2'), (112, '1')] {
            sky.cursor = Some(cursor);
            press(&mut sky, KeyCode::Char(key));
            assert!(sky.focus.is_some() && sky.members[sky.focus.unwrap()].model.as_ref().unwrap().paused());
            press(&mut sky, KeyCode::Char('M'));
            assert_eq!(sky.cursor, Some(cursor));
        }
        // What was on display has been forgotten in the meantime, and whoever comes back is told.
        sky.cursor = Some(112);
        press(&mut sky, KeyCode::Char('1'));
        (113..160).for_each(|n| round(&mut sky, &mut story, n, &[0, 1, 2]));
        press(&mut sky, KeyCode::Char('M'));
        assert_eq!(sky.cursor, Some(sky.oldest()));
        assert!(sky.flash.as_ref().unwrap().text.contains("do not remember"));
    }

    #[test]
    fn what_comes_too_late_says_nothing_about_a_round() {
        use omni_collect::fleet::Fiction;
        let names: [Arc<str>; 2] = ["a".into(), "b".into()];
        let law = read_among("not (cpu@a > 80 and cpu@b > 80)", &names).unwrap();
        let mut sky = Constellation::new(["a", "b"], Config::default(), vec![law]);
        let mut story = [Fiction::new(0, 1, 0), Fiction::new(1, 2, 0)];
        for (machine, fiction) in story.iter().enumerate() {
            let host = Box::new(fiction.host().clone());
            sky.update(Signal::News(News::Here { machine, at: 1_000_000, host, kind: SourceKind::Remote }));
        }
        let at = |n: u64| 1_000_000 + n * 1_000;
        // The first is busy from second 100 to 102. The second, busy from 104 on, needs 4 seconds for an answer.
        let mut answer = |sky: &mut Constellation, machine: usize, round: u64, way: u64, busy: bool| {
            let (_, mut snapshot) = story[machine].answer(0);
            snapshot.cpu.total = if busy { 95.0 } else { 5.0 };
            let asked = 1_000_000 + round * 1_000;
            let (between, snapshot) = ((asked, asked + way), Box::new(snapshot));
            sky.update(Signal::News(News::Answer { machine, round, between, bytes: 1, snapshot }));
        };
        for n in 0..120 {
            if n % 4 == 0 && n > 0 {
                answer(&mut sky, 1, n - 4, 3_950, n >= 104);
            }
            sky.update(Signal::News(News::Round { round: n, asked: at(n), wall: at(n) }));
            answer(&mut sky, 0, n, 5, (100..102).contains(&n));
        }
        assert!(sky.members[1].at(100).unwrap().late && !sky.members[0].at(100).unwrap().late);
        let law = &sky.laws.list()[0];
        assert_eq!((law.times_broken(), sky.judged()), (0, 118), "they were never busy at the same time");
        // Laid down afterwards, it finds the same.
        write(&mut sky, "not (cpu@a > 80 and cpu@b > 80)");
        assert!(!sky.prompt.as_ref().unwrap().answer.contains("broken"), "{:?}", sky.prompt);
        // A little too late is too late as well.
        press(&mut sky, KeyCode::Esc);
        for n in 120..122 {
            sky.update(Signal::News(News::Round { round: n, asked: at(n), wall: at(n) }));
            if n == 121 {
                answer(&mut sky, 1, 120, 1_001, true);
            }
            answer(&mut sky, 0, n, 5, n == 120);
        }
        assert_eq!((sky.laws.list()[0].times_broken(), sky.judged()), (0, 121));
        // One that is in time is held to it.
        for n in 122..127 {
            sky.update(Signal::News(News::Round { round: n, asked: at(n), wall: at(n) }));
            (0..2).for_each(|machine| answer(&mut sky, machine, n, 5, true));
        }
        assert_eq!(sky.laws.list()[0].times_broken(), 1);
    }

    #[test]
    fn no_distance_is_claimed_across_a_time_in_which_this_machine_slept() {
        use omni_collect::fleet::Fiction;
        let mut sky = Constellation::new(["a", "b"], Config::default(), Vec::new());
        let mut story = [Fiction::new(0, 1, 0), Fiction::new(1, 1, 0)];
        for (machine, fiction) in story.iter().enumerate() {
            let host = Box::new(fiction.host().clone());
            sky.update(Signal::News(News::Here { machine, at: 1_000_000, host, kind: SourceKind::Remote }));
        }
        (0..10).for_each(|n| round(&mut sky, &mut story, n, &[0, 1]));
        let line = |machine: usize, from: i64| Happening {
            when: Range { from, to: from + 1_000 },
            began: true,
            round: 9,
            what: What::Line(machine, Severity::Info, "Test", String::new()),
        };
        sky.write_down(line(0, 1_005_000));
        sky.write_down(line(1, 1_008_000));
        let last = |sky: &Constellation| sky.order(sky.journal().len() - 1);
        assert!(matches!(last(&sky), Some(Order::After(0, _))));
        // Half a minute it slept, or was set: who can tell?
        sky.update(Signal::News(News::Shift { by: 30_000 }));
        assert!(sky.members.iter().all(|m| m.clock.ahead().is_none()), "it is ours that went elsewhere");
        sky.write_down(line(0, 1_010_000 + 30_000));
        assert_eq!(last(&sky), None);
        // What came after it is compared as ever.
        sky.write_down(line(1, 1_014_000 + 30_000));
        assert!(matches!(last(&sky), Some(Order::After(0, by)) if by.from == 3_000));
        // Set back by five seconds: our time goes on, and what is on the wall is told.
        sky.update(Signal::News(News::Shift { by: -5_000 }));
        sky.update(Signal::News(News::Round { round: 10, asked: 1_045_000, wall: 1_040_000 }));
        assert_eq!((sky.on_the_wall(1_045_000), last(&sky).is_some()), (1_040_000, true));
        // Nor can anything be said about what has been so for nobody knows how long, whichever of the two it is.
        for (first, second) in [(true, false), (false, true)] {
            sky.journal.clear();
            sky.write_down(Happening { began: first, ..line(0, 1_046_000) });
            sky.write_down(Happening { began: second, ..line(1, 1_055_000) });
            assert_eq!((sky.journal().len(), last(&sky)), (2, None));
        }
        // But it does not hide what can be said about others.
        sky.journal.clear();
        sky.write_down(line(0, 1_046_000));
        sky.write_down(Happening { began: false, ..line(0, 1_050_000) });
        sky.write_down(line(1, 1_055_000));
        assert!(matches!(last(&sky), Some(Order::After(0, by)) if by.from == 8_000));
        // The same machine, back again, knows how it was; another one in its place does not.
        assert!(!sky.members[0].questions.is_empty());
        let mut host = Box::new(story[0].host().clone());
        let back = |host| Signal::News(News::Here { machine: 0, at: 1_060_000, host, kind: SourceKind::Remote });
        sky.update(back(host.clone()));
        assert!(!sky.members[0].questions.is_empty());
        host.hostname = "another".into();
        sky.update(back(host));
        assert!(sky.members[0].questions.is_empty());
    }

    #[test]
    fn what_was_so_when_a_machine_was_met_may_have_been_so_for_long() {
        use omni_collect::fleet::Fiction;
        let mut sky = Constellation::new(["a", "b"], Config::default(), Vec::new());
        let mut story = [Fiction::new(0, 1, 0), Fiction::new(1, 2, 0)];
        // Both have had too little memory all along, but one is met six seconds later.
        for n in 0..12 {
            let asked = 1_000_000 + n * 1_000;
            sky.update(Signal::News(News::Round { round: n, asked, wall: asked }));
            for (machine, fiction) in story.iter_mut().enumerate().take(if n < 6 { 1 } else { 2 }) {
                if n == machine as u64 * 6 {
                    let host = Box::new(fiction.host().clone());
                    sky.update(Signal::News(News::Here { machine, at: asked, host, kind: SourceKind::Remote }));
                }
                let (_, mut snapshot) = fiction.answer(asked);
                snapshot.memory.used = snapshot.memory.total / 100 * 97;
                let (between, snapshot) = ((asked, asked + 5), Box::new(snapshot));
                sky.update(Signal::News(News::Answer { machine, round: n, between, bytes: 1, snapshot }));
            }
        }
        let pressed: Vec<(usize, &Happening)> = sky.journal().iter().enumerate().collect();
        let pressed = pressed.into_iter().filter(|(_, h)| sky.kind(&h.what).is_some_and(|k| k.starts_with("Memory")));
        let told: Vec<_> = pressed.map(|(i, h)| (h.whose(), h.began, h.when.to, sky.order(i))).collect();
        assert_eq!(told, [(Some(0), false, 1_000_005, None), (Some(1), false, 1_006_005, None)]);
    }
}
