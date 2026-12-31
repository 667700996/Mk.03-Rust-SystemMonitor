//! Several machines on one time axis.
//!
//! A machine gets a chart of its own, but all charts share their columns: what moves from one machine to the next can
//! be seen moving. Where there is no room for charts, every machine is a line.

use super::laws::{Court, draw_lanes, draw_law_prompt};
use super::overlay::centered;
use super::theme::{ColorDepth, Rgb, Theme};
use super::widgets::{ChartStyle, TimeAxis, area_chart, put, put_bold, put_right, slim_gauge, sparkline};
use super::{MIN_SIZE, ViewState, panel, span, style, title, view};
use crate::app::constellation::{Constellation, Happening, Member, Order, State, What};
use crate::app::events::Severity;
use crate::app::fmt_interval;
use crate::app::laws::Watched;
use omni_collect::fleet::MOST_PROGRAMS;
use omni_collect::{Snapshot, SourceKind};
use omni_core::clock::Range;
use omni_core::fmt::{Bytes, Clock, Rate};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Widget};
use std::borrow::Cow;
use std::sync::Arc;

/// Least rows a machine needs for a chart, its frame included, and the most that look good.
const CARD: (u16, u16) = (5, 14);

/// What can be said about several machines.
const LAW_NOTES: [&str; 4] = [
    "values  cpu@web  mem@db  rustc@ci  rustc.mem@ci  as anywhere else, and whose",
    "time    for 10s · in last 10s · within 10s · for next 10s · avg(cpu@web, 30s)",
    "logic   and · or · not · this -> that",
    "laws    cpu < 90  without an @ is one for each machine · drop 1  repeals 1",
];

/// Renders all machines, or the one that is looked at.
pub fn view_all(f: &mut Frame<'_>, sky: &Constellation, theme: &Theme, depth: ColorDepth, state: &mut ViewState) {
    if let Some(model) = sky.focus.and_then(|i| sky.members[i].model.as_ref()) {
        return view(f, model, theme, depth, state);
    }
    let area = f.area();
    let buf = f.buffer_mut();
    buf.set_style(area, Style::new().bg(theme.bg.color()).fg(theme.text.color()));
    state.hit = super::HitMap::default();
    if area.width < MIN_SIZE.0 || area.height < MIN_SIZE.1 {
        super::draw_too_small(buf, area, theme);
        depth.apply(buf, theme);
        return;
    }
    let row = |y: u16, height: u16| Rect { y, height, ..area };
    draw_header(buf, row(area.y, 1), sky, theme);
    draw_footer(buf, row(area.bottom() - 1, 1), sky, theme);

    let body = area.height - 2;
    let count = sky.members.len() as u16;
    let laws = match sky.laws.list().len() as u16 {
        0 => 0,
        n => n.min((body / 8).max(1)) + 2,
    };
    // The journal gets what charts of a good size leave, but never less than a few lines.
    let journal = (body / 5).max(4);
    let room = body - laws - journal;
    let cards = room / count >= CARD.0;
    let machines = if cards { (room / count).min(CARD.1) * count } else { (count + 2).min(room) };
    let whole = row(area.y + 1, machines);
    let lane = lane(sky, whole, cards);
    if cards {
        for i in 0..sky.members.len() {
            let height = machines / count;
            draw_card(buf, row(whole.y + height * i as u16, height), lane.width, sky, i, theme, depth, state);
        }
    } else {
        draw_list(buf, whole, lane, sky, theme, state);
    }
    if laws > 0 {
        draw_laws(buf, row(whole.bottom(), laws), lane, sky, theme, state);
    }
    draw_journal(buf, row(whole.bottom() + laws, body - machines - laws), sky, theme);

    if let Some(prompt) = &sky.prompt {
        draw_law_prompt(buf, area, theme, prompt, &LAW_NOTES);
    } else if sky.help {
        draw_help(buf, area, theme);
    }
    depth.apply(buf, theme);
}

/// The columns all charts share, whatever is drawn in them: what lies above each other happened at the same time.
fn lane(sky: &Constellation, area: Rect, cards: bool) -> Rect {
    let inner = Rect { x: area.x + 1, width: area.width - 2, ..area };
    if cards {
        return Rect { width: inner.width * if area.width < 100 { 50 } else { 62 } / 100, ..inner };
    }
    let names = 4 + name_width(sky, inner.width / 4);
    Rect { x: inner.x + names, width: (inner.width * 36 / 100).min(inner.width.saturating_sub(names + 26)), ..inner }
}

/// Columns for the longest name and for "all", but at most so many.
fn name_width(sky: &Constellation, most: u16) -> u16 {
    let longest = sky.members.iter().map(|m| Span::raw(&*m.name).width()).max().unwrap_or(0);
    (longest as u16).clamp(3, most.max(3))
}

/// What machine `i` is called, in `room` columns. What all names begin and end with goes first, since that tells nobody
/// apart, and then the middle of what is left.
fn short(sky: &Constellation, i: usize, room: u16) -> Cow<'_, str> {
    let (room, name) = (usize::from(room), &*sky.members[i].name);
    if Span::raw(name).width() <= room {
        return Cow::Borrowed(name);
    }
    let letters: Vec<char> = name.chars().collect();
    let shared = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
        a.zip(b).take_while(|(a, b)| a == b).count()
    };
    let others = || sky.members.iter().filter(|m| *m.name != *name).map(|m| &*m.name);
    let begin = others().map(|other| shared(&mut other.chars(), &mut name.chars())).min().unwrap_or(0);
    let end = others().map(|other| shared(&mut other.chars().rev(), &mut name.chars().rev())).min().unwrap_or(0);
    let end = letters.len() - end.min(letters.len() - begin);
    let wide = |from: usize, to: usize| Span::raw(letters[from..to].iter().collect::<String>()).width();
    let fits =
        |from: usize, to: usize| wide(from, to) + usize::from(from > 0) + usize::from(to < letters.len()) <= room;
    let (mut from, mut to) = (begin, end);
    if fits(from, to) {
        // As much of what stands around it as there is room for.
        while from > 0 && fits(from - 1, to) {
            from -= 1;
        }
        while to < letters.len() && fits(from, to + 1) {
            to += 1;
        }
        let mark = |cut: bool| if cut { "…" } else { "" };
        let kept: String = letters[from..to].iter().collect();
        return Cow::Owned(format!("{}{kept}{}", mark(from > 0), mark(to < letters.len())));
    }
    // Even that is too long: its two ends.
    while to > from && wide(to - 1, end) < room.div_ceil(2) {
        to -= 1;
    }
    let tail: String = letters[to..end].iter().collect();
    let mut head = begin;
    while head < to && wide(begin, head + 1) + 1 + wide(to, end) <= room {
        head += 1;
    }
    Cow::Owned(format!("{}…{tail}", letters[begin..head].iter().collect::<String>()))
}

fn axis(sky: &Constellation, columns: u16) -> TimeAxis {
    let dots = usize::from(columns) * 2;
    TimeAxis { latest: sky.edge((dots.saturating_sub(1) << sky.zoom) + 1), cursor: sky.cursor, zoom: sky.zoom }
}

/// How machine `i` is, or was at the moment on display: a sign, a word, and their colour.
fn standing(sky: &Constellation, i: usize, theme: &Theme) -> (&'static str, String, Rgb) {
    if let Some(round) = sky.cursor {
        return match sky.members[i].at(round) {
            Some(dot) if dot.late => ("◌", "answered later".to_owned(), theme.warn),
            Some(_) => ("●", String::new(), theme.ok),
            None => ("◌", "no answer then".to_owned(), theme.muted),
        };
    }
    let now = sky.latest().and_then(|round| sky.time_of(round)).unwrap_or(0);
    match &sky.members[i].state {
        State::Calling => ("◌", "calling…".to_owned(), theme.muted),
        State::Gone { why, again, .. } => {
            // It is said when it is tried again, but what matters is why it is gone.
            let wait = again.saturating_sub(now).div_ceil(1_000);
            ("✗", format!("{why} · again in {wait}s"), theme.crit)
        }
        State::Here => match sky.silent(i) {
            Some(rounds) => ("◌", format!("silent for {rounds} rounds"), theme.warn),
            None => ("●", String::new(), theme.ok),
        },
    }
}

/// The sample of machine `i` that is on display.
fn shot(sky: &Constellation, i: usize) -> Option<&Arc<Snapshot>> {
    sky.members[i].shot(sky.round_of(i)?)
}

/// The programs that use the most CPU, added up by name, the busiest first.
fn busiest(shot: &Snapshot) -> Vec<(&str, f32)> {
    let mut sums: Vec<(&str, f32)> = Vec::new();
    let mut sorted: Vec<(&str, f32)> =
        shot.processes.iter().filter(|p| p.cpu > 0.0).map(|p| (&*p.name, p.cpu)).collect();
    sorted.sort_unstable_by(|a, b| a.0.cmp(b.0));
    for (name, cpu) in sorted {
        match sums.last_mut().filter(|(last, _)| *last == name) {
            Some((_, sum)) => *sum += cpu,
            None => sums.push((name, cpu)),
        }
    }
    sums.sort_by(|a, b| b.1.total_cmp(&a.1));
    sums
}

/// "3.21 s ahead ±6 ms"
fn clock_text(member: &Member) -> Option<String> {
    let ahead = member.clock.ahead()?;
    let (middle, room) = (i64::midpoint(ahead.from, ahead.to), (ahead.width() + 1) / 2);
    let (off, word) = (middle.unsigned_abs(), if middle < 0 { "behind" } else { "ahead" });
    let text = |ms: u64| if ms < 1_000 { format!("{ms} ms") } else { format!("{:.2} s", ms as f64 / 1e3) };
    // Not known to be off at all.
    if ahead.from <= 0 && ahead.to >= 0 {
        let most = middle.unsigned_abs() + room as u64;
        let word = if most < 500 { "agrees to ±" } else { "is off by at most " };
        return Some(format!("clock {word}{}", text(most)));
    }
    Some(format!("clock {} {word} ±{}", text(off), text(room as u64)))
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    buf: &mut Buffer,
    area: Rect,
    chart: u16,
    sky: &Constellation,
    i: usize,
    theme: &Theme,
    depth: ColorDepth,
    state: &mut ViewState,
) {
    let member = &sky.members[i];
    let chosen = i == sky.selected;
    let (sign, word, tone) = standing(sky, i, theme);
    let shot = shot(sky, i);
    // Nobody knows how a machine is that cannot be reached; only how it was.
    let gone = sky.cursor.is_none() && matches!(member.state, State::Gone { .. });
    let mut head = Vec::new();
    if let Some(s) = shot.filter(|_| !gone) {
        head.push(Span::styled(format!("{:.1}%", s.cpu.total), style(theme.text).add_modifier(Modifier::BOLD)));
    }
    let called = short(sky, i, area.width / 3);
    let room = usize::from(area.width).saturating_sub(Span::raw(&*called).width() + 20);
    let word: String = word.chars().take(room).collect();
    head.push(Span::styled(format!("  {sign} {word}"), style(tone)));
    let about = member.model.as_ref().map(|m| {
        let h = &m.host;
        Line::from(Span::styled(format!(" {} · {} ×{} ", h.hostname, h.os, h.logical_cores), style(theme.muted)))
    });
    let name = format!("{}{called}", if chosen { "▸ " } else { "" });
    let inner = panel(buf, area, theme, title(&name, if chosen { theme.accent } else { theme.text }, head), about);
    if chosen {
        // The frame says it again, where the eye looks for it.
        for y in area.y + 1..area.bottom() - 1 {
            buf[(area.x, y)].set_fg(theme.accent.color());
        }
    }
    state.hit.machines.push((area, i));
    let chart = Rect { width: chart, ..inner };
    let ax = axis(sky, chart.width);
    let marks = sky.journal().iter().filter(|h| h.whose() == Some(i) && grave(sky, &h.what)).map(|h| h.round);
    let grid: &[f64] = if chart.height >= 5 { &[0.25, 0.5, 0.75] } else { &[0.5] };
    let cs = ChartStyle { lo: 0.0, hi: 100.0, gradient: &theme.cpu, inverted: false, grid };
    area_chart(buf, chart, |dot| member.dot(ax.zoom, dot), cs, ax, marks, theme, &mut state.scratch);
    state.hit.charts.push((chart, ax));

    let x = chart.right() + 2;
    let side = Rect { x, width: inner.right().saturating_sub(x), ..inner };
    for y in inner.y..inner.bottom() {
        put(buf, chart.right(), y, "│", 1, style(theme.border));
    }
    let Some(s) = shot else {
        let known = member.model.as_ref().is_some_and(|model| !model.history.is_empty());
        let text = if known { "nothing known of this moment" } else { "nothing known yet" };
        put(buf, side.x, side.y, text, side.width, style(theme.muted));
        return;
    };
    // The most telling lines first: there may be room for three only.
    let mut y = side.y;
    if gone {
        let ago = sky
            .latest()
            .zip(sky.round_of(i))
            .and_then(|(now, then)| Some(span(sky.time_of(now)?.saturating_sub(sky.time_of(then)?)).to_string()));
        put(buf, side.x, y, &format!("last heard of {} ago", ago.unwrap_or_default()), side.width, style(theme.warn));
        y += 1;
    }
    let gauge = |buf: &mut Buffer, y: u16, name: &str, value: f64, text: &str, gradient| {
        let at = put(buf, side.x, y, &format!("{name:<4}"), 4, style(theme.text_dim)) + 1;
        let end = put_right(buf, side.right(), y, text, style(theme.text));
        let bar = Rect::new(at, y, end.saturating_sub(at + 1), 1);
        slim_gauge(buf, bar, value / 100.0, gradient, depth.track(theme.surface_alt));
    };
    if y < side.bottom() {
        let top = busiest(s);
        let programs: Vec<String> = top.iter().take(3).map(|(name, cpu)| format!("{name} {cpu:.0}%")).collect();
        put(buf, side.x, y, "top ", 4, style(theme.text_dim));
        fit(buf, side.x + 5, y, side.right(), &programs, " · ", theme.text);
        y += 1;
    }
    if y < side.bottom() {
        let used = s.memory.used_pct();
        let text = format!("{used:.0}% of {}", Bytes(s.memory.total));
        gauge(buf, y, "mem", used, &text, &theme.load);
        y += 1;
    }
    if y < side.bottom() {
        put(buf, side.x, y, "net ", 4, style(theme.text_dim));
        let at =
            put(buf, side.x + 5, y, &format!("↓ {}", Rate(s.network.rx_rate)), side.width, style(theme.rx.at(0.8)));
        let up = format!("↑ {}", Rate(s.network.tx_rate));
        if at + 2 + up.chars().count() as u16 <= side.right() {
            put(buf, at + 2, y, &up, side.right() - at - 2, style(theme.tx.at(0.8)));
        }
        y += 1;
    }
    let mut more: Vec<(&str, Vec<String>)> = Vec::new();
    if let Some(model) = member.model.as_ref().filter(|m| !m.laws.list().is_empty()) {
        let broken: u64 = model.laws.list().iter().map(Watched::times_broken).sum();
        let count = model.laws.list().len();
        more.push(("laws", vec![format!("{count} in force"), format!("{broken}× broken")]));
    }
    if let Some(clock) = clock_text(member) {
        let answers = member.way.map(|way| format!("answers in {way} ms"));
        let (bytes, count) = member.traffic;
        let size = (bytes > 0).then(|| format!("{} each", Bytes(bytes / count.max(1))));
        more.push(("line", std::iter::once(clock).chain(answers).chain(size).collect()));
    }
    if let Some(hot) = s.max_temperature() {
        let load = format!("load {:.2} {:.2} {:.2}", s.cpu.load[0], s.cpu.load[1], s.cpu.load[2]);
        more.push((
            "temp",
            vec![
                format!("{hot:.0} °C"),
                load,
                format!("{}{} processes", if s.processes.len() < MOST_PROGRAMS { "" } else { "≥ " }, s.processes.len()),
            ],
        ));
    }
    for (name, parts) in more {
        if y >= side.bottom() {
            break;
        }
        put(buf, side.x, y, name, 4, style(theme.text_dim));
        fit(buf, side.x + 5, y, side.right(), &parts, " · ", theme.text_dim);
        y += 1;
    }
    if gone {
        let rest = Rect { y: side.y + 1, height: side.height.saturating_sub(1), ..side };
        for at in rest.positions() {
            buf[at].set_fg(theme.muted.color());
        }
    }
}

/// Writes as many of `parts` as fit whole; the first is cut if it has to be. Returns where they end.
fn fit(buf: &mut Buffer, x: u16, y: u16, end: u16, parts: &[String], between: &str, tone: Rgb) -> u16 {
    let mut at = x;
    for (n, part) in parts.iter().enumerate() {
        let text = if n == 0 { part.clone() } else { format!("{between}{part}") };
        if n > 0 && at + Span::raw(&text).width() as u16 > end {
            break;
        }
        at = put(buf, at, y, &text, end.saturating_sub(at), style(tone));
    }
    at
}

/// A line per machine, for many of them or a small screen.
fn draw_list(buf: &mut Buffer, area: Rect, lane: Rect, sky: &Constellation, theme: &Theme, state: &mut ViewState) {
    let rows = usize::from(area.height.saturating_sub(2));
    let count = sky.members.len();
    let first = sky.selected.saturating_sub(rows.saturating_sub(1)).min(count.saturating_sub(rows));
    let kept = if count > rows { format!("{rows} of {count} shown") } else { count.to_string() };
    let inner =
        panel(buf, area, theme, title("MACHINES", theme.accent, vec![Span::styled(kept, style(theme.text_dim))]), None);
    let names = name_width(sky, inner.width / 4);
    for (y, i) in (inner.y..inner.bottom()).zip(first..count) {
        let member = &sky.members[i];
        let line = Rect { y, height: 1, ..inner };
        state.hit.machines.push((line, i));
        if i == sky.selected {
            buf.set_style(line, Style::new().bg(theme.selection.color()));
        }
        let (sign, word, tone) = standing(sky, i, theme);
        put(buf, inner.x, y, if i == sky.selected { "▸" } else { " " }, 1, style(theme.accent));
        put_bold(buf, inner.x + 1, y, sign, 1, tone);
        put(buf, inner.x + 3, y, &short(sky, i, names), names, style(theme.text).add_modifier(Modifier::BOLD));
        let lane = Rect { y, height: 1, ..lane };
        let ax = axis(sky, lane.width);
        state.hit.charts.push((lane, ax));
        for c in 0..lane.width {
            // Two dots to a cell: the higher one shows.
            let w = usize::from(lane.width) * 2;
            let dots = [0, 1].map(|n| ax.dot_at(usize::from(c) * 2 + n, w).and_then(|dot| member.dot(ax.zoom, dot)));
            let most = dots.into_iter().flatten().map(|e| e.max).reduce(f32::max);
            let cell = Rect { x: lane.x + c, width: 1, ..lane };
            sparkline(buf, cell, most.into_iter(), 100.0, &theme.cpu);
        }
        if let Some(px) = ax.cursor.and_then(|c| ax.px_of(c, usize::from(lane.width) * 2)) {
            buf[(lane.x + px as u16 / 2, y)].set_bg(theme.cursor.color());
        }
        let at = lane.right() + 1;
        let end = inner.right();
        match shot(sky, i).filter(|_| word.is_empty() || sky.cursor.is_some()) {
            Some(s) => {
                let cpu = format!("{:>5.1}%", s.cpu.total);
                let at = put_bold(buf, at, y, &cpu, end - at, theme.cpu.at(f64::from(s.cpu.total) / 100.0));
                let at =
                    put(buf, at, y, &format!("  mem {:>3.0}%  ", s.memory.used_pct()), end - at, style(theme.text_dim));
                let top = busiest(s);
                let parts: Vec<String> = top.iter().take(3).map(|(name, cpu)| format!("{name} {cpu:.0}%")).collect();
                fit(buf, at, y, end, &parts, " · ", theme.text);
            }
            None => {
                put(buf, at, y, &word, end.saturating_sub(at), style(tone));
            }
        }
    }
}

fn draw_laws(buf: &mut Buffer, area: Rect, lane: Rect, sky: &Constellation, theme: &Theme, state: &mut ViewState) {
    let list = sky.laws.list();
    let rows = usize::from(area.height - 2);
    let shown = if list.len() > rows { format!("{rows} of {} shown", list.len()) } else { list.len().to_string() };
    let mut rest = vec![Span::styled(format!("between machines  {shown}"), style(theme.text_dim))];
    // Whoever answers too late is not measured, and a law that nobody measures looks as if it were kept.
    let late: Vec<usize> = (0..sky.members.len())
        .filter(|&i| sky.round_of(i).and_then(|round| sky.members[i].at(round)).is_some_and(|dot| dot.late))
        .collect();
    if let Some(&first) = late.first() {
        let more = if late.len() > 1 { format!(" and {} more answer", late.len() - 1) } else { " answers".to_owned() };
        let text = format!("  ▲ {}{more} too late to count, + asks less often", short(sky, first, 16));
        let room = usize::from(area.width).saturating_sub(30);
        rest.push(Span::styled(text.chars().take(room).collect::<String>(), style(theme.warn)));
    }
    let inner = panel(buf, area, theme, title("LAWS", theme.accent, rest), None);
    let past = Rect { y: inner.y, height: inner.height, ..lane };
    let ax = axis(sky, past.width);
    state.hit.charts.push((past, ax));
    let words = Rect { x: past.right() + 1, width: inner.right().saturating_sub(past.right() + 1), ..inner };
    let latest = sky.latest().unwrap_or(0);
    let court = Court {
        list,
        // The newest round may still wait for answers; the verdicts end where the judging does.
        shown: sky.cursor.unwrap_or_else(|| sky.judged().saturating_sub(1)),
        ax,
        pace: (sky.interval.as_millis() as u64).max(1),
        now: sky.time_of(latest).unwrap_or(0),
        live: sky.cursor.is_none(),
        finished: false,
    };
    draw_lanes(buf, &court, [past, Rect { width: 0, ..past }, words], theme);
}

/// Whether an entry deserves a mark on the chart.
fn grave(sky: &Constellation, what: &What) -> bool {
    match what {
        What::Event(machine, number) => sky.event(*machine, *number).is_some_and(|e| e.severity > Severity::Info),
        What::Line(_, severity, ..) => *severity > Severity::Info,
        What::Law(..) => true,
    }
}

/// "2.1–4.0 s"
fn between(range: Range) -> String {
    let secs = |ms: i64| ms.max(0) as f64 / 1_000.0;
    format!("{:.1}–{:.1}s", secs(range.from), secs(range.to))
}

/// When an entry of the journal happened, by the clock on the wall, and how exactly that is known.
fn when(sky: &Constellation, entry: &Happening, wide: bool) -> String {
    // If nobody knows since when it has been so, only by when it was.
    let known = entry.when.from > 0;
    let (sign, at) = if known { ("", i64::midpoint(entry.when.from, entry.when.to)) } else { ("≤", entry.when.to) };
    let at = sky.on_the_wall(at);
    let time = Clock(at / 1_000);
    if !wide {
        return if known { time.to_string() } else { format!("{sign}{time}") };
    }
    let tenths = at % 1_000 / 100;
    if known {
        let room = (entry.when.width() + 1) as f64 / 2_000.0;
        // A machine that was gone for long may tell of anything in between.
        let room = if room < 10.0 { format!("{room:.1}s") } else { span(room as u64 * 1_000).to_string() };
        format!("{time}.{tenths} ±{room:<4}")
    } else {
        format!("{sign} {time}.{tenths}    ")
    }
}

fn draw_journal(buf: &mut Buffer, area: Rect, sky: &Constellation, theme: &Theme) {
    if area.height < 3 {
        return;
    }
    let journal = sky.journal();
    let rest = vec![Span::styled("newest first, by this machine's clock", style(theme.text_dim))];
    let inner = panel(buf, area, theme, title("IN ORDER", theme.accent, rest), None);
    if journal.is_empty() {
        put(buf, inner.x, inner.y, "all quiet — no anomalies detected", inner.width, style(theme.muted));
        return;
    }
    let names = name_width(sky, inner.width / 5);
    let wide = inner.width >= 90;
    // As in a machine's own journal, the moment on display is where the reading starts.
    let cursor = sky.cursor.unwrap_or(u64::MAX);
    let later = journal.iter().rev().take_while(|h| h.round > cursor).count();
    let skipped = later.saturating_sub(usize::from(inner.height / 4));
    let mut entries = (0..journal.len()).rev().skip(skipped);
    for y in inner.y..inner.bottom() {
        // Those whose words are forgotten have nothing to show.
        let next = entries.find_map(|i| {
            let words = match &journal[i].what {
                What::Event(machine, number) => {
                    let e = sky.event(*machine, *number)?;
                    (e.severity, e.title.as_str(), e.detail.as_str())
                }
                What::Line(_, severity, title, why) => (*severity, *title, why.as_str()),
                What::Law(title, detail) => (Severity::Crit, title.as_str(), detail.as_str()),
            };
            Some((i, words))
        });
        let Some((i, (severity, title, detail))) = next else { break };
        let entry = &journal[i];
        let dim = |c: Rgb| if entry.round > cursor { c.dim(0.55) } else { c };
        let (glyph, colour) = match severity {
            Severity::Info => ("•", theme.accent),
            Severity::Warn => ("▲", theme.warn),
            Severity::Crit => ("◆", theme.crit),
        };
        let time = when(sky, entry, wide);
        let mut x = put(buf, inner.x, y, &time, inner.width, style(dim(theme.muted))) + 1;
        x = put_bold(buf, x, y, glyph, 1, dim(colour)) + 1;
        let whose = entry.whose().map_or(Cow::Borrowed("all"), |m| short(sky, m, names));
        put_bold(buf, x, y, &whose, names, dim(theme.text));
        x += names + 1;
        // What is certain about the order, and what is not, in words.
        let order = sky.order(i).map(|order| match order {
            Order::After(other, range) => {
                (format!(" {} after {} ", between(range), short(sky, other, 16)), theme.accent)
            }
            Order::With(other) => (format!(" ≈ {}: too close to tell ", short(sky, other, 16)), theme.muted),
        });
        let mut end = inner.right();
        if let Some((text, tone)) = order {
            let taken = Span::raw(&text).width() as u16;
            if x + taken + 16 <= end {
                end = put_right(buf, end, y, &text, style(dim(tone)));
            }
        }
        x = put(buf, x, y, title, end.saturating_sub(x), style(dim(theme.text)));
        put(buf, x + 2, y, detail, end.saturating_sub(x + 2), style(dim(theme.text_dim)));
    }
}

fn draw_header(buf: &mut Buffer, area: Rect, sky: &Constellation, theme: &Theme) {
    buf.set_style(area, Style::new().bg(theme.surface.color()));
    let x = put_bold(buf, area.x, area.y, " ◆ omni ", area.width, theme.accent);
    let mut right = area.right();
    let shown = sky.time_of(sky.shown());
    if let Some(time) = shown {
        let time = Clock(sky.on_the_wall(time as i64) / 1_000);
        right = put_right(buf, right, area.y, &format!(" {time}Z "), style(theme.text_dim));
    }
    if sky.perf.frames > 0 && area.width >= 100 {
        let [p50, p99] = [&sky.perf.p50, &sky.perf.p99].map(|p| p.estimate().unwrap_or(0.0) / 1000.0);
        let text = format!(" frame {p50:.2}ms p99 {p99:.2}ms ");
        right = put_right(buf, right, area.y, &text, style(theme.muted));
    }
    right = put_right(buf, right, area.y, &format!(" ⟳ {} ", fmt_interval(sky.interval)), style(theme.text_dim));
    let latest = sky.latest().and_then(|round| sky.time_of(round));
    let models = || sky.members.iter().filter_map(|m| m.model.as_ref());
    let demo = models().next().is_some() && models().all(|m| m.source == SourceKind::Synthetic);
    let (badge, tone) = match (sky.cursor.and(shown), latest) {
        (Some(at), Some(latest)) => (format!(" ⏸ T−{} ", span(latest.saturating_sub(at))), theme.warn),
        _ if demo => (" ◆ DEMO ".to_owned(), theme.accent),
        _ => (" ● LIVE ".to_owned(), theme.ok),
    };
    let taken = Span::raw(&badge).width() as u16;
    let at = right.saturating_sub(taken);
    let look = Style::new().fg(theme.bg.color()).bg(tone.color()).add_modifier(Modifier::BOLD);
    buf.set_stringn(at, area.y, &badge, usize::from(taken), look);
    let count = sky.members.len();
    let here = (0..count).filter(|&i| sky.members[i].state == State::Here && sky.silent(i).is_none()).count();
    let all = match (here == count, count) {
        (true, 1) => "1 machine".to_owned(),
        (true, _) => format!("{count} machines"),
        (false, 1) => "it does not answer".to_owned(),
        (false, _) => format!("{here} of {count} machines answer"),
    };
    put_bold(buf, x + 1, area.y, &all, at.saturating_sub(x + 2), if here == count { theme.text } else { theme.warn });
}

fn draw_footer(buf: &mut Buffer, area: Rect, sky: &Constellation, theme: &Theme) {
    buf.set_style(area, Style::new().bg(theme.surface.color()));
    let text = format!(" round {} ", sky.shown());
    let right = put_right(buf, area.right(), area.y, &text, style(theme.muted));
    if let Some(flash) = &sky.flash {
        let tone = match flash.severity {
            Severity::Info => theme.accent,
            Severity::Warn => theme.warn,
            Severity::Crit => theme.crit,
        };
        put_bold(buf, area.x + 1, area.y, &flash.text, right.saturating_sub(area.x + 2), tone);
        return;
    }
    let hints: &[(&str, &str)] = if sky.prompt.is_some() {
        &[("enter", "lay down"), ("esc", "cancel"), ("^w", "word"), ("^u", "line")]
    } else if sky.help {
        &[("any key", "close")]
    } else {
        &[
            ("?", "help"),
            ("enter", "look closely"),
            ("↑↓", "select"),
            ("space", if sky.cursor.is_some() { "live" } else { "pause" }),
            ("←→", "step"),
            (":", "law"),
            ("z", "zoom"),
            ("+-", "interval"),
            ("T", "theme"),
            ("q", "quit"),
        ]
    };
    let mut x = area.x + 1;
    for (key, word) in hints {
        let taken = (Span::raw(*key).width() + Span::raw(*word).width() + 3) as u16;
        if x + taken > right {
            break;
        }
        x = put_bold(buf, x, area.y, key, taken, theme.accent);
        x = put(buf, x, area.y, &format!(" {word}  "), taken, style(theme.text_dim));
    }
}

fn draw_help(buf: &mut Buffer, area: Rect, theme: &Theme) {
    let r = centered(area, 72, 20);
    Clear.render(r, buf);
    let rest = vec![Span::styled("— several machines", style(theme.text_dim))];
    let inner = panel(buf, r, theme, title("omni", theme.accent, rest), None);
    // Every key, and what it does in full and in short.
    let keys = [
        ("↑ ↓  1 … 9", "select a machine, or open one", "select, or open"),
        ("enter", "look closely: everything omni knows of that machine", "look closely"),
        ("M  Esc  tab", "from there: back to all, or on to the next", "back to all, or the next"),
        ("space  ← →", "pause, and step through time on all of them at once", "pause and step, all at once"),
        ("⇧← ⇧→  Home", "ten dots, or to the oldest moment they all remember", "ten dots, or to the oldest"),
        ("z  Z  0", "zoom out, in, or reset", "zoom out, in, or reset"),
        (":", "a law: cpu@web > 80 -> cpu@db > 50 within 5s", "a law: cpu@web > cpu@db"),
        ("", "without @ it is one for each machine; drop 1 repeals", "without @, one for each"),
        ("+  -  T  q", "interval, theme, quit", "interval, theme, quit"),
    ];
    let notes = [
        "Everything is dated by this machine's clock: it happened after the",
        "last answer was asked for and before this one was here. An order is",
        "claimed only where that leaves no doubt.",
    ];
    let top = inner.y + u16::from(inner.height > 14);
    let room = inner.width.saturating_sub(16);
    let full = keys.iter().all(|(_, word, _)| Span::raw(*word).width() <= usize::from(room));
    for ((key, word, brief), y) in keys.iter().zip(top..inner.bottom()) {
        put_bold(buf, inner.x + 1, y, key, 13, theme.text);
        put(buf, inner.x + 15, y, if full { word } else { brief }, room, style(theme.text_dim));
    }
    let fits = notes.iter().all(|note| Span::raw(*note).width() + 2 <= usize::from(inner.width));
    for (note, y) in notes.iter().filter(|_| fits).zip(top + keys.len() as u16 + 1..inner.bottom()) {
        put(buf, inner.x + 1, y, note, inner.width.saturating_sub(2), style(theme.muted));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Config;

    #[test]
    fn what_names_have_in_common_goes_before_what_tells_them_apart() {
        let sky =
            |names: &[String]| Constellation::new(names.iter().map(String::as_str), Config::default(), Vec::new());
        let shorts = |sky: &Constellation, room: u16| -> Vec<String> {
            (0..sky.members.len()).map(|i| short(sky, i, room).into_owned()).collect()
        };
        let many: Vec<String> = (0..12).map(|i| format!("prod-eu-west-1-web-server-{i:02}.example")).collect();
        let many = sky(&many);
        assert_eq!(shorts(&many, 40)[7], "prod-eu-west-1-web-server-07.example");
        assert_eq!(shorts(&many, 16)[7], "…-web-server-07…");
        assert_eq!(shorts(&many, 4)[7], "…07…");
        for room in 4..40 {
            let mut all = shorts(&many, room);
            assert!(all.iter().all(|name| Span::raw(name).width() <= usize::from(room)), "{all:?}");
            all.dedup();
            assert_eq!(all.len(), 12, "in {room} columns: {all:?}");
        }
        // One by itself, two that begin alike, two that have nothing in common, wide letters.
        assert_eq!(shorts(&sky(&["a-rather-long-name".into()]), 7), ["a-r…ame"]);
        assert_eq!(shorts(&sky(&["web".into(), "web-of-things".into()]), 6)[0], "web");
        let two = sky(&["alpha-of-seoul".into(), "omega-in-busan".into()]);
        assert_eq!(shorts(&two, 7), ["alp…oul", "ome…san"]);
        let wide = sky(&["데이터베이스-1".into(), "데이터베이스-2".into()]);
        assert!(shorts(&wide, 6).iter().enumerate().all(|(i, name)| name.ends_with(&format!("-{}", i + 1))));
    }
}
