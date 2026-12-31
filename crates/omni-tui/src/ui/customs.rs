//! The unwritten laws: what the machine has kept so far without being told, and how close it came to breaking it.

use super::theme::Theme;
use super::widgets::{put, put_bold, put_right};
use super::{panel, still_now, style, title};
use crate::app::Model;
use crate::app::chapters::length;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

/// The rows the panel is worth, borders included.
pub(super) fn customs_height(model: &Model) -> u16 {
    model.customs().map_or(6, |c| (c.list.len() as u16 * 2).clamp(3, 20) + 3)
}

/// A law in two rows: its text, and how far every occasion went towards the limit.
pub(super) fn draw_customs(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme) {
    let Some(customs) = model.customs() else { return };
    let span = length(customs.span_ms as f64 / 1_000.0);
    let mut rest = vec![Span::styled(format!("{} kept for {span}", customs.list.len()), style(theme.text_dim))];
    rest.extend(still_now(model, theme));
    let hint = (!customs.list.is_empty()).then(|| {
        Line::from(vec![
            Span::styled(" :keep 1 ", style(theme.accent)),
            Span::styled("lays it down ", style(theme.muted)),
        ])
    });
    let inner = panel(buf, area, theme, title("UNWRITTEN LAWS", theme.accent, rest), hint);
    if customs.list.is_empty() {
        let text = [
            "None yet. A law is found in what comes back:",
            "it takes ten builds, or ten of anything else,",
            "until one half of the past can judge the other.",
        ];
        for (line, y) in text.iter().zip(inner.y..inner.bottom()) {
            put(buf, inner.x, y, line, inner.width, style(theme.text_dim));
        }
        return;
    }
    let trust = [
        format!(
            "{} of {} written from the first half stood in the second; room {:.2}×",
            customs.stood, customs.written, customs.room
        ),
        format!("{} of {} stood the test; room {:.2}×", customs.stood, customs.written, customs.room),
        format!("{} of {} stood", customs.stood, customs.written),
    ];
    let wide = |s: &str| Span::raw(s).width();
    // A row for each, and a second one for the first of them, as long as there is room.
    let (count, rows) = (customs.list.len(), usize::from(inner.height.saturating_sub(1)));
    let tall = rows.saturating_sub(count);
    let more = if count > rows { format!("  +{} more: U", count - rows) } else { String::new() };
    // Where all have their place there is nothing to turn.
    let from = if count > rows { model.customs_from() % count } else { 0 };
    let free = usize::from(put_right(buf, inner.right(), inner.y, &more, style(theme.muted)) - inner.x);
    if let Some(text) = trust.iter().find(|t| wide(t) <= free) {
        put(buf, inner.x, inner.y, text, inner.width, style(theme.muted));
    }
    for (i, (which, custom)) in customs.list.iter().enumerate().cycle().skip(from).take(rows.min(count)).enumerate() {
        let y = inner.y + 1 + (i + i.min(tall)) as u16;
        let text = custom.law.text();
        let in_force = model.laws.list().iter().any(|w| w.law().resembles(&custom.law));
        put_right(buf, inner.x + 2, y, &(which + 1).to_string(), style(theme.accent));
        put_bold(buf, inner.x + 2, y, if in_force { "✓" } else { " " }, 1, theme.ok);
        let x = inner.x + 4;
        let room = inner.right().saturating_sub(x);
        put(buf, x, y, text, room, style(theme.text));
        if wide(text) > usize::from(room) && room > 0 {
            put(buf, inner.right() - 1, y, "…", 1, style(theme.text));
        }
        if i >= tall {
            // What the law leaves free.
            let times = format!(" {}×", custom.times);
            let left = usize::from(room).saturating_sub(wide(text) + 2);
            if left >= wide(&times) {
                let end = put_right(buf, inner.right(), y, &times, style(theme.text_dim));
                let bars = (left - wide(&times)).min(12).min(custom.nearness.len());
                // Two or three of them show no course.
                let bars = if bars < 4 { 0 } else { bars };
                draw_nearness(buf, end - bars as u16, y, bars, &custom.nearness, theme);
            }
            continue;
        }
        let bars = usize::from(room / 3).min(24).min(custom.nearness.len());
        let end = draw_nearness(buf, x, y + 1, bars, &custom.nearness, theme);
        let (usual, extreme, word) = (&custom.usual, &custom.extreme, if custom.up { "at most" } else { "at least" });
        let forms = [
            format!("{}× usually {usual}, {word} {extreme}", custom.times),
            format!("{}× {usual}, {word} {extreme}", custom.times),
            format!("{}× {extreme}", custom.times),
        ];
        let room = usize::from(inner.right().saturating_sub(end + 1));
        if let Some(text) = forms.iter().find(|t| wide(t) <= room) {
            put(buf, end + 1, y + 1, text, room as u16, style(theme.text_dim));
        }
    }
}

/// The last `bars` occasions, one beside the other: a bar that filled its cell would be at the limit. So that they can be
/// told apart, the cell begins at four fifths of the limit, or at the lowest of them. Returns where they end.
fn draw_nearness(buf: &mut Buffer, x: u16, y: u16, bars: usize, nearness: &[f32], theme: &Theme) -> u16 {
    let last = &nearness[nearness.len() - bars..];
    let floor = last.iter().copied().fold(0.8, f32::min);
    let mut end = x;
    for near in last {
        let eighths = ((near - floor) / (1.0 - floor) * 8.0).ceil().clamp(1.0, 8.0) as usize;
        let glyph = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"][eighths - 1];
        let tone = theme.ok.mix(theme.warn, ((f64::from(*near) - 0.75) * 4.0).clamp(0.0, 1.0));
        end = put(buf, end, y, glyph, 1, style(tone));
    }
    end
}
