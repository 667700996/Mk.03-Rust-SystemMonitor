//! Hand-written widgets that draw straight into the frame buffer.
//!
//! * [`area_chart`] — a Braille area chart: a bright Bresenham crest over a
//!   dimmer fill, coloured by height through an OKLab gradient, with a
//!   time-travel cursor column, anomaly markers and a dotted grid that only
//!   shows through empty space;
//! * [`cloud`] — a forecast: the same area, dissolving into dots that thin out as
//!   a height becomes less likely, so past and future differ even without colour;
//! * [`heatmap`] — the per-core matrix, using `▀` with independent fore- and
//!   background colours to pack **two** cores into every terminal row;
//! * [`gauge`] — a horizontal bar with ⅛-cell resolution whose gradient runs
//!   *along* the bar;
//! * [`sparkline`] — eight-level block sparkline.
//!
//! All scratch memory lives in [`Scratch`] and is reused across frames.

use super::theme::{ColorDepth, Gradient, Rgb, Theme};
use omni_collect::{ProcessSample, Snapshot};
use omni_core::analog::FULL_SCALE;
use omni_core::forecast::{Band, Fan};
use omni_core::pyramid::Extent;
use omni_core::{BrailleCanvas, Ring};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use std::borrow::Cow;

/// Reusable per-frame scratch space.
#[derive(Debug)]
pub struct Scratch {
    pub(super) crest: BrailleCanvas,
    pub(super) fill: BrailleCanvas,
}

impl Default for Scratch {
    fn default() -> Self {
        Self { crest: BrailleCanvas::new(0, 0), fill: BrailleCanvas::new(0, 0) }
    }
}

/// Where "now" and the cursor sit on a chart's time axis.
#[derive(Clone, Copy, Debug)]
pub struct TimeAxis {
    /// Sequence number drawn at the right edge: the newest sample, or an older
    /// one while the view is paused.
    pub latest: u64,
    /// Time-travel cursor, if paused.
    pub cursor: Option<u64>,
    /// A dot stands for `2^zoom` samples, the first of them a multiple of that.
    pub zoom: u32,
}

impl TimeAxis {
    /// Pixel column of `seq` on a chart `width_px` wide, if visible.
    #[must_use]
    pub fn px_of(&self, seq: u64, width_px: usize) -> Option<usize> {
        if seq > self.latest {
            return None;
        }
        let age = usize::try_from((self.latest >> self.zoom).checked_sub(seq >> self.zoom)?).ok()?;
        (age < width_px).then(|| width_px - 1 - age)
    }

    /// Number of the dot at pixel column `px`, counted from the first sample on; `None` before that.
    #[must_use]
    pub fn dot_at(&self, px: usize, width_px: usize) -> Option<u64> {
        (self.latest >> self.zoom).checked_sub(width_px.saturating_sub(1 + px) as u64)
    }

    /// The last sample of the dot at pixel column `px`.
    #[must_use]
    pub fn seq_at(&self, px: usize, width_px: usize) -> u64 {
        let next = (self.dot_at(px, width_px).unwrap_or(0) + 1) << self.zoom;
        (next - 1).min(self.latest)
    }
}

/// How an [`area_chart`] is drawn.
#[derive(Clone, Copy, Debug)]
pub struct ChartStyle<'a> {
    /// Value at the baseline.
    pub lo: f64,
    /// Value at the far edge.
    pub hi: f64,
    /// Colour by height.
    pub gradient: &'a Gradient,
    /// Grow downwards from the top edge (for the mirrored half of a chart).
    pub inverted: bool,
    /// Grid fractions to draw (e.g. 0.25, 0.5, 0.75).
    pub grid: &'a [f64],
}

/// Draws the dots of a series up to the axis's edge as a Braille area chart
/// filling `area`. Where a dot stands for many samples, the line is their peak and
/// the body is solid up to their mean, dotted above.
#[allow(clippy::too_many_arguments)]
pub fn area_chart(
    buf: &mut Buffer,
    area: Rect,
    dot: impl Fn(u64) -> Option<Extent>,
    style: ChartStyle<'_>,
    axis: TimeAxis,
    marks: impl Iterator<Item = u64>,
    theme: &Theme,
    scratch: &mut Scratch,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let (cols, rows) = (area.width as usize, area.height as usize);
    let (crest, fill) = (&mut scratch.crest, &mut scratch.fill);
    crest.reset(cols, rows);
    fill.reset(cols, rows);
    let (w, h) = (crest.width(), crest.height());
    let span = (style.hi - style.lo).max(f64::EPSILON);

    // Map each visible dot to a pixel row (0 = top) and rasterise.
    let row = |v: f32| {
        let t = ((f64::from(v) - style.lo) / span).clamp(0.0, 1.0);
        let level = (t * (h - 1) as f64).round() as usize;
        (t > 0.0, if style.inverted { level } else { h - 1 - level })
    };
    let mut prev: Option<(isize, isize)> = None;
    for x in 0..w {
        let Some(e) = axis.dot_at(x, w).and_then(&dot) else {
            // Nothing is known here, so nothing is drawn across it either.
            prev = None;
            continue;
        };
        let ((_, y), (some, mean)) = (row(e.max), row(e.mean()));
        if some {
            if style.inverted { fill.vline(x, 0, mean) } else { fill.vline(x, mean, h - 1) }
        }
        for between in (y.min(mean)..y.max(mean)).filter(|between| (between + x) % 2 == 0) {
            fill.set(x, between);
        }
        let p = (x as isize, y as isize);
        match prev {
            Some(q) => crest.line(q.0, q.1, p.0, p.1),
            None => crest.set(x, y),
        }
        prev = Some(p);
    }

    let cursor_col = axis.cursor.and_then(|c| axis.px_of(c, w)).map(|px| px / 2);
    let grid_rows: Vec<usize> = style
        .grid
        .iter()
        .map(|&g| {
            let level = (g * (h - 1) as f64).round() as usize;
            if style.inverted { level } else { h - 1 - level }
        })
        .collect();

    for r in 0..rows {
        // Colour by the cell's height above the baseline.
        let height = (r as f64 + 0.5) / rows as f64;
        let t = if style.inverted { height } else { 1.0 - height };
        let bright = style.gradient.at(0.25 + 0.75 * t);
        let dim = style.gradient.at(t * 0.8).dim(0.62);
        for c in 0..cols {
            let (cb, fb) = (crest.cell_bits(c, r), fill.cell_bits(c, r));
            let cell = &mut buf[(area.x + c as u16, area.y + r as u16)];
            if cursor_col == Some(c) {
                cell.set_bg(theme.cursor.color());
            }
            if cb == 0 && fb == 0xFF {
                // Solid body: a full block reads as a surface, not a dot grid.
                cell.set_char('█');
                cell.set_fg(dim.color());
            } else if cb | fb != 0 {
                cell.set_char(omni_core::braille::to_char(cb | fb));
                cell.set_fg(if cb != 0 { bright.color() } else { dim.color() });
            } else if let Some(&gy) = grid_rows.iter().find(|&&gy| gy / 4 == r) {
                // One dot every other cell keeps the grid a whisper.
                if c % 2 == 0 {
                    let bit = [0x01u8, 0x02, 0x04, 0x40][gy % 4];
                    cell.set_char(omni_core::braille::to_char(bit));
                    cell.set_fg(theme.muted.color());
                }
            }
        }
    }

    // Anomaly markers sit on the edge the chart grows towards.
    let mark_row = if style.inverted { area.y + area.height - 1 } else { area.y };
    for seq in marks {
        if let Some(px) = axis.px_of(seq, w) {
            let cell = &mut buf[(area.x + (px / 2) as u16, mark_row)];
            cell.set_char(if style.inverted { '▴' } else { '▾' });
            cell.set_fg(theme.warn.color());
        }
    }
}

/// Draws a line over an [`area_chart`] of the same area and scale: one value per pixel
/// column, `None` where there is none.
pub fn trace(
    buf: &mut Buffer,
    area: Rect,
    values: impl Iterator<Item = Option<f32>>,
    colour: Rgb,
    scratch: &mut Scratch,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let line = &mut scratch.crest;
    line.reset(area.width as usize, area.height as usize);
    let (w, h) = (line.width(), line.height());
    let mut prev: Option<(isize, isize)> = None;
    for (x, v) in values.take(w).enumerate() {
        let level = v.map(|v| (f64::from(v / 100.0).clamp(0.0, 1.0) * (h - 1) as f64).round() as isize);
        let p = level.map(|level| (x as isize, (h - 1) as isize - level));
        if let Some(p) = p {
            let q = prev.unwrap_or(p);
            line.line(q.0, q.1, p.0, p.1);
        }
        prev = p;
    }
    for r in 0..area.height {
        for c in 0..area.width {
            let bits = line.cell_bits(usize::from(c), usize::from(r));
            if bits == 0 {
                continue;
            }
            let cell = &mut buf[(area.x + c, area.y + r)];
            // Over the solid body the line is drawn on the body's colour.
            if cell.symbol() == "█" {
                cell.bg = cell.fg;
            }
            cell.set_char(omni_core::braille::to_char(bits));
            cell.set_fg(colour.color());
        }
    }
}

/// Where a [`cloud`] sits in time.
#[derive(Clone, Copy, Debug)]
pub struct CloudAxis {
    /// Cells of the chart that belong to the past; the cloud may reach into them.
    pub past: u16,
    /// Sequence number drawn in the last past cell.
    pub edge: u64,
    /// Sequence number of the newest sample: beyond the edge if the view is paused.
    pub latest: u64,
    /// The sample the forecast was made at.
    pub origin: u64,
    /// The moment on display.
    pub cursor: u64,
    /// A dot stands for `2^zoom` samples.
    pub zoom: u32,
}

/// Ordered dithering: a dot is set where the chance exceeds its threshold / 16.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// The chance that the value reaches `v`, read off the five quantiles of `band`.
fn chance_of(band: &Band, v: f64) -> f64 {
    let marks =
        [(band.outer.0, 0.95), (band.inner.0, 0.75), (band.median, 0.5), (band.inner.1, 0.25), (band.outer.1, 0.05)]
            .map(|(x, p)| (f64::from(x), p));
    if v <= marks[0].0 {
        return marks[0].1;
    }
    marks.windows(2).find(|m| v <= m[1].0).map_or(0.0, |m| {
        let ((a, p), (b, q)) = (m[0], m[1]);
        p + (q - p) * (v - a) / (b - a)
    })
}

/// Draws the forecast `fan` over a chart from 0 to 100 %. The density of dots at a
/// height is the chance of reaching it, and the line is the median. Where the
/// forecast lies over samples that have since arrived, the line is what really
/// happened, in the critical colour wherever it left the 90 % band.
#[allow(clippy::too_many_arguments)]
pub fn cloud(
    buf: &mut Buffer,
    area: Rect,
    values: &Ring<f32>,
    fan: &Fan,
    axis: CloudAxis,
    gradient: &Gradient,
    theme: &Theme,
    scratch: &mut Scratch,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let (cols, rows) = (area.width as usize, area.height as usize);
    let (crest, fill) = (&mut scratch.crest, &mut scratch.fill);
    crest.reset(cols, rows);
    fill.reset(cols, rows);
    let (w, h) = (crest.width(), crest.height());
    let dot = |seq: u64| (seq >> axis.zoom) as usize;
    let px_of = |seq: u64| (usize::from(axis.past) * 2 + dot(seq)).checked_sub(1 + dot(axis.edge));
    // Start in a cell of its own: the present stays solid.
    let start = px_of(axis.origin).map_or(0, |px| px / 2 + 1);

    // Outcomes per cell, and those of them outside the band.
    let mut missed = vec![(0u32, 0u32); cols];
    let (mut end, mut prev) = (start, None::<(isize, isize)>);
    for (seq, band) in (axis.origin + 1..).zip(fan.bands()) {
        let Some(x) = px_of(seq).filter(|&x| x < w && x / 2 >= start) else { continue };
        end = x / 2 + 1;
        for y in 0..h {
            let v = (h - 1 - y) as f64 / (h - 1) as f64 * f64::from(FULL_SCALE);
            if (f64::from(BAYER[y % 4][x % 4]) + 0.5) / 16.0 < chance_of(band, v) {
                fill.set(x, y);
            }
        }
        let actual = values.get_seq(seq).map(|&v| (f64::from(v) * 100.0).round());
        if let Some(v) = actual {
            missed[x / 2].0 += 1;
            missed[x / 2].1 += u32::from(v < f64::from(band.outer.0) || v > f64::from(band.outer.1));
        }
        let t = (actual.unwrap_or(f64::from(band.median)) / f64::from(FULL_SCALE)).clamp(0.0, 1.0);
        let p = (x as isize, (h - 1) as isize - (t * (h - 1) as f64).round() as isize);
        // The line breaks where knowledge ends: the median starts afresh.
        match prev.filter(|_| seq != axis.latest + 1) {
            Some(q) => crest.line(q.0, q.1, p.0, p.1),
            None => crest.set(p.0 as usize, p.1 as usize),
        }
        prev = Some(p);
    }

    let cursor = px_of(axis.cursor).filter(|_| axis.cursor != axis.origin).map(|px| px / 2);
    // Where the median takes over from what happened.
    let unknown = px_of(axis.latest).map_or(0, |px| px / 2 + 1);
    for r in 0..rows {
        let t = 1.0 - (r as f64 + 0.5) / rows as f64;
        let (bright, dim) = (gradient.at(0.25 + 0.75 * t), gradient.at(0.15 + 0.7 * t).dim(0.72));
        for c in start..end {
            let cell = &mut buf[(area.x + c as u16, area.y + r as u16)];
            if cursor == Some(c) {
                cell.set_bg(theme.cursor.color());
            }
            let (line, dots) = (crest.cell_bits(c, r), fill.cell_bits(c, r));
            cell.set_char(if line | dots == 0 { ' ' } else { omni_core::braille::to_char(line | dots) });
            let colour = match line {
                0 => dim,
                // More of them than the one in ten it allows itself.
                _ if missed[c].1 * 10 > missed[c].0 => theme.crit,
                _ if c < unknown => bright,
                _ => theme.text,
            };
            cell.set_fg(colour.color());
        }
    }
}

/// The heatmap's colour scale as glyphs, for terminals without colour.
#[must_use]
pub fn shade(t: f64) -> char {
    const SHADES: [char; 5] = ['·', '░', '▒', '▓', '█'];
    SHADES[((t.clamp(0.0, 1.0) * 4.0).round() as usize).min(4)]
}

/// Draws a heatmap of `count` series (one per row, `at(series, column)` from left to right),
/// two series per terminal row using upper-half blocks. When there are more
/// series than pixel rows, adjacent series are merged by their maximum, so a
/// single pegged core is never averaged away. Without colour the two series of
/// a cell share one [`shade`], again of their maximum.
pub fn heatmap(
    buf: &mut Buffer,
    area: Rect,
    count: usize,
    at: impl Fn(usize, usize) -> Option<f32>,
    cursor: Option<usize>,
    theme: &Theme,
    depth: ColorDepth,
) {
    if area.width == 0 || area.height == 0 || count == 0 {
        return;
    }
    let pixel_rows = area.height as usize * 2;
    let group = count.div_ceil(pixel_rows);
    let bands = count.div_ceil(group);
    let cols = area.width as usize;
    let value = |band: usize, col: usize| -> Option<f32> {
        (band * group..((band + 1) * group).min(count)).filter_map(|series| at(series, col)).reduce(f32::max)
    };
    let scale = |v: f32| (f64::from(v) / 100.0).powf(0.8);
    let colour = |v: Option<f32>| -> Rgb { v.map_or(theme.surface, |v| theme.heat.at(scale(v))) };
    // Vertically centre the bands.
    let used_rows = bands.div_ceil(2);
    let top = area.y + ((area.height as usize - used_rows.min(area.height as usize)) / 2) as u16;
    for r in 0..used_rows.min(area.height as usize) {
        for c in 0..cols {
            let (upper, lower) = (value(2 * r, c), if 2 * r + 1 < bands { value(2 * r + 1, c) } else { None });
            let cell = &mut buf[(area.x + c as u16, top + r as u16)];
            if depth == ColorDepth::Monochrome {
                cell.set_char(upper.into_iter().chain(lower).reduce(f32::max).map_or(' ', |v| shade(scale(v))));
                if cursor == Some(c) {
                    cell.set_bg(theme.cursor.color());
                }
                continue;
            }
            let (upper, lower) = (colour(upper), colour(lower));
            cell.set_char('▀');
            cell.set_fg(upper.color());
            cell.set_bg(if cursor == Some(c) { lower.mix(theme.text, 0.35) } else { lower }.color());
            if cursor == Some(c) {
                cell.set_fg(upper.mix(theme.text, 0.35).color());
            }
        }
    }
}

/// Horizontal ⅛-resolution bar for `ratio ∈ [0, 1]` with the gradient
/// running along its length.
pub fn gauge(buf: &mut Buffer, area: Rect, ratio: f64, gradient: &Gradient, track: Rgb) {
    const EIGHTHS: [char; 8] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉'];
    if area.width == 0 || area.height == 0 {
        return;
    }
    let width = area.width as usize;
    let filled = (ratio.clamp(0.0, 1.0) * width as f64 * 8.0).round() as usize;
    for c in 0..width {
        let colour = gradient.at((c as f64 + 0.5) / width as f64);
        let cell = &mut buf[(area.x + c as u16, area.y)];
        let eighths = filled.saturating_sub(c * 8).min(8);
        cell.set_bg(track.color());
        if eighths == 8 {
            cell.set_char('█');
        } else {
            cell.set_char(EIGHTHS[eighths]);
        }
        cell.set_fg(colour.color());
    }
}

/// A half-height bar with half-cell resolution: `▄` for whole cells, `▖`
/// for the final half. Unlike full-height blocks, slim bars stacked in
/// consecutive rows stay visually separate. The unfilled track is drawn in
/// the same half-height glyph so filled and empty parts align, or left blank
/// if it has no colour.
pub fn slim_gauge(buf: &mut Buffer, area: Rect, ratio: f64, gradient: &Gradient, track: Option<Rgb>) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let width = area.width as usize;
    let halves = (ratio.clamp(0.0, 1.0) * width as f64 * 2.0).round() as usize;
    for c in 0..width {
        let cell = &mut buf[(area.x + c as u16, area.y)];
        match halves.saturating_sub(c * 2).min(2) {
            2 => {
                cell.set_char('▄');
                cell.set_fg(gradient.at((c as f64 + 0.5) / width as f64).color());
            }
            1 => {
                cell.set_char('▖');
                cell.set_fg(gradient.at((c as f64 + 0.25) / width as f64).color());
            }
            _ => {
                if let Some(track) = track {
                    cell.set_char('▄');
                    cell.set_fg(track.color());
                }
            }
        }
    }
}

/// Eight-level block sparkline of the newest values, right-aligned.
pub fn sparkline(
    buf: &mut Buffer,
    area: Rect,
    values: impl DoubleEndedIterator<Item = f32>,
    hi: f32,
    gradient: &Gradient,
) {
    const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    if area.width == 0 || area.height == 0 {
        return;
    }
    let hi = hi.max(f32::EPSILON);
    for (i, v) in values.rev().take(area.width as usize).enumerate() {
        let t = (v / hi).clamp(0.0, 1.0);
        let cell = &mut buf[(area.x + area.width - 1 - i as u16, area.y)];
        cell.set_char(LEVELS[((t * 7.0).round() as usize).min(7)]);
        cell.set_fg(gradient.at(f64::from(t)).color());
    }
}

/// Writes `text` at `(x, y)` clipped to `max` columns; returns the end column.
pub fn put(buf: &mut Buffer, x: u16, y: u16, text: &str, max: u16, style: Style) -> u16 {
    if max == 0 {
        return x;
    }
    buf.set_stringn(x, y, text, max as usize, style).0
}

/// `put` with bold.
pub fn put_bold(buf: &mut Buffer, x: u16, y: u16, text: &str, max: u16, colour: Rgb) -> u16 {
    put(buf, x, y, text, max, Style::new().fg(colour.color()).add_modifier(Modifier::BOLD))
}

/// The programs that use the most of something, added up by name, the greatest first.
pub(super) fn busiest(shot: &Snapshot, used: impl Fn(&ProcessSample) -> f64) -> Vec<(&str, f64)> {
    let mut sorted: Vec<(&str, f64)> =
        shot.processes.iter().map(|p| (&*p.name, used(p))).filter(|(_, used)| *used > 0.0).collect();
    sorted.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let mut sums: Vec<(&str, f64)> = Vec::new();
    for (name, used) in sorted {
        match sums.last_mut().filter(|(last, _)| *last == name) {
            Some((_, sum)) => *sum += used,
            None => sums.push((name, used)),
        }
    }
    sums.sort_by(|a, b| b.1.total_cmp(&a.1));
    sums
}

/// A name in at most `room` columns: if it is longer its two ends, for names often differ only in the last word.
///
/// Only what is shown is measured, for a name can be as long as whoever chose it liked.
pub fn ends(name: &str, room: usize) -> Cow<'_, str> {
    let wide = |c: char| Span::raw(c.encode_utf8(&mut [0; 4]) as &str).width();
    // How much of it fits, letter by letter, and how wide that is.
    let fitting = |letters: &mut dyn Iterator<Item = char>, room: usize| {
        let (mut bytes, mut used) = (0, 0);
        for c in letters {
            if used + wide(c) > room || bytes > 8 * room {
                break;
            }
            (bytes, used) = (bytes + c.len_utf8(), used + wide(c));
        }
        (bytes, used)
    };
    if fitting(&mut name.chars(), room).0 == name.len() {
        return Cow::Borrowed(name);
    }
    let (tail, used) = fitting(&mut name.chars().rev(), room / 2);
    let (head, _) = fitting(&mut name.chars(), room.saturating_sub(used + 1));
    Cow::Owned(format!("{}…{}", &name[..head], &name[name.len() - tail..]))
}

/// Writes `text` right-aligned so that it ends at column `right` (exclusive).
pub fn put_right(buf: &mut Buffer, right: u16, y: u16, text: &str, style: Style) -> u16 {
    let w = ratatui::text::Span::raw(text).width() as u16;
    let x = right.saturating_sub(w);
    buf.set_stringn(x, y, text, w as usize, style);
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(f: impl FnOnce(&mut Buffer, Rect)) -> Buffer {
        let area = Rect::new(0, 0, 8, 2);
        let mut buf = Buffer::empty(area);
        f(&mut buf, area);
        buf
    }

    fn row(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_owned()).collect()
    }

    #[test]
    fn a_long_name_keeps_both_ends() {
        assert_eq!(ends("rustc", 5), "rustc");
        assert_eq!(ends("Google Chrome Helper", 18), "Google C…me Helper");
        assert_ne!(ends("Google Chrome Helper (GPU)", 18), ends("Google Chrome Helper (Renderer)", 18));
        for name in ["크롬 도우미 프로세스 (렌더러)", "aaaaaaaaaaaaaaaaaaaaaaaa", "👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧 family"]
        {
            for room in 1..24 {
                let short = ends(name, room);
                assert!(Span::raw(&*short).width() <= room, "{short} in {room}");
            }
        }
        // As fast for a book as for a word, and one without any width does not get far either.
        for c in ["a", "\u{301}"] {
            let book = c.repeat(4_000_000);
            assert!((0..200).all(|_| ends(&book, 18).len() < 400));
        }
    }

    #[test]
    fn time_axis_maps_both_ways() {
        let axis = TimeAxis { latest: 100, cursor: None, zoom: 0 };
        assert_eq!(axis.px_of(100, 10), Some(9));
        assert_eq!(axis.px_of(91, 10), Some(0));
        assert_eq!(axis.px_of(90, 10), None);
        assert_eq!(axis.px_of(101, 10), None);
        assert_eq!(axis.seq_at(9, 10), 100);
        assert_eq!(axis.seq_at(0, 10), 91);

        // Eight samples a dot: 96 to 103 share the last one, of which 100 is the newest there is.
        let axis = TimeAxis { zoom: 3, ..axis };
        assert_eq!((axis.px_of(100, 10), axis.px_of(96, 10), axis.px_of(95, 10)), (Some(9), Some(9), Some(8)));
        assert_eq!((axis.seq_at(9, 10), axis.seq_at(8, 10), axis.dot_at(8, 10)), (100, 95, Some(11)));
        assert_eq!((axis.px_of(24, 10), axis.px_of(23, 10), axis.dot_at(0, 14)), (Some(0), None, None));
    }

    #[test]
    fn a_dot_of_many_samples_shows_their_peak_and_their_mean() {
        let theme = Theme::nebula();
        let mut dots = omni_core::Pyramid::new(16);
        // One sample in eight is at the top.
        (0..128).for_each(|i| dots.push(Extent::from(if i % 8 == 5 { 100.0 } else { 0.0 })));
        let buf = render(|b, a| {
            let style = ChartStyle { lo: 0.0, hi: 100.0, gradient: &theme.cpu, inverted: false, grid: &[] };
            let axis = TimeAxis { latest: 127, cursor: None, zoom: 3 };
            let none = std::iter::empty();
            area_chart(b, a, |i| dots.get(3, i), style, axis, none, &theme, &mut Scratch::default());
        });
        // The line runs along the top; the mean, an eighth of the height, is the lower half of the bottom row.
        let bits = |c: u16, r: u16| buf[(c, r)].symbol().chars().next().map_or(0, |c| c as u32 - 0x2800);
        for c in 0..8 {
            assert_eq!(bits(c, 0) & 0x09, 0x09, "the peak");
            assert_eq!(bits(c, 1) & 0xE4, 0xE4, "the mean");
            assert_eq!(bits(c, 1).count_ones(), 4 + 2, "and every other dot between them");
        }
    }

    #[test]
    fn full_scale_chart_fills_every_cell() {
        let theme = Theme::nebula();
        let mut ring = Ring::with_capacity(16);
        ring.extend([100.0; 16]);
        let buf = render(|b, a| {
            let style = ChartStyle { lo: 0.0, hi: 100.0, gradient: &theme.cpu, inverted: false, grid: &[] };
            area_chart(
                b,
                a,
                |i| ring.get_seq(i).map(|&v| v.into()),
                style,
                TimeAxis { latest: 15, cursor: None, zoom: 0 },
                std::iter::empty(),
                &theme,
                &mut Scratch::default(),
            );
        });
        // The crest sits on the top pixel row; everything below is solid body.
        assert_eq!(row(&buf, 0), "⣿".repeat(8));
        assert_eq!(row(&buf, 1), "█".repeat(8));
    }

    #[test]
    fn short_history_is_right_aligned() {
        let theme = Theme::nebula();
        let mut ring = Ring::with_capacity(16);
        ring.extend([50.0; 4]);
        let buf = render(|b, a| {
            let style = ChartStyle { lo: 0.0, hi: 100.0, gradient: &theme.cpu, inverted: false, grid: &[] };
            area_chart(
                b,
                a,
                |i| ring.get_seq(i).map(|&v| v.into()),
                style,
                TimeAxis { latest: 3, cursor: None, zoom: 0 },
                std::iter::once(3),
                &theme,
                &mut Scratch::default(),
            );
        });
        let bottom = row(&buf, 1);
        assert!(bottom.starts_with("      "), "{bottom:?}");
        assert_eq!(&buf[(7, 0)].symbol(), &"▾");
    }

    #[test]
    fn a_cloud_is_denser_where_the_value_is_likelier() {
        let band = Band { outer: (2_000, 9_000), inner: (4_000, 6_000), median: 5_000 };
        let chances = [0.0, 2_000.0, 4_000.0, 5_000.0, 6_000.0, 9_000.0, 9_100.0]
            .map(|v| (chance_of(&band, v) * 100.0).round() / 100.0);
        assert_eq!(chances, [0.95, 0.95, 0.75, 0.5, 0.25, 0.05, 0.0]);
        // A band without width is a step, not a division by zero.
        let flat = Band { outer: (4_000, 4_000), inner: (4_000, 4_000), median: 4_000 };
        assert_eq!((chance_of(&flat, 4_000.0), chance_of(&flat, 4_001.0)), (0.95, 0.0));
    }

    #[test]
    fn a_cloud_shows_what_happened_as_far_as_it_is_known() {
        let theme = Theme::nebula();
        // Forty steady samples; the forecast of sample 35 has four outcomes so far.
        let mut forecaster = omni_core::Forecaster::new(64);
        (0..36).for_each(|_| forecaster.push(2_000));
        let fan = *forecaster.fan().unwrap();
        let mut ring = Ring::with_capacity(64);
        ring.extend([20.0; 38]);
        ring.extend([95.0; 2]);
        let buf = render(|b, a| {
            let axis = CloudAxis { past: 4, edge: 39, latest: 39, origin: 35, cursor: 35, zoom: 0 };
            cloud(b, a, &ring, &fan, axis, &theme.cpu, &theme, &mut Scratch::default());
        });
        // Cell 1 holds the origin, cell 3 the two outcomes far outside the band.
        assert_eq!(buf[(1, 1)].symbol(), " ", "the present is not a forecast");
        assert_eq!(buf[(3, 0)].fg, theme.crit.color());
        assert_ne!(buf[(2, 1)].fg, theme.crit.color());
        assert_eq!(buf[(4, 1)].fg, theme.text.color(), "beyond now the line is the median");
        assert_ne!(buf[(7, 1)].symbol(), " ");
    }

    #[test]
    fn a_cell_of_many_outcomes_is_red_if_more_missed_than_promised() {
        let theme = Theme::nebula();
        let mut forecaster = omni_core::Forecaster::new(64);
        (0..36).for_each(|_| forecaster.push(2_000));
        let fan = *forecaster.fan().unwrap();
        // Sixteen samples a dot: the forecast of sample 31 for 32 to 63 is one cell. Three misses are fewer than
        // the one in ten it allows itself, four are more.
        for (misses, red) in [(3, false), (4, true)] {
            let mut ring = Ring::with_capacity(64);
            ring.extend((0..64).map(|i| if i >= 64 - misses { 95.0 } else { 20.0 }));
            let buf = render(|b, a| {
                let axis = CloudAxis { past: 8, edge: 63, latest: 63, origin: 31, cursor: 31, zoom: 4 };
                cloud(b, a, &ring, &fan, axis, &theme.cpu, &theme, &mut Scratch::default());
            });
            let any = (0..8).any(|c| (0..2).any(|r| buf[(c, r)].fg == theme.crit.color()));
            assert_eq!(any, red, "{misses} of 32 missed");
        }
    }

    #[test]
    fn gauge_has_eighth_resolution() {
        let theme = Theme::nebula();
        let buf = render(|b, a| gauge(b, Rect { height: 1, ..a }, 0.5 + 1.0 / 64.0, &theme.load, theme.surface));
        assert_eq!(row(&buf, 0), "████▏   ");
    }

    #[test]
    fn slim_gauge_has_half_cell_resolution() {
        let theme = Theme::nebula();
        let buf = render(|b, a| slim_gauge(b, Rect { height: 1, ..a }, 0.32, &theme.load, Some(theme.surface)));
        assert_eq!(row(&buf, 0), "▄▄▖▄▄▄▄▄");
        assert_eq!(buf[(7, 0)].fg, theme.surface.color(), "track");
        assert_ne!(buf[(0, 0)].fg, theme.surface.color(), "fill");
    }

    #[test]
    fn heatmap_packs_two_series_per_row() {
        let theme = Theme::nebula();
        let buf = render(|buf, area| {
            heatmap(
                buf,
                Rect { height: 1, ..area },
                2,
                |i, _| Some([100.0, 0.0][i]),
                None,
                &theme,
                ColorDepth::TrueColor,
            );
        });
        let cell = &buf[(7, 0)];
        assert_eq!(cell.symbol(), "▀");
        assert_eq!(cell.fg, theme.heat.at(1.0).color());
        assert_eq!(cell.bg, theme.heat.at(0.0).color());
    }

    #[test]
    fn sparkline_scales_to_max() {
        let theme = Theme::nebula();
        let buf =
            render(|b, a| sparkline(b, Rect { height: 1, ..a }, [0.0, 50.0, 100.0].into_iter(), 100.0, &theme.cpu));
        assert_eq!(row(&buf, 0), "     ▁▅█");
    }
}
