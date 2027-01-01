//! Commands that run without a terminal UI: SVG export and recording analysis.

use crate::app::atlas::Atlas;
use crate::app::beats::Beats;
use crate::app::chapters::{Book, length};
use crate::app::constellation::{Constellation, Signal};
use crate::app::customs::Ledger;
use crate::app::events::{Event, EventLog, Severity};
use crate::app::history::Series;
use crate::app::laws::{self, Report, Trial};
use crate::app::overlook::{MEMORY, rhythm};
use crate::app::story::{self, Breaking, Extract};
use crate::app::surprise::Surprise;
use crate::app::without::Program;
use crate::app::{Config, Effect, Mode, Model, Msg};
use crate::ui::theme::{ColorDepth, Theme};
use crate::ui::{self, ViewState, svg};
use anyhow::{Context, Result, bail, ensure};
use omni_collect::fleet::{Fiction, Machine, News, Target};
use omni_collect::recording::{RecordingReader, RecordingWriter, Tail};
use omni_collect::{HostInfo, Snapshot, Source, SourceKind};
use omni_core::fmt::{Bytes, Clock, Rate, Uptime};
use omni_core::law::Law;
use omni_core::{P2Quantile, Ring, Welford};
use omni_lumen::cells::Family;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};

/// What to show in a headless render.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// Samples to feed before rendering.
    pub frames: usize,
    /// Samples to travel back in time before rendering.
    pub rewind: u64,
    /// Terminal size.
    pub size: (u16, u16),
    /// The characters that pictures are made of.
    pub family: Family,
    /// The colours.
    pub depth: ColorDepth,
}

/// Takes one sample to the model and does what it wants done, with nobody there to ask: an experiment
/// that the command line is for begins. Returns whether there was a sample.
pub fn advance(model: &mut Model, source: &mut dyn Source) -> bool {
    let Some(snapshot) = source.sample() else { return false };
    let mut effect = model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
    if matches!(model.mode, Mode::Try(_)) {
        effect = model.update(Msg::Key(KeyCode::Enter.into()));
    }
    if let Some(Effect::Hold(hold)) = effect {
        let answer = source.hold(&hold.keys, hold.limit);
        model.update(Msg::Held(answer));
    }
    true
}

/// Takes so many samples to the model, or as many as there are, before anybody looks at it.
pub fn advance_by(count: usize, model: &mut Model, source: &mut dyn Source) {
    model.hurry(true);
    for _ in 0..count {
        if !advance(model, source) {
            break;
        }
    }
    model.hurry(false);
}

/// Feeds samples from `source` into a fresh model and renders one frame as SVG.
///
/// The busiest process is selected, so the inspector has something to say.
pub fn render_svg(mut source: Box<dyn Source>, shot: Shot, theme: &Theme, config: &Config) -> Result<String> {
    let mut model = Model::new(source.host().clone(), source.kind(), config);
    advance_by(shot.frames, &mut model, &mut *source);
    // No frame times are fed in: a headless render has no terminal to time,
    // and inventing numbers would make the picture lie. The header omits them.
    for _ in 0..shot.rewind {
        model.update(Msg::Key(KeyCode::Left.into()));
    }
    // Whatever is on its way there has arrived.
    model.update(Msg::Frame(60.0));
    let (w, h) = shot.size;
    let mut terminal = Terminal::new(TestBackend::new(w, h))?;
    let mut state = ViewState::with(shot.family);
    terminal.draw(|f| ui::view(f, &model, theme, shot.depth, &mut state))?;
    Ok(svg::to_svg(terminal.backend().buffer(), theme, &format!("omni — {}", model.host.hostname)))
}

/// Writes [`render_svg`]'s output to `path`.
pub fn export_svg(source: Box<dyn Source>, shot: Shot, theme: &Theme, config: &Config, path: &Path) -> Result<()> {
    let svg = render_svg(source, shot, theme, config)?;
    std::fs::write(path, svg).with_context(|| format!("writing {}", path.display()))?;
    eprintln!("wrote {} ({}×{}, {} samples)", path.display(), shot.size.0, shot.size.1, shot.frames);
    Ok(())
}

/// Fictional machines that are asked in rounds, without waiting for a clock.
pub struct Story {
    fictions: Vec<Fiction>,
    round: u64,
}

impl Story {
    /// The machines, if all of them are fictional.
    #[must_use]
    pub fn of(machines: &[Machine]) -> Option<Self> {
        let fiction = |(i, m): (usize, &Machine)| match m.target {
            Target::Fiction(seed, late) => Some(Fiction::new(i as u64, seed, late)),
            _ => None,
        };
        Some(Self { fictions: machines.iter().enumerate().map(fiction).collect::<Option<_>>()?, round: 0 })
    }

    /// The machines themselves.
    #[must_use]
    pub fn fictions(&self) -> &[Fiction] {
        &self.fictions
    }

    /// Asks everybody once more, and tells `sky`.
    pub fn advance(&mut self, sky: &mut Constellation) {
        /// 2025-01-01, a second a round.
        const BEGIN: u64 = 1_735_689_600_000;
        if self.round == 0 {
            for (machine, fiction) in self.fictions.iter().enumerate() {
                let host = Box::new(fiction.host().clone());
                let kind = SourceKind::Synthetic;
                sky.update(Signal::News(News::Here { machine, at: BEGIN, host, kind }));
            }
        }
        let (round, asked) = (self.round, BEGIN + self.round * 1_000);
        sky.update(Signal::News(News::Round { round, asked, wall: asked }));
        for (machine, fiction) in self.fictions.iter_mut().enumerate() {
            let (way, snapshot) = fiction.answer(asked);
            let between = (asked, asked + way);
            let snapshot = Box::new(snapshot);
            sky.update(Signal::News(News::Answer { machine, round, between, bytes: 0, snapshot }));
        }
        self.round += 1;
    }
}

/// Renders a frame of several fictional machines to `path`.
pub fn export_all_svg(
    mut sky: Constellation,
    machines: &[Machine],
    shot: Shot,
    themes: &[Theme],
    path: &Path,
) -> Result<()> {
    let story = Story::of(machines);
    let mut story = story.context("only fictional machines (demo:1) can be drawn without being waited for")?;
    for _ in 0..shot.frames {
        story.advance(&mut sky);
    }
    for _ in 0..shot.rewind {
        sky.update(Signal::Key(KeyCode::Left.into()));
    }
    let (w, h) = shot.size;
    let mut terminal = Terminal::new(TestBackend::new(w, h))?;
    let theme = &themes[sky.theme % themes.len()];
    terminal.draw(|f| ui::view_all(f, &sky, theme, shot.depth, &mut ViewState::default()))?;
    let names = sky.names();
    let title = if names.len() > 6 { format!("{} machines", names.len()) } else { names.join(", ") };
    let title = format!("omni — {title}");
    std::fs::write(path, svg::to_svg(terminal.backend().buffer(), theme, &title))
        .with_context(|| format!("writing {}", path.display()))?;
    eprintln!("wrote {} ({w}×{h}, {} rounds)", path.display(), shot.frames);
    Ok(())
}

/// Streaming summary of one metric.
struct Summary {
    moments: Welford,
    p50: P2Quantile,
    p95: P2Quantile,
    p99: P2Quantile,
}

impl Summary {
    fn new() -> Self {
        Self {
            moments: Welford::new(),
            p50: P2Quantile::new(0.5),
            p95: P2Quantile::new(0.95),
            p99: P2Quantile::new(0.99),
        }
    }

    fn push(&mut self, v: f64) {
        self.moments.push(v);
        self.p50.push(v);
        self.p95.push(v);
        self.p99.push(v);
    }

    fn row(&self, name: &str, fmt: &dyn Fn(f64) -> String) -> String {
        let g = |v: Option<f64>| v.map_or_else(|| "—".to_owned(), fmt);
        format!(
            "  {name:<10} {:>12} {:>12} {:>12} {:>12} {:>12}\n",
            g(self.moments.mean()),
            g(self.p50.estimate()),
            g(self.p95.estimate()),
            g(self.p99.estimate()),
            g(self.moments.max())
        )
    }
}

/// Keeps the five highest moments (how high, when, who) that lie at least half a minute apart.
fn keep_apart(moments: &mut Vec<(f64, u64, String)>, new: (f64, u64, String)) {
    let near = |m: &(f64, u64, String)| m.1.abs_diff(new.1) < 30_000;
    if moments.iter().any(|m| near(m) && m.0 >= new.0) {
        return;
    }
    moments.retain(|m| !near(m));
    moments.push(new);
    moments.sort_by(|a, b| b.0.total_cmp(&a.0));
    moments.truncate(5);
}

/// The recording at `path`, to be read from beginning to end, and its size.
pub fn open(path: &Path) -> Result<(RecordingReader, u64)> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let size = bytes.len() as u64;
    let reader = RecordingReader::new(bytes).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    Ok((reader.in_a_hurry(), size))
}

/// Where `path` leads to in the end, also if there is nothing there yet.
fn leads_to(path: &Path) -> PathBuf {
    let mut path = path.to_owned();
    // More links than that lead nowhere.
    for _ in 0..40 {
        if let Ok(there) = path.canonicalize() {
            return there;
        }
        let Ok(next) = path.read_link() else { break };
        path = path.parent().map_or_else(|| next.clone(), |folder| folder.join(&next));
    }
    path
}

/// The first name that is not taken: `path` with `suffix` after it, then with `suffix` and 2, and so on.
fn free_name(path: &Path, suffix: &str) -> std::io::Result<PathBuf> {
    let mut names = (1u32..).map(|n| {
        let mut name = path.as_os_str().to_owned();
        name.push(if n == 1 { suffix.to_owned() } else { format!("{suffix}{n}") });
        PathBuf::from(name)
    });
    names.find(|name| name.symlink_metadata().is_err()).ok_or_else(|| std::io::ErrorKind::AlreadyExists.into())
}

/// Moves a file that is about to be written over out of the way, to the same name with a `~`, and says where it went.
/// If that name is taken it becomes `~2`, and so on: nothing is ever lost.
///
/// Only a file with something in it is worth that. What is no file, such as `/dev/null`, is left alone.
fn set_aside(path: &Path) -> std::io::Result<Option<PathBuf>> {
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Ok(None);
    }
    let aside = free_name(path, "~")?;
    std::fs::rename(path, &aside)?;
    Ok(Some(aside))
}

/// Puts a file back that was set aside for one that did not come, and says so if that fails.
fn put_back(aside: Option<PathBuf>, path: &Path) -> String {
    match aside {
        Some(old) if std::fs::rename(&old, path).is_err() => format!("; what was there is now {}", old.display()),
        _ => String::new(),
    }
}

/// Begins a recording at `path`, and says where the file went that was there.
pub fn begin_recording(path: &Path, host: &HostInfo) -> Result<(RecordingWriter<BufWriter<File>>, Option<PathBuf>)> {
    // A link goes on pointing where it did.
    let path = &leads_to(path);
    let aside = set_aside(path).with_context(|| {
        let path = path.display();
        format!("{path} is there already and cannot be moved to {path}~: record to another file, or remove it")
    })?;
    match File::create(path).and_then(|file| RecordingWriter::new(BufWriter::new(file), host)) {
        Ok(writer) => Ok((writer, aside)),
        Err(e) => {
            let where_now = put_back(aside, path);
            Err(e).with_context(|| format!("creating {}{where_now}", path.display()))
        }
    }
}

/// The sixty seconds with the highest mean CPU, up to the sample at which they end.
#[derive(Default)]
struct BusiestMinute {
    last: Option<u64>,
    /// When each stretch began, how long it took, and its mean, in milliseconds and hundredths: nothing is rounded.
    recent: VecDeque<(u64, u64, u64)>,
    /// How long they took together, and the sum of all, each as often as it took milliseconds.
    sums: (u64, u64),
    best: Option<(f64, u64)>,
}

impl BusiestMinute {
    const MINUTE: u64 = 60_000;

    /// The longest a reading may be about: whoever looks once a minute is now and then a little late.
    const LONGEST: u64 = Self::MINUTE + Self::MINUTE / 16;

    /// A reading is the mean since the one before it.
    fn push(&mut self, at: u64, pct: f32) {
        let took = self.last.replace(at).map_or(0, |last| at.saturating_sub(last));
        if took > Self::LONGEST {
            // Nobody knows which part of it was the busy one.
            (self.recent, self.sums) = (VecDeque::new(), (0, 0));
        }
        // If the clock was set back, nobody knows how long it was.
        if !(1..=Self::LONGEST).contains(&took) {
            return;
        }
        let value = (f64::from(pct).clamp(0.0, 1e7) * 100.0).round() as u64;
        self.recent.push_back((at - took, took, value));
        self.sums = (self.sums.0 + took, self.sums.1 + took * value);
        while let Some(&(began, first, value)) = self.recent.front() {
            let Some(over) = self.sums.0.checked_sub(Self::MINUTE) else { break };
            if over >= first {
                self.recent.pop_front();
                self.sums = (self.sums.0 - first, self.sums.1 - first * value);
                continue;
            }
            let mean = (self.sums.1 - over * value) as f64 / Self::MINUTE as f64 / 100.0;
            if self.best.is_none_or(|(best, _)| mean > best) {
                self.best = Some((mean, began + over));
            }
            break;
        }
    }
}

/// The first of all events, and how many there were: a journal forgets.
#[derive(Default)]
struct Tally {
    first: Vec<Event>,
    seen: u64,
    warnings: usize,
}

impl Tally {
    const SHOWN: usize = 12;

    fn observe(&mut self, journal: &Ring<Event>) {
        let new = usize::try_from(journal.total_pushed() - self.seen).unwrap_or(usize::MAX).min(journal.len());
        self.seen = journal.total_pushed();
        self.warnings += journal.iter().skip(journal.len() - new).filter(|e| e.severity >= Severity::Warn).count();
        // Who was behind the first ones may be found out later, but not after a hundred others.
        if self.first.len() < Self::SHOWN || self.seen < 100 {
            self.first = journal.iter().take(Self::SHOWN).cloned().collect();
        }
    }
}

/// The five most surprising moments of what comes in.
fn surprises(samples: &Receiver<Arc<Snapshot>>) -> Vec<(f64, u64, String)> {
    let (mut surprise, mut moments) = (Surprise::new(1), Vec::new());
    for (seq, s) in samples.iter().enumerate() {
        surprise.observe(&s);
        if let Some((bits, _, who)) = surprise.at(seq as u64) {
            let who = who.map_or_else(String::new, |who| format!("led by {who}"));
            keep_apart(&mut moments, (bits, s.timestamp_ms, who));
        }
    }
    moments
}

/// The chapters of what comes in.
fn chapters(samples: &Receiver<Arc<Snapshot>>, own: Option<u32>) -> Book {
    let mut book = Book::new(own);
    samples.iter().for_each(|s| drop(book.observe(&s)));
    book.close();
    book
}

/// Analyses a recording in a single pass, with statistics that take the same
/// memory however long the session was, and returns a printable report.
pub fn inspect(path: &Path) -> Result<String> {
    let (mut reader, size) = open(path)?;
    let host = reader.host().clone();

    let (mut cpu, mut mem, mut rx, mut tx, mut temp) =
        (Summary::new(), Summary::new(), Summary::new(), Summary::new(), Summary::new());
    let mut busiest = BusiestMinute::default();
    let (mut events, mut tally) = (EventLog::new(), Tally::default());
    let mut recent = Series::new(MEMORY);
    let (mut frames, mut first_ts, mut last_ts) = (0u64, None, 0u64);
    let mut max_procs = 0usize;
    // To learn the machine and to divide its past takes longer than to read about it: others do that meanwhile.
    let ((to_learn, lessons), (to_divide, past)) = (sync_channel::<Arc<Snapshot>>(64), sync_channel(64));
    let learner = std::thread::spawn(move || surprises(&lessons));
    let divider = std::thread::spawn(move || chapters(&past, host.observer_pid));
    while let Some(s) = reader.next_frame().map(Arc::new) {
        first_ts.get_or_insert(s.timestamp_ms);
        last_ts = s.timestamp_ms;
        cpu.push(f64::from(s.cpu.total));
        recent.push(f64::from(s.cpu.total));
        busiest.push(s.timestamp_ms, s.cpu.total);
        mem.push(s.memory.used_pct());
        rx.push(s.network.rx_rate as f64);
        tx.push(s.network.tx_rate as f64);
        if let Some(t) = s.max_temperature() {
            temp.push(f64::from(t));
        }
        max_procs = max_procs.max(s.processes.len());
        events.observe(frames, &s);
        tally.observe(events.events());
        frames += 1;
        // They listen until there is no more to say.
        let _ = to_divide.send(Arc::clone(&s));
        let _ = to_learn.send(s);
    }
    drop((to_learn, to_divide));
    let (Ok(mut moments), Ok(book)) = (learner.join(), divider.join()) else {
        bail!("{} could not be weighed to its end", path.display());
    };

    let mut out = String::new();
    let duration = last_ts.saturating_sub(first_ts.unwrap_or(last_ts)) / 1000;
    let _ = writeln!(out, "{}", path.display());
    let _ = writeln!(out, "  host       {} · {} · {} ×{}", host.hostname, host.os, host.cpu_brand, host.logical_cores);
    let _ = writeln!(out, "  frames     {frames} over {} (peak {max_procs} processes)", Uptime(duration));
    let per_frame = size.checked_div(frames).unwrap_or(0);
    let _ = writeln!(out, "  size       {} ({} per frame, format {})", Bytes(size), Bytes(per_frame), reader.version());
    let damage = reader.damage().map(|d| d.to_string());
    let tail = match (reader.tail(), damage) {
        (Some(Tail::Clean) | None, None) => "clean".to_owned(),
        (Some(Tail::Clean) | None, Some(damage)) => damage,
        (Some(Tail::Truncated), damage) => format!("truncated: {}", damage.unwrap_or_default()),
        (Some(Tail::Corrupt(e)), damage) => format!("corrupt ({e}): {}", damage.unwrap_or_default()),
    };
    let _ = writeln!(out, "  integrity  {tail}\n");
    let _ = writeln!(out, "  {:<10} {:>12} {:>12} {:>12} {:>12} {:>12}", "metric", "mean", "p50", "p95", "p99", "max");
    let pct = |v: f64| format!("{v:.1}%");
    let rate = |v: f64| Rate(v as u64).to_string();
    out.push_str(&cpu.row("cpu", &pct));
    out.push_str(&mem.row("memory", &pct));
    out.push_str(&rx.row("net ↓", &rate));
    out.push_str(&tx.row("net ↑", &rate));
    out.push_str(&temp.row("temp", &|v| format!("{v:.1}°C")));
    let _ = writeln!(out, "\n  quantiles: P² streaming estimates · moments: Welford · constant memory\n");

    let since = |ts: u64| format!("+{:<8}", Uptime(ts.saturating_sub(first_ts.unwrap_or(0)) / 1000).to_string());
    if let Some((mean, at)) = busiest.best {
        let _ = writeln!(out, "  busiest minute {} cpu {mean:.1}% on average\n", since(at));
    }
    if let Some(samples) = rhythm(&recent.values().iter().copied().collect::<Vec<_>>(), 100.0) {
        let pace = duration as f64 / (frames - 1) as f64;
        let _ =
            writeln!(out, "  rhythm of the CPU at the end: every {}\n", Uptime((samples as f64 * pace).round() as u64));
    }
    let _ = writeln!(out, "  {} anomalies ({} warnings or worse)", tally.seen, tally.warnings);
    for e in &tally.first {
        let _ = writeln!(out, "    {} {:<38} {}", since(e.timestamp_ms), e.title, e.detail);
    }
    if let Some(more) = tally.seen.checked_sub(Tally::SHOWN as u64).filter(|&n| n > 0) {
        let _ = writeln!(out, "    … and {more} more");
    }
    if !moments.is_empty() {
        let _ = writeln!(out, "\n  the most surprising moments");
        moments.sort_by_key(|m| m.1);
        for (bits, at, who) in &moments {
            let _ = writeln!(out, "    {} {:<38} {who}", since(*at), format!("{bits:.0} bits nobody expected"));
        }
    }
    out.push_str(&activities(&book, 6));
    Ok(out)
}

/// Writes a recording to `to`, and says how many samples and bytes it has, and where the file went that was there.
/// Whatever goes wrong, no file that is there already is lost to half of a new one.
fn write_anew(
    to: &Path,
    host: &HostInfo,
    samples: impl Iterator<Item = Snapshot>,
) -> Result<(u64, u64, Option<PathBuf>)> {
    // Whoever names a link means what it leads to.
    let to = &leads_to(to);
    let half = free_name(to, ".part").with_context(|| format!("writing {}", to.display()))?;
    let write = || -> std::io::Result<(u64, u64, Option<PathBuf>)> {
        let mut writer = RecordingWriter::new(BufWriter::new(File::create_new(&half)?), host)?;
        for s in samples {
            writer.write(&s)?;
        }
        let aside = set_aside(to)?;
        std::fs::rename(&half, to)
            .map_err(|e| std::io::Error::new(e.kind(), format!("{e}{}", put_back(aside.clone(), to))))?;
        Ok((writer.frames(), writer.bytes_written(), aside))
    };
    write().with_context(|| {
        let _ = std::fs::remove_file(&half);
        format!("writing {}", to.display())
    })
}

/// Whether both lead to the same file.
fn is_same(a: &Path, b: &Path) -> bool {
    a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

fn moved(aside: Option<PathBuf>) -> String {
    aside.map_or_else(String::new, |old| format!("what was there is now {}\n", old.display()))
}

/// Writes the recording at `from` anew, in the newest format, to `to`: what can be read of it, sample for sample.
///
/// # Errors
///
/// Also if some of it could not be read. The new file is there then, but the old one should not go: the new one no
/// longer knows that there was more.
pub fn repack(from: &Path, to: &Path) -> Result<String> {
    let (mut reader, before) = open(from)?;
    ensure!(!is_same(from, to), "{} would be written over itself: name another file", from.display());
    let host = reader.host().clone();
    let (frames, after, aside) = write_anew(to, &host, reader.by_ref())?;
    let (aside, to) = (moved(aside), leads_to(to));
    if let Some(damage) = reader.damage() {
        bail!("{} is {damage}. What could be read is in {}: keep both\n{aside}", from.display(), to.display());
    }
    let (times, from, to) = (before as f64 / after as f64, from.display(), to.display());
    Ok(format!("{from} · {}\n{to} · {} · {frames} samples · {times:.1}× smaller\n{aside}", Bytes(before), Bytes(after)))
}

/// Columns of a story that is printed.
const STORY: u16 = 72;

/// Prints the shortest stretch of a recording that shows `law` to be broken, and writes it `to` a recording of its own.
pub fn excerpt(from: &Path, law: &Law, to: Option<&Path>) -> Result<String> {
    if let Some(to) = to {
        ensure!(!is_same(from, to), "{} would be written over itself: name another file", from.display());
    }
    let (mut reader, _) = open(from)?;
    let mut extract = Extract::new(law);
    reader.by_ref().for_each(|s| extract.push(&s));
    let damage = reader.damage().map(|damage| format!("{} is {damage}\n", from.display())).unwrap_or_default();
    let all = extract.times.len();
    let Some(excerpt) = extract.shortest(law, 0..all) else {
        bail!("{} is not broken in any stretch of {} that shows all it looks at\n{damage}", law.text(), from.display());
    };
    let scene = extract.scene(law, &excerpt);
    let clock = |i: usize| Clock(extract.times[i] / 1_000);
    let count = excerpt.samples.len();
    let mut out = format!("{} · {all} samples\n{damage}\n  {}\n", from.display(), law.text());
    let noun = if count == 1 { "sample shows" } else { "samples show" };
    let _ = writeln!(out, "  broken at {}Z: {count} {noun} it, and no fewer do\n", clock(excerpt.about));
    out.push_str(&ui::story::plain(&scene, STORY));
    if let Some(to) = to {
        // It was read once to find the stretch, and is read again to cut it out.
        let (reader, _) = open(from)?;
        let samples = reader.skip(excerpt.samples.start).take(count).map(|s| story::strip(law, &s));
        out.push_str(&write_story(law, samples.collect(), to, false)?);
    }
    Ok(out)
}

/// Prints a small story that would break `law`, and writes it `to` a recording.
pub fn imagine(law: &Law, to: Option<&Path>) -> Result<String> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let scene = match story::imagine(law, cores, 1_000) {
        Breaking::So(scene) => scene,
        nothing => {
            ensure!(to.is_none(), "{}: {}", law.text(), ui::story::heading(&nothing));
            return Ok(format!("{}\n  {}\n", law.text(), ui::story::heading(&nothing)));
        }
    };
    let mut out = format!("{}\n  {}\n\n", law.text(), ui::story::heading(&Breaking::So(Arc::clone(&scene))));
    out.push_str(&ui::story::plain(&scene, STORY));
    if let Some(to) = to {
        out.push_str(&write_story(law, story::stage(law, &scene), to, true)?);
    }
    Ok(out)
}

/// Writes the samples of a story, but only if they tell it.
fn write_story(law: &Law, samples: Vec<Snapshot>, to: &Path, made_up: bool) -> Result<String> {
    ensure!(
        story::is_broken(law, samples.iter()),
        "no recording can hold this story: its readings contradict each other, are too close together, or are too large"
    );
    let (frames, bytes, aside) = write_anew(to, &story::anybody(law, made_up), samples.into_iter())?;
    let to = leads_to(to);
    Ok(format!("\n{} · {} · {frames} samples\n{}", to.display(), Bytes(bytes), moved(aside)))
}

/// Without the characters that would command a terminal: names come from whoever made a recording.
#[must_use]
pub fn plain(text: &str) -> String {
    text.chars().map(|c| if c.is_control() && c != '\n' { '\u{FFFD}' } else { c }).collect()
}

/// A name that stays on its line and is written in the direction of all others: what else it holds could pass for
/// something that omni says.
pub(crate) fn one_line(name: &str) -> String {
    let turns = |c: char| matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    let breaks = |c: char| c.is_control() || turns(c) || matches!(c, '\u{2028}' | '\u{2029}');
    name.replace(breaks, "\u{FFFD}")
}

/// The table of contents of the recording at `path`: every chapter, and then the activities that came back.
pub fn contents(path: &Path) -> Result<String> {
    let (mut reader, _) = open(path)?;
    let mut book = Book::new(reader.host().observer_pid);
    let mut remarks = Vec::new();
    for s in reader.by_ref() {
        remarks.extend(book.observe(&s).map(|(_, _, detail)| one_line(&detail)));
    }
    book.close();
    let start = book.chapters().next().with_context(|| format!("{}: no sample could be read", path.display()))?.from_ms;
    let mut out = format!("{}\n\n", path.display());
    let mut at = 0;
    for c in book.chapters() {
        // If the clock was set back, time went on all the same.
        at = at.max(c.from_ms.saturating_sub(start) / 1_000);
        let gap = if c.after_gap && c.start > 0 { "  after a silence" } else { "" };
        let letter = c.activity.map_or_else(|| "·".to_owned(), Book::letter);
        let clock = format!("+{}:{:02}:{:02}", at / 3_600, at / 60 % 60, at % 60);
        let _ = writeln!(out, "  {clock:<10} {:>8}  {letter:<2} {}{gap}", length(c.secs), one_line(book.name_in(c)));
        at += c.secs as u64;
    }
    out.push_str(&activities(&book, usize::MAX));
    for remark in remarks {
        let _ = writeln!(out, "    {remark}");
    }
    if let Some(damage) = reader.damage() {
        let _ = writeln!(out, "\n  warning: the recording is {damage}");
    }
    Ok(out)
}

/// Which programs of the recording at `path` move together: the atlas, for those who would rather read it.
pub fn atlas(path: &Path) -> Result<String> {
    let (mut reader, _) = open(path)?;
    let mut ledger = Ledger::new(reader.host().observer_pid).whole();
    reader.by_ref().for_each(|s| ledger.observe(&s));
    ensure!(!ledger.is_empty(), "{}: there is no sample in it", path.display());
    // Nobody waits for the next frame here, so the pieces of time may be smaller.
    let atlas = Atlas::survey(&ledger, 16_384, None);
    let mut out = format!("{}\n", path.display());
    let past = Uptime(atlas.span_ms / 1_000);
    if atlas.samples < atlas.needed() {
        let _ = writeln!(out, "  {} samples are too few to tell: it takes {}", atlas.samples, atlas.needed());
    } else {
        let (here, all, ties) = (atlas.summits.len(), atlas.programs, atlas.ties.len());
        let who = if all > here { format!("the {here} busiest of {all} programs") } else { format!("{all} programs") };
        let _ = writeln!(out, "  {} samples over {past}: {who} at work", atlas.samples);
        let _ = writeln!(out, "  {ties} of {} pairs stand out: they move together", atlas.pairs);
    }
    for range in (0..atlas.ranges).filter(|r| atlas.members(*r) > 1) {
        let _ = writeln!(out, "\n  {}", atlas.names(range).map(one_line).collect::<Vec<_>>().join(" · "));
        for tie in atlas.ties.iter().filter(|t| atlas.summits[t.ends.0].range == range) {
            let [a, b] = [tie.ends.0, tie.ends.1].map(|i| one_line(&atlas.summits[i].name));
            let lag = tie.accord.lag;
            let (first, second) = if lag < 0 { (b, a) } else { (a, b) };
            let late = if lag == 0 { String::new() } else { format!(", {} later", atlas.delay(lag)) };
            let kin = if tie.kin { "  (one starts the other)" } else { "" };
            let _ = writeln!(out, "    {:.2}  {first} and {second}{late}{kin}", tie.accord.best);
        }
    }
    let alone = (0..atlas.ranges).filter(|r| atlas.members(*r) == 1).flat_map(|r| atlas.names(r));
    let alone: Vec<String> = alone.map(one_line).collect();
    if !alone.is_empty() {
        let _ = writeln!(out, "\n  no partner stands out for: {}", alone.join(", "));
    }
    if let Some(damage) = reader.damage() {
        let _ = writeln!(out, "\n  warning: the recording is {damage}");
    }
    Ok(out)
}

/// The hidden clocks of the recording at `path`: what comes back at regular times in it, and when it would next.
pub fn hear(path: &Path) -> Result<String> {
    let (mut reader, _) = open(path)?;
    let mut ledger = Ledger::new(reader.host().observer_pid).whole();
    reader.by_ref().for_each(|s| ledger.observe(&s));
    ensure!(!ledger.is_empty(), "{}: there is no sample in it", path.display());
    let beats = Beats::listen(&ledger, None);
    let mut out = format!("{}\n", path.display());
    let (count, past) = (beats.clocks.len(), Uptime(beats.now.round() as u64));
    let clocks = if count == 1 { "hidden clock" } else { "hidden clocks" };
    let signs = if beats.heard == 1 { "sign" } else { "signs" };
    let _ =
        writeln!(out, "  {} samples over {past}: {count} {clocks} in {} {signs} of life", ledger.len(), beats.heard);
    out.push_str(&crate::ui::beats::report(&beats));
    if count > 0 {
        let _ = writeln!(
            out,
            "\n  Of a hundred signs of life that come at random no more than one is taken for a clock, on average. Work\n  that comes in bursts can look more regular than it is."
        );
    }
    if let Some(damage) = reader.damage() {
        let _ = writeln!(out, "\n  warning: the recording is {damage}");
    }
    Ok(out)
}

/// The laws that the recording at `path` has kept, as a file that `--laws` reads. If `blanks` are given, those laws
/// with their `?` filled in instead of any others.
pub fn mine(path: &Path, blanks: &[String]) -> Result<String> {
    let (mut reader, _) = open(path)?;
    if let Some(text) = blanks.iter().find(|text| !text.contains('?')) {
        bail!("{text}: there is no ? to fill in; --check {} judges it", path.display());
    }
    let mut ledger = Ledger::new(reader.host().observer_pid).whole();
    let samples: Vec<Snapshot> = if blanks.is_empty() {
        reader.by_ref().for_each(|s| ledger.observe(&s));
        Vec::new()
    } else {
        reader.by_ref().collect()
    };
    ensure!(!ledger.is_empty() || !samples.is_empty(), "{}: there is no sample in it", path.display());
    // Everything but the laws is a comment. A name is a line's own business: it may not end one.
    let name = path.display().to_string().replace(char::is_control, "\u{FFFD}");
    let mut out = String::new();
    if let Some(damage) = reader.damage() {
        let _ = writeln!(out, "# warning: the recording is {damage}; the laws are those of what could be read\n#");
    }
    if !blanks.is_empty() {
        let _ = writeln!(out, "# The tightest that all {} samples of {name} have kept.\n", samples.len());
        for text in blanks {
            let law = laws::fill(text, samples.iter()).map_err(|e| anyhow::anyhow!("{text}: {e}"))?;
            let _ = writeln!(out, "{}", law.text());
        }
        return Ok(out);
    }
    let customs = ledger.mine();
    let _ = writeln!(
        out,
        "# What {name} has kept, though nobody wrote it down: {} samples over {}.",
        customs.samples,
        Uptime(customs.span_ms / 1_000)
    );
    if customs.list.is_empty() {
        let _ = writeln!(out, "# Nothing in it comes back often enough, and alike enough, to be called a law.");
        return Ok(out);
    }
    let _ = writeln!(
        out,
        "# {} were written from its first half. In the second, {} of them stood as they were, and {} would have with
# the room that the limits below leave: {:.2}× the distance between the usual and the extreme.
# Those that went too far beyond their limits to be called laws are left out: {}.
#
# Judge another recording by them:  omni --check OTHER.omni --laws THIS_FILE",
        customs.written,
        customs.stood,
        customs.fit,
        customs.room,
        customs.written - customs.kept
    );
    for custom in &customs.list {
        let word = if custom.up { "at most" } else { "at least" };
        let _ = writeln!(out, "\n# {}×, usually {}, {word} {}", custom.times, custom.usual, custom.extreme);
        let _ = writeln!(out, "{}", custom.law.text());
    }
    Ok(out)
}

/// The activities of a book, those that took the most time first.
fn activities(book: &Book, most: usize) -> String {
    let rows = book.table(None);
    let all: f64 = rows.iter().map(|row| row.secs).sum();
    let count = |n: usize, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
    let chapters = count(book.chapters().count(), "chapter", "chapters");
    let mut out = format!("\n  {chapters}, {}\n", count(rows.len(), "activity", "activities"));
    for row in rows.iter().take(most) {
        let title = one_line(&book.title(row.activity));
        let usual = row.usual.map_or_else(String::new, |(usual, least, most)| {
            format!("  usually {} ({}–{})", length(usual), length(least), length(most))
        });
        let next = row.next.filter(|(_, n, of)| *of >= 3 && n * 2 > *of);
        let next = next.map_or_else(String::new, |(next, n, of)| format!("  then {} {n} of {of}×", Book::letter(next)));
        let share = row.secs / all * 100.0;
        let _ = writeln!(out, "    {title:<34} {:>4}×  {share:>3.0}%{usual}{next}", row.times);
    }
    if rows.len() > most {
        let _ = writeln!(out, "    … and {} more", rows.len() - most);
    }
    out
}

/// Judges a recording by `laws`: how many of them it broke, and a printable report.
pub fn check(path: &Path, laws: Vec<Law>, without: Option<Program>) -> Result<Report> {
    let (mut reader, _) = open(path)?;
    let mut trial = Trial::new(laws).without(without);
    for s in reader.by_ref() {
        trial.take(&s);
    }
    ensure!(trial.samples() > 0, "{}: there is no sample to judge", path.display());
    let report = trial.close();
    let Some(damage) = reader.damage() else {
        return Ok(Report { text: format!("{} · {}", path.display(), report.text), ..report });
    };
    let warning = format!("warning: the recording is {damage}; what could be read was judged\n");
    // A law that was kept wherever it could be read may have been broken in between.
    let unclear = if damage.holes.0 > 0 { report.unclear.max(1) } else { report.unclear };
    Ok(Report { text: format!("{} · {}{warning}", path.display(), report.text), unclear, ..report })
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::SyntheticSource;
    use omni_collect::recording::encode_all;

    #[test]
    fn svg_export_is_deterministic() {
        let config = Config { theme_count: 4, ..Config::default() };
        let a = render_svg(
            Box::new(SyntheticSource::new(9)),
            Shot { frames: 40, rewind: 0, size: (120, 36), family: Family::Quadrant, depth: ColorDepth::TrueColor },
            &Theme::aurora(),
            &config,
        )
        .unwrap();
        let b = render_svg(
            Box::new(SyntheticSource::new(9)),
            Shot { frames: 40, rewind: 0, size: (120, 36), family: Family::Quadrant, depth: ColorDepth::TrueColor },
            &Theme::aurora(),
            &config,
        )
        .unwrap();
        assert_eq!(a, b);
        assert!(a.contains("omni-demo"));
    }

    #[test]
    fn inspect_summarises_a_session() {
        let mut s = SyntheticSource::new(5);
        let frames: Vec<_> = (0..240).map(|_| s.sample().unwrap()).collect();
        let dir = std::env::temp_dir().join(format!("omni-inspect-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.omni");
        std::fs::write(&path, encode_all(s.host(), &frames)).unwrap();
        let report = inspect(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(report.contains("frames     240"), "{report}");
        assert!(report.contains("integrity  clean"));
        // The journal of a live omni, which was awake all the time.
        let mut log = EventLog::new();
        (0..).zip(&frames).for_each(|(i, s)| log.observe(i, s));
        let events = log.events();
        let warnings = events.iter().filter(|e| e.severity >= Severity::Warn).count();
        assert!(events.len() > 3 && warnings > 0);
        assert!(report.contains(&format!("  {} anomalies ({warnings} warnings or worse)\n", events.len())), "{report}");
        assert!(events.iter().take(12).all(|e| report.contains(&*e.title) && report.contains(&*e.detail)), "{report}");
    }

    #[test]
    fn the_first_events_are_kept_and_all_are_counted() {
        let (mut journal, mut tally) = (EventLog::new(), Tally::default());
        for i in 0..1_000u64 {
            let severity = if i % 4 == 0 { Severity::Warn } else { Severity::Info };
            // Now and then two at once.
            journal.push(i, i, severity, format!("event {i}"), "");
            // Something about the first ones is found out later.
            if i == 30 {
                journal.excuse(0, &"rustc".into());
            }
            if i % 5 > 0 {
                tally.observe(journal.events());
            }
        }
        assert!(tally.first.iter().all(|e| e.paused.is_some()));
        let first: Vec<u64> = tally.first.iter().map(|e| e.seq).collect();
        assert_eq!((tally.seen, tally.warnings, first), (1_000, 250, (0..12).collect()));
    }

    #[test]
    fn the_busiest_minute_is_the_one_with_the_highest_mean() {
        let minute = |samples: &mut dyn Iterator<Item = (u64, f32)>| {
            let mut busiest = BusiestMinute::default();
            samples.for_each(|(at, pct)| busiest.push(at, pct));
            busiest.best
        };
        // A minute at 50 % is busier than ten seconds at 100 %.
        let load = |i: u64| {
            if (100..160).contains(&i) {
                50.0
            } else if (200..210).contains(&i) {
                100.0
            } else {
                20.0
            }
        };
        assert_eq!(minute(&mut (0..300).map(|i| (i * 1_000, load(i)))), Some((50.0, 99_000)));
        // Ten seconds do not count for more because somebody looked more often.
        let often = (0..=40).map(|i| (i * 250, 100.0)).chain((11..=60).map(|i| (i * 1_000, 0.0)));
        let (mean, at) = minute(&mut often.into_iter()).unwrap();
        assert!((mean - 100.0 / 6.0).abs() < 1e-9 && at == 0, "{mean} {at}");
        // Whoever looks every ten seconds, more or less, sees it too, also if the clock is put right now and then.
        let seldom = (0..60).map(|i| (i * 10_000 + i % 2 * 3 - u64::from(i % 5 == 4), if i > 30 { 80.0 } else { 5.0 }));
        assert_eq!(minute(&mut seldom.into_iter()).unwrap().0, 80.0);
        let back = (0..200).map(|i| (i * 1_000 - u64::from(i >= 50) * 5_500, 30.0));
        assert_eq!(minute(&mut back.into_iter()).unwrap().0, 30.0);
        // Less than a minute in all is no minute, and neither is one that nobody watched.
        assert_eq!(minute(&mut (0..300).map(|i| (i * 100, 9.0))), None);
        assert_eq!(minute(&mut (0..300).map(|i| (i * 64_000, 9.0))), None);
        assert_eq!(minute(&mut (0..9).map(|i| (i * 60_000 + i % 2 * 3, 9.0))), Some((9.0, 3)));
        assert_eq!(minute(&mut (0..9).map(|i| (u64::MAX - 8 + i, f32::INFINITY))), None);
    }

    #[test]
    #[cfg(unix)]
    fn a_link_goes_on_leading_where_it_did() {
        let dir = std::env::temp_dir().join(format!("omni-link-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("far")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let (link, far) = (dir.join("link"), dir.join("far/new.omni"));
        std::os::unix::fs::symlink("far/new.omni", &link).unwrap();
        assert_eq!(leads_to(&link), far, "though there is nothing yet");
        let host = HostInfo::default();
        assert_eq!(begin_recording(&link, &host).unwrap().1, None);
        let aside = begin_recording(&link, &host).unwrap().1.unwrap();
        assert!(aside == dir.join("far/new.omni~") && link.is_symlink() && far.exists());
        assert_eq!(put_back(Some(aside.clone()), &far), "");
        assert!(put_back(Some(aside), &far).contains("what was there is now"), "it is gone by now");
        // One that leads to itself leads nowhere.
        std::os::unix::fs::symlink("round", dir.join("round")).unwrap();
        assert!(begin_recording(&dir.join("round"), &host).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_would_be_written_over_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("omni-aside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, old) = (dir.join("a.omni"), dir.join("a.omni~"));
        assert_eq!(set_aside(&path).unwrap(), None);
        std::fs::write(&path, "").unwrap();
        assert_eq!(set_aside(&path).unwrap(), None, "nothing is not worth keeping");
        std::fs::write(&path, "precious").unwrap();
        let aside = set_aside(&path).unwrap().unwrap();
        assert!(aside.ends_with("a.omni~") && !path.exists());
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "precious");
        // What is there already is not touched, and a link still leads to the new file.
        std::fs::write(&path, "newer").unwrap();
        assert!(set_aside(&path).unwrap().unwrap().ends_with("a.omni~2"));
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "precious");
        for no_file in [Path::new("/dev/null"), &dir] {
            assert_eq!(set_aside(no_file).unwrap(), None);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
