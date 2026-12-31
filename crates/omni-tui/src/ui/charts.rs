//! The panels that show the machine over time and at a glance: CPU, cores, memory, network, storage.

use super::chapters::draw_ribbon;
use super::experiment::{draw_pauses, draw_runs};
use super::theme::{ColorDepth, Gradient, Theme};
use super::widgets::{
    ChartStyle, CloudAxis, TimeAxis, area_chart, cloud, heatmap, put, put_right, shade, slim_gauge, trace,
};
use super::without::{caption, draw_absence};
use super::{ViewState, ahead_label, band_spans, counterpart, panel, pct, still_now, style, title};
use crate::app::Model;
use crate::app::reference::Moment as Then;
use crate::app::surprise::Rank;
use crate::app::without::Moment as Absent;
use omni_collect::Snapshot;
use omni_core::Ring;
use omni_core::fmt::{Bytes, Rate, Uptime};
use omni_core::forecast::{Fan, HORIZON};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// Splits a chart into past and future. The future is as wide as the forecast
/// reaches but takes no more than three tenths, unless the cursor walks further;
/// one sample is one dot column.
pub(super) fn split_future(area: Rect, model: &Model) -> [Rect; 2] {
    // A cell is two dots wide.
    let cells = |samples: usize| samples.div_ceil(2 << model.scale()) as u16;
    let walked = cells(model.ahead()).min(area.width * 2 / 3);
    let future = if model.outlook.is_some() { (area.width * 3 / 10).max(walked).min(cells(HORIZON)) } else { 0 };
    Layout::horizontal([Constraint::Fill(1), Constraint::Length(future)]).areas(area)
}

/// Draws the forecast issued at the moment on display: over the future, and
/// when travelling back over what has happened since. Makes the future clickable.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_future(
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
    let zoom = model.scale();
    let edge = axis(model, usize::from(past.width) * 2).latest;
    if let Some(fan) = fan {
        let axis = CloudAxis { past: past.width, edge, latest, origin: shown, cursor, zoom };
        let whole = Rect { width: past.width + future.width, ..past };
        cloud(buf, whole, values, fan, axis, gradient, theme, &mut state.scratch);
    }
    // The border between what is known and what is not.
    for y in future.y..future.bottom() {
        if buf[(future.x, y)].symbol() == " " {
            put(buf, future.x, y, "┊", 1, style(theme.border));
        }
    }
    let last = (((edge >> zoom) + u64::from(future.width) * 2 + 1) << zoom) - 1;
    state.hit.charts.push((future, TimeAxis { latest: last, cursor: Some(cursor), zoom }));
}

/// Draws the reference recording's `value` over a chart, each moment
/// where its counterpart is.
pub(super) fn draw_reference(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    axis: TimeAxis,
    value: fn((f32, f32)) -> f32,
    theme: &Theme,
    state: &mut ViewState,
) {
    let Some(reference) = &model.reference else { return };
    let w = usize::from(area.width) * 2;
    let values = (0..w).map(|px| reference.dot(axis.zoom, axis.dot_at(px, w)?, axis.latest + 1).map(value));
    trace(buf, area, values, theme.text, &mut state.scratch);
}

/// The time axis of a chart `dots` wide.
pub(super) fn axis(model: &Model, dots: usize) -> TimeAxis {
    let (zoom, cursor) = (model.scale(), model.cursor.and_then(|c| model.history.clamp_seq(c)));
    // Counted from anywhere within the first dot, the last sample is still on the chart.
    TimeAxis { latest: model.edge((dots.saturating_sub(1) << zoom) + 1), cursor, zoom }
}

/// What the title of a chart holds against the value on display: the one without a program, or else the reference's.
fn aside(model: &Model, without: fn(&Absent) -> [f32; 2], reference: fn(&Then) -> f32) -> Option<String> {
    caption(model, without).or_else(|| Some(format!("  was {:.1}%", reference(counterpart(model)?))))
}

pub(super) fn draw_cpu(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    shown: &Snapshot,
    theme: &Theme,
    state: &mut ViewState,
) {
    let h = &model.history;
    let issued = model.shown_seq().and_then(|seq| model.outlook.as_ref()?.at(seq));
    let fan = issued.and_then(|i| i.cpu.as_ref());
    let expected = fan.and_then(|f| f.at(model.ahead()));
    let rest = expected.map_or_else(
        || {
            let [a, b, c] = shown.cpu.load;
            let other =
                aside(model, |m| m.cpu, |was| was.cpu).unwrap_or_else(|| format!("  load {a:.2} {b:.2} {c:.2}"));
            vec![
                Span::styled(format!("{:.1}%", shown.cpu.total), style(theme.text).add_modifier(Modifier::BOLD)),
                Span::styled(other, style(theme.text_dim)),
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
    let book = u16::from(inner.height >= 6);
    let [chart, ribbon, stats] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(book), Constraint::Length(1)]).areas(inner);
    let split = split_future(chart, model);
    let [chart, future] = split;
    let ax = axis(model, usize::from(chart.width) * 2);
    // Where nearly every dot has one, marks tell nothing apart.
    let marks = model.events.cpu_marks();
    let marked: Vec<_> = marks.iter().filter_map(|&seq| ax.px_of(seq, usize::from(chart.width) * 2)).collect();
    let sparse = ax.zoom == 0 || marked.len() <= usize::from(chart.width) / 4;
    let marks = marks.iter().copied().filter(|_| sparse);
    let cs = ChartStyle { lo: 0.0, hi: 100.0, gradient: &theme.cpu, inverted: false, grid: &[0.25, 0.5, 0.75] };
    area_chart(buf, chart, |i| h.cpu.dot(ax.zoom, i, ax.latest + 1), cs, ax, marks, theme, &mut state.scratch);
    draw_absence(buf, chart, model, ax, |m| m.cpu, theme);
    draw_pauses(buf, chart, model, ax, theme);
    draw_runs(buf, chart, model, ax, theme);
    state.hit.charts.push((chart, ax));
    draw_future(buf, split, model, h.cpu.values(), fan, &theme.cpu, theme, state);
    draw_reference(buf, chart, model, ax, |(cpu, _)| cpu, theme, state);
    draw_verdict(buf, future, model, shown, fan, theme);
    if ribbon.height > 0 {
        draw_ribbon(buf, split_future(ribbon, model), model, ax, theme);
    }
    draw_surprise(buf, Rect { y: area.bottom() - 1, height: 1, ..chart }, future.width, model, ax, theme);
    put(buf, chart.x, chart.y, "100", 3, style(theme.muted));
    if chart.height >= 5 {
        put(buf, chart.x, chart.y + chart.height / 2, " 50", 3, style(theme.muted));
    }

    // Every figure says what it is about: what is kept sample by sample or, zoomed out, the chart; or all there was.
    let w = usize::from(chart.width) * 2;
    let dots = (0..w).filter_map(|px| h.cpu.dot(ax.zoom, ax.dot_at(px, w)?, ax.latest + 1));
    let (about, peak) = if ax.zoom == 0 {
        (format!("last {}: peak", h.len()), h.cpu.peak())
    } else {
        ("here: peak".to_owned(), dots.map(|e| f64::from(e.max)).reduce(f64::max))
    };
    let f = |v: Option<f64>| v.map_or_else(|| "—".to_owned(), |v| format!("{v:.1}%"));
    // Where one has travelled to: how unlike all that came before.
    let here =
        model.cursor.and(model.shown_seq()).filter(|_| model.ahead() == 0).and_then(|seq| model.surprise.at(seq));
    let here = here.map(|(bits, rank, who)| {
        let rank = match rank {
            Rank::Usual => "",
            Rank::High => ", top 5%",
            Rank::Highest => ", top 1%",
        };
        ("surprise", format!("{bits:.0} bits{rank}{}", who.map_or_else(String::new, |who| format!(", {who}"))))
    });
    let figures = [
        (&*about, f(peak)),
        ("since start: avg", f(h.cpu.mean())),
        ("σ", h.cpu.std_dev().map_or_else(|| "—".into(), |v| format!("{v:.1}"))),
        ("p95", f(h.cpu.p95())),
        ("ewma", f(h.cpu.smoothed())),
    ];
    let mut window = format!("window {}", Uptime(window_ms(model, ax, w) / 1000));
    if ax.zoom > 0 {
        window = format!("{} samples a dot · {window}", 1u64 << ax.zoom);
    }
    // What the chart covers comes first; then as many figures as fit whole.
    let end = stats.right().saturating_sub(Span::raw(&window).width() as u16);
    let mut x = stats.x;
    for (k, v) in here.into_iter().chain(figures) {
        if x + (Span::raw(k).width() + Span::raw(&v).width()) as u16 + 2 > end {
            break;
        }
        x = put(buf, x, stats.y, k, end - x, style(theme.muted));
        x = put(buf, x + 1, stats.y, &v, end - x - 1, style(theme.text_dim)) + 3;
    }
    put_right(buf, stats.right(), stats.y, &window, style(theme.muted));
}

/// Draws how surprising each moment was along the border under the chart: like a seismograph, a line that swells.
fn draw_surprise(buf: &mut Buffer, lane: Rect, future: u16, model: &Model, ax: TimeAxis, theme: &Theme) {
    let w = usize::from(lane.width) * 2;
    let dot = |px| model.surprise.dot(ax.zoom, ax.dot_at(px, w)?, ax.latest + 1);
    let dots: Vec<(f32, Rank)> = (0..w).map(|px| dot(px).unwrap_or((0.0, Rank::Usual))).collect();
    // Zoomed out every dot has its surprises: those stand out that do so among what is in view.
    let mut order: Vec<f32> = if ax.zoom == 0 { Vec::new() } else { dots.iter().map(|d| d.0).collect() };
    order.sort_by(f32::total_cmp);
    let bar = |share: f64| order.get((order.len() as f64 * share) as usize).copied().unwrap_or(0.0);
    let (high, highest) = (bar(0.95), bar(0.99));
    for (x, pair) in (lane.x..lane.right()).zip(dots.chunks(2)) {
        let most = pair.iter().fold((0.0, Rank::Usual), |a: (f32, Rank), b| (a.0.max(b.0), a.1.max(b.1)));
        let glyph = match most {
            (bits, Rank::Highest) if bits >= highest => "█",
            (bits, Rank::High | Rank::Highest) if bits >= high => "━",
            _ => continue,
        };
        put(buf, x, lane.y, glyph, 1, style(theme.accent));
    }
    if future >= 12 && model.surprise.is_settled() {
        put(buf, lane.right() + 1, lane.y, " surprise ", 10, style(theme.muted));
    }
}

/// The time a chart `dots` wide covers, by the samples' own clock.
pub(super) fn window_ms(model: &Model, axis: TimeAxis, dots: usize) -> u64 {
    let h = &model.history;
    let first = axis.dot_at(0, dots).unwrap_or(0) << axis.zoom;
    let covered = h.elapsed_ms(axis.latest).zip(h.elapsed_ms(first)).map_or(0, |(to, from)| to - from);
    // The first sample stands for the interval before it, too.
    covered + h.pace_ms().unwrap_or(model.interval.as_millis() as u64)
}

/// The first large change the medians of `fan` lead to: when, and to what level.
pub(super) fn turn(fan: &Fan, now: f64) -> Option<(usize, u16)> {
    const LARGE: f64 = 20.0;
    let first = fan.bands().iter().position(|b| (pct(b.median) - now).abs() >= LARGE)?;
    // Report the level it settles at, not the first step over the threshold.
    let settled = fan.bands()[first..].iter().take(10).map(|b| b.median);
    let level = if pct(fan.bands()[first].median) > now { settled.max() } else { settled.min() };
    Some((first + 1, level?))
}

/// Words for the future part of the CPU chart: what is coming, and how far the
/// forecast is to be believed.
pub(super) fn draw_verdict(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    shown: &Snapshot,
    fan: Option<&Fan>,
    theme: &Theme,
) {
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
    } else if outlook.seen() < 30 {
        ("learning".to_owned(), theme.text, format!("{} of 30 samples", outlook.seen()))
    } else {
        ("no forecast".to_owned(), theme.text, "is kept from so long ago".to_owned())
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

pub(super) fn draw_cores(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    shown: &Snapshot,
    theme: &Theme,
    depth: ColorDepth,
) {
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
    let heat_w = usize::from(heat_area.width);
    let columns: Vec<_> =
        (0..heat_w).map(|c| model.history.core_loads(ax.zoom, ax.dot_at(c, heat_w)?, ax.latest + 1)).collect();
    let at = |core: usize, c: usize| columns[c].as_ref()?.get(core).copied();
    let cursor = ax.cursor.and_then(|c| ax.px_of(c, usize::from(heat_area.width)));
    if labelled {
        // Give each core a full row (two pixel rows), drawn as its own band.
        let top = map.y + (map.height - n as u16) / 2;
        for i in 0..cores.len() {
            let row = Rect { y: top + i as u16, height: 1, ..heat_area };
            heatmap(buf, row, 1, |_, c| at(i, c), cursor, theme, depth);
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
        heatmap(buf, heat_area, cores.len(), at, cursor, theme, depth);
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

pub(super) fn draw_memory(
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
            // Whole or not at all: beside the name, the percentage and the frame.
            let room = usize::from(area.width).saturating_sub(18);
            let text = Some(format!("{} / {}", Bytes(m.used), Bytes(m.total))).filter(|t| t.len() <= room);
            let text = text.unwrap_or_else(|| Bytes(m.used).to_string());
            let room = room.saturating_sub(text.len());
            let other = aside(model, |m| m.mem, |was| was.mem).filter(|t| Span::raw(t).width() <= room);
            vec![Span::styled(text + &other.unwrap_or_default(), style(theme.text_dim))]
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
        area_chart(
            buf,
            split[0],
            |i| model.history.mem.dot(ax.zoom, i, ax.latest + 1),
            cs,
            ax,
            std::iter::empty(),
            theme,
            &mut state.scratch,
        );
        // In the order of the CPU chart: what is not there is hatched before anything is drawn over it.
        draw_absence(buf, split[0], model, ax, |m| m.mem, theme);
        draw_pauses(buf, split[0], model, ax, theme);
        state.hit.charts.push((split[0], ax));
        draw_future(buf, split, model, values, fan, &theme.mem, theme, state);
        draw_reference(buf, split[0], model, ax, |(_, mem)| mem, theme, state);
    }
}

pub(super) fn draw_network(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme, state: &mut ViewState) {
    let h = &model.history;
    let (rx, tx) = model.shown().map_or((0, 0), |s| (s.network.rx_rate, s.network.tx_rate));
    let (down, up) = (format!("↓ {}", Rate(rx)), format!("  ↑ {}", Rate(tx)));
    // Whole or not at all: a rate without its unit is another rate.
    let whole = "╭ NETWORK  ╮".chars().count() + down.chars().count() + up.chars().count() <= usize::from(area.width);
    let mut rest = vec![Span::styled(down, style(theme.rx.at(0.8)).add_modifier(Modifier::BOLD))];
    rest.extend(whole.then(|| Span::styled(up, style(theme.tx.at(0.8)).add_modifier(Modifier::BOLD))));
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
    let dots = (0..w).filter_map(|px| ax.dot_at(px, w));
    let (rx_dot, tx_dot) = (|i| h.rx.dot(ax.zoom, i, ax.latest + 1), |i| h.tx.dot(ax.zoom, i, ax.latest + 1));
    let rates = dots.flat_map(|i| [rx_dot(i), tx_dot(i)]).flatten();
    let peak = rates.fold(0.0f32, |a, e| a.max(e.max));
    let scale = (f64::from(peak).max(64.0 * 1024.0) as u64).next_power_of_two() as f64;
    let half = chart.height / 2;
    let up = Rect { height: chart.height - half, ..chart };
    let down = Rect { y: chart.y + up.height, height: half, ..chart };
    let rx_style = ChartStyle { lo: 0.0, hi: scale, gradient: &theme.rx, inverted: false, grid: &[0.5] };
    area_chart(buf, up, rx_dot, rx_style, ax, std::iter::empty(), theme, &mut state.scratch);
    let tx_style = ChartStyle { lo: 0.0, hi: scale, gradient: &theme.tx, inverted: true, grid: &[0.5] };
    area_chart(buf, down, tx_dot, tx_style, ax, std::iter::empty(), theme, &mut state.scratch);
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

pub(super) fn draw_storage(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    shown: &Snapshot,
    theme: &Theme,
    depth: ColorDepth,
) {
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
}
