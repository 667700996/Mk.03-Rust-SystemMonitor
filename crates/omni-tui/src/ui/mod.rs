//! The view: a pure function from [`Model`] to a frame.
//!
//! The only state the view keeps ([`ViewState`]) is presentational — scroll
//! offset, scratch rasters, and a [`HitMap`] of where interactive things were
//! drawn, which the runtime uses to translate raw mouse coordinates into
//! semantic [`Msg`]s *before* they reach the reducer.

mod atlas;
pub(crate) mod beats;
mod chapters;
mod charts;
mod constellation;
mod customs;
mod experiment;
mod laws;
pub mod lull;
mod overlay;
mod overlook;
mod side;
pub mod story;
pub mod svg;
mod table;
#[cfg(test)]
mod tests;
pub mod theme;
pub mod widgets;
mod without;

use crate::app::constellation::Signal;
use crate::app::events::Severity;
use crate::app::reference::Moment;
use crate::app::{Mode, Model, Msg, Side, fmt_interval};
use atlas::draw_atlas;
use charts::{draw_cores, draw_cpu, draw_memory, draw_network, draw_storage};
pub use constellation::view_all;
use experiment::draw_try;
use laws::{draw_law_prompt, draw_laws};
use omni_collect::SourceKind;
use omni_core::FuzzyMatcher;
use omni_core::fmt::{Bytes, Clock, Uptime};
use omni_core::forecast::Band;
use omni_lumen::cells::{Cells, Family};
use overlay::{draw_confirm, draw_help};
use overlook::{Easel, draw_overlook};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Widget};
use side::{draw_events, draw_side, side_height};
use table::draw_processes;
use theme::{ColorDepth, Rgb, Theme};
use widgets::{Scratch, TimeAxis, put, put_bold, put_right};

/// Smallest terminal the full UI is laid out for.
pub const MIN_SIZE: (u16, u16) = (60, 16);

/// Where the interactive regions of the last frame were drawn.
#[derive(Clone, Debug, Default)]
pub struct HitMap {
    table: Option<(Rect, usize)>,
    charts: Vec<(Rect, TimeAxis)>,
    /// The machines, where several are shown.
    machines: Vec<(Rect, usize)>,
    /// The map, and the programs on it: marks and names.
    map: Rect,
    summits: Vec<(Rect, usize)>,
    /// The land.
    land: Rect,
    /// The hidden clocks: planets, names and rows.
    clocks: Vec<(Rect, usize)>,
    /// Their score, with the moment at its left side and the seconds in a cell.
    score: Option<(Rect, f64, f64)>,
}

/// Presentation state that survives between frames.
#[derive(Debug, Default)]
pub struct ViewState {
    scratch: Scratch,
    hit: HitMap,
    table_offset: usize,
    matcher: FuzzyMatcher,
    positions: Vec<usize>,
    prefix: String,
    /// The characters that pictures are made of.
    pub family: Family,
    easel: Easel,
    /// The last picture of the clocks.
    dial: Option<Cells>,
    /// Where the button went down on the land, and whether the mouse has moved since.
    grip: Option<(Position, bool)>,
}

/// A cell is half as wide as it is high, and to drag the land across a screen turns it half round.
const DRAG: (f64, f64) = (-0.02, 0.03);

impl ViewState {
    /// Draws pictures with these characters.
    #[must_use]
    pub fn with(family: Family) -> Self {
        Self { family, ..Self::default() }
    }

    /// The land is taken hold of and turned. A click without a move is about the moment that lies there.
    fn handle(&mut self, kind: MouseEventKind, pos: Position) -> Option<Msg> {
        match kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.grip = Some((pos, false));
                None
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                let (from, _) = self.grip.replace((pos, true))?;
                let by = |to: u16, from: u16| f64::from(to) - f64::from(from);
                Some(Msg::Orbit(by(pos.x, from.x) * DRAG.0, by(pos.y, from.y) * DRAG.1))
            }
            MouseEventKind::Up(MouseButton::Left) => {
                let (_, moved) = self.grip.take()?;
                if moved {
                    return None;
                }
                let clock = self.hit.clocks.iter().find(|(r, _)| r.contains(pos)).map(|(_, i)| Msg::SelectClock(*i));
                let score = self.hit.score.filter(|(r, ..)| r.contains(pos));
                let moment =
                    |(r, from, cell): (Rect, f64, f64)| Msg::Moment(from + cell * (f64::from(pos.x - r.x) + 0.5));
                clock.or_else(|| score.map(moment)).or_else(|| self.easel.pick(pos.x, pos.y).map(Msg::Seek))
            }
            MouseEventKind::ScrollDown => Some(Msg::Scroll(1)),
            MouseEventKind::ScrollUp => Some(Msg::Scroll(-1)),
            _ => None,
        }
    }

    /// Translates a mouse event into a message, using the last frame's layout.
    pub fn hit_test(&mut self, ev: MouseEvent) -> Option<Msg> {
        let pos = Position::new(ev.column, ev.row);
        if self.hit.land.contains(pos) || self.grip.is_some() {
            return self.handle(ev.kind, pos);
        }
        let over_table = self.hit.table.filter(|(r, _)| r.contains(pos));
        let over_chart = self.hit.charts.iter().find(|(r, _)| r.contains(pos));
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some((r, offset)) = over_table {
                    return Some(Msg::SelectRow(offset + usize::from(ev.row - r.y)));
                }
                if let Some((_, i)) = self.hit.summits.iter().find(|(r, _)| r.contains(pos)) {
                    return Some(Msg::SelectSummit(*i));
                }
                over_chart.map(|(r, axis)| {
                    let w = usize::from(r.width) * 2;
                    Msg::Seek(axis.seq_at(usize::from(ev.column - r.x) * 2 + 1, w))
                })
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let down = ev.kind == MouseEventKind::ScrollDown;
                if over_table.is_some() {
                    Some(Msg::Scroll(if down { 3 } else { -3 }))
                } else if self.hit.map.contains(pos) {
                    Some(Msg::Scroll(if down { 1 } else { -1 }))
                } else {
                    over_chart.map(|_| Msg::Step(if down { 1 } else { -1 }))
                }
            }
            _ => None,
        }
    }

    /// The same while several machines are shown: a round is what a sample is there.
    pub fn hit_test_all(&mut self, ev: MouseEvent) -> Option<Signal> {
        match self.hit_test(ev) {
            Some(Msg::Seek(round)) => Some(Signal::Seek(round)),
            Some(Msg::Step(dots)) => Some(Signal::Step(dots)),
            _ if ev.kind == MouseEventKind::Down(MouseButton::Left) => {
                let pos = Position::new(ev.column, ev.row);
                self.hit.machines.iter().find(|(r, _)| r.contains(pos)).map(|(_, i)| Signal::Choose(*i))
            }
            _ => None,
        }
    }
}

fn style(fg: Rgb) -> Style {
    Style::new().fg(fg.color())
}

fn panel(buf: &mut Buffer, area: Rect, theme: &Theme, title: Line<'_>, right: Option<Line<'_>>) -> Rect {
    let left_w = title.width();
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(theme.border))
        .style(Style::new().bg(theme.surface.color()).fg(theme.text.color()))
        .title(title);
    // A right-hand title is a luxury: drop it rather than let it collide.
    if let Some(r) = right.filter(|r| left_w + r.width() + 3 <= usize::from(area.width)) {
        block = block.title_top(r.right_aligned());
    }
    let inner = block.inner(area);
    block.render(area, buf);
    inner
}

fn title<'a>(name: &'a str, accent: Rgb, rest: Vec<Span<'a>>) -> Line<'a> {
    let mut spans = vec![Span::styled(format!(" {name} "), style(accent).add_modifier(Modifier::BOLD))];
    spans.extend(rest);
    spans.push(Span::raw(" "));
    Line::from(spans)
}

/// A span of time in whole seconds.
const fn span(ms: u64) -> Uptime {
    Uptime(ms / 1_000)
}

/// How far ahead `h` samples are, at the pace of the newest ones.
fn ahead_label(model: &Model, h: usize) -> String {
    let ms = model.history.pace_ms().unwrap_or(model.interval.as_millis() as u64) * h as u64;
    if ms < 10_000 && !ms.is_multiple_of(1000) { format!("{:.1}s", ms as f64 / 1000.0) } else { span(ms).to_string() }
}

fn pct(hundredths: u16) -> f64 {
    f64::from(hundredths) / 100.0
}

/// "≈34%  90% chance of 12–71"
fn band_spans<'a>(band: &Band, theme: &Theme) -> Vec<Span<'a>> {
    let (lo, hi) = band.outer;
    vec![
        Span::styled(format!("≈{:.0}%", pct(band.median)), style(theme.text).add_modifier(Modifier::BOLD)),
        Span::styled(format!("  90% chance of {:.0}–{:.0}", pct(lo), pct(hi)), style(theme.text_dim)),
    ]
}

/// Marks a panel that keeps showing the present while others show the future.
fn still_now<'a>(model: &Model, theme: &Theme) -> Option<Span<'a>> {
    (model.ahead() > 0).then(|| Span::styled("  now", style(theme.muted)))
}

/// Renders the whole UI.
pub fn view(f: &mut Frame<'_>, model: &Model, theme: &Theme, depth: ColorDepth, state: &mut ViewState) {
    let area = f.area();
    let buf = f.buffer_mut();
    buf.set_style(area, Style::new().bg(theme.bg.color()).fg(theme.text.color()));
    state.hit = HitMap::default();

    if area.width < MIN_SIZE.0 || area.height < MIN_SIZE.1 {
        draw_too_small(buf, area, theme);
        depth.apply(buf, theme);
        return;
    }

    let [header, body, footer] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    draw_header(buf, header, model, theme);
    draw_footer(buf, footer, model, theme);

    let Some(shown) = model.shown().cloned() else {
        let msg = match model.source {
            SourceKind::Live => "warming up the sensors…",
            SourceKind::Synthetic => "spinning up the demo workstation…",
            SourceKind::Replay => "opening the recording…",
            SourceKind::Remote => "waiting for the first answer…",
        };
        put(
            buf,
            body.x + body.width.saturating_sub(msg.len() as u16) / 2,
            body.y + body.height / 2,
            msg,
            body.width,
            style(theme.text_dim),
        );
        depth.apply(buf, theme);
        return;
    };

    if let Some(works) = model.clockwork() {
        state.hit.land = body;
        // No click may lead to a land that is not there any more.
        state.easel = Easel::default();
        beats::draw_beats(buf, body, model, works, (theme, depth), state);
        draw_over(buf, area, model, theme);
        depth.apply(buf, theme);
        return;
    }
    if let Some(overlook) = model.overlook() {
        state.hit.land = body;
        let tools = (state.family, &mut state.easel);
        draw_overlook(buf, body, model, overlook, theme, depth, tools);
        draw_over(buf, area, model, theme);
        depth.apply(buf, theme);
        return;
    }

    let compact = area.width < 120 || area.height < 34;
    // The map lies over everything but the time axis.
    let mapped = model.atlas().is_some();
    // Laws get a row each, right under the CPU chart they share the time axis with.
    let most = if area.height < 24 { 1 } else { area.height / 9 };
    let rows = (model.laws.list().len() as u16).min(most);
    let laws = if rows == 0 { 0 } else { rows + 2 };
    let split = |body: Rect, top: u16, mid: u16, least: u16| {
        // They take their room from every panel, but never so much that two cores have to share a row.
        let share = |h: u16, percent: u16| (u32::from(h) * u32::from(percent)).div_ceil(100) as u16;
        let left = body.height - laws;
        let t = share(left, top).max(least.min(share(body.height, top)));
        let m = share(left - t, mid * 100 / (100 - top));
        let row = |y: u16, height: u16| Rect { y: body.y + y, height, ..body };
        (row(0, t), row(t, laws), row(t + laws, m), row(t + laws + m, left - t - m))
    };
    if compact {
        let (top, laws, mid, bottom) = split(body, 34, 26, 0);
        draw_laws(buf, laws, laws.width, model, theme, state);
        draw_cpu(buf, top, model, &shown, theme, state);
        if mapped {
            draw_atlas(buf, mid.union(bottom), model, &shown, theme, state);
        } else {
            let [mem, net] = Layout::horizontal([Constraint::Percentage(45), Constraint::Fill(1)]).areas(mid);
            draw_memory(buf, mem, model, &shown, theme, depth, state);
            draw_network(buf, net, model, theme, state);
            // A panel that was called up lies over the table, and leaves it what it does not need.
            let covers = model.side_covers() && model.ahead() == 0;
            let least = side_height(model);
            let height = match bottom.height {
                _ if !covers => 0,
                h if h >= least + 6 => least,
                h => h,
            };
            let [side, procs] = Layout::vertical([Constraint::Length(height), Constraint::Fill(1)]).areas(bottom);
            if height > 0 {
                draw_side(buf, side, model, &shown, theme, depth);
            }
            if procs.height > 0 {
                draw_processes(buf, procs, model, &shown, theme, depth, state);
            }
        }
    } else {
        let (top, laws, mid, bottom) = split(body, 36, 25, shown.cpu.per_core.len() as u16 + 3);
        let [cpu, cores] = Layout::horizontal([Constraint::Percentage(62), Constraint::Fill(1)]).areas(top);
        draw_cpu(buf, cpu, model, &shown, theme, state);
        draw_cores(buf, cores, model, &shown, theme, depth);
        draw_laws(buf, laws, cpu.width, model, theme, state);
        if mapped {
            draw_atlas(buf, mid.union(bottom), model, &shown, theme, state);
        } else {
            let [mem, net, storage] =
                Layout::horizontal([Constraint::Percentage(31), Constraint::Percentage(38), Constraint::Fill(1)])
                    .areas(mid);
            draw_memory(buf, mem, model, &shown, theme, depth, state);
            draw_network(buf, net, model, theme, state);
            draw_storage(buf, storage, model, &shown, theme, depth);
            let [procs, side] = Layout::horizontal([Constraint::Percentage(63), Constraint::Fill(1)]).areas(bottom);
            draw_processes(buf, procs, model, &shown, theme, depth, state);
            // The events keep a line, unless there is an experiment, which needs all the room there is.
            let whole = model.ahead() == 0 && model.side() == Side::Experiment && model.experiment.is_some();
            let tall = if whole { side.height } else { side_height(model).min(side.height.saturating_sub(3)).max(9) };
            let [upper, events] = Layout::vertical([Constraint::Length(tall), Constraint::Fill(1)]).areas(side);
            draw_side(buf, upper, model, &shown, theme, depth);
            if events.height > 0 {
                draw_events(buf, events, model, &shown, theme);
            }
        }
    }

    draw_over(buf, area, model, theme);
    depth.apply(buf, theme);
}

/// Draws what lies over everything else, if there is something.
fn draw_over(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme) {
    match &model.mode {
        Mode::Help => {
            let page = match (model.clockwork(), model.overlook()) {
                (Some(_), _) => &overlay::ON_CLOCKS,
                (_, Some(_)) => &overlay::ON_LAND,
                _ => &overlay::ON_PANELS,
            };
            draw_help(buf, area, theme, page);
        }
        Mode::Confirm(target) => draw_confirm(buf, area, theme, &target.name, target.key.pid),
        Mode::Law(prompt) => {
            draw_law_prompt(buf, area, theme, prompt, &laws::NOTES, model.overlook().is_some());
        }
        Mode::Try(subject) => draw_try(buf, area, theme, subject, model),
        Mode::Normal | Mode::Search => {}
    }
}

fn draw_too_small(buf: &mut Buffer, area: Rect, theme: &Theme) {
    let msg = format!("omni needs {}×{} — this terminal is {}×{}", MIN_SIZE.0, MIN_SIZE.1, area.width, area.height);
    let y = area.y + area.height / 2;
    let w = (msg.chars().count() as u16).min(area.width);
    put(buf, area.x + (area.width - w) / 2, y, &msg, area.width, style(theme.text_dim));
}

fn draw_header(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme) {
    buf.set_style(area, Style::new().bg(theme.surface.color()));
    let h = &model.host;
    let mut x = put_bold(buf, area.x, area.y, " ◆ omni ", area.width, theme.accent);
    let cores = format!(" ×{}", h.logical_cores);
    // Among others it goes by the name it was given; what it calls itself comes after that.
    let host = match &model.name {
        Some(name) if **name != *h.hostname => format!(" {name} ({}) ", h.hostname),
        _ => format!(" {} ", h.hostname),
    };
    x = put_bold(buf, x, area.y, &host, area.right().saturating_sub(x), theme.text);
    // Most to least informative; the first that fits is shown, whole.
    let details = [format!("· {} · {}{cores}", h.os, h.cpu_brand), format!("· {}", h.os), String::new()];

    let ahead = model.ahead();
    let (badge, colour) = match (model.cursor, model.source) {
        _ if ahead > 0 => (format!(" » T+{} ", ahead_label(model, ahead)), theme.accent),
        (Some(seq), _) => {
            let latest = model.history.latest().map_or(0, |s| s.timestamp_ms);
            let at = model.history.snapshot(seq).map_or(latest, |s| s.timestamp_ms);
            (format!(" ⏸ T−{} ", span(latest.saturating_sub(at))), theme.warn)
        }
        (None, SourceKind::Live) => (" ● LIVE ".to_owned(), theme.ok),
        (None, SourceKind::Remote) => (" ● REMOTE ".to_owned(), theme.ok),
        (None, SourceKind::Synthetic) => (" ◆ DEMO ".to_owned(), theme.accent),
        (None, SourceKind::Replay) if model.finished => (" ■ END ".to_owned(), theme.text_dim),
        (None, SourceKind::Replay) => (" ▶ REPLAY ".to_owned(), theme.accent),
    };
    let badge_w = Span::raw(&badge).width() as u16;

    // Right-hand status cluster, from the right edge inwards. Where there is no room for all, the least important goes,
    // whole: the last number says who stays longest.
    let mut status: Vec<(String, Style, u8)> = Vec::with_capacity(5);
    if let Some(s) = model.shown() {
        let clock = Clock((s.timestamp_ms + model.history.pace_ms().unwrap_or(0) * ahead as u64) / 1000);
        status.push((format!(" {clock}Z "), style(theme.text_dim), 3));
    }
    if model.perf.frames > 0 {
        let [p50, p99] = [&model.perf.p50, &model.perf.p99].map(|p| p.estimate().unwrap_or(0.0) / 1000.0);
        status.push((format!(" frame {p50:.2}ms p99 {p99:.2}ms "), style(theme.muted), 0));
    }
    let own = h.observer_pid.zip(model.history.latest()).and_then(|(pid, s)| s.process(pid));
    if let Some(me) = own {
        status.push((format!(" self {:.1}% {} ", me.cpu, Bytes(me.memory)), style(theme.muted), 1));
    }
    if let Some(rec) = model.recording {
        let dot = if model.history.latest_seq().unwrap_or(0).is_multiple_of(2) { "●" } else { "○" };
        let look = style(theme.crit).add_modifier(Modifier::BOLD);
        status.push((format!(" {dot} REC {} ", Bytes(rec.bytes)), look, 4));
    }
    let interval = if model.source == SourceKind::Replay { "rec".to_owned() } else { fmt_interval(model.interval) };
    status.push((format!(" ⟳ {interval} "), style(theme.text_dim), 2));
    let width = |(text, ..): &(String, Style, u8)| Span::raw(text).width() as u16;
    let room = area.right().saturating_sub(x + badge_w);
    while status.iter().map(width).sum::<u16>() > room {
        let least = status.iter().enumerate().min_by_key(|(_, item)| item.2).map(|(i, _)| i);
        least.map(|i| status.remove(i));
    }
    let mut right = area.right();
    for (text, look, _) in &status {
        right = put_right(buf, right, area.y, text, *look);
    }
    let bx = right.saturating_sub(badge_w);
    buf.set_stringn(
        bx,
        area.y,
        &badge,
        badge_w as usize,
        Style::new().fg(theme.bg.color()).bg(colour.color()).add_modifier(Modifier::BOLD),
    );
    let room = usize::from(bx.saturating_sub(x + 1));
    if let Some(detail) = details.iter().find(|d| Span::raw(d.as_str()).width() <= room) {
        put(buf, x, area.y, detail, bx.saturating_sub(x + 1), style(theme.text_dim));
    }
}

fn draw_footer(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme) {
    buf.set_style(area, Style::new().bg(theme.surface.color()));
    let (shown, seen) = (model.shown_seq().unwrap_or(0), model.history.latest_seq().map_or(0, |s| s + 1));
    let text = format!(" #{shown} · {seen} samples ");
    let right = area.right().saturating_sub(Span::raw(&text).width() as u16);
    if let Some(flash) = &model.flash {
        let colour = match flash.severity {
            Severity::Info => theme.accent,
            Severity::Warn => theme.warn,
            Severity::Crit => theme.crit,
        };
        put_bold(buf, area.x + 1, area.y, &flash.text, area.width.saturating_sub(2), colour);
    } else {
        let hints: &[(&str, &str)] = match model.mode {
            Mode::Law(_) => &[("enter", "lay down"), ("esc", "cancel"), ("^w", "word"), ("^u", "line")],
            Mode::Search => &[
                ("type", "filter"),
                ("↑↓", "select"),
                ("enter", "keep"),
                ("esc", "clear"),
                ("^w", "word"),
                ("^u", "line"),
            ],
            Mode::Try(_) => &[("y", "begin"), ("esc", "cancel")],
            Mode::Confirm(_) => &[("y", "SIGTERM"), ("K", "SIGKILL"), ("esc", "cancel")],
            Mode::Help => &[("any key", "close")],
            // The most useful ones first: there may be no room for all.
            Mode::Normal if model.clockwork().is_some() => &[
                ("b", "panels"),
                ("↑↓", "which clock"),
                ("←→", "past/future"),
                ("enter", "a law for it"),
                ("o", "its land"),
                ("space", if model.paused() || model.ahead() > 0 { "live" } else { "pause" }),
                ("< >", "turn"),
                ("pgup/dn", "rise / sink"),
                ("+-", "closer / further"),
                ("click", "that clock or moment"),
            ],
            Mode::Normal if model.ahead() > 0 && model.overlook().is_some() => &[
                ("space", "live"),
                ("←→", "step"),
                ("o", "panels"),
                ("s", "sea level"),
                (":", "law"),
                ("< >", "turn"),
                ("d", "closest twin"),
                ("↑↓", "a row back / on"),
                ("⇧←→", "×10"),
                ("click", "go there"),
            ],
            Mode::Normal if model.ahead() > 0 => {
                &[("space", "live"), ("←→", "step"), ("d", "closest twin"), ("⇧←→", "×10"), ("click", "seek")]
            }
            Mode::Normal if model.overlook().is_some() => &[
                ("o", "panels"),
                ("←→", "past/future"),
                ("s", "sea level"),
                (":", "law"),
                ("< >", "turn"),
                ("↑↓", "a row back / on"),
                ("pgup/dn", "rise / sink"),
                (", .", "rows a little shorter / longer"),
                ("z", "twice as long"),
                ("0", "own rhythm"),
                ("c m n", "CPU / memory / network"),
                ("+-", "closer / further"),
                ("drag", "turn"),
                ("click", "go there"),
            ],
            Mode::Normal if model.atlas().is_some() => &[
                ("a", "table"),
                ("←→", "step"),
                ("↑↓", "select"),
                ("space", if model.paused() { "live" } else { "pause" }),
                ("⇧←→", "×10"),
                ("[]", "chapter"),
                ("w", if model.without.is_some() { "with it again" } else { "without" }),
                ("e", "experiment"),
                ("z", "zoom"),
                ("click", "select or seek"),
            ],
            Mode::Normal if model.paused() => &[
                ("space", "live"),
                ("←→", "step"),
                ("⇧←→", "×10"),
                ("w", if model.without.is_some() { "with it again" } else { "without" }),
                ("[]", "chapter"),
                ("d", "twin"),
                ("z", "zoom out"),
                ("home", "oldest"),
                ("click", "seek"),
            ],
            Mode::Normal => &[
                ("space", "pause"),
                ("←→", "past/future"),
                ("/", "search"),
                ("w", if model.without.is_some() { "with it again" } else { "without" }),
                ("e", "experiment"),
                (":", "law"),
                ("o", "overlook"),
                ("b", "hidden clocks"),
                ("a", "atlas"),
                ("z", "zoom"),
                ("C", "chapters"),
                ("u", "unwritten laws"),
                ("s", "sort"),
                ("t", "tree"),
                ("x", "signal"),
                ("T", "theme"),
                ("+-", "interval"),
                ("q", "quit"),
            ],
        };
        let wide = |(k, v): &(&str, &str)| (Span::raw(*k).width() + Span::raw(*v).width() + 3) as u16;
        // The key that explains all others is always there, and the way back to the other machines.
        let help = matches!(model.mode, Mode::Normal).then_some(("?", "help"));
        let back = (model.name.is_some() && help.is_some()).then_some(("M", "all machines"));
        let end = right.saturating_sub(1 + help.iter().chain(&back).map(wide).sum::<u16>());
        let mut x = area.x + 1;
        let mut write = |(k, v): &(&str, &str)| {
            let after = put_bold(buf, x, area.y, k, area.right() - x, theme.accent);
            x = put(buf, after, area.y, &format!(" {v}  "), area.right() - after, style(theme.text_dim));
            x
        };
        let mut at = area.x + 1;
        if let Some(back) = &back {
            at = write(back);
        }
        let end = end + back.as_ref().map_or(0, wide);
        // What is only watched is neither experimented on nor signalled.
        let idle = |key: &str| model.name.is_some() && matches!(key, "e" | "x");
        for hint in hints.iter().filter(|(key, _)| !idle(key)) {
            if at + wide(hint) > end {
                break;
            }
            at = write(hint);
        }
        if let Some(hint) = &help {
            write(hint);
        }
    }
    put_right(buf, area.right(), area.y, &text, style(theme.muted));
}

/// The reference's counterpart of the moment on display.
fn counterpart(model: &Model) -> Option<&Moment> {
    model.reference.as_ref()?.at(model.shown_seq()?).filter(|_| model.ahead() == 0)
}
