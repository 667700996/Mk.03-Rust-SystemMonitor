//! Rendering a frame buffer to SVG.
//!
//! `omni --demo --export-svg shot.svg` draws a frame headlessly and writes it
//! as a vector image — this is how the README screenshot is produced, and
//! because the demo source is deterministic, regenerating it is reproducible
//! byte for byte.
//!
//! Each row becomes run-length-encoded background `<rect>`s plus one
//! `<text>` per run of identically styled cells. Every run carries an
//! explicit `textLength`, so glyphs that come from fallback fonts (Braille,
//! box drawing) still land exactly on the terminal grid.

use super::theme::{Rgb, Theme, from_ansi256};
use omni_lumen::cells::Family;
use ratatui::buffer::{Buffer, Cell};
use ratatui::style::{Color, Modifier};
use std::fmt::Write;

const CELL_W: f64 = 8.4;
const CELL_H: f64 = 18.0;
const FONT_SIZE: f64 = 14.0;
const PAD: f64 = 16.0;
const CHROME: f64 = 30.0;

fn hex(c: Color, fallback: Rgb) -> String {
    let Rgb(r, g, b) = match c {
        Color::Rgb(r, g, b) => Rgb(r, g, b),
        Color::Indexed(i) => from_ansi256(i).unwrap_or(fallback),
        _ => fallback,
    };
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The colours of a cell, in front and behind, as they are seen.
fn colours(cell: &Cell, theme: &Theme) -> (String, String) {
    let (front, back) = (hex(cell.fg, theme.text), hex(cell.bg, theme.bg));
    if cell.modifier.contains(Modifier::REVERSED) { (back, front) } else { (front, back) }
}

fn escape(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

#[derive(PartialEq)]
struct Run {
    fg: String,
    bold: bool,
    underline: bool,
    /// Dots come from another font, and how wide that is must not move the letters beside them.
    dots: bool,
}

/// The rectangle (x, y, w, h as fractions of a cell) a block element fills.
///
/// Fonts draw `█` and friends with side bearings and without filling the
/// line height, which shows up as hairline gaps in a browser. Emitting them
/// as rectangles keeps the image as seamless as a real terminal.
fn block_rect(symbol: &str) -> Option<(f64, f64, f64, f64)> {
    let mut chars = symbol.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(match c {
        '█' => (0.0, 0.0, 1.0, 1.0),
        '▀' => (0.0, 0.0, 1.0, 0.5),
        '▐' => (0.5, 0.0, 0.5, 1.0),
        '▄' => (0.0, 0.5, 1.0, 0.5),
        '▖' => (0.0, 0.5, 0.5, 0.5),
        '▁'..='▇' => {
            let h = f64::from(c as u32 - '▁' as u32 + 1) / 8.0;
            (0.0, 1.0 - h, 1.0, h)
        }
        '▉'..='▏' => {
            // U+2589 (7/8) down to U+258F (1/8).
            let w = f64::from('▏' as u32 - c as u32 + 1) / 8.0;
            (0.0, 0.0, w, 1.0)
        }
        _ => return None,
    })
}

/// The rectangles of a character made of parts, two to a row: whole rows of them, and what goes on below in the same
/// way is one with what is above.
fn parts(symbol: &str) -> Vec<(f64, f64, f64, f64)> {
    let mut found: Vec<(f64, f64, f64, f64)> = Vec::new();
    let Some(glyph) = symbol.chars().next().filter(|c| !c.is_ascii() && block_rect(symbol).is_none()) else {
        return found;
    };
    let read = |family: Family| Some((family.pattern(glyph)?, family.grid().1));
    let Some((pattern, rows)) = read(Family::Octant).or_else(|| read(Family::Sextant)) else { return found };
    let high = 1.0 / rows as f64;
    for row in 0..rows {
        let (x, wide) = match pattern >> (2 * row) & 3 {
            0 => continue,
            1 => (0.0, 0.5),
            2 => (0.5, 0.5),
            _ => (0.0, 1.0),
        };
        let y = row as f64 * high;
        match found.last_mut() {
            Some(above) if (above.0, above.2) == (x, wide) && above.1 + above.3 > y - 1e-9 => above.3 += high,
            _ => found.push((x, y, wide, high)),
        }
    }
    found
}

fn run_of(cell: &Cell, theme: &Theme) -> Run {
    Run {
        fg: colours(cell, theme).0,
        bold: cell.modifier.contains(Modifier::BOLD),
        underline: cell.modifier.contains(Modifier::UNDERLINED),
        dots: cell.symbol().chars().all(|c| ('\u{2800}'..='\u{28FF}').contains(&c)),
    }
}

/// Serialises `buf` as a standalone SVG document with a window frame.
#[must_use]
pub fn to_svg(buf: &Buffer, theme: &Theme, title: &str) -> String {
    let (w, h) = (buf.area.width as usize, buf.area.height as usize);
    let width = w as f64 * CELL_W + 2.0 * PAD;
    let height = h as f64 * CELL_H + 2.0 * PAD + CHROME;
    let mut svg = String::with_capacity(w * h * 24);
    let _ = write!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" viewBox="0 0 {width:.0} {height:.0}">"#
    );
    svg.push_str(concat!(
        r#"<style>text{font-family:"JetBrains Mono","SF Mono",Menlo,Consolas,"DejaVu Sans Mono",monospace;"#,
        r#"font-size:14px;white-space:pre}.b{font-weight:700}.u{text-decoration:underline}.p{shape-rendering:crispEdges}</style>"#
    ));
    let bg = hex(theme.bg.color(), theme.bg);
    let _ = write!(svg, r#"<rect width="{width:.0}" height="{height:.0}" rx="10" fill="{bg}"/>"#);
    // Window chrome: three neutral dots and a title.
    for (i, c) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
        let _ = write!(svg, r#"<circle cx="{}" cy="15" r="6" fill="{c}"/>"#, 20 + i * 20);
    }
    let _ = write!(
        svg,
        r#"<text x="{:.1}" y="20" fill="{}" text-anchor="middle">"#,
        width / 2.0,
        hex(theme.text_dim.color(), theme.text_dim)
    );
    escape(title, &mut svg);
    svg.push_str("</text>");

    let _ = write!(svg, r#"<g transform="translate({PAD},{})">"#, PAD + CHROME - 8.0);
    for y in 0..h {
        let top = y as f64 * CELL_H;
        // Backgrounds, run-length encoded.
        let mut x = 0;
        while x < w {
            let colour = colours(&buf[(x as u16, y as u16)], theme).1;
            let start = x;
            while x < w && colours(&buf[(x as u16, y as u16)], theme).1 == colour {
                x += 1;
            }
            if colour != bg {
                let _ = write!(
                    svg,
                    r#"<rect class="p" x="{:.1}" y="{top:.1}" width="{:.1}" height="{CELL_H}" fill="{colour}"/>"#,
                    start as f64 * CELL_W,
                    (x - start) as f64 * CELL_W
                );
            }
        }
        // Block elements become rectangles (merged across identical neighbours).
        let mut x = 0;
        while x < w {
            let cell = &buf[(x as u16, y as u16)];
            let Some(rect) = block_rect(cell.symbol()) else {
                x += 1;
                continue;
            };
            let colour = colours(cell, theme).0;
            let start = x;
            while x < w {
                let next = &buf[(x as u16, y as u16)];
                if block_rect(next.symbol()) != Some(rect) || hex(next.fg, theme.text) != colour {
                    break;
                }
                x += 1;
                // What does not reach the next cell cannot be one with it.
                if rect.2 < 1.0 {
                    break;
                }
            }
            let (rx, ry, rw, rh) = rect;
            let _ = write!(
                svg,
                r#"<rect class="p" x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{colour}"/>"#,
                (start as f64 + rx) * CELL_W,
                top + ry * CELL_H,
                ((x - start - 1) as f64 + rw) * CELL_W,
                rh * CELL_H
            );
        }
        for x in 0..w {
            let cell = &buf[(x as u16, y as u16)];
            for (rx, ry, rw, rh) in parts(cell.symbol()) {
                let _ = write!(
                    svg,
                    r#"<rect class="p" x="{:.1}" y="{:.2}" width="{:.1}" height="{:.2}" fill="{}"/>"#,
                    (x as f64 + rx) * CELL_W,
                    top + ry * CELL_H,
                    rw * CELL_W,
                    rh * CELL_H,
                    hex(cell.fg, theme.text)
                );
            }
        }
        // Foreground text, one element per style run.
        let mut x = 0;
        while x < w {
            let run = run_of(&buf[(x as u16, y as u16)], theme);
            let start = x;
            let mut text = String::new();
            while x < w {
                let cell = &buf[(x as u16, y as u16)];
                if run_of(cell, theme) != run {
                    break;
                }
                let sym = cell.symbol();
                let drawn = block_rect(sym).is_some() || !parts(sym).is_empty();
                text.push_str(if sym.is_empty() || drawn { " " } else { sym });
                x += 1;
            }
            if text.trim().is_empty() {
                continue;
            }
            let class = match (run.bold, run.underline) {
                (true, true) => r#" class="b u""#,
                (true, false) => r#" class="b""#,
                (false, true) => r#" class="u""#,
                (false, false) => "",
            };
            let _ = write!(
                svg,
                r#"<text x="{:.1}" y="{:.1}" fill="{}"{class} textLength="{:.1}" lengthAdjust="spacingAndGlyphs">"#,
                start as f64 * CELL_W,
                top + CELL_H * 0.75,
                run.fg,
                (x - start) as f64 * CELL_W
            );
            escape(&text, &mut svg);
            svg.push_str("</text>");
        }
    }
    let _ = FONT_SIZE;
    svg.push_str("</g></svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    #[test]
    fn emits_well_formed_runs() {
        let theme = Theme::nebula();
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 1));
        buf.set_string(0, 0, "a<b", Style::new().fg(theme.accent.color()).bg(theme.selection.color()));
        let svg = to_svg(&buf, &theme, "t & t");
        assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("a&lt;b"));
        assert!(svg.contains("t &amp; t"));
        assert!(svg.contains(r#"textLength="25.2""#));
        assert_eq!(svg.matches("<text").count(), 2, "title + one run");
    }

    #[test]
    fn dots_do_not_move_what_is_beside_them_and_turned_colours_are_turned() {
        let theme = Theme::nebula();
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 1));
        buf.set_string(0, 0, "│⠒⠒│", Style::new().fg(theme.text.color()));
        buf.set_string(5, 0, "x", Style::new().add_modifier(Modifier::REVERSED));
        let svg = to_svg(&buf, &theme, "");
        let Rgb(r, g, b) = theme.text;
        let of = |text: &str| svg.contains(&format!(">{text}<"));
        assert!(of("│") && of("⠒⠒"), "{svg}");
        let behind = format!(r##"x="42.0" y="0.0" width="8.4" height="18" fill="#{r:02x}{g:02x}{b:02x}"/>"##);
        assert!(svg.contains(&behind), "{svg}");
    }

    #[test]
    fn pictures_become_the_parts_that_their_characters_show() {
        assert_eq!(parts("▞"), [(0.5, 0.0, 0.5, 0.5), (0.0, 0.5, 0.5, 0.5)]);
        assert_eq!(parts("▙"), [(0.0, 0.0, 0.5, 0.5), (0.0, 0.5, 1.0, 0.5)]);
        assert_eq!(parts("\u{1CD00}"), [(0.0, 0.25, 0.5, 0.25)], "the octant that shows its third part");
        assert_eq!(parts("\u{1FB00}"), [(0.0, 0.0, 0.5, 1.0 / 3.0)], "the sextant that shows its first part");
        // Whatever the font draws, or a rectangle of its own does, is left to them.
        assert!(["a", " ", "█", "▀", "⣿", "─", ""].into_iter().all(|other| parts(other).is_empty()));
    }

    #[test]
    fn block_elements_become_rects() {
        assert_eq!(block_rect("█"), Some((0.0, 0.0, 1.0, 1.0)));
        assert_eq!(block_rect("▁"), Some((0.0, 0.875, 1.0, 0.125)));
        assert_eq!(block_rect("▇"), Some((0.0, 0.125, 1.0, 0.875)));
        assert_eq!(block_rect("▏"), Some((0.0, 0.0, 0.125, 1.0)));
        assert_eq!(block_rect("▉"), Some((0.0, 0.0, 0.875, 1.0)));
        // Two cores in one cell: the upper one is drawn in front, the lower one is what is behind.
        assert_eq!(block_rect("▀"), Some((0.0, 0.0, 1.0, 0.5)));
        assert_eq!(block_rect("▄"), Some((0.0, 0.5, 1.0, 0.5)));
        assert_eq!(block_rect("a"), None);
        let theme = Theme::nebula();
        let mut buf = Buffer::empty(Rect::new(0, 0, 4, 1));
        buf.set_string(0, 0, "███a", Style::new().fg(theme.accent.color()));
        let svg = to_svg(&buf, &theme, "");
        assert!(svg.contains(r#"width="25.20""#), "three merged cells: {svg}");
        buf.set_string(0, 0, "▏▏▏a", Style::new().fg(theme.accent.color()));
        let svg = to_svg(&buf, &theme, "");
        assert_eq!(svg.matches(r#"width="1.05""#).count(), 3, "three thin lines: {svg}");
    }
}
