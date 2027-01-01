//! A story that breaks a law, drawn: a lane for every reading that matters, and the moment at which it is broken.

use super::theme::Theme;
use super::widgets::{put, put_bold, put_right};
use super::{panel, still_now, style, title};
use crate::app::Model;
use crate::app::story::{Breaking, Lane, Proof, Scene, brief};
use omni_core::fmt::Clock;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// Rows of a lane that is not short of room, its caption included.
const LANE: u16 = 5;
/// Most columns beside a lane for what it is held against.
const LIMITS: u16 = 12;

/// The rows that a scene is worth.
pub(super) const fn scene_height(scene: &Scene) -> u16 {
    let lanes = if scene.lanes.len() > 4 { 4 } else { scene.lanes.len() as u16 };
    let spans = if scene.spans.len() > 3 { 3 } else { scene.spans.len() as u16 };
    lanes * LANE + spans + 1
}

/// Draws as many readings as there is room for, each at least two rows high, and below them the moment that counts.
pub(super) fn draw_scene(buf: &mut Buffer, area: Rect, scene: &Scene, theme: &Theme) {
    let count = scene.lanes.len().min(usize::from(area.height.saturating_sub(1) / 2));
    if count == 0 || area.width < 2 * LIMITS {
        return;
    }
    let each = ((area.height - 1) / count as u16).min(LANE);
    let shown = &scene.lanes[..count];
    let labels = shown.iter().flat_map(|lane| lane.limits.iter().map(|l| Span::raw(lane.say(*l)).width() as u16));
    let chart = area.width - labels.max().map_or(0, |wide| wide + 1).min(LIMITS);
    for (i, lane) in shown.iter().enumerate() {
        let y = area.y + i as u16 * each;
        let end = put_bold(buf, area.x, y, &lane.name, area.width / 2, theme.accent);
        let more = scene.lanes.len() - count;
        let more = if i + 1 == count && more > 0 { format!(" · and {more} more") } else { String::new() };
        let text = format!("{}{more}", scene.tale(i));
        put(buf, end + 2, y, &text, area.right().saturating_sub(end + 2), style(theme.text));
        draw_lane(buf, Rect::new(area.x, y + 1, area.width, each - 1), chart, lane, theme);
    }
    // What the law says about the time around it.
    let mut y = area.y + count as u16 * each;
    let mut free = area.bottom() - y - 1;
    let (from, all) = (scene.times[0], scene.span().max(1));
    let column = |time: u64| (((time - from) as f64 / all as f64) * f64::from(chart - 1)).round() as u16;
    let mut taken = area.x;
    for (words, begin, end) in &scene.spans {
        let (left, right) = (area.x + column(*begin), area.x + column(*end));
        // Side by side, if one begins where the last one ended.
        if left < taken || taken == area.x {
            if free == 0 {
                break;
            }
            (y, free) = (y + u16::from(taken > area.x), free - 1);
        }
        draw_span(buf, [left, right], y, words, theme);
        taken = right.max(area.x + 1);
    }
    y += u16::from(taken > area.x);
    // Where it is broken, and how long all of it took.
    let at = area.x + column(scene.times[scene.about]);
    let words = "broken here";
    let wide = words.len() as u16;
    if at + 2 + wide <= area.x + chart {
        put(buf, at, y, "▲", 1, style(theme.crit));
        put(buf, at + 2, y, words, wide, style(theme.text_dim));
    } else {
        put(buf, at, y, "▲", 1, style(theme.crit));
        put(buf, at.saturating_sub(wide + 1).max(area.x), y, words, wide, style(theme.text_dim));
    }
    let span = brief(scene.span());
    // Not over the arrow: the words above say how long it is, too.
    if scene.times.len() > 1 && at + 1 + span.len() as u16 <= area.right() - 1 {
        put_right(buf, area.right(), y, &span, style(theme.muted));
    }
}

/// A bracket under a stretch of time, with its words in the middle if there is room.
fn draw_span(buf: &mut Buffer, [left, right]: [u16; 2], y: u16, words: &str, theme: &Theme) {
    for x in left..=right {
        let glyph = match x {
            // Where the last one ended.
            _ if x == left && buf[(x, y)].symbol() == "╯" => "┴",
            _ if x == left => "╰",
            _ if x == right => "╯",
            _ => "─",
        };
        put(buf, x, y, glyph, 1, style(theme.muted));
    }
    let wide = Span::raw(words).width() as u16 + 2;
    if right > left + wide {
        let x = left + (right - left + 1 - wide) / 2;
        put(buf, x, y, &format!(" {words} "), wide, style(theme.text_dim));
    }
}

fn draw_lane(buf: &mut Buffer, area: Rect, chart: u16, lane: &Lane, theme: &Theme) {
    const EIGHTHS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    let (top, n) = (lane.top(), lane.values.len());
    let steps = f64::from(area.height) * 8.0;
    // The row in which a value ends, from the bottom, and by how many eighths it fills it.
    let place = |v: f64| {
        let eighths = (v / top * steps).round().clamp(0.0, steps) as u16;
        (eighths / 8, eighths % 8)
    };
    let height = |row: u16| (f64::from(row) + 1.0) / f64::from(area.height);
    let limits: Vec<u16> = lane.limits.iter().map(|limit| place(*limit).0.min(area.height - 1)).collect();
    let mut labelled = Vec::new();
    for (limit, row) in lane.limits.iter().zip(&limits) {
        let y = area.bottom() - 1 - row;
        for x in area.x..area.x + chart {
            put(buf, x, y, "╌", 1, style(theme.muted));
        }
        // Two that lie in one row share its label's place: the first one has it.
        if !labelled.contains(&y) {
            put(buf, area.x + chart + 1, y, &lane.say(*limit), area.width - chart - 1, style(theme.muted));
            labelled.push(y);
        }
    }
    for column in 0..usize::from(chart) {
        // Where a column stands for several samples it shows the highest of them.
        let from = column * n / usize::from(chart);
        let to = ((column + 1) * n / usize::from(chart)).max(from + 1).min(n);
        let value = lane.values[from..to].iter().copied().filter(|v| v.is_finite()).reduce(f64::max);
        let Some(value) = value else { continue };
        let (rows, rest) = place(value);
        let x = area.x + column as u16;
        for row in 0..area.height {
            let y = area.bottom() - 1 - row;
            let glyph = match row.cmp(&rows) {
                // A limit is to be seen through what goes beyond it.
                std::cmp::Ordering::Less if area.height > 1 && limits.contains(&row) => {
                    let fill = theme.cpu.at(height(row)).mix(theme.surface, 0.45);
                    put(buf, x, y, "╌", 1, style(theme.text).bg(fill.color()));
                    continue;
                }
                std::cmp::Ordering::Less => "█",
                std::cmp::Ordering::Equal if rest > 0 => EIGHTHS[usize::from(rest) - 1],
                // What is there but next to nothing is still there.
                std::cmp::Ordering::Equal if row == 0 => "▁",
                _ => continue,
            };
            // The crest is bright, and what lies below it is not.
            let deep = row < rows && !(rest == 0 && row + 1 == rows);
            put(
                buf,
                x,
                y,
                glyph,
                1,
                style(theme.cpu.at(height(row)).mix(theme.surface, if deep { 0.45 } else { 0.0 })),
            );
        }
    }
}

/// The rows that the panel is worth, borders included.
pub(super) const fn proof_height(proof: &Proof) -> u16 {
    scene_height(&proof.scene) + 5
}

/// The shortest stretch of the past that shows why a law was broken.
pub(super) fn draw_proof(buf: &mut Buffer, area: Rect, model: &Model, proof: &Proof, theme: &Theme) {
    let mut rest = vec![Span::styled(format!("law {} was broken", proof.number), style(theme.text_dim))];
    rest.extend(still_now(model, theme));
    let inner = panel(buf, area, theme, title("WHY", theme.crit, rest), None);
    if inner.height == 0 {
        return;
    }
    let end = put(buf, inner.x, inner.y, &proof.law, inner.width, style(theme.text));
    if Span::raw(&proof.law).width() > usize::from(inner.width) {
        put(buf, end - 1, inner.y, "…", 1, style(theme.muted));
    }
    let count = proof.samples.end - proof.samples.start;
    let first = proof.scene.times.first().copied().unwrap_or(0);
    let from = Clock(first / 1_000);
    let noun = if count == 1 { "sample shows" } else { "samples show" };
    let text = format!("{count} {noun} it, from {from}Z; fewer do not");
    if inner.height > 1 {
        put(buf, inner.x, inner.y + 1, &text, inner.width, style(theme.muted));
    }
    if inner.height < 3 {
        return;
    }
    let below = Rect { y: inner.y + 2, height: inner.height - 2, ..inner };
    // A row of air, if there is one.
    let air = u16::from(below.height > scene_height(&proof.scene));
    draw_scene(buf, Rect { y: below.y + air, height: below.height - air, ..below }, &proof.scene, theme);
}

/// What would break a law that is being written, in words that stand above the drawing.
#[must_use]
pub fn heading(breaking: &Breaking) -> String {
    match breaking {
        Breaking::So(_) => "it would be broken by this, for example:".to_owned(),
        Breaking::Never(pace) => format!("nothing can break it, looked at every {}", brief(*pace)),
        Breaking::Unknown => "no example was found that breaks it".to_owned(),
    }
}

/// The same drawing as lines of text.
#[must_use]
pub fn plain(scene: &Scene, width: u16) -> String {
    let area = Rect::new(0, 0, width, (scene.lanes.len() * usize::from(LANE) + scene.spans.len().min(3) + 1) as u16);
    let mut buf = Buffer::empty(area);
    draw_scene(&mut buf, area, scene, &Theme::nebula());
    let mut out = String::new();
    for y in 0..area.height {
        let (mut line, mut x) = (String::from("  "), 0);
        while x < width {
            let symbol = buf[(x, y)].symbol();
            line.push_str(symbol);
            // A wide one lies over the next cell as well.
            x += (Span::raw(symbol).width() as u16).max(1);
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}
