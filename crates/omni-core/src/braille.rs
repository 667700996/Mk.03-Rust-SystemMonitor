//! A Braille sub-cell rasteriser.
//!
//! Unicode Braille patterns (`U+2800..=U+28FF`) encode a 2 × 4 grid of dots
//! as eight bits, which turns every terminal cell into eight addressable
//! pixels — 8× the resolution of block characters. The bit layout is the
//! historical, non-row-major one:
//!
//! ```text
//!   col 0  col 1
//!   ┌────┬────┐
//!   │ 0x01 0x08 │ row 0
//!   │ 0x02 0x10 │ row 1
//!   │ 0x04 0x20 │ row 2
//!   │ 0x40 0x80 │ row 3
//!   └────┴────┘
//! ```
//!
//! [`BrailleCanvas`] stores exactly one byte per terminal cell; setting a
//! pixel is a table lookup and an OR. Lines are drawn with integer
//! Bresenham, so there are no floating point gaps or doubled pixels.

use alloc::vec::Vec;

/// Bit for pixel `(x % 2, y % 4)` within a cell, indexed `[y][x]`.
const DOT: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// First code point of the Braille Patterns block (the empty pattern).
pub const BRAILLE_BASE: u32 = 0x2800;

/// A monochrome raster of `cols × rows` terminal cells (`2·cols × 4·rows` pixels).
///
/// Pixel `(0, 0)` is the **top-left** corner.
///
/// ```
/// use omni_core::BrailleCanvas;
///
/// let mut c = BrailleCanvas::new(2, 1);
/// c.line(0, 3, 3, 0); // a rising diagonal across both cells
/// assert_eq!(c.row_string(0), "⡠⠊");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrailleCanvas {
    cols: usize,
    rows: usize,
    cells: Vec<u8>,
}

impl BrailleCanvas {
    /// A blank canvas.
    #[must_use]
    pub fn new(cols: usize, rows: usize) -> Self {
        Self { cols, rows, cells: alloc::vec![0; cols * rows] }
    }

    /// Resizes (and clears) the canvas, reusing the allocation.
    pub fn reset(&mut self, cols: usize, rows: usize) {
        self.cols = cols;
        self.rows = rows;
        self.cells.clear();
        self.cells.resize(cols * rows, 0);
    }

    /// Clears every pixel.
    pub fn clear(&mut self) {
        self.cells.fill(0);
    }

    /// Width in pixels.
    #[inline]
    #[must_use]
    pub fn width(&self) -> usize {
        self.cols * 2
    }

    /// Height in pixels.
    #[inline]
    #[must_use]
    pub fn height(&self) -> usize {
        self.rows * 4
    }

    /// Width in cells.
    #[inline]
    #[must_use]
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Height in cells.
    #[inline]
    #[must_use]
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Lights one pixel; out-of-range coordinates are ignored.
    #[inline]
    pub fn set(&mut self, x: usize, y: usize) {
        if x < self.width() && y < self.height() {
            self.cells[(y / 4) * self.cols + x / 2] |= DOT[y % 4][x % 2];
        }
    }

    /// `true` if the pixel is lit.
    #[must_use]
    pub fn get(&self, x: usize, y: usize) -> bool {
        x < self.width() && y < self.height() && self.cells[(y / 4) * self.cols + x / 2] & DOT[y % 4][x % 2] != 0
    }

    /// Draws a line between two pixels (inclusive) with Bresenham's algorithm.
    ///
    /// Coordinates may lie outside the canvas; only visible pixels are lit.
    pub fn line(&mut self, x0: isize, y0: isize, x1: isize, y1: isize) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            if x >= 0 && y >= 0 {
                self.set(x as usize, y as usize);
            }
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Lights a vertical run of pixels in column `x`, `y_top..=y_bottom`.
    pub fn vline(&mut self, x: usize, y_top: usize, y_bottom: usize) {
        if x >= self.width() || self.height() == 0 {
            return;
        }
        let bottom = y_bottom.min(self.height() - 1);
        for y in y_top..=bottom {
            self.set(x, y);
        }
    }

    /// Raw dot bits of a cell.
    #[inline]
    #[must_use]
    pub fn cell_bits(&self, col: usize, row: usize) -> u8 {
        self.cells[row * self.cols + col]
    }

    /// The Braille character for a cell (`'⠀'`, U+2800, when empty).
    #[inline]
    #[must_use]
    pub fn cell_char(&self, col: usize, row: usize) -> char {
        to_char(self.cell_bits(col, row))
    }

    /// One row of cells rendered as a string.
    #[must_use]
    pub fn row_string(&self, row: usize) -> alloc::string::String {
        (0..self.cols).map(|c| self.cell_char(c, row)).collect()
    }
}

/// Converts dot bits to their Braille character.
#[inline]
#[must_use]
pub fn to_char(bits: u8) -> char {
    // Every value in U+2800..=U+28FF is a valid scalar value.
    char::from_u32(BRAILLE_BASE + u32::from(bits)).unwrap_or(' ')
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn dot_layout_matches_unicode() {
        let mut c = BrailleCanvas::new(1, 1);
        c.set(0, 0);
        assert_eq!(c.cell_char(0, 0), '⠁');
        c.clear();
        c.set(1, 3);
        assert_eq!(c.cell_char(0, 0), '⢀');
        for y in 0..4 {
            for x in 0..2 {
                c.set(x, y);
            }
        }
        assert_eq!(c.cell_char(0, 0), '⣿');
    }

    #[test]
    fn vline_fills_full_height() {
        let mut c = BrailleCanvas::new(1, 2);
        c.vline(0, 0, 100);
        assert_eq!(c.row_string(0), "⡇");
        assert_eq!(c.row_string(1), "⡇");
    }

    #[test]
    fn zero_sized_canvas_is_inert() {
        let mut c = BrailleCanvas::new(0, 0);
        c.line(-5, -5, 5, 5);
        c.vline(0, 0, 3);
        assert_eq!(c.width(), 0);
    }

    proptest! {
        #[test]
        fn line_lights_both_endpoints_and_is_connected(x0 in 0isize..40, y0 in 0isize..40, x1 in 0isize..40, y1 in 0isize..40) {
            let mut c = BrailleCanvas::new(20, 10);
            c.line(x0, y0, x1, y1);
            prop_assert!(c.get(x0 as usize, y0 as usize));
            prop_assert!(c.get(x1 as usize, y1 as usize));
            // Bresenham lights exactly max(|dx|, |dy|) + 1 pixels.
            let lit = (0..40).flat_map(|x| (0..40).map(move |y| (x, y))).filter(|&(x, y)| c.get(x, y)).count();
            prop_assert_eq!(lit as isize, (x1 - x0).abs().max((y1 - y0).abs()) + 1);
        }
    }
}
