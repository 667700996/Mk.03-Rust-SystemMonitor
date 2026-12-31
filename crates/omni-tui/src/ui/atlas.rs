//! The atlas: a map on which every program is a summit, as high as the CPU it uses at the moment on display.
//!
//! Colour says which range a slope belongs to and how the light falls on it. Nothing depends on it: the contour lines
//! are drawn in Braille dots, and every summit that has room for it bears its name and its height.

use super::theme::{Rgb, Theme};
use super::widgets::{ends, put, put_bold, put_right, sparkline};
use super::{ViewState, panel, still_now, style, title};
use crate::app::Model;
use crate::app::atlas::{Atlas, SIZE};
use crate::app::chapters::length;
use omni_collect::Snapshot;
use omni_core::BrailleCanvas;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::Span;
use std::collections::HashMap;

/// Where the contour lines run, in percent of a core. The first one is the coast.
const CONTOURS: [f64; 13] =
    [2.0, 5.0, 10.0, 25.0, 50.0, 100.0, 200.0, 400.0, 800.0, 1_600.0, 3_200.0, 6_400.0, 12_800.0];
/// How far the foot of a mountain reaches, and of a ridge, as a share of what is apart.
pub(super) const FOOT: f64 = 0.62;
const RIDGE: f64 = 0.3;
/// Around the frame in which the summits lie there is some more sea, or half of a coast would be cut off.
pub(super) const MARGIN: f64 = 0.13;
/// Every other dot, like the black fields of a chessboard.
const DOTTED: u8 = 0x95;
/// How far the ground may go towards the colour of the writing on it, which has to stay readable, and how far away from
/// it. On a dark theme the first is light and the second shadow, on a light one it is the other way round.
const TOWARDS: f64 = 0.05;
const AWAY: f64 = 0.25;

/// The height on the map: twice the CPU is about one step up, and what is idle is at sea level.
fn height(cpu: f64) -> f64 {
    (cpu.max(0.0) / 2.0).ln_1p()
}

/// Where a point of the map lies, as a share of the whole picture.
fn across(at: (f64, f64)) -> (f64, f64) {
    let share = |v: f64, size: f64| (v + MARGIN) / (size + 2.0 * MARGIN);
    (share(at.0, SIZE.0), share(at.1, SIZE.1))
}

/// The land: heights at the corners of all cells, and whose slope it is.
pub(super) struct Land {
    pub(super) cols: usize,
    pub(super) corners: Vec<f64>,
    pub(super) whose: Vec<u16>,
}

impl Land {
    /// Raises every summit of `atlas` to its height, and a ridge between those that are tied.
    ///
    /// Where slopes meet, the ground is the eighth root of the sum of their eighth powers: hardly more than the higher
    /// one, but without a crease.
    pub(super) fn new(atlas: &Atlas, heights: &[f64], cols: usize, rows: usize) -> Self {
        let (wide, count) = (cols + 1, (cols + 1) * (rows + 1));
        let (mut powers, mut most) = (vec![0.0f64; count], vec![0.0f32; count]);
        let mut whose = vec![u16::MAX; count];
        let step = |size: f64, cells: usize| (size + 2.0 * MARGIN) / cells.max(1) as f64;
        let (dx, dy) = (step(SIZE.0, cols), step(SIZE.1, rows));
        // A slope from the line between two points, which may be the same.
        let mut raise = |a: (f64, f64), b: (f64, f64), top: f64, foot: f64, owner: usize| {
            if top <= 0.0 {
                return;
            }
            let along = (b.0 - a.0, b.1 - a.1);
            let long = along.0 * along.0 + along.1 * along.1;
            let range = |a: f64, b: f64, step: f64, last: usize| {
                let (from, to) = ((a.min(b) - foot) / step, (a.max(b) + foot) / step);
                (from.ceil().max(0.0) as usize, (to.floor().max(0.0) as usize).min(last))
            };
            let ((left, right), (up, down)) = (range(a.0, b.0, dx, cols), range(a.1, b.1, dy, rows));
            for row in up..=down {
                for col in left..=right {
                    let (x, y) = (col as f64 * dx - a.0, row as f64 * dy - a.1);
                    let t = if long > 0.0 { ((x * along.0 + y * along.1) / long).clamp(0.0, 1.0) } else { 0.0 };
                    let (x, y) = (x - t * along.0, y - t * along.1);
                    let near = 1.0 - (x * x + y * y) / (foot * foot);
                    if near > 0.0 {
                        let (i, h) = (row * wide + col, top * near * near);
                        powers[i] += h.powi(8);
                        if h as f32 > most[i] {
                            (most[i], whose[i]) = (h as f32, owner as u16);
                        }
                    }
                }
            }
        };
        let foot = atlas.apart * FOOT;
        let at = |i: usize| (atlas.summits[i].at.0 + MARGIN, atlas.summits[i].at.1 + MARGIN);
        for (i, top) in heights.iter().enumerate() {
            raise(at(i), at(i), *top, foot, i);
        }
        for tie in &atlas.ties {
            let (a, b) = tie.ends;
            let top = heights[a].min(heights[b]) * tie.accord.best;
            raise(at(a), at(b), top, atlas.apart * RIDGE, a);
        }
        let corners = powers.iter().map(|p| p.sqrt().sqrt().sqrt()).collect();
        Self { cols, corners, whose }
    }

    /// The heights at the corners of a cell: top left, top right, bottom left, bottom right.
    pub(super) fn cell(&self, col: usize, row: usize) -> [f64; 4] {
        let (top, low) = (row * (self.cols + 1) + col, (row + 1) * (self.cols + 1) + col);
        [self.corners[top], self.corners[top + 1], self.corners[low], self.corners[low + 1]]
    }

    /// Draws the lines of equal height through one cell (marching squares).
    pub(super) fn trace(&self, col: usize, row: usize, levels: &[f64], canvas: &mut BrailleCanvas) {
        let z = self.cell(col, row);
        let (low, high) = z.iter().fold((f64::INFINITY, 0.0f64), |(l, h), z| (l.min(*z), h.max(*z)));
        for &level in levels.iter().filter(|l| low < **l && **l <= high) {
            let above = z.map(|z| z >= level);
            // Where the line crosses an edge, in dots.
            let cross = |a: usize, b: usize| {
                let t = (level - z[a]) / (z[b] - z[a]);
                let at = |i: usize| ((i % 2) as f64 * 2.0, (i / 2) as f64 * 4.0);
                let ((ax, ay), (bx, by)) = (at(a), at(b));
                let (x, y) = (ax + t * (bx - ax), ay + t * (by - ay));
                ((col * 2) as isize + x.round() as isize, (row * 4) as isize + y.round() as isize)
            };
            let edges = [(0, 1), (1, 3), (3, 2), (2, 0)].into_iter().filter(|(a, b)| above[*a] != above[*b]);
            let points: Vec<(isize, isize)> = edges.map(|(a, b)| cross(a, b)).collect();
            // Two opposite corners are above. Whether the middle is as well says how they are connected.
            let middle = z.iter().sum::<f64>() / 4.0 >= level;
            let pairs: &[(usize, usize)] = match points.len() {
                2 => &[(0, 1)],
                4 if middle == above[0] => &[(0, 1), (2, 3)],
                4 => &[(3, 0), (1, 2)],
                _ => &[],
            };
            for &(a, b) in pairs {
                canvas.line(points[a].0, points[a].1, points[b].0, points[b].1);
            }
        }
    }
}

/// What each program on the map uses at the moment on display.
fn loads(atlas: &Atlas, shown: &Snapshot) -> Vec<f64> {
    let mut out = vec![0.0; atlas.summits.len()];
    for p in shown.processes.iter().filter(|p| p.cpu > 0.0) {
        if let Some(i) = atlas.find(&p.name) {
            out[i] += f64::from(p.cpu);
        }
    }
    out
}

/// The ground at a height from 0 to 1: in the colour of its range, and the higher the more in that of a busy CPU.
/// `slope` is above zero where it faces the light.
pub(super) fn ground(theme: &Theme, range: Option<usize>, height: f64, slope: f64) -> Rgb {
    let base = range.map_or(theme.border, |r| theme.tint(r));
    let ground = theme.surface.mix(base, 0.6 + 0.3 * height).mix(theme.cpu.at(height), 0.1 * height * height);
    let (side, most) = if (slope > 0.0) == theme.is_light() { (theme.bg, AWAY) } else { (theme.text, TOWARDS) };
    ground.mix(side, (slope.abs() * 2.0).min(most))
}

/// Draws the map in all of `area`.
pub(super) fn draw_atlas(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    shown: &Snapshot,
    theme: &Theme,
    state: &mut ViewState,
) {
    let Some(atlas) = model.atlas() else { return };
    let mut rest = Vec::new();
    if !atlas.summits.is_empty() {
        let past = length(atlas.span_ms as f64 / 1_000.0);
        let (here, all) = (atlas.summits.len(), atlas.programs);
        let of = if all > here { format!(" of {all}") } else { String::new() };
        let what = format!("{here}{of} programs, {} ranges  {past}", atlas.ranges);
        rest.push(Span::styled(what, style(theme.text_dim)));
        rest.push(Span::styled(format!("  off by {:.0}%", atlas.off * 100.0), style(theme.muted)));
    }
    rest.extend(still_now(model, theme));
    let inner = panel(buf, area, theme, title("ATLAS", theme.accent, rest), None);
    if atlas.summits.is_empty() {
        let lines = if atlas.samples < atlas.needed() {
            let far = format!("{} of the {} samples a map takes.", atlas.samples, atlas.needed());
            ["The land is still rising.".to_owned(), far]
        } else {
            ["The sea is calm.".to_owned(), "No program has done anything worth a map.".to_owned()]
        };
        for (y, line) in (inner.y..inner.bottom()).zip(lines) {
            put(buf, inner.x, y, &line, inner.width, style(theme.text_dim));
        }
        return;
    }
    let loads = loads(atlas, shown);
    let (map, legend) = if inner.width >= 96 {
        let [map, legend] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(36)]).areas(inner);
        (map, Rect { x: legend.x + 1, width: legend.width - 1, ..legend })
    } else {
        let [map, line] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
        (map, line)
    };
    draw_land(buf, map, model, atlas, &loads, theme, state);
    draw_summits(buf, map, model, atlas, &loads, theme, state);
    if legend.height > 1 {
        draw_legend(buf, legend, model, atlas, &loads, theme);
    } else {
        draw_line(buf, legend, model, atlas, &loads, theme);
    }
}

fn draw_land(
    buf: &mut Buffer,
    map: Rect,
    model: &Model,
    atlas: &Atlas,
    loads: &[f64],
    theme: &Theme,
    state: &mut ViewState,
) {
    let (cols, rows) = (usize::from(map.width), usize::from(map.height));
    let heights: Vec<f64> = loads.iter().map(|cpu| height(*cpu)).collect();
    let usual: Vec<f64> = atlas.summits.iter().map(|s| height(s.usual)).collect();
    let (land, before) = (Land::new(atlas, &heights, cols, rows), Land::new(atlas, &usual, cols, rows));
    let levels = CONTOURS.map(height);
    let top = height(f64::from(model.host.logical_cores.max(1)) * 100.0);
    let (lines, coast) = (&mut state.scratch.crest, &mut state.scratch.fill);
    lines.reset(cols, rows);
    coast.reset(cols, rows);
    for row in 0..rows {
        for col in 0..cols {
            land.trace(col, row, &levels, lines);
            before.trace(col, row, &levels[..1], coast);
        }
    }
    // Those that stand alone share the colour of bare ground.
    let ranges: Vec<Option<usize>> =
        atlas.summits.iter().map(|s| Some(s.range).filter(|r| atlas.members(*r) > 1)).collect();
    let mut shades = HashMap::new();
    for row in 0..rows {
        for col in 0..cols {
            let z = land.cell(col, row);
            let mean = z.iter().sum::<f64>() / 4.0;
            let cell = &mut buf[(map.x + col as u16, map.y + row as u16)];
            if mean >= levels[0] {
                let owner = land.whose[row * (cols + 1) + col].min(land.whose[(row + 1) * (cols + 1) + col + 1]);
                let range = ranges.get(usize::from(owner)).copied().flatten();
                // The light comes from the upper left.
                let slope = (z[3] - z[0]) / top;
                // Mixing a colour costs more than all else about a cell, and no eye tells finer shades than these apart.
                let shade = ((mean / top).min(1.0) * 32.0).round() as u8;
                let tilt = (slope * 64.0).round().clamp(-8.0, 8.0) as i8;
                let colour = shades
                    .entry((range, shade, tilt))
                    .or_insert_with(|| ground(theme, range, f64::from(shade) / 32.0, f64::from(tilt) / 64.0).color());
                cell.set_bg(*colour);
            }
            let (now, usual) = (lines.cell_bits(col, row), coast.cell_bits(col, row) & DOTTED);
            if now != 0 {
                cell.set_char(omni_core::braille::to_char(now)).set_fg(theme.cpu.at(0.35 + 0.65 * mean / top).color());
            } else if usual != 0 {
                cell.set_char(omni_core::braille::to_char(usual)).set_fg(theme.muted.color());
            }
        }
    }
}

/// "812%"
fn percent(cpu: f64) -> String {
    if cpu < 9.95 { format!("{cpu:.1}%") } else { format!("{cpu:.0}%") }
}

/// Marks the summits, and names those that have room for it: the one that is selected first, then the highest.
fn draw_summits(
    buf: &mut Buffer,
    map: Rect,
    model: &Model,
    atlas: &Atlas,
    loads: &[f64],
    theme: &Theme,
    state: &mut ViewState,
) {
    let cell = |at: (f64, f64)| {
        let (x, y) = across(at);
        let x = map.x + ((x * f64::from(map.width)) as u16).min(map.width - 1);
        (x, map.y + ((y * f64::from(map.height)) as u16).min(map.height - 1))
    };
    let selected = model.summit();
    let mut order: Vec<usize> = (0..atlas.summits.len()).collect();
    order.sort_by(|a, b| {
        let key = |i: usize| if Some(i) == selected { f64::INFINITY } else { loads[i] };
        key(*b).total_cmp(&key(*a)).then(a.cmp(b))
    });
    let mut taken: Vec<Rect> = atlas.summits.iter().map(|s| cell(s.at)).map(|(x, y)| Rect::new(x, y, 1, 1)).collect();
    // Where two share a cell the more important one is seen, and found by a click.
    for &i in order.iter().rev() {
        let (x, y) = cell(atlas.summits[i].at);
        let (glyph, tone) = match (selected == Some(i), loads[i] >= CONTOURS[0]) {
            (true, _) => ("◆", theme.text),
            (_, true) => ("▲", theme.text),
            _ => ("·", theme.text),
        };
        put_bold(buf, x, y, glyph, 1, tone);
    }
    state.hit.map = map;
    state.hit.summits.extend(order.iter().map(|i| (taken[*i], *i)));
    for i in order {
        let summit = &atlas.summits[i];
        let (x, y) = cell(summit.at);
        let (on, chosen) = (loads[i] >= CONTOURS[0], selected == Some(i));
        let name = ends(&summit.name, 18);
        // In a low window there is hardly room for the names.
        let high = if on && (chosen || map.height >= 10) { format!(" {}", percent(loads[i])) } else { String::new() };
        let wide = |s: &str| Span::raw(s).width() as u16;
        let free = |r: &Rect| {
            r.x >= map.x
                && r.right() <= map.right()
                && (map.y..map.bottom()).contains(&r.y)
                // One column of air to either side.
                && !taken.iter().any(|t| t.y == r.y && t.x < r.right() + 1 && r.x < t.right() + 1 && *t != Rect::new(x, y, 1, 1))
        };
        let place = |w: u16| {
            let middle = x.saturating_sub(w / 2);
            let spots = [
                (x + 2, y),
                (x.wrapping_sub(w + 1), y),
                (middle, y + 1),
                (middle, y.wrapping_sub(1)),
                (x + 1, y + 1),
                (x + 1, y.wrapping_sub(1)),
            ];
            spots.into_iter().filter(|(x, _)| *x < map.right()).map(|(x, y)| Rect::new(x, y, w, 1)).find(free)
        };
        let whole = place(wide(&name) + wide(&high)).map(|r| (r, true));
        let Some((spot, whole)) = whole.or_else(|| place(wide(&name)).map(|r| (r, false))) else { continue };
        // Dimmer writing would be lost on high ground. That a program sleeps is told by its mark.
        let look = if chosen {
            style(theme.text).bg(theme.selection.color()).add_modifier(Modifier::BOLD)
        } else {
            style(theme.text)
        };
        let end = put(buf, spot.x, spot.y, &name, spot.width, look);
        if whole {
            put(buf, end, spot.y, &high, spot.width, look);
        }
        state.hit.summits.push((spot, i));
        taken.push(spot);
    }
}

/// How one that moves with another does so: "0.93 cargo  3s later".
fn friend(atlas: &Atlas, (other, best, lag, kin): (usize, f64, isize, bool)) -> [String; 2] {
    let when = match lag {
        0 => String::new(),
        1.. => format!("  {} later", atlas.delay(lag)),
        _ => format!("  {} earlier", atlas.delay(lag)),
    };
    let kin = if kin { "  kin" } else { "" };
    [format!("{best:.2} {}", atlas.summits[other].name), format!("{when}{kin}")]
}

/// The one line there is room for: whom the selected program moves with.
fn draw_line(buf: &mut Buffer, area: Rect, model: &Model, atlas: &Atlas, loads: &[f64], theme: &Theme) {
    let Some(i) = model.summit() else { return };
    let name = &atlas.summits[i].name;
    let x = put_bold(buf, area.x, area.y, name, area.width, theme.text);
    let x = put(buf, x, area.y, &format!(" {}", percent(loads[i])), area.right() - x, style(theme.text_dim));
    let friends: Vec<String> = atlas
        .friends(i)
        .map(|(other, tie, lag)| friend(atlas, (other, tie.accord.best, lag, false)).concat())
        .collect();
    let text = if friends.is_empty() {
        "  no partner stands out yet".to_owned()
    } else {
        format!("  with {}", friends.join(", "))
    };
    put(buf, x, area.y, &text, area.right() - x, style(theme.text_dim));
}

/// Beside the map: the selected program, whom it moves with, and all ranges.
fn draw_legend(buf: &mut Buffer, area: Rect, model: &Model, atlas: &Atlas, loads: &[f64], theme: &Theme) {
    let (mut y, right) = (area.y, area.right());
    let room = |y: u16| y < area.bottom();
    if let Some(i) = model.summit() {
        let s = &atlas.summits[i];
        put_bold(buf, area.x, y, &s.name, area.width.saturating_sub(8), theme.text);
        put_right(buf, right, y, &percent(loads[i]), style(theme.text).add_modifier(Modifier::BOLD));
        y += 1;
        let usual = format!("usually {} at work, at most {}", percent(s.usual), percent(s.high));
        put(buf, area.x, y, &usual, area.width, style(theme.muted));
        y += 1;
        let friends: Vec<_> = atlas.friends(i).map(|(o, tie, lag)| (o, tie.accord.best, lag, tie.kin)).collect();
        if friends.is_empty() && room(y) {
            put(buf, area.x, y, "no partner stands out yet", area.width, style(theme.text_dim));
            y += 1;
        }
        // What everybody did before the moment on display, one above the other, is the best evidence there is.
        let until = model.cursor.and_then(|_| model.shown_seq());
        let trace = |buf: &mut Buffer, y: u16, i: usize| {
            let past = atlas.past(i, until);
            let cells =
                past.rchunks(4).take(usize::from(area.width)).map(|c| c.iter().copied().fold(0.0, f32::max)).rev();
            let cells: Vec<f32> = cells.collect();
            let most = cells.iter().copied().fold(0.0, f32::max);
            sparkline(buf, Rect::new(area.x, y, area.width, 1), cells.into_iter(), most, &theme.cpu);
        };
        let shown = friends.len().min(usize::from(area.height.saturating_sub(6)) / 2).min(6);
        if shown > 0 {
            trace(buf, y, i);
            y += 1;
        }
        for one in friends.iter().take(shown) {
            let [name, when] = friend(atlas, *one);
            let x = put(buf, area.x, y, &name, area.width, style(theme.text));
            put(buf, x, y, &when, right - x, style(theme.muted));
            trace(buf, y + 1, one.0);
            y += 2;
        }
        y += 1;
    }
    let lines = (0..atlas.ranges).filter(|r| atlas.members(*r) > 1);
    let count = lines.clone().count();
    if room(y) {
        let head = match count {
            0 => format!("NO PAIR OF {} STANDS OUT YET", atlas.pairs),
            _ => format!("MOVE TOGETHER  {} of {} pairs", atlas.ties.len(), atlas.pairs),
        };
        put(buf, area.x, y, &head, area.width, style(theme.muted));
        y += 1;
    }
    for range in lines {
        if !room(y + 1) {
            break;
        }
        buf[(area.x, y)].set_bg(theme.tint(range).color());
        let text = atlas.names(range).collect::<Vec<&str>>().join(" · ");
        put(buf, area.x + 2, y, &text, area.width - 2, style(theme.text_dim));
        if Span::raw(&text).width() > usize::from(area.width - 2) {
            put(buf, right - 1, y, "…", 1, style(theme.text_dim));
        }
        y += 1;
    }
    let key = "contours at 2 5 10 25 50 100 200 …%";
    if room(y) {
        put(buf, area.x, area.bottom() - 1, key, area.width, style(theme.muted));
    }
}
