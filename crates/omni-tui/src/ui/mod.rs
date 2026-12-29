//! The view: a pure function from [`Model`] to a frame.
//!
//! The only state the view keeps ([`ViewState`]) is presentational — scroll
//! offset, scratch rasters, and a [`HitMap`] of where interactive things were
//! drawn, which the runtime uses to translate raw mouse coordinates into
//! semantic [`Msg`]s *before* they reach the reducer.

pub mod svg;
pub mod theme;
pub mod widgets;

use crate::app::events::Severity;
use crate::app::outlook::episodes;
use crate::app::procs::{SortKey, tree_prefix};
use crate::app::reference::{Moment, Reference};
use crate::app::{Mode, Model, fmt_interval};
use omni_collect::{ProcState, Snapshot, SourceKind};
use omni_core::fmt::{Bytes, Clock, Rate, Uptime};
use omni_core::forecast::{Band, EXPERT_NAMES, Fan, HORIZON};
use omni_core::{FuzzyMatcher, Ring};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Widget};
use theme::{ColorDepth, Gradient, Rgb, Theme};
use widgets::{
    ChartStyle, CloudAxis, Scratch, TimeAxis, area_chart, cloud, heatmap, newer_than, put, put_bold, put_right, shade,
    slim_gauge, sparkline, trace, up_to,
};

use crate::app::Msg;

/// Smallest terminal the full UI is laid out for.
pub const MIN_SIZE: (u16, u16) = (60, 16);

/// Where the interactive regions of the last frame were drawn.
#[derive(Clone, Debug, Default)]
pub struct HitMap {
    table: Option<(Rect, usize)>,
    charts: Vec<(Rect, TimeAxis)>,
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
}

impl ViewState {
    /// Translates a mouse event into a message, using the last frame's layout.
    #[must_use]
    pub fn hit_test(&self, ev: MouseEvent) -> Option<Msg> {
        let pos = Position::new(ev.column, ev.row);
        let over_table = self.hit.table.filter(|(r, _)| r.contains(pos));
        let over_chart = self.hit.charts.iter().find(|(r, _)| r.contains(pos));
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some((r, offset)) = over_table {
                    return Some(Msg::SelectRow(offset + usize::from(ev.row - r.y)));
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
                } else {
                    over_chart.map(|(_, axis)| {
                        let at = axis.cursor.unwrap_or(axis.latest);
                        Msg::Seek(if down { at.saturating_add(1) } else { at.saturating_sub(1) })
                    })
                }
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

fn age_label(ms: u64) -> String {
    let s = ms / 1000;
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m{:02}s", s / 60, s % 60)
    } else {
        format!("{}h{:02}m", s / 3600, (s % 3600) / 60)
    }
}

/// How far ahead `h` samples are, at the pace of the newest ones.
fn ahead_label(model: &Model, h: usize) -> String {
    let ms = model.history.pace_ms().unwrap_or(model.interval.as_millis() as u64) * h as u64;
    if ms < 10_000 && !ms.is_multiple_of(1000) { format!("{:.1}s", ms as f64 / 1000.0) } else { age_label(ms) }
}

/// Splits a chart into past and future. The future is as wide as the forecast
/// reaches but takes no more than three tenths, unless the cursor walks further;
/// one sample is one dot column.
fn split_future(area: Rect, model: &Model) -> [Rect; 2] {
    let walked = (model.ahead() as u16).div_ceil(2).min(area.width * 2 / 3);
    let future = if model.outlook.is_some() { (area.width * 3 / 10).max(walked).min(HORIZON as u16 / 2) } else { 0 };
    Layout::horizontal([Constraint::Fill(1), Constraint::Length(future)]).areas(area)
}

/// Draws the forecast issued at the moment on display: over the future, and
/// when travelling back over what has happened since. Makes the future clickable.
#[allow(clippy::too_many_arguments)]
fn draw_future(
    buf: &mut Buffer,
    [past, future]: [Rect; 2],
    model: &Model,
    values: &Ring<f32>,
    fan: Option<&Fan>,
    gradient: &Gradient,
    theme: &Theme,
    state: &mut ViewState,
) {
    let (Some(latest), Some(shown)) = (model.history.latest_seq(), model.shown_seq()) else { return };
    if future.width == 0 {
        return;
    }
    let cursor = shown + model.ahead() as u64;
    let edge = model.edge(usize::from(past.width) * 2);
    if let Some(fan) = fan {
        let axis = CloudAxis { past: past.width, edge, latest, origin: shown, cursor };
        let whole = Rect { width: past.width + future.width, ..past };
        cloud(buf, whole, values, fan, axis, gradient, theme, &mut state.scratch);
    }
    // The border between what is known and what is not.
    for y in future.y..future.bottom() {
        if buf[(future.x, y)].symbol() == " " {
            put(buf, future.x, y, "┊", 1, style(theme.border));
        }
    }
    let reach = u64::from(future.width) * 2;
    state.hit.charts.push((future, TimeAxis { latest: edge + reach, cursor: Some(cursor) }));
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
        let msg = format!("omni needs {}×{} — this terminal is {}×{}", MIN_SIZE.0, MIN_SIZE.1, area.width, area.height);
        let y = area.y + area.height / 2;
        let w = (msg.chars().count() as u16).min(area.width);
        put(buf, area.x + (area.width - w) / 2, y, &msg, area.width, style(theme.text_dim));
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

    let compact = area.width < 120 || area.height < 34;
    if compact {
        let [top, mid, bottom] =
            Layout::vertical([Constraint::Percentage(34), Constraint::Percentage(26), Constraint::Fill(1)]).areas(body);
        draw_cpu(buf, top, model, &shown, theme, state);
        let [mem, net] = Layout::horizontal([Constraint::Percentage(45), Constraint::Fill(1)]).areas(mid);
        draw_memory(buf, mem, model, &shown, theme, depth, state);
        draw_network(buf, net, model, theme, state);
        draw_processes(buf, bottom, model, &shown, theme, depth, state);
    } else {
        let [top, mid, bottom] =
            Layout::vertical([Constraint::Percentage(36), Constraint::Percentage(25), Constraint::Fill(1)]).areas(body);
        let [cpu, cores] = Layout::horizontal([Constraint::Percentage(62), Constraint::Fill(1)]).areas(top);
        draw_cpu(buf, cpu, model, &shown, theme, state);
        draw_cores(buf, cores, model, &shown, theme, depth);
        let [mem, net, storage] =
            Layout::horizontal([Constraint::Percentage(31), Constraint::Percentage(38), Constraint::Fill(1)])
                .areas(mid);
        draw_memory(buf, mem, model, &shown, theme, depth, state);
        draw_network(buf, net, model, theme, state);
        draw_storage(buf, storage, model, &shown, theme, depth);
        let [procs, side] = Layout::horizontal([Constraint::Percentage(63), Constraint::Fill(1)]).areas(bottom);
        draw_processes(buf, procs, model, &shown, theme, depth, state);
        let [inspector, events] = Layout::vertical([Constraint::Length(9), Constraint::Fill(1)]).areas(side);
        draw_inspector(buf, inspector, model, &shown, theme);
        draw_events(buf, events, model, &shown, theme);
    }

    match &model.mode {
        Mode::Help => draw_help(buf, area, theme),
        Mode::Confirm(target) => draw_confirm(buf, area, theme, &target.name, target.key.pid),
        Mode::Normal | Mode::Search => {}
    }
    depth.apply(buf, theme);
}

fn draw_header(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme) {
    buf.set_style(area, Style::new().bg(theme.surface.color()));
    let h = &model.host;
    let mut x = put_bold(buf, area.x, area.y, " ◆ omni ", area.width, theme.accent);
    let cores = format!(" ×{}", h.logical_cores);
    let host = format!(" {} ", h.hostname);
    x = put_bold(buf, x, area.y, &host, area.right().saturating_sub(x), theme.text);
    // Most to least informative; the first that fits is shown, whole.
    let details = [format!("· {} · {}{cores}", h.os, h.cpu_brand), format!("· {}", h.os), String::new()];

    // Right-hand status cluster, built from the right edge inwards.
    let mut right = area.right();
    let shown = model.shown();
    if let Some(s) = shown {
        let ahead = model.history.pace_ms().unwrap_or(0) * model.ahead() as u64;
        let clock = Clock((s.timestamp_ms + ahead) / 1000);
        right = put_right(buf, right, area.y, &format!(" {clock}Z "), style(theme.text_dim));
    }
    if model.perf.frames > 0 {
        let p99 = model.perf.p99.estimate().unwrap_or(0.0) / 1000.0;
        let text = format!(" frame {:.2}ms p99 {:.2}ms ", model.perf.last.as_secs_f64() * 1000.0, p99);
        right = put_right(buf, right, area.y, &text, style(theme.muted));
    }
    if let (Some(pid), Some(s)) = (h.observer_pid, model.history.latest()) {
        if let Some(me) = s.process(pid) {
            let text = format!(" self {:.1}% {} ", me.cpu, Bytes(me.memory));
            right = put_right(buf, right, area.y, &text, style(theme.muted));
        }
    }
    if let Some(rec) = model.recording {
        let blink = model.history.latest_seq().unwrap_or(0).is_multiple_of(2);
        let dot = if blink { "●" } else { "○" };
        right = put_right(
            buf,
            right,
            area.y,
            &format!(" {dot} REC {} ", Bytes(rec.bytes)),
            style(theme.crit).add_modifier(Modifier::BOLD),
        );
    }
    let interval = if model.source == SourceKind::Replay { "rec".to_owned() } else { fmt_interval(model.interval) };
    right = put_right(buf, right, area.y, &format!(" ⟳ {interval} "), style(theme.text_dim));
    let ahead = model.ahead();
    let (badge, colour) = match (model.cursor, model.source) {
        _ if ahead > 0 => (format!(" » T+{} ", ahead_label(model, ahead)), theme.accent),
        (Some(seq), _) => {
            let latest = model.history.latest().map_or(0, |s| s.timestamp_ms);
            let at = model.history.snapshot(seq).map_or(latest, |s| s.timestamp_ms);
            (format!(" ⏸ T−{} ", age_label(latest.saturating_sub(at))), theme.warn)
        }
        (None, SourceKind::Live) => (" ● LIVE ".to_owned(), theme.ok),
        (None, SourceKind::Synthetic) => (" ◆ DEMO ".to_owned(), theme.accent),
        (None, SourceKind::Replay) if model.finished => (" ■ END ".to_owned(), theme.text_dim),
        (None, SourceKind::Replay) => (" ▶ REPLAY ".to_owned(), theme.accent),
    };
    let badge_w = Span::raw(&badge).width() as u16;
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
    if let Some(flash) = &model.flash {
        let colour = match flash.severity {
            Severity::Info => theme.accent,
            Severity::Warn => theme.warn,
            Severity::Crit => theme.crit,
        };
        put_bold(buf, area.x + 1, area.y, &flash.text, area.width.saturating_sub(2), colour);
    } else {
        let hints: &[(&str, &str)] = match model.mode {
            Mode::Search => &[
                ("type", "filter"),
                ("↑↓", "select"),
                ("enter", "keep"),
                ("esc", "clear"),
                ("^w", "word"),
                ("^u", "line"),
            ],
            Mode::Confirm(_) => &[("y", "SIGTERM"), ("K", "SIGKILL"), ("esc", "cancel")],
            Mode::Help => &[("any key", "close")],
            Mode::Normal if model.ahead() > 0 => &[
                ("←→", "step"),
                ("⇧←→", "×10"),
                ("d", "closest twin"),
                ("end/space", "live"),
                ("click", "seek"),
                ("?", "help"),
            ],
            Mode::Normal if model.paused() => &[
                ("←→", "step"),
                ("⇧←→", "×10"),
                ("d", "twin"),
                ("home", "oldest"),
                ("end/space", "live"),
                ("click", "seek"),
                ("?", "help"),
            ],
            Mode::Normal => &[
                ("/", "search"),
                ("s", "sort"),
                ("t", "tree"),
                ("x", "signal"),
                ("space", "pause"),
                ("←→", "past/future"),
                ("+-", "interval"),
                ("T", "theme"),
                ("?", "help"),
                ("q", "quit"),
            ],
        };
        let mut x = area.x + 1;
        for (k, v) in hints {
            if x + (k.len() + v.len() + 3) as u16 > area.right().saturating_sub(24) {
                break;
            }
            x = put_bold(buf, x, area.y, k, area.right() - x, theme.accent);
            x = put(buf, x, area.y, &format!(" {v}  "), area.right() - x, style(theme.text_dim));
        }
    }
    let (first, latest) = (model.history.first_seq(), model.history.latest_seq().unwrap_or(0));
    let shown = model.shown_seq().unwrap_or(0);
    let text = format!(" #{shown} · {}/{} samples ", latest + 1 - first.min(latest + 1), model.history.capacity());
    put_right(buf, area.right(), area.y, &text, style(theme.muted));
}

/// Draws the reference recording's `value` over a chart that ends at `edge`, each
/// moment where its counterpart is.
fn draw_reference(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    edge: u64,
    value: fn(&Moment) -> f32,
    theme: &Theme,
    state: &mut ViewState,
) {
    let Some(reference) = &model.reference else { return };
    let first = model.history.first_seq();
    let seq_at = |px: u64| (edge + px + 1).checked_sub(u64::from(area.width) * 2).filter(|&seq| seq >= first);
    let values = (0..).map(|px| reference.at(seq_at(px)?).map(value));
    trace(buf, area, values, theme.text, &mut state.scratch);
}

/// The reference's counterpart of the moment on display.
fn counterpart(model: &Model) -> Option<&Moment> {
    model.reference.as_ref()?.at(model.shown_seq()?).filter(|_| model.ahead() == 0)
}

/// The time axis of a chart `span` samples wide.
fn axis(model: &Model, span: usize) -> TimeAxis {
    TimeAxis { latest: model.edge(span), cursor: model.cursor.and_then(|c| model.history.clamp_seq(c)) }
}

fn draw_cpu(buf: &mut Buffer, area: Rect, model: &Model, shown: &Snapshot, theme: &Theme, state: &mut ViewState) {
    let h = &model.history;
    let issued = model.shown_seq().and_then(|seq| model.outlook.as_ref()?.at(seq));
    let fan = issued.and_then(|i| i.cpu.as_ref());
    let expected = fan.and_then(|f| f.at(model.ahead()));
    let rest = expected.map_or_else(
        || {
            vec![
                Span::styled(format!("{:.1}%", shown.cpu.total), style(theme.text).add_modifier(Modifier::BOLD)),
                Span::styled(
                    counterpart(model).map_or_else(
                        || {
                            let [a, b, c] = shown.cpu.load;
                            format!("  load {a:.2} {b:.2} {c:.2}")
                        },
                        |was| format!("  was {:.1}%", was.cpu),
                    ),
                    style(theme.text_dim),
                ),
            ]
        },
        |band| band_spans(band, theme),
    );
    let marks = model.events.cpu_marks().total_pushed();
    let right = (marks > 0).then(|| {
        let noun = if marks == 1 { "anomaly" } else { "anomalies" };
        Line::from(Span::styled(format!(" ▾ {marks} {noun} "), style(theme.warn)))
    });
    let inner = panel(buf, area, theme, title("CPU", theme.accent, rest), right);
    if inner.height < 2 {
        return;
    }
    let [chart, stats] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    let split = split_future(chart, model);
    let [chart, future] = split;
    let ax = axis(model, usize::from(chart.width) * 2);
    let marks = model.events.cpu_marks().iter().copied();
    let cs = ChartStyle { lo: 0.0, hi: 100.0, gradient: &theme.cpu, inverted: false, grid: &[0.25, 0.5, 0.75] };
    area_chart(buf, chart, h.cpu.values(), cs, ax, marks, theme, &mut state.scratch);
    state.hit.charts.push((chart, ax));
    draw_future(buf, split, model, h.cpu.values(), fan, &theme.cpu, theme, state);
    draw_reference(buf, chart, model, ax.latest, |was| was.cpu, theme, state);
    draw_verdict(buf, future, model, shown, fan, theme);
    put(buf, chart.x, chart.y, "100", 3, style(theme.muted));
    if chart.height >= 5 {
        put(buf, chart.x, chart.y + chart.height / 2, " 50", 3, style(theme.muted));
    }

    let f = |v: Option<f64>| v.map_or_else(|| "—".to_owned(), |v| format!("{v:.1}%"));
    let parts = [
        ("avg", f(h.cpu.mean())),
        ("σ", h.cpu.std_dev().map_or_else(|| "—".into(), |v| format!("{v:.1}"))),
        ("p95", f(h.cpu.p95())),
        ("peak", f(h.cpu.peak())),
        ("ewma", f(h.cpu.smoothed())),
    ];
    let mut x = stats.x;
    for (k, v) in parts {
        x = put(buf, x, stats.y, k, stats.right().saturating_sub(x), style(theme.muted));
        x = put(buf, x + 1, stats.y, &v, stats.right().saturating_sub(x + 1), style(theme.text_dim));
        x += 3;
    }
    let window = format!("window {}", Uptime(window_ms(model, ax.latest, usize::from(chart.width) * 2) / 1000));
    put_right(buf, stats.right(), stats.y, &window, style(theme.muted));
}

/// The time covered by the `span` samples up to `edge`, by their own clock: a
/// replay runs at the pace of its recording, and the interval may have changed.
fn window_ms(model: &Model, edge: u64, span: usize) -> u64 {
    let h = &model.history;
    let first = (edge + 1).saturating_sub(span as u64).max(h.first_seq());
    let times = (first..=edge).filter_map(|seq| h.snapshot(seq)).map(|s| s.timestamp_ms);
    // Step by step, so that a clock that was set back costs one step, not the window.
    let covered: u64 = times.clone().zip(times.skip(1)).map(|(a, b)| b.saturating_sub(a)).sum();
    // The first sample stands for the interval before it, too.
    covered + h.pace_ms().unwrap_or(model.interval.as_millis() as u64)
}

/// The first large change the medians of `fan` lead to: when, and to what level.
fn turn(fan: &Fan, now: f64) -> Option<(usize, u16)> {
    const LARGE: f64 = 20.0;
    let first = fan.bands().iter().position(|b| (pct(b.median) - now).abs() >= LARGE)?;
    // Report the level it settles at, not the first step over the threshold.
    let settled = fan.bands()[first..].iter().take(10).map(|b| b.median);
    let level = if pct(fan.bands()[first].median) > now { settled.max() } else { settled.min() };
    Some((first + 1, level?))
}

/// Words for the future part of the CPU chart: what is coming, and how far the
/// forecast is to be believed.
fn draw_verdict(buf: &mut Buffer, area: Rect, model: &Model, shown: &Snapshot, fan: Option<&Fan>, theme: &Theme) {
    let Some(outlook) = &model.outlook else { return };
    let (Some(latest), Some(seq)) = (model.history.latest_seq(), model.shown_seq()) else { return };
    let (headline, tone, detail) = if let Some(fan) = fan.filter(|_| latest - seq >= HORIZON as u64) {
        // Everything this forecast said has been put to the test.
        let actual = |h: usize| model.history.cpu.at(seq + h as u64).map(|v| (v * 100.0).round() as u16);
        let held = |&h: &usize| fan.at(h).zip(actual(h)).is_some_and(|(b, x)| (b.outer.0..=b.outer.1).contains(&x));
        let held = (1..=HORIZON).filter(held).count();
        (format!("kept {held} of {HORIZON}"), theme.text, "the forecast made then".to_owned())
    } else if let Some(fan) = fan {
        let (headline, tone) = match turn(fan, f64::from(shown.cpu.total)) {
            Some((h, level)) if pct(level) > f64::from(shown.cpu.total) => {
                (format!("▲ {:.0}% in {}", pct(level), ahead_label(model, h)), theme.warn)
            }
            Some((h, level)) => (format!("▽ {:.0}% in {}", pct(level), ahead_label(model, h)), theme.ok),
            None => (format!("steady for {}", ahead_label(model, HORIZON)), theme.text),
        };
        let held = outlook.held().map(|(share, _)| format!("promised 90%, kept {:.0}%", share * 100.0));
        (headline, tone, held.unwrap_or_default())
    } else {
        ("learning".to_owned(), theme.text, format!("{} of 30 samples", outlook.seen()))
    };
    let width = area.width.saturating_sub(2);
    let line = |buf: &mut Buffer, y: u16, text: &str, s: Style| {
        if y < area.bottom() && Span::raw(text).width() <= usize::from(width) {
            put(buf, area.x + 1, y, &format!(" {text} "), width + 1, s);
        }
    };
    line(buf, area.y, &headline, style(tone).add_modifier(Modifier::BOLD));
    line(buf, area.y + 1, &detail, style(theme.muted));
}

fn draw_cores(buf: &mut Buffer, area: Rect, model: &Model, shown: &Snapshot, theme: &Theme, depth: ColorDepth) {
    let hottest = shown.cpu.per_core.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1));
    let mut rest = vec![Span::styled(
        format!(
            "{} logical{}",
            shown.cpu.per_core.len(),
            model.host.physical_cores.map_or_else(String::new, |p| format!(" / {p} physical"))
        ),
        style(theme.text_dim),
    )];
    rest.extend(still_now(model, theme));
    let right = hottest.map(|(i, v)| Line::from(Span::styled(format!(" hottest #{i} {v:.0}% "), style(theme.muted))));
    let inner = panel(buf, area, theme, title("CORES", theme.accent, rest), right);
    if inner.height < 2 || inner.width < 8 {
        return;
    }
    let [map, legend] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);

    let cores = model.history.cores();
    let n = cores.len().max(1);
    let pixel_rows = usize::from(map.height) * 2;
    // One terminal row per core when it fits: label them.
    let labelled = n * 2 <= pixel_rows && n <= usize::from(map.height);
    let gutter = if labelled { 3 } else { 0 };
    let heat_area = Rect { x: map.x + gutter, width: map.width.saturating_sub(gutter), ..map };
    let ax = axis(model, usize::from(heat_area.width));
    let newer = newer_than(model.history.cpu.values(), ax.latest);
    let cursor = ax.cursor.and_then(|c| ax.px_of(c, usize::from(heat_area.width)));
    if labelled {
        // Give each core a full row (two pixel rows), drawn as its own band.
        let top = map.y + (map.height - n as u16) / 2;
        for (i, ring) in cores.iter().enumerate() {
            let row = Rect { y: top + i as u16, height: 1, ..heat_area };
            heatmap(buf, row, std::slice::from_ref(ring), newer, cursor, theme, depth);
            // Repeat the band into the lower half of the cell too.
            let halves = if depth == ColorDepth::Monochrome { 0 } else { row.width };
            for c in 0..halves {
                let cell = &mut buf[(row.x + c, row.y)];
                cell.bg = cell.fg;
                if cursor == Some(usize::from(c)) {
                    cell.set_char('┃');
                    cell.set_fg(theme.text.color());
                } else {
                    cell.set_char(' ');
                }
            }
            put_right(buf, map.x + gutter - 1, row.y, &i.to_string(), style(theme.muted));
        }
    } else {
        heatmap(buf, heat_area, cores, newer, cursor, theme, depth);
    }

    // Legend: a gradient strip from idle to saturated.
    let lw = legend.width.saturating_sub(10);
    let x = put(buf, legend.x, legend.y, "idle ", 5, style(theme.muted));
    for i in 0..lw {
        let t = (f64::from(i) + 0.5) / f64::from(lw.max(1));
        let cell = &mut buf[(x + i, legend.y)];
        cell.set_char(if depth == ColorDepth::Monochrome { shade(t) } else { '▬' });
        cell.set_fg(theme.heat.at(t).color());
    }
    put(buf, x + lw, legend.y, " 100%", 5, style(theme.muted));
}

fn draw_memory(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    shown: &Snapshot,
    theme: &Theme,
    depth: ColorDepth,
    state: &mut ViewState,
) {
    let m = &shown.memory;
    let issued = model.shown_seq().and_then(|seq| model.outlook.as_ref()?.at(seq));
    let fan = issued.and_then(|i| i.mem.as_ref());
    let expected = fan.and_then(|f| f.at(model.ahead()));
    let rest = expected.map_or_else(
        || {
            let was = counterpart(model).map_or_else(String::new, |was| format!("  was {:.0}%", was.mem));
            vec![Span::styled(format!("{} / {}{was}", Bytes(m.used), Bytes(m.total)), style(theme.text_dim))]
        },
        |band| band_spans(band, theme),
    );
    let used = expected.map_or(m.used_pct(), |band| pct(band.median));
    let right = Line::from(Span::styled(format!(" {used:.0}% "), style(theme.text).add_modifier(Modifier::BOLD)));
    let inner = panel(buf, area, theme, title("MEMORY", theme.accent, rest), Some(right));
    if inner.height < 2 || inner.width < 16 {
        return;
    }
    let bars = [("RAM ", used, format!(" {used:>4.1}%")), ("SWAP", m.swap_pct(), format!(" {:>4.1}%", m.swap_pct()))];
    for (i, (label, pct, text)) in bars.iter().enumerate() {
        let y = inner.y + i as u16;
        if y >= inner.bottom() {
            break;
        }
        put(buf, inner.x, y, label, 4, style(theme.text_dim));
        let gw = inner.width.saturating_sub(4 + 1 + 7);
        slim_gauge(buf, Rect::new(inner.x + 5, y, gw, 1), pct / 100.0, &theme.mem, depth.track(theme.surface_alt));
        put(buf, inner.x + 5 + gw, y, text, 7, style(theme.text));
    }
    if inner.height > 3 {
        let chart = Rect { y: inner.y + 2, height: inner.height - 2, ..inner };
        let split = split_future(chart, model);
        let ax = axis(model, usize::from(split[0].width) * 2);
        let cs = ChartStyle { lo: 0.0, hi: 100.0, gradient: &theme.mem, inverted: false, grid: &[0.5] };
        let values = model.history.mem.values();
        area_chart(buf, split[0], values, cs, ax, std::iter::empty(), theme, &mut state.scratch);
        state.hit.charts.push((split[0], ax));
        draw_future(buf, split, model, values, fan, &theme.mem, theme, state);
        draw_reference(buf, split[0], model, ax.latest, |was| was.mem, theme, state);
    }
}

fn draw_network(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme, state: &mut ViewState) {
    let h = &model.history;
    let seq = model.shown_seq().unwrap_or(0);
    let (rx, tx) = (h.rx.at(seq).unwrap_or(0.0) as u64, h.tx.at(seq).unwrap_or(0.0) as u64);
    let mut rest = vec![
        Span::styled(format!("↓ {}", Rate(rx)), style(theme.rx.at(0.8)).add_modifier(Modifier::BOLD)),
        Span::styled(format!("  ↑ {}", Rate(tx)), style(theme.tx.at(0.8)).add_modifier(Modifier::BOLD)),
    ];
    rest.extend(still_now(model, theme));
    let inner = panel(buf, area, theme, title("NETWORK", theme.accent, rest), None);
    if inner.height < 3 {
        return;
    }
    let [chart, totals] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    // Scale to the visible window's peak, rounded up to a power of two so
    // the axis label is always a round binary unit.
    let w = usize::from(chart.width) * 2;
    let ax = axis(model, w);
    let rates = up_to(h.rx.values(), ax.latest, w).chain(up_to(h.tx.values(), ax.latest, w));
    let peak = rates.fold(0.0f32, |a, &b| a.max(b));
    let scale = (f64::from(peak).max(64.0 * 1024.0) as u64).next_power_of_two() as f64;
    let half = chart.height / 2;
    let up = Rect { height: chart.height - half, ..chart };
    let down = Rect { y: chart.y + up.height, height: half, ..chart };
    let rx_style = ChartStyle { lo: 0.0, hi: scale, gradient: &theme.rx, inverted: false, grid: &[0.5] };
    area_chart(buf, up, h.rx.values(), rx_style, ax, std::iter::empty(), theme, &mut state.scratch);
    let tx_style = ChartStyle { lo: 0.0, hi: scale, gradient: &theme.tx, inverted: true, grid: &[0.5] };
    area_chart(buf, down, h.tx.values(), tx_style, ax, std::iter::empty(), theme, &mut state.scratch);
    state.hit.charts.push((chart, ax));
    put(buf, chart.x, chart.y, &format!("↓{}", Rate(scale as u64)), chart.width, style(theme.muted));
    if down.height > 0 {
        put(buf, chart.x, down.bottom() - 1, &format!("↑{}", Rate(scale as u64)), chart.width, style(theme.muted));
    }
    if let Some(s) = model.shown() {
        let text = format!("Σ ↓ {}  ↑ {}", Bytes(s.network.rx_total), Bytes(s.network.tx_total));
        put(buf, totals.x, totals.y, &text, totals.width, style(theme.text_dim));
        if let Some(p) = h.rx.p95() {
            put_right(buf, totals.right(), totals.y, &format!("p95 ↓ {}", Rate(p as u64)), style(theme.muted));
        }
    }
}

fn draw_storage(buf: &mut Buffer, area: Rect, model: &Model, shown: &Snapshot, theme: &Theme, depth: ColorDepth) {
    let mut rest = vec![Span::styled("& SENSORS", style(theme.text_dim))];
    rest.extend(still_now(model, theme));
    let inner = panel(buf, area, theme, title("STORAGE", theme.accent, rest), None);
    if inner.height == 0 || inner.width < 20 {
        return;
    }
    let mut y = inner.y;
    let label_w = 12u16;
    let text_w = 15u16;
    let gw = inner.width.saturating_sub(label_w + text_w + 2);
    for d in &shown.disks {
        if y >= inner.bottom() {
            return;
        }
        let ratio = d.used as f64 / d.total.max(1) as f64;
        put(buf, inner.x, y, &d.mount, label_w, style(theme.text_dim));
        slim_gauge(buf, Rect::new(inner.x + label_w + 1, y, gw, 1), ratio, &theme.load, depth.track(theme.surface_alt));
        let text = format!("{:>3.0}% {:>9}", ratio * 100.0, Bytes(d.total).to_string());
        put(
            buf,
            inner.x + label_w + 2 + gw,
            y,
            &text,
            text_w,
            style(if ratio > 0.9 { theme.crit } else { theme.text }),
        );
        y += 1;
    }
    y += 1;
    for t in &shown.sensors {
        if y >= inner.bottom() {
            return;
        }
        put(buf, inner.x, y, &t.label, label_w, style(theme.text_dim));
        let ratio = (f64::from(t.celsius) - 25.0) / 75.0;
        slim_gauge(buf, Rect::new(inner.x + label_w + 1, y, gw, 1), ratio, &theme.temp, depth.track(theme.surface_alt));
        let colour = theme.temp.at(ratio.clamp(0.0, 1.0));
        put(
            buf,
            inner.x + label_w + 2 + gw,
            y,
            &format!("{:>6.1}°C", t.celsius),
            text_w,
            style(colour).add_modifier(Modifier::BOLD),
        );
        y += 1;
    }
    if y < inner.bottom() {
        let text = format!("uptime {}  ·  collect {:.1}ms", Uptime(shown.uptime), f64::from(shown.collect_us) / 1000.0);
        put(buf, inner.x, inner.bottom() - 1, &text, inner.width, style(theme.muted));
    }
    let _ = model;
}

fn state_colour(state: ProcState, theme: &Theme) -> Rgb {
    match state {
        ProcState::Running => theme.ok,
        ProcState::Zombie => theme.crit,
        ProcState::Stopped => theme.warn,
        _ => theme.muted,
    }
}

fn draw_processes(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    shown: &Snapshot,
    theme: &Theme,
    depth: ColorDepth,
    state: &mut ViewState,
) {
    if model.ahead() > 0 {
        return draw_likely(buf, area, model, theme, depth);
    }
    let pv = &model.procs;
    let arrow = if pv.descending { "↓" } else { "↑" };
    let mut rest = vec![
        Span::styled(format!("{}", shown.processes.len()), style(theme.text).add_modifier(Modifier::BOLD)),
        Span::styled(format!("  sort {} {arrow}", pv.sort.label()), style(theme.text_dim)),
    ];
    if pv.tree {
        rest.push(Span::styled("  tree", style(theme.text_dim)));
    }
    if !pv.query().is_empty() {
        rest.push(Span::styled("  ranked by match", style(theme.text_dim)));
    }
    let inner = panel(buf, area, theme, title("PROCESSES", theme.accent, rest), None);
    if inner.height < 2 || inner.width < 30 {
        return;
    }
    let mut y = inner.y;

    let searching = model.mode == Mode::Search;
    if searching || !pv.query().is_empty() {
        let x = put_bold(buf, inner.x, y, "⌕ ", 2, theme.accent);
        let x = put(buf, x, y, pv.query(), inner.width.saturating_sub(20), style(theme.text));
        if searching {
            put(buf, x, y, "▏", 1, style(theme.accent));
        }
        let matched = pv.rows().iter().filter(|r| r.matched).count();
        put_right(buf, inner.right(), y, &format!("{matched} matches"), style(theme.muted));
        y += 1;
    }

    // Columns: PID | NAME (flex) | S | CPU% + bar | TREND | MEM | AGE
    let wide = inner.width >= 84;
    let (pid_w, state_w, cpu_w, bar_w, mem_w) = (7u16, 2u16, 6u16, 6u16, 10u16);
    let (trend_w, age_w) = if wide { (14u16, 9u16) } else { (0, 0) };
    let name_w = inner.width.saturating_sub(pid_w + state_w + cpu_w + bar_w + trend_w + mem_w + age_w + 2);
    let col_name = inner.x + pid_w;
    let col_state = col_name + name_w;
    let col_cpu = col_state + state_w;
    let col_bar = col_cpu + cpu_w + 1;
    let col_trend = col_bar + bar_w;
    let col_mem = col_trend + trend_w;
    let col_age = col_mem + mem_w;

    let header_style = |key: Option<SortKey>| {
        if key == Some(pv.sort) { style(theme.accent).add_modifier(Modifier::BOLD) } else { style(theme.muted) }
    };
    let mark = |key: SortKey| if key == pv.sort { arrow } else { "" };
    put_right(buf, col_name - 1, y, &format!("{}PID", mark(SortKey::Pid)), header_style(Some(SortKey::Pid)));
    put(buf, col_name, y, &format!("NAME{}", mark(SortKey::Name)), name_w, header_style(Some(SortKey::Name)));
    put(buf, col_state, y, "S", 1, header_style(None));
    put_right(buf, col_cpu + cpu_w, y, &format!("{}CPU%", mark(SortKey::Cpu)), header_style(Some(SortKey::Cpu)));
    put_right(buf, col_mem + mem_w, y, &format!("{}MEM", mark(SortKey::Memory)), header_style(Some(SortKey::Memory)));
    if wide {
        put(buf, col_trend + 1, y, "TREND", trend_w, header_style(None));
        put_right(buf, col_age + age_w, y, "AGE", header_style(None));
    }
    y += 1;

    let rows_area =
        Rect { x: inner.x, y, width: inner.width.saturating_sub(1), height: inner.bottom().saturating_sub(y) };
    let visible = usize::from(rows_area.height);
    let rows = pv.rows();
    let selected = pv.selected_index();
    if let Some(sel) = selected {
        if sel < state.table_offset {
            state.table_offset = sel;
        } else if sel >= state.table_offset + visible {
            state.table_offset = sel + 1 - visible;
        }
    }
    state.table_offset = state.table_offset.min(rows.len().saturating_sub(visible));
    state.hit.table = Some((rows_area, state.table_offset));
    state.matcher.set_needle(pv.query());

    let seq = model.shown_seq().unwrap_or(0);
    for (i, row) in rows.iter().enumerate().skip(state.table_offset).take(visible) {
        let p = &shown.processes[row.index as usize];
        let ry = rows_area.y + (i - state.table_offset) as u16;
        let is_sel = selected == Some(i);
        let bg = if is_sel {
            theme.selection
        } else if i % 2 == 1 {
            theme.surface_alt
        } else {
            theme.surface
        };
        buf.set_style(Rect::new(rows_area.x, ry, rows_area.width, 1), Style::new().bg(bg.color()));
        if is_sel {
            put_bold(buf, rows_area.x, ry, "▌", 1, theme.accent);
        }

        put_right(buf, col_name - 1, ry, &p.pid.to_string(), style(theme.text_dim));

        // Name: tree guides, then the name with fuzzy-match highlights.
        tree_prefix(row, &mut state.prefix);
        let mut x = put(buf, col_name, ry, &state.prefix, name_w, style(theme.muted));
        let base = if row.matched { theme.text } else { theme.text_dim };
        let mut name_style = style(base);
        if is_sel {
            name_style = name_style.add_modifier(Modifier::BOLD);
        }
        state.matcher.positions(&p.name, &mut state.positions);
        let room = (col_state - 1).saturating_sub(x);
        let hl = style(theme.accent).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        let mut spans: Vec<Span<'_>> = Vec::new();
        let mut hits = state.positions.iter().peekable();
        for (ci, ch) in p.name.chars().enumerate() {
            let is_hit = hits.peek().is_some_and(|&&h| h == ci);
            if is_hit {
                hits.next();
            }
            spans.push(Span::styled(ch.to_string(), if is_hit { hl } else { name_style }));
        }
        let line = Line::from(spans);
        if line.width() as u16 > room && room > 1 {
            buf.set_line(x, ry, &line, room - 1);
            put(buf, x + room - 1, ry, "…", 1, style(theme.muted));
        } else {
            x = buf.set_line(x, ry, &line, room).0;
            let _ = x;
        }

        put(buf, col_state, ry, &p.state.code().to_string(), 1, style(state_colour(p.state, theme)));
        let load = f64::from(p.cpu) / 100.0;
        let cpu_colour = theme.load.at(load.min(1.0));
        put_right(
            buf,
            col_cpu + cpu_w,
            ry,
            &format!("{:.1}", p.cpu),
            style(if p.cpu > 0.05 { cpu_colour } else { theme.muted }),
        );
        slim_gauge(
            buf,
            Rect::new(col_bar, ry, bar_w - 1, 1),
            load.min(1.0),
            &theme.load,
            depth.track(bg.mix(theme.border, 0.5)),
        );
        put_right(buf, col_mem + mem_w, ry, &Bytes(p.memory).to_string(), style(theme.text_dim));
        if wide {
            // The sparkline keeps only the newest samples that fit.
            // Scaled per row (with a 10 % floor) so quiet processes still show their shape.
            let trace = model.history.process_trace(p.key(), seq);
            let peak = trace.clone().rev().take(usize::from(trend_w)).fold(0.0f32, f32::max);
            sparkline(buf, Rect::new(col_trend + 1, ry, trend_w - 2, 1), trace, (peak * 1.15).max(10.0), &theme.cpu);
            let age = (shown.timestamp_ms / 1000).saturating_sub(p.start_time);
            put_right(buf, col_age + age_w, ry, &Uptime(age).to_string(), style(theme.muted));
        }
    }

    // Scrollbar.
    if rows.len() > visible && visible > 0 {
        let x = inner.right() - 1;
        let thumb = (visible * visible / rows.len()).max(1);
        let top = state.table_offset * (visible - thumb) / (rows.len() - visible).max(1);
        for r in 0..visible {
            let on = r >= top && r < top + thumb;
            let cell = &mut buf[(x, rows_area.y + r as u16)];
            cell.set_char(if on { '┃' } else { '│' });
            cell.set_fg(if on { theme.accent } else { theme.border }.color());
        }
    }
}

/// The process table of a moment that has not happened: programs, by the CPU
/// they are expected to use.
fn draw_likely(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme, depth: ColorDepth) {
    let ahead = model.ahead();
    let likely = model.shown_seq().and_then(|seq| model.outlook.as_ref()?.likely(&model.history, seq, ahead));
    let Some((list, vouched)) = likely else { return };
    let source = if vouched { "what its closest twins did next" } else { "same as now, the best guess so far" };
    let rest = vec![
        Span::styled(
            format!("likely in {}", ahead_label(model, ahead)),
            style(theme.text).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("  {source}"), style(theme.text_dim)),
    ];
    let inner = panel(buf, area, theme, title("PROCESSES", theme.accent, rest), None);
    if inner.height < 2 || inner.width < 30 {
        return;
    }
    let (num_w, bar_w) = (8u16, (inner.width / 4).min(24));
    let col_bar = inner.right() - bar_w;
    let (then_right, now_right) = (col_bar - 1, col_bar - 1 - num_w);
    let name_w = now_right - num_w - inner.x;
    put(buf, inner.x + 1, inner.y, "NAME", name_w, style(theme.muted));
    put_right(buf, now_right, inner.y, "NOW%", style(theme.muted));
    put_right(buf, then_right, inner.y, "THEN%", style(theme.accent).add_modifier(Modifier::BOLD));
    // What will have gone sinks to the bottom of the list, so it gets a line.
    let gone: Vec<String> =
        list.iter().filter(|p| p.now >= 1.0 && p.then < 0.5).map(|p| format!("{} {:.0}%", p.name, p.now)).collect();
    let bottom = inner.bottom() - u16::from(!gone.is_empty());
    if !gone.is_empty() {
        let x = put(buf, inner.x + 1, bottom, "▽ gone by then: ", inner.width - 1, style(theme.muted));
        put(buf, x, bottom, &gone.join(" · "), inner.right() - x, style(theme.text_dim));
    }
    // Programs of the same name add up, and can use more than one core's 100 %.
    let full = list.iter().fold(100.0f32, |max, p| max.max(p.then));
    for (y, p) in (inner.y + 1..bottom).zip(&list) {
        let bg = if (y - inner.y) % 2 == 0 { theme.surface_alt } else { theme.surface };
        buf.set_style(Rect::new(inner.x, y, inner.width, 1), Style::new().bg(bg.color()));
        // What appears and what goes away is the news; steady rows stay quiet.
        let (glyph, tone) = match (p.now, p.then) {
            (now, then) if then >= 1.0 && then > 2.0 * now => ("▲", theme.warn),
            (now, then) if now >= 1.0 && now > 2.0 * then => ("▽", theme.muted),
            _ => (" ", theme.text),
        };
        put(buf, inner.x + 1, y, glyph, 1, style(tone));
        let name_style = style(if p.then > 0.05 { theme.text } else { theme.muted });
        put(buf, inner.x + 3, y, &p.name, name_w.saturating_sub(4), name_style);
        put_right(buf, now_right, y, &format!("{:.1}", p.now), style(theme.muted));
        let load = f64::from(p.then / 100.0).min(1.0);
        let colour = if p.then > 0.05 { theme.load.at(load) } else { theme.muted };
        put_right(buf, then_right, y, &format!("{:.1}", p.then), style(colour));
        let track = depth.track(bg.mix(theme.border, 0.5));
        slim_gauge(buf, Rect::new(col_bar, y, bar_w, 1), f64::from(p.then / full), &theme.load, track);
    }
}

/// What the forecast is based on: the most similar past moments, and what each
/// of them did next.
fn draw_twins(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme) {
    let rest = vec![Span::styled("moments like this one", style(theme.text_dim))];
    let inner = panel(buf, area, theme, title("TWINS", theme.accent, rest), None);
    let (Some(seq), Some(outlook)) = (model.shown_seq(), &model.outlook) else { return };
    let twins = outlook.at(seq).map_or_else(Vec::new, |i| episodes(&i.twins));
    if inner.height < 2 {
        return;
    }
    if twins.is_empty() {
        put(buf, inner.x, inner.y, "none yet — the history is too short", inner.width, style(theme.muted));
    }
    let h = model.ahead();
    let rows = inner.height - 1;
    for (y, twin) in (inner.y..inner.y + rows).zip(&twins) {
        let then = seq.saturating_sub(u64::from(twin.lag));
        // Root mean square gap per sample, over the forty that were compared.
        let gap = (f64::from(twin.distance) / 40.0).sqrt() / 100.0;
        let x =
            put(buf, inner.x, y, &format!("{:>7} ago", ahead_label(model, twin.lag as usize)), 12, style(theme.text));
        let x = put(buf, x + 2, y, &format!("{:<8}", format!("±{gap:.1} pt")), 8, style(theme.muted));
        let x = put(buf, x + 1, y, "then ", 5, style(theme.muted));
        if let Some(v) = model.history.cpu.at(then + h as u64) {
            let x = put_bold(buf, x, y, &format!("{v:>3.0}% "), 5, theme.cpu.at(v / 100.0));
            let bar = Rect::new(x, y, inner.right().saturating_sub(x), 1);
            slim_gauge(buf, bar, v / 100.0, &theme.cpu, None);
        }
    }
    if let Some(weights) = outlook.cpu().weights(h) {
        let mut order: Vec<usize> = (0..weights.len()).collect();
        order.sort_by(|&a, &b| weights[b].total_cmp(&weights[a]));
        let [a, b] = [order[0], order[1]].map(|e| format!("{} {:.0}%", EXPERT_NAMES[e], weights[e] * 100.0));
        put(buf, inner.x, inner.bottom() - 1, &format!("leans on {a} · {b}"), inner.width, style(theme.muted));
    }
}

/// What is different from the reference recording at the matching moment.
fn draw_versus(buf: &mut Buffer, area: Rect, model: &Model, reference: &Reference, theme: &Theme) {
    let moment = model.shown_seq().and_then(|seq| Some((seq, reference.at(seq)?)));
    let at = moment.map_or_else(String::new, |(_, was)| format!(" at {}", Uptime(was.elapsed_ms / 1_000)));
    let rest = vec![Span::styled(format!("{}{at}", reference.name), style(theme.text_dim))];
    let inner = panel(buf, area, theme, title("VERSUS", theme.accent, rest), None);
    if moment.is_none() && model.shown_seq().is_some() {
        put(buf, inner.x, inner.y, "that recording had ended by now", inner.width, style(theme.muted));
    }
    let Some((seq, _)) = moment.filter(|_| inner.height >= 3 && inner.width >= 30) else { return };
    let (was_right, now_right) = (inner.right(), inner.right() - 9);
    put(buf, inner.x + 2, inner.y, "PROGRAM, 10-SAMPLE MEAN", inner.width - 22, style(theme.muted));
    put_right(buf, now_right, inner.y, "NOW%", style(theme.accent).add_modifier(Modifier::BOLD));
    put_right(buf, was_right, inner.y, "WAS%", style(theme.muted));
    let list = reference.differences(&model.history, seq);
    // Differences of less than a point are weather.
    let list = list.iter().filter(|d| (d.now - d.was).abs() >= 1.0);
    let mut rows = 0;
    for (y, d) in (inner.y + 1..inner.bottom() - 1).zip(list) {
        let (glyph, tone) = if d.now > d.was { ("▲", theme.warn) } else { ("▽", theme.ok) };
        put(buf, inner.x, y, glyph, 1, style(tone));
        put(buf, inner.x + 2, y, &d.name, inner.width - 22, style(theme.text));
        put_right(buf, now_right, y, &format!("{:.1}", d.now), style(theme.text));
        put_right(buf, was_right, y, &format!("{:.1}", d.was), style(theme.text_dim));
        rows += 1;
    }
    if rows == 0 {
        put(buf, inner.x, inner.y + 1, "no program differs by a point or more", inner.width, style(theme.muted));
    }
    if let Some((now, was)) = reference.work(seq) {
        let change = if was > 0.0 { format!(" ({:+.0}%)", (now / was - 1.0) * 100.0) } else { String::new() };
        let text = format!("so far {now:.0} core-seconds, was {was:.0}{change}");
        put(buf, inner.x, inner.bottom() - 1, &text, inner.width, style(theme.muted));
    }
}

fn draw_inspector(buf: &mut Buffer, area: Rect, model: &Model, shown: &Snapshot, theme: &Theme) {
    if model.ahead() > 0 {
        return draw_twins(buf, area, model, theme);
    }
    if let Some(reference) = model.reference.as_ref().filter(|_| model.versus) {
        return draw_versus(buf, area, model, reference, theme);
    }
    let key = model.procs.selected();
    let p = key.and_then(|k| shown.process(k.pid).filter(|p| p.key() == k));
    let rest = p.map_or_else(Vec::new, |p| {
        vec![Span::styled(p.name.to_string(), style(theme.text).add_modifier(Modifier::BOLD))]
    });
    let inner = panel(buf, area, theme, title("INSPECT", theme.accent, rest), None);
    let Some(p) = p else {
        put(buf, inner.x, inner.y, "no process selected", inner.width, style(theme.muted));
        return;
    };
    let mut y = inner.y;
    let w = inner.width;
    let line = |buf: &mut Buffer, y: u16, k: &str, v: &str| {
        let x = put(buf, inner.x, y, k, w, style(theme.muted));
        put(buf, x + 1, y, v, w.saturating_sub(x + 1 - inner.x), style(theme.text));
    };
    let parent = p.parent.map_or_else(
        || "—".to_owned(),
        |pp| shown.process(pp).map_or_else(|| pp.to_string(), |q| format!("{pp} ({})", q.name)),
    );
    line(buf, y, "pid   ", &format!("{}  ·  parent {parent}", p.pid));
    y += 1;
    let age = (shown.timestamp_ms / 1000).saturating_sub(p.start_time);
    line(buf, y, "state ", &format!("{:?}  ·  started {} ago", p.state, Uptime(age)));
    y += 1;
    let rank = shown.processes.iter().filter(|q| q.cpu > p.cpu).count() + 1;
    let children = shown.processes.iter().filter(|q| q.parent == Some(p.pid)).count();
    line(buf, y, "rank  ", &format!("#{rank} of {} by CPU  ·  {children} children", shown.processes.len()));
    y += 1;
    let mem_pct = p.memory as f64 / shown.memory.total.max(1) as f64 * 100.0;
    line(buf, y, "mem   ", &format!("{}  ·  {mem_pct:.1}% of RAM", Bytes(p.memory)));
    y += 1;
    if y + 1 < inner.bottom() {
        line(buf, y, "cpu   ", &format!("{:.1}%", p.cpu));
        y += 1;
        let seq = model.shown_seq().unwrap_or(0);
        let trace: Vec<f32> = model.history.process_trace(p.key(), seq).collect();
        let peak = trace.iter().copied().fold(0.0f32, f32::max);
        let label = format!(" peak {peak:.1}%");
        let lw = label.len() as u16;
        sparkline(
            buf,
            Rect::new(inner.x, y, w.saturating_sub(lw), 1),
            trace.iter().copied(),
            (peak * 1.1).max(1.0),
            &theme.cpu,
        );
        put(buf, inner.right().saturating_sub(lw), y, &label, lw, style(theme.muted));
    }
}

fn draw_events(buf: &mut Buffer, area: Rect, model: &Model, shown: &Snapshot, theme: &Theme) {
    let total = model.events.events().len();
    let rest = vec![Span::styled(format!("{total}"), style(theme.text_dim))];
    let inner = panel(buf, area, theme, title("EVENTS", theme.accent, rest), None);
    if inner.height == 0 {
        return;
    }
    if total == 0 {
        put(buf, inner.x, inner.y, "all quiet — no anomalies detected", inner.width, style(theme.muted));
        return;
    }
    let now = shown.timestamp_ms;
    let cursor = model.shown_seq().unwrap_or(u64::MAX);
    for (y, e) in (inner.y..inner.bottom()).zip(model.events.events().iter().rev()) {
        let future = e.seq > cursor;
        let (glyph, colour) = match e.severity {
            Severity::Info => ("•", theme.accent),
            Severity::Warn => ("▲", theme.warn),
            Severity::Crit => ("◆", theme.crit),
        };
        let when = if e.timestamp_ms == 0 {
            "start".to_owned()
        } else if future {
            format!("+{}", age_label(e.timestamp_ms - now))
        } else {
            format!("−{}", age_label(now.saturating_sub(e.timestamp_ms)))
        };
        let dim = |c: Rgb| if future { c.dim(0.55) } else { c };
        let mut x = put(buf, inner.x, y, &format!("{when:>7} "), 8, style(dim(theme.muted)));
        x = put_bold(buf, x, y, glyph, 2, dim(colour));
        x = put(buf, x + 1, y, &e.title, inner.right().saturating_sub(x + 1), style(dim(theme.text)));
        if !e.detail.is_empty() {
            put(buf, x + 2, y, &e.detail, inner.right().saturating_sub(x + 2), style(dim(theme.text_dim)));
        }
    }
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let (w, h) = (w.min(area.width), h.min(area.height));
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

fn draw_help(buf: &mut Buffer, area: Rect, theme: &Theme) {
    let r = centered(area, 76, 24);
    Clear.render(r, buf);
    let inner =
        panel(buf, r, theme, title("omni", theme.accent, vec![Span::styled("— keys", style(theme.text_dim))]), None);
    let columns: [&[(&str, &str)]; 2] = [
        &[
            ("PROCESSES", ""),
            ("↑ ↓  j k", "select"),
            ("PgUp PgDn", "page"),
            ("g  G", "top / bottom"),
            ("/", "fuzzy search (fzy)"),
            ("s", "cycle sort column"),
            ("c m p n", "sort cpu/mem/pid/name"),
            ("t", "process tree"),
            ("x", "signal (TERM / KILL)"),
        ],
        &[
            ("TIME TRAVEL", ""),
            ("space", "pause / resume live"),
            ("← →  h l", "step one sample"),
            ("⇧← ⇧→  H L", "step ten samples"),
            ("Home  End", "oldest / live"),
            ("click", "seek on any chart"),
            ("→  at live", "into the forecast"),
            ("d", "most similar moment"),
            ("f", "forecast on / off"),
            ("VIEW", ""),
            ("+  -", "sampling interval"),
            ("T", "next theme"),
            ("v", "versus / inspector"),
        ],
    ];
    let col_w = inner.width / 2;
    for (ci, col) in columns.iter().enumerate() {
        let x0 = inner.x + 1 + col_w * ci as u16;
        for (ri, (k, v)) in col.iter().enumerate() {
            let y = inner.y + 1 + ri as u16;
            if y >= inner.bottom() {
                break;
            }
            if v.is_empty() {
                put_bold(buf, x0, y, k, col_w, theme.accent);
            } else {
                put_bold(buf, x0 + 1, y, k, 12, theme.text);
                put(buf, x0 + 14, y, v, col_w.saturating_sub(15), style(theme.text_dim));
            }
        }
    }
    let notes = [
        "Under the hood: P² streaming quantiles · Welford moments · monotonic-deque",
        "window peaks · EWMA z-score anomaly detection · fzy-optimal fuzzy matching ·",
        "nearest-neighbour forecasts with a proven miss rate · OKLab gradients ·",
        "delta/varint/CRC-32 .omni session recording.",
    ];
    for (i, n) in notes.iter().enumerate() {
        let y = inner.bottom().saturating_sub(notes.len() as u16 + 1) + i as u16;
        put(buf, inner.x + 1, y, n, inner.width.saturating_sub(2), style(theme.muted));
    }
}

fn draw_confirm(buf: &mut Buffer, area: Rect, theme: &Theme, name: &str, pid: u32) {
    let r = centered(area, 58, 7);
    Clear.render(r, buf);
    let inner = panel(buf, r, theme, title("SIGNAL", theme.crit, vec![]), None);
    let x = inner.x + 2;
    let y = put(buf, x, inner.y + 1, "Terminate ", inner.width, style(theme.text));
    let y2 = put_bold(buf, y, inner.y + 1, name, inner.width.saturating_sub(y - inner.x + 12), theme.text);
    put(buf, y2, inner.y + 1, &format!(" (pid {pid})?"), inner.right().saturating_sub(y2), style(theme.text_dim));
    let mut x = x;
    for (k, v, c) in
        [("y", " SIGTERM   ", theme.warn), ("K", " SIGKILL   ", theme.crit), ("esc", " cancel", theme.text_dim)]
    {
        x = put_bold(buf, x, inner.y + 3, k, 4, c);
        x = put(buf, x, inner.y + 3, v, 12, style(theme.text_dim));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::reference::tests::two_runs;
    use crate::app::{Config, KillTarget};
    use omni_collect::{HostInfo, ProcessKey, Source, SyntheticSource};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};
    use ratatui::style::Color;

    fn demo_model(frames: usize) -> Model {
        let mut source = SyntheticSource::new(42);
        let mut model =
            Model::new(source.host().clone(), source.kind(), &Config { theme_count: 4, ..Config::default() });
        for _ in 0..frames {
            model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
        }
        model
    }

    fn render(model: &Model, w: u16, h: u16, state: &mut ViewState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| view(f, model, &Theme::nebula(), ColorDepth::TrueColor, state)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn full_layout_shows_every_panel() {
        let model = demo_model(120);
        let screen = render(&model, 180, 50, &mut ViewState::default());
        for needle in [
            "omni",
            "CPU",
            "CORES",
            "MEMORY",
            "NETWORK",
            "STORAGE",
            "PROCESSES",
            "INSPECT",
            "EVENTS",
            "DEMO",
            "rust-analyzer",
        ] {
            assert!(screen.contains(needle), "missing {needle}:\n{screen}");
        }
    }

    #[test]
    fn compact_and_tiny_layouts_degrade_gracefully() {
        let model = demo_model(30);
        let screen = render(&model, 90, 28, &mut ViewState::default());
        assert!(screen.contains("PROCESSES") && !screen.contains("INSPECT"));
        let tiny = render(&model, 40, 10, &mut ViewState::default());
        assert!(tiny.contains("omni needs"));
        for (w, h) in [(1, 1), (60, 16), (61, 17), (119, 33), (120, 34)] {
            render(&model, w, h, &mut ViewState::default());
        }
        // Narrow full layout: titles and the header degrade by whole words.
        let narrow = render(&model, 120, 36, &mut ViewState::default());
        let header = narrow.lines().next().unwrap();
        assert!(header.contains("Linux 6.12 (synthetic)") && !header.contains("Synthetic Workstation"), "{header}");
        assert!(!narrow.contains("test #"), "a clipped right title leaked:\n{narrow}");
    }

    #[test]
    fn without_colour_the_screen_still_tells_things_apart() {
        let mut model = demo_model(120);
        model.update(Msg::Key(KeyCode::Left.into()));
        for theme in Theme::all() {
            let mut terminal = Terminal::new(TestBackend::new(180, 50)).unwrap();
            let mut state = ViewState::default();
            terminal.draw(|f| view(f, &model, &theme, ColorDepth::Monochrome, &mut state)).unwrap();
            let buf = terminal.backend().buffer();
            assert!(buf.content.iter().all(|c| c.fg == Color::Reset && c.bg == Color::Reset), "{}", theme.name);

            let reversed = |y: u16| (0..180).filter(move |&x| buf[(x, y)].modifier.contains(Modifier::REVERSED));
            let badge: String = reversed(0).map(|x| buf[(x, 0)].symbol()).collect();
            assert_eq!(badge, " ⏸ T−1s ", "{}", theme.name);
            assert!((1..18).all(|y| reversed(y).count() <= 2), "only the time cursor's column is reversed");
            assert!((2..17).any(|y| reversed(y).count() == 2), "in the CPU chart and in the heatmap");

            let screen = terminal.backend().to_string();
            assert!(!screen.contains('▀') && screen.contains('░') && screen.contains('▒'), "{screen}");
            let ram = screen.lines().find(|l| l.contains("RAM ")).unwrap();
            let gauge = ram.split('│').nth(1).unwrap();
            assert!(gauge.contains("▄ ") || gauge.contains("▖ "), "the track is not drawn as filled: {ram}");
        }
    }

    #[test]
    fn a_search_with_no_matches_renders_an_empty_table() {
        // Regression: found by tests/state_machine.rs. `selected_index` used
        // `bool::then_some`, whose argument is evaluated eagerly, so drawing an
        // empty table computed `0 - 1` and panicked in debug builds.
        let mut model = demo_model(10);
        for c in "/qqqzzz".chars() {
            model.update(Msg::Key(KeyCode::Char(c).into()));
        }
        assert_eq!(model.procs.rows().len(), 0);
        let screen = render(&model, 164, 50, &mut ViewState::default());
        assert!(screen.contains("INSPECT"), "the rest of the layout still renders");
    }

    #[test]
    fn overlays_and_time_travel_render() {
        let mut model = demo_model(60);
        model.update(Msg::Key(ratatui::crossterm::event::KeyEvent::new(KeyCode::Left, KeyModifiers::NONE)));
        let screen = render(&model, 160, 48, &mut ViewState::default());
        assert!(screen.contains("⏸ T−1s"), "{screen}");
        model.mode = Mode::Help;
        assert!(render(&model, 160, 48, &mut ViewState::default()).contains("TIME TRAVEL"));
        model.mode = Mode::Confirm(KillTarget { key: ProcessKey { pid: 4242, start_time: 0 }, name: "victim".into() });
        assert!(render(&model, 160, 48, &mut ViewState::default()).contains("victim (pid 4242)?"));
    }

    #[test]
    fn the_future_has_its_own_panels_in_every_layout_and_without_colour() {
        let mut model = demo_model(442);
        model.update(Msg::Seek(441 + 42));
        let screen = render(&model, 164, 50, &mut ViewState::default());
        for needle in ["» T+42s", "PROCESSES likely in 42s", "THEN%", "TWINS", "ago", "leans on", "NETWORK", "  now"] {
            assert!(screen.contains(needle), "missing {needle}:\n{screen}");
        }
        assert!(screen.lines().any(|l| l.contains("▲ rustc")), "the next build:\n{screen}");
        for (w, h) in [(60, 16), (61, 17), (80, 24), (119, 33), (120, 34), (250, 80)] {
            let screen = render(&model, w, h, &mut ViewState::default());
            assert!(screen.contains("» T+42s") && screen.contains("THEN%"), "{w}×{h}:\n{screen}");
        }

        let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
        let mut state = ViewState::default();
        terminal.draw(|f| view(f, &model, &Theme::nebula(), ColorDepth::Monochrome, &mut state)).unwrap();
        let buf = terminal.backend().buffer();
        let (past, _) = state.hit.charts[0];
        let (future, _) = state.hit.charts[1];
        let glyphs = |r: Rect| {
            let cells = (r.y..r.bottom()).flat_map(|y| (r.x..r.right()).map(move |x| (x, y)));
            cells.map(|c| buf[c].symbol().to_owned()).collect::<String>()
        };
        assert!(glyphs(past).contains('█') && !glyphs(future).contains('█'), "solid past, dotted future");
    }

    #[test]
    fn a_forecast_is_announced_and_later_put_to_the_test() {
        let mut model = demo_model(442);
        let screen = render(&model, 164, 50, &mut ViewState::default());
        assert!(screen.contains("▲ 9") && screen.contains("promised 90%, kept"), "{screen}");
        model.update(Msg::Seek(300));
        let screen = render(&model, 164, 50, &mut ViewState::default());
        assert!(screen.contains(" of 60") && screen.contains("the forecast made then"), "{screen}");
        assert!(render(&demo_model(12), 164, 50, &mut ViewState::default()).contains("12 of 30 samples"));
        model.update(Msg::Key(KeyCode::End.into()));
        model.update(Msg::Key(KeyCode::Char('f').into()));
        assert!(!render(&model, 164, 50, &mut ViewState::default()).contains("promised"));
    }

    #[test]
    fn a_click_beyond_now_lands_in_the_future() {
        let mut model = demo_model(200);
        let mut state = ViewState::default();
        render(&model, 164, 50, &mut state);
        let (future, _) = state.hit.charts[1];
        let mouse = |kind, column| MouseEvent { kind, column, row: future.y + 1, modifiers: KeyModifiers::NONE };
        let click = |column| mouse(MouseEventKind::Down(MouseButton::Left), column);
        for (x, ahead) in [(future.x, 2), (future.x + 9, 20), (future.right() - 1, usize::from(future.width) * 2)] {
            model.update(state.hit_test(click(x)).unwrap());
            assert_eq!((model.ahead(), model.cursor), (ahead, None));
        }
        model.update(state.hit_test(click(future.x)).unwrap());
        render(&model, 164, 50, &mut state);
        model.update(state.hit_test(mouse(MouseEventKind::ScrollDown, future.x)).unwrap());
        assert_eq!(model.ahead(), 3, "the wheel steps from the moment on display");
    }

    /// The glyphs inside `r`, row by row.
    fn glyphs(buf: &Buffer, r: Rect) -> Vec<String> {
        (r.y..r.bottom()).map(|y| (r.x..r.right()).map(|x| buf[(x, y)].symbol()).collect()).collect()
    }

    #[test]
    fn a_paused_view_holds_still_while_the_forecast_comes_true() {
        let mut source = SyntheticSource::new(42);
        let mut model = Model::new(source.host().clone(), source.kind(), &Config::default());
        let mut feed = |model: &mut Model, n: usize| {
            for _ in 0..n {
                model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
            }
        };
        let mut state = ViewState::default();
        let mut draw = |model: &Model| {
            let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
            terminal.draw(|f| view(f, model, &Theme::nebula(), ColorDepth::Monochrome, &mut state)).unwrap();
            let charts: Vec<Rect> = state.hit.charts.iter().map(|(r, _)| *r).collect();
            (terminal.backend().buffer().clone(), charts)
        };
        feed(&mut model, 442);
        model.update(Msg::Key(KeyCode::Char(' ').into()));
        let (before, charts) = draw(&model);
        feed(&mut model, 50);
        let (after, _) = draw(&model);
        // CPU and its future, memory and its future, network; then the heatmap.
        assert_eq!(charts.len(), 5);
        let cores = Rect { x: 106, y: 2, width: 55, height: 12 };
        for r in [charts[0], charts[2], charts[4], cores] {
            assert_eq!(glyphs(&before, r), glyphs(&after, r), "{r:?} moved");
        }
        assert_ne!(glyphs(&before, charts[1]), glyphs(&after, charts[1]), "the median gives way to the outcome");
        // Resumed, the chart catches up.
        model.update(Msg::Key(KeyCode::Char(' ').into()));
        assert_ne!(glyphs(&before, charts[0]), glyphs(&draw(&model).0, charts[0]));
    }

    #[test]
    fn the_cursor_stays_on_every_chart_however_far_back_it_goes() {
        let mut model = demo_model(500);
        for seq in [0, 100, 300, 480] {
            model.update(Msg::Seek(seq));
            let mut state = ViewState::default();
            let screen = render(&model, 164, 50, &mut state);
            for (r, axis) in state.hit.charts.iter().step_by(2) {
                assert!(axis.px_of(seq, usize::from(r.width) * 2).is_some(), "sample {seq} is off a chart");
            }
            assert!(screen.contains('┃'), "and off the heatmap:\n{screen}");
        }
    }

    #[test]
    fn the_window_is_measured_by_the_samples_own_clock() {
        // Four samples a second, played back by an omni whose own interval is a second.
        let mut model = Model::new(HostInfo::default(), SourceKind::Replay, &Config::default());
        for i in 0..100 {
            let snapshot = Snapshot { timestamp_ms: 5_000 + i * 250, ..Snapshot::default() };
            model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
        }
        assert_eq!((window_ms(&model, 99, 80), window_ms(&model, 99, 300)), (20_000, 25_000));
        assert_eq!(window_ms(&model, 50, 40), 10_000);
        assert!(render(&model, 164, 50, &mut ViewState::default()).contains("window 25s"));
        // The clock is set back a second: about one step is lost, not the window.
        let snapshot = Snapshot { timestamp_ms: 28_750, ..Snapshot::default() };
        model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
        assert!((19_700..=19_750).contains(&window_ms(&model, 100, 80)));
    }

    #[test]
    fn a_replay_is_compared_with_its_reference_wherever_the_cursor_goes() {
        let (before, after, bytes) = two_runs(17, "rustc");
        let reference = Reference::from_bytes("before.omni".into(), before, bytes).unwrap();
        let config = Config { reference: Some(reference.into()), ..Config::default() };
        let mut model = Model::new(HostInfo::default(), SourceKind::Replay, &config);
        for s in after.into_iter().take(200 + 17) {
            model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
        }
        model.update(Msg::Seek(192 + 17));
        let mut state = ViewState::default();
        let screen = render(&model, 164, 50, &mut state);
        for needle in ["VERSUS before.omni at 3m 12s", "▲ rustc", "WAS%", "core-seconds, was", "  was "] {
            assert!(screen.contains(needle), "missing {needle}:\n{screen}");
        }
        assert!(!screen.contains("INSPECT") && !screen.contains("  load "));
        let colour = |model: &Model| {
            let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
            let theme = Theme::nebula();
            terminal.draw(|f| view(f, model, &theme, ColorDepth::TrueColor, &mut ViewState::default())).unwrap();
            let buf = terminal.backend().buffer().clone();
            let (chart, _) = state.hit.charts[0];
            let cells = (chart.y..chart.bottom()).flat_map(|y| (chart.x + 4..chart.right()).map(move |x| (x, y)));
            cells.filter(|&c| buf[c].symbol() != " " && buf[c].fg == theme.text.color()).count()
        };
        assert!(colour(&model) >= 80, "a line across the chart, not {} cells", colour(&model));
        model.update(Msg::Key(KeyCode::Char('v').into()));
        assert!(render(&model, 164, 50, &mut ViewState::default()).contains("INSPECT"));
        for (w, h) in [(60, 16), (80, 24), (120, 34), (250, 80)] {
            assert!(render(&model, w, h, &mut ViewState::default()).contains("was"), "{w}×{h}");
        }
        // Without one there is nothing to switch to.
        model.reference = None;
        assert_eq!(colour(&model), 0);
        model.update(Msg::Key(KeyCode::Char('v').into()));
        assert!(!model.versus && model.flash.is_some());
    }

    #[test]
    fn the_reference_line_is_drawn_over_the_old_forecast_and_stains_nothing() {
        // The earlier run used half the CPU, so its line runs inside this one's body.
        let (_, after, bytes) = two_runs(0, "");
        let halved = after.iter().cloned().map(|mut s| {
            s.cpu.total /= 2.0;
            s
        });
        let halved = omni_collect::recording::encode_all(&HostInfo::default(), &halved.collect::<Vec<_>>());
        let reference = Reference::from_bytes("half.omni".into(), halved, bytes).unwrap();
        let mut model = Model::new(HostInfo::default(), SourceKind::Replay, &Config::default());
        for s in after.into_iter().take(200) {
            model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
        }
        // The next storm comes after the cursor, under the forecast made there.
        model.update(Msg::Seek(160));
        let theme = Theme::nebula();
        let draw = |model: &Model, state: &mut ViewState| {
            let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
            terminal.draw(|f| view(f, model, &theme, ColorDepth::TrueColor, state)).unwrap();
            terminal.backend().buffer().clone()
        };
        let mut state = ViewState::default();
        let without = draw(&model, &mut state);
        model.reference = Some(reference.into());
        let with = draw(&model, &mut state);
        let (chart, axis) = state.hit.charts[0];
        let cursor = chart.x + (axis.px_of(160, usize::from(chart.width) * 2).unwrap() / 2) as u16;
        let mut line = 0;
        for at in (chart.y + 1..chart.bottom()).flat_map(|y| (cursor + 1..chart.right()).map(move |x| (x, y))) {
            if with[at].fg == theme.text.color() && with[at] != without[at] {
                line += 1;
            } else {
                assert_eq!(with[at], without[at], "a stain at {at:?}");
            }
        }
        assert!(line >= 15, "{line} cells of the line after the cursor");
    }

    #[test]
    fn past_the_end_of_the_reference_the_panel_says_so() {
        let (_, after, bytes) = two_runs(0, "");
        let short = omni_collect::recording::encode_all(&HostInfo::default(), &after[..100]);
        let reference = Reference::from_bytes("short.omni".into(), short, bytes).unwrap();
        let config = Config { reference: Some(reference.into()), ..Config::default() };
        let mut model = Model::new(HostInfo::default(), SourceKind::Replay, &config);
        for s in after.into_iter().take(150) {
            model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
        }
        let ended = "that recording had ended by now";
        let screen = render(&model, 164, 50, &mut ViewState::default());
        assert!(screen.contains(ended) && !screen.contains("  was "), "{screen}");
        model.update(Msg::Seek(80));
        let screen = render(&model, 164, 50, &mut ViewState::default());
        assert!(!screen.contains(ended) && screen.contains("  was "), "{screen}");
    }

    #[test]
    fn mouse_hits_map_to_rows_and_time() {
        let model = demo_model(100);
        let mut state = ViewState::default();
        render(&model, 160, 48, &mut state);
        let (table, offset) = state.hit.table.unwrap();
        let click = |col, row| MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        };
        assert!(matches!(state.hit_test(click(table.x + 3, table.y + 2)), Some(Msg::SelectRow(i)) if i == offset + 2));
        let (chart, _) = state.hit.charts[0];
        let Some(Msg::Seek(seq)) = state.hit_test(click(chart.right() - 1, chart.y + 1)) else { panic!() };
        assert_eq!(seq, 99, "the right edge is now");
    }
}
