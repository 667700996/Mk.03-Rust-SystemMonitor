//! The process table, and what may be busy in the future.

use super::theme::{ColorDepth, Rgb, Theme};
use super::widgets::{put, put_bold, put_right, slim_gauge, sparkline};
use super::{ViewState, ahead_label, panel, style, title};
use crate::app::procs::{SortKey, tree_prefix};
use crate::app::{Mode, Model};
use omni_collect::{ProcState, Snapshot};
use omni_core::fmt::{Bytes, Uptime};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

pub(super) fn state_colour(state: ProcState, theme: &Theme) -> Rgb {
    match state {
        ProcState::Running => theme.ok,
        ProcState::Zombie => theme.crit,
        ProcState::Stopped => theme.warn,
        _ => theme.muted,
    }
}

pub(super) fn draw_processes(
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
pub(super) fn draw_likely(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme, depth: ColorDepth) {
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
