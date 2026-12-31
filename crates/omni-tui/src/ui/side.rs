//! Beside the table: the inspector, what differs, similar moments and the events.

use super::chapters::{chapters_height, draw_chapters};
use super::customs::{customs_height, draw_customs};
use super::experiment::draw_experiment;
use super::lull::{HEIGHT, draw_lull};
use super::story::{draw_proof, proof_height};
use super::theme::{ColorDepth, Rgb, Theme};
use super::widgets::{put, put_bold, put_right, slim_gauge, sparkline};
use super::without::draw_without;
use super::{ahead_label, panel, span, style, title};
use crate::app::events::Severity;
use crate::app::outlook::episodes;
use crate::app::reference::Reference;
use crate::app::{Model, Side};
use omni_collect::Snapshot;
use omni_core::fmt::{Bytes, Uptime};
use omni_core::forecast::EXPERT_NAMES;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::Span;

/// What the forecast is based on: the most similar past moments, and what each
/// of them did next.
pub(super) fn draw_twins(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme) {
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
pub(super) fn draw_versus(buf: &mut Buffer, area: Rect, model: &Model, reference: &Reference, theme: &Theme) {
    let moment = model.shown_seq().and_then(|seq| Some((seq, reference.at(seq)?)));
    let at = moment.map_or_else(String::new, |(_, was)| format!(" at {}", Uptime(was.elapsed_ms / 1_000)));
    let rest = vec![Span::styled(format!("{}{at}", reference.name), style(theme.text_dim))];
    let inner = panel(buf, area, theme, title("VERSUS", theme.accent, rest), None);
    if moment.is_none() && model.shown_seq().is_some() {
        put(buf, inner.x, inner.y, "that recording had ended by now", inner.width, style(theme.muted));
    }
    let Some((seq, _)) = moment.filter(|_| inner.height >= 3 && inner.width >= 30) else { return };
    let (was_right, now_right) = (inner.right(), inner.right() - 9);
    let (list, samples) = reference.differences(&model.history, seq);
    let over = if samples > 1 { format!("PROGRAM, {samples}-SAMPLE MEAN") } else { "PROGRAM, ONE SAMPLE".to_owned() };
    put(buf, inner.x + 2, inner.y, &over, inner.width - 22, style(theme.muted));
    put_right(buf, now_right, inner.y, "NOW%", style(theme.accent).add_modifier(Modifier::BOLD));
    put_right(buf, was_right, inner.y, "WAS%", style(theme.muted));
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
        let change = if was > 0.0 {
            format!(" ({:+.0}%)", (now / was - 1.0) * 100.0).replace('-', "−")
        } else {
            String::new()
        };
        let text = format!("so far {now:.0} core-seconds, was {was:.0}{change}");
        put(buf, inner.x, inner.bottom() - 1, &text, inner.width, style(theme.muted));
    }
}

/// The rows that the panel beside the table is worth, borders included.
pub(super) fn side_height(model: &Model) -> u16 {
    match (model.side(), &model.without) {
        (Side::Without, Some(without)) => without.laws().len() as u16 + 7,
        (Side::Experiment, _) => 24,
        (Side::Chapters, _) => chapters_height(model),
        (Side::Customs, _) => customs_height(model),
        (Side::Lull, _) => HEIGHT,
        (Side::Proof, _) => model.proof.as_ref().map_or(9, proof_height),
        _ => 9,
    }
}

/// Whatever was called up beside the table; in the future, what that is based on.
pub(super) fn draw_side(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    shown: &Snapshot,
    theme: &Theme,
    depth: ColorDepth,
) {
    if model.ahead() > 0 {
        return draw_twins(buf, area, model, theme);
    }
    if let (Side::Lull, Some(lull)) = (model.side(), &model.lull) {
        return draw_lull(buf, area, model, lull, theme, depth);
    }
    if let (Side::Proof, Some(proof)) = (model.side(), &model.proof) {
        return draw_proof(buf, area, model, proof, theme);
    }
    match (model.side(), &model.experiment, &model.without, &model.reference) {
        (Side::Experiment, Some(experiment), ..) => draw_experiment(buf, area, model, experiment, theme),
        (Side::Without, _, Some(without), _) => draw_without(buf, area, model, without, theme),
        (Side::Chapters, ..) => draw_chapters(buf, area, model, theme),
        (Side::Customs, ..) => draw_customs(buf, area, model, theme),
        (Side::Versus, .., Some(reference)) => draw_versus(buf, area, model, reference, theme),
        _ => draw_inspector(buf, area, model, shown, theme),
    }
}

fn draw_inspector(buf: &mut Buffer, area: Rect, model: &Model, shown: &Snapshot, theme: &Theme) {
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
        if trace.is_empty() {
            put(buf, inner.x, y, "its trend then is no longer known", w, style(theme.muted));
            return;
        }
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

pub(super) fn draw_events(buf: &mut Buffer, area: Rect, model: &Model, shown: &Snapshot, theme: &Theme) {
    let (events, cursor) = (model.events.events(), model.shown_seq().unwrap_or(u64::MAX));
    let (total, all) = (events.len(), events.total_pushed());
    let kept = if all > total as u64 { format!("the last {total} of {all}") } else { total.to_string() };
    let rest = vec![Span::styled(kept, style(theme.text_dim))];
    let inner = panel(buf, area, theme, title("EVENTS", theme.accent, rest), None);
    if inner.height == 0 {
        return;
    }
    if total == 0 {
        put(buf, inner.x, inner.y, "all quiet — no anomalies detected", inner.width, style(theme.muted));
        return;
    }
    let now = shown.timestamp_ms;
    // The moment on display is where the reading starts: what came next, if there is room, and then what was before.
    let later = events.iter().rev().take_while(|e| e.seq > cursor).count();
    let skipped = later.saturating_sub(usize::from(inner.height / 4));
    for (y, e) in (inner.y..inner.bottom()).zip(events.iter().rev().skip(skipped)) {
        let future = e.seq > cursor;
        let (glyph, colour) = match e.severity {
            Severity::Info => ("•", theme.accent),
            Severity::Warn => ("▲", theme.warn),
            Severity::Crit => ("◆", theme.crit),
        };
        let when = if e.timestamp_ms == 0 {
            "start".to_owned()
        } else if future {
            format!("+{}", span(e.timestamp_ms.saturating_sub(now)))
        } else {
            format!("−{}", span(now.saturating_sub(e.timestamp_ms)))
        };
        let dim = |c: Rgb| if future { c.dim(0.55) } else { c };
        let mut x = put(buf, inner.x, y, &format!("{when:>7} "), 8, style(dim(theme.muted)));
        x = put_bold(buf, x, y, glyph, 2, dim(colour));
        x = put(buf, x + 1, y, &e.title, inner.right().saturating_sub(x + 1), style(dim(theme.text)));
        // Who meddles has to say so first.
        if let Some(name) = &e.paused {
            let text = format!("while omni paused {name}");
            x = put(buf, x + 2, y, &text, inner.right().saturating_sub(x + 2), style(dim(theme.accent)));
        }
        if !e.detail.is_empty() {
            put(buf, x + 2, y, &e.detail, inner.right().saturating_sub(x + 2), style(dim(theme.text_dim)));
        }
    }
}
