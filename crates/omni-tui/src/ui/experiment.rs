//! The experiment: what it is about to do, how far it is, and what it found.

use super::overlay::centered;
use super::theme::{Rgb, Theme};
use super::widgets::{TimeAxis, put, put_bold, put_right};
use super::{panel, span, style, title};
use crate::app::experiment::{Experiment, Findings, MISS, PAIRS, State, Subject, is_real};
use crate::app::{Model, fmt_interval};
use omni_core::fmt::{Bytes, Rate};
use omni_core::trial::Effect;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::Span;
use ratatui::widgets::{Clear, Widget};

/// Marks the stretches in which the program was paused, over a chart.
pub(super) fn draw_pauses(buf: &mut Buffer, chart: Rect, model: &Model, ax: TimeAxis, theme: &Theme) {
    if let Some(experiment) = &model.experiment {
        mark(buf, chart, ax, experiment.span(), |seq| experiment.paused_at(seq), theme.accent, theme);
    }
}

/// Marks those in which the job of `--lull` ran.
pub(super) fn draw_runs(buf: &mut Buffer, chart: Rect, model: &Model, ax: TimeAxis, theme: &Theme) {
    if let Some(lull) = &model.lull {
        mark(buf, chart, ax, (0, u64::MAX), |seq| lull.ran_at(seq), theme.ok, theme);
    }
}

/// Marks the samples between `first` and `last` that are `meant`.
fn mark(
    buf: &mut Buffer,
    chart: Rect,
    ax: TimeAxis,
    (first, last): (u64, u64),
    meant: impl Fn(u64) -> bool,
    tone: Rgb,
    theme: &Theme,
) {
    let w = usize::from(chart.width) * 2;
    let paused = |px: usize| {
        let Some(dot) = ax.dot_at(px, w) else { return false };
        let samples = (dot << ax.zoom).max(first)..=((dot + 1) << ax.zoom).saturating_sub(1).min(last).min(ax.latest);
        samples.into_iter().any(&meant)
    };
    let cursor = ax.cursor.and_then(|c| ax.px_of(c, w)).map(|px| px / 2);
    for c in 0..usize::from(chart.width) {
        let (line, share) = match (paused(2 * c), paused(2 * c + 1)) {
            (true, true) => ('▀', 0.16),
            (true, false) => ('▘', 0.08),
            (false, true) => ('▝', 0.08),
            _ => continue,
        };
        let x = chart.x + c as u16;
        if cursor != Some(c) {
            let tint = theme.surface.mix(tone, share).color();
            for y in chart.top()..chart.bottom() {
                buf[(x, y)].set_bg(tint);
            }
        }
        let cell = &mut buf[(x, chart.y)];
        if cell.symbol() != "▾" {
            cell.set_char(line).set_fg(tone.color());
        }
    }
}

/// Values on a line, in percent of a core, around a zero that is always on it.
struct Scale {
    lo: f64,
    hi: f64,
    x: u16,
    width: u16,
}

impl Scale {
    fn new(values: impl Iterator<Item = f64>, x: u16, width: u16) -> Self {
        let (lo, hi) = values.filter(|v| v.is_finite()).fold((0.0f64, 0.0f64), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let room = (hi - lo).max(1.0) * 0.04;
        Self { lo: lo - room, hi: hi + room, x, width }
    }

    /// The column of `v`, or the end it lies beyond.
    fn column(&self, v: f64) -> Result<u16, u16> {
        let last = f64::from(self.width.saturating_sub(1));
        let at = (v - self.lo) / (self.hi - self.lo) * last;
        if at < -0.5 {
            Err(self.x)
        } else if at > last + 0.5 {
            Err(self.x + last as u16)
        } else {
            Ok(self.x + at.round() as u16)
        }
    }

    fn zero(&self, buf: &mut Buffer, y: u16, theme: &Theme) {
        let (Ok(x) | Err(x)) = self.column(0.0);
        put(buf, x, y, "│", 1, style(theme.muted));
    }

    /// An effect and the interval around it.
    fn interval(&self, buf: &mut Buffer, y: u16, e: &Effect, tone: Rgb, theme: &Theme) {
        self.zero(buf, y, theme);
        let (low, high) = (self.column(e.low), self.column(e.high));
        let (Ok(from) | Err(from), Ok(to) | Err(to)) = (low, high);
        for x in from..=to {
            let cap = match (x == from, x == to) {
                (true, true) => "─",
                (true, _) => {
                    if low.is_ok() {
                        "├"
                    } else {
                        "‹"
                    }
                }
                (_, true) => {
                    if high.is_ok() {
                        "┤"
                    } else {
                        "›"
                    }
                }
                _ => "─",
            };
            put(buf, x, y, cap, 1, style(tone));
        }
        if let Ok(x) = self.column(e.mean) {
            // Hollow where nothing is shown, for whoever sees no colours.
            put_bold(buf, x, y, if is_real(e) { "●" } else { "○" }, 1, tone);
        }
    }
}

/// One effect on a scale of its own.
#[cfg(test)]
pub(super) fn draw_effect(buf: &mut Buffer, width: u16, e: &Effect, theme: &Theme) {
    Scale::new([e.low, e.high].into_iter(), 0, width).interval(buf, 0, e, theme.warn, theme);
}

fn signed(v: f64) -> String {
    // No "−0.0", and no hyphen for a minus.
    let text = format!("{:.1}", v.abs());
    if text == "0.0" { text } else { format!("{}{text}", if v < 0.0 { '−' } else { '+' }) }
}

/// The experiment in place of the panels beside or below the charts.
pub(super) fn draw_experiment(buf: &mut Buffer, area: Rect, model: &Model, experiment: &Experiment, theme: &Theme) {
    let subject = experiment.subject();
    let about = Span::styled(subject.name.to_string(), style(theme.text).add_modifier(Modifier::BOLD));
    let what = Span::styled(format!(" ({})", subject.key.pid), style(theme.muted));
    let inner = panel(buf, area, theme, title("EXPERIMENT", theme.accent, vec![about, what]), None);
    let mut y = inner.y;
    let (stretches, paused) = experiment.progress();
    let status = match experiment.state() {
        State::Running => {
            let left = experiment.left() * model.history.pace_ms().unwrap_or(1_000);
            format!("{} · {} left", if paused { "paused" } else { "running" }, span(left.next_multiple_of(1_000)))
        }
        State::Done(_) => "E hides this".to_owned(),
        State::Ended(_) => "given up".to_owned(),
    };
    let tone = if paused { theme.accent } else { theme.text_dim };
    if inner.height < 4 || inner.width < 30 {
        let text = match experiment.state() {
            State::Running => status,
            State::Done(found) => format!("{} {}", subject.name, found.verdict()),
            State::Ended(why) => format!("given up: {why}"),
        };
        for (y, line) in (inner.y..inner.bottom()).zip(wrap(&text, inner.width)) {
            put(buf, inner.x, y, &line, inner.width, style(theme.text));
        }
        return;
    }
    let right = put_right(buf, inner.right(), y, &status, style(tone));
    // What the coins have not decided yet nobody needs to know.
    let mut x = inner.x;
    let order: Vec<bool> = experiment.order().collect();
    for pair in 0..PAIRS {
        for half in [2 * pair, 2 * pair + 1] {
            let (mark, tone) = match order.get(half) {
                Some(true) => ("▄", theme.accent),
                Some(false) => ("█", theme.text_dim),
                None => ("·", theme.muted),
            };
            if x + 1 < right {
                let bold =
                    if half + 1 == stretches && experiment.is_running() { Modifier::BOLD } else { Modifier::empty() };
                put(buf, x, y, mark, 1, style(tone).add_modifier(bold));
            }
            x += 1;
        }
        x += 1;
    }
    y += 1;
    match experiment.state() {
        State::Running => {
            draw_pairs(buf, Rect { y: y + 1, height: inner.bottom() - y - 1, ..inner }, experiment, theme);
        }
        State::Done(found) => {
            draw_findings(buf, Rect { y, height: inner.bottom() - y, ..inner }, subject, found, theme);
        }
        State::Ended(why) => {
            put(buf, inner.x, y + 1, why, inner.width, style(theme.warn));
            put(buf, inner.x, y + 2, "no verdict without all pairs", inner.width, style(theme.muted));
        }
    }
}

/// Columns of a list of effects: names, values, and the rest for the scale.
fn columns(inner: Rect) -> (u16, u16, u16) {
    let name = (inner.width * 2 / 5).clamp(12, 24);
    (name, inner.x + name + 8, inner.x + name + 10)
}

/// While it runs: the difference in every pair that is complete, and no verdict.
fn draw_pairs(buf: &mut Buffer, inner: Rect, experiment: &Experiment, theme: &Theme) {
    let (name_w, value_right, scale_x) = columns(inner);
    let pairs = experiment.pairs();
    let scale = Scale::new(pairs.iter().flatten().copied(), scale_x, inner.right().saturating_sub(scale_x));
    let rows = ["itself", "all others"];
    for ((y, name), d) in (inner.y..inner.bottom()).zip(rows).zip(&pairs) {
        put(buf, inner.x, y, name, name_w, style(theme.text));
        scale.zero(buf, y, theme);
        for v in d {
            let (Ok(x) | Err(x)) = scale.column(*v);
            put(buf, x, y, "•", 1, style(theme.accent));
        }
        if let Some(last) = d.last() {
            put_right(buf, value_right, y, &signed(*last), style(theme.text_dim));
        }
    }
    let note = "a dot per pair: % of a core with it minus without it. The verdict waits for all pairs: \
                who peeks finds what they hope for.";
    for (y, note) in (inner.y + 3..inner.bottom()).zip(wrap(note, inner.width)) {
        put(buf, inner.x, y, &note, inner.width, style(theme.muted));
    }
}

fn draw_findings(buf: &mut Buffer, inner: Rect, subject: &Subject, found: &Findings, theme: &Theme) {
    let mut y = inner.y;
    for line in wrap(&format!("{} {}", subject.name, found.verdict()), inner.width) {
        put_bold(buf, inner.x, y, &line, inner.width, theme.text);
        y += 1;
    }
    let (name_w, value_right, scale_x) = columns(inner);
    // A small terminal has better use for the lines around the list.
    let roomy = inner.height >= 9;
    if roomy {
        put(buf, inner.x, y, "% OF A CORE", name_w, style(theme.muted));
        let room = inner.right().saturating_sub(scale_x);
        let head = if room < 17 { "DIFFERENCE" } else { "WITH IT − WITHOUT" };
        put(buf, scale_x, y, head, room, style(theme.muted));
        y += 1;
    }

    // First itself, then what it moves, and last what may be weather.
    let sums = [("all others", &found.others), ("whole machine", &found.machine)];
    let mut list = vec![("itself", &found.own)];
    list.extend(sums.iter().filter(|(_, e)| is_real(e)));
    list.extend(found.moved.iter().map(|(name, e)| (&**name, e)));
    // Where nothing is shown, the interval may be wide: it runs off the scale.
    let ends: Vec<f64> = list.iter().flat_map(|(_, e)| [e.low, e.high]).collect();
    let ends = ends.into_iter();
    list.extend(sums.iter().filter(|(_, e)| !is_real(e)));
    let scale = Scale::new(ends, scale_x, inner.right().saturating_sub(scale_x));
    let note_y = inner.bottom() - u16::from(roomy);
    let total = list.len();
    for ((name, e), row) in list.into_iter().zip(0usize..) {
        if y >= note_y {
            break;
        }
        if y + 1 == note_y && row + 1 < total {
            put(buf, inner.x, y, &format!("… and {} more", total - row), inner.width, style(theme.muted));
            y += 1;
            break;
        }
        let tone = match e {
            _ if row == 0 => theme.accent,
            e if !is_real(e) => theme.muted,
            e if e.mean > 0.0 => theme.warn,
            _ => theme.ok,
        };
        let clear = row == 0 || is_real(e);
        put(buf, inner.x, y, name, name_w, style(if clear { theme.text } else { theme.muted }));
        put_right(buf, value_right, y, &signed(e.mean), style(if clear { theme.text } else { theme.muted }));
        scale.interval(buf, y, e, tone, theme);
        y += 1;
    }
    let late = found.catches_up().map(|_| "It may be catching up: it moves less when left alone.".to_owned());
    for text in rest(found).chain(late) {
        if y < note_y {
            put(buf, inner.x, y, &text, inner.width, style(theme.text));
            y += 1;
        }
    }
    let note = format!("{} watched · ○ not shown · errs in ≤{:.0}%", found.tested, MISS * 100.0);
    if roomy {
        put(buf, inner.x, note_y, &note, inner.width, style(theme.muted));
    }
}

/// What else moved, in units of its own.
fn rest(found: &Findings) -> impl Iterator<Item = String> + '_ {
    let bytes: fn(u64) -> String = |v| Bytes(v).to_string();
    let rate: fn(u64) -> String = |v| Rate(v).to_string();
    let kinds = [("memory", bytes), ("received", rate), ("sent", rate)];
    found.rest.iter().zip(kinds).filter(|(e, _)| is_real(e)).map(|(e, (name, unit))| {
        let sign = if e.mean < 0.0 { '−' } else { '+' };
        format!("{name} {sign}{}", unit(e.mean.abs() as u64))
    })
}

/// Breaks a sentence into lines of at most `width`.
fn wrap(text: &str, width: u16) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().map_or(0, |line| Span::raw(line.as_str()).width());
        if line > 0 && line + 1 + Span::raw(word).width() > usize::from(width) {
            lines.push(String::new());
        }
        if let Some(line) = lines.last_mut() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

/// Asks before a process is paused.
pub(super) fn draw_try(buf: &mut Buffer, area: Rect, theme: &Theme, subject: &Subject, model: &Model) {
    let r = centered(area, 64, if subject.shell.is_some() { 12 } else { 10 });
    Clear.render(r, buf);
    let inner = panel(buf, r, theme, title("EXPERIMENT", theme.accent, vec![]), None);
    let (x, w) = (inner.x + 2, inner.width.saturating_sub(4));
    let with = match subject.below {
        0 => String::new(),
        1 => " and the process below it".to_owned(),
        n => format!(" and the {n} processes below it"),
    };
    let mut y = inner.y + 1;
    let end = put(buf, x, y, "What does ", w, style(theme.text));
    let end = put_bold(buf, end, y, &subject.name, w.saturating_sub(end - x + 7), theme.text);
    put(buf, end, y, " cause?", 7, style(theme.text));
    y += 1;
    let (stretch, total) = Experiment::lasts(model.interval);
    let plan = [
        format!("omni pauses it{with}"),
        format!(
            "{PAIRS} times for {} within {}, at moments that coins decide",
            fmt_interval(stretch),
            span(total.as_millis() as u64)
        ),
        format!("(at most {} on end), and watches what the others do.", fmt_interval(stretch * 2)),
    ];
    for line in &plan {
        put(buf, x, y, line, w, style(theme.text_dim));
        y += 1;
    }
    if let Some(shell) = &subject.shell {
        put(buf, x, y, &format!("{shell} started it and will call it suspended:"), w, style(theme.warn));
        put(buf, x, y + 1, "type fg there afterwards.", w, style(theme.warn));
        y += 2;
    }
    let mut x = x;
    for (k, v, c) in [("y", " begin   ", theme.accent), ("esc", " cancel", theme.text_dim)] {
        x = put_bold(buf, x, y + 1, k, 4, c);
        x = put(buf, x, y + 1, v, 12, style(theme.text_dim));
    }
}
