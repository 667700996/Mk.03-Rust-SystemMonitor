//! From pixels to character cells, as exactly as cells allow.
//!
//! A cell shows one character in two colours: its subpixels fall into two groups, and each group has one colour. [`fit`]
//! looks for the groups and colours that come closest to the picture, by the squared distance in OKLab.
//!
//! **Any colour.** Then the best colour of a group is its mean, and `n` subpixels leave `2^(n-1)` ways to group them:
//! 128 for an octant. Let `x` be the subpixels less their mean, and `S` the sum of `x` over a group of `k`. The other
//! group adds up to `-S`, so grouping saves `|S|²/k + |S|²/(n-k)`, that is `|S|² · n/(k(n-k))`, and only the sums are
//! needed. Each is that of a group with one member less, plus this member: one addition for each channel, as in a walk
//! in the order of Gray's code. But there every step waits for the one before it. Here the eight groups among the first
//! three subpixels go through all groups of the others side by side, which is what a processor does best.
//!
//! **A [`Palette`].** Then the pair of colours comes first and the groups follow; a bound rules out most pairs unseen.
//! What no pair can show is mixed from dots. The module `palette` says how, and what it guarantees.
//!
//! **Letters.** For terminals without blocks, a letter counts as a block whose subpixels are partly drawn.
//!
//! **Time.** A cell changes its character only if that brings it closer by more than [`STEADY`], or noise too weak to be
//! seen would make it flicker, which is well seen. With a palette the whole cell stays, colours and all, a little longer.
//!
//! ```
//! use omni_lumen::cells::{Family, Palette, fit};
//! use omni_lumen::light::{Picture, from_srgb};
//!
//! let mut picture = Picture::dark(2, 4);
//! picture.pixels[4..].fill(from_srgb([255, 160, 0])); // the lower half glows
//! let cells = fit(&picture, Family::Octant, &Palette::full(), None);
//! assert_eq!((cells.cells[0].glyph, cells.cells[0].front), ('▀', Some([0, 0, 0])));
//! assert_eq!(cells.cells[0].back, Some([255, 160, 0]));
//! ```

mod glyphs;
mod letters;
mod palette;
mod split;

use crate::light::{Light, Picture, oklab_lanes};
use alloc::vec::Vec;
use omni_core::math::clamp;
use omni_maths::space::Vec3;
pub use palette::Palette;

/// By how much a cell has to come closer to the picture before it changes its character: squared distance in OKLab,
/// for each subpixel. Two colours at a distance of 0.02 can just be told apart.
pub const STEADY: f64 = 0.02 * 0.02;

/// The characters to choose from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family {
    /// Upper and lower half: 1 x 2 subpixels. Every terminal has them.
    Half,
    /// Quarters: 2 x 2.
    #[default]
    Quadrant,
    /// Sixths: 2 x 3, since Unicode 13.
    Sextant,
    /// Eighths: 2 x 4, since Unicode 16.
    Octant,
    /// Dots: 2 x 4. The lighter colour is always that of the dots. They are fitted as if each filled its eighth of
    /// the cell, though in most fonts it is smaller, so the picture comes out somewhat closer to its ground.
    Braille,
    /// Letters, digits and signs of ASCII, told apart at 4 x 8.
    Letters,
}

impl Family {
    /// How many pixels a cell is wide and high.
    pub const fn grid(self) -> (usize, usize) {
        match self {
            Self::Half => (1, 2),
            Self::Quadrant => (2, 2),
            Self::Sextant => (2, 3),
            Self::Octant | Self::Braille => (2, 4),
            Self::Letters => (letters::WIDE, letters::HIGH),
        }
    }
}

/// One character on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// The character.
    pub glyph: char,
    /// Its colour in sRGB; nothing where it is not seen, or where the terminal's own is meant.
    pub front: Option<[u8; 3]>,
    /// The colour behind it; nothing where the terminal's own is meant.
    pub back: Option<[u8; 3]>,
}

/// A screen of them, row by row from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cells {
    /// Cells in a row.
    pub width: usize,
    /// All cells.
    pub cells: Vec<Cell>,
}

/// The cells that come closest to a picture. Where the last cells reach beyond its edge, the edge goes on.
///
/// With the cells shown `before`, if they are as many in a row, what need not change does not. Takes time in
/// proportion to the pixels, and for a palette also to its colours.
#[must_use]
pub fn fit(picture: &Picture, family: Family, palette: &Palette, before: Option<&Cells>) -> Cells {
    let (wide, high) = family.grid();
    let rows = picture.height().div_ceil(high);
    let cells = (0..rows).flat_map(|row| fit_row(picture, row, family, palette, before)).collect();
    Cells { width: picture.width.div_ceil(wide), cells }
}

/// One row of what [`fit`] returns. No row depends on another, so they can be shared out among threads.
#[must_use]
pub fn fit_row(picture: &Picture, row: usize, family: Family, palette: &Palette, before: Option<&Cells>) -> Vec<Cell> {
    let (wide, high) = family.grid();
    let width = picture.width.div_ceil(wide);
    if row >= picture.height().div_ceil(high) {
        return Vec::new();
    }
    let before = before.filter(|b| b.width == width).and_then(|b| b.cells.get(row * width..)).unwrap_or(&[]);
    let mut lanes = lanes(picture, row, (wide, high));
    // From a distance the light of a cell adds up; only a palette has to ask for it.
    let lights =
        if palette.is_full() { [const { Vec::new() }; 3] } else { lanes.each_ref().map(|l| means(l, wide * high)) };
    oklab_lanes(lanes.each_mut().map(Vec::as_mut_slice));
    let job = Job { row, family, palette, before, lanes, lights };
    match family {
        Family::Half => job.blocks::<2>(),
        Family::Quadrant => job.blocks::<4>(),
        Family::Sextant => job.blocks::<6>(),
        Family::Octant | Family::Braille => job.blocks::<8>(),
        Family::Letters => job.letters(),
    }
}

/// The pixels of a row of cells, as far as a screen can show them: one lane for each channel, cell after cell and in
/// each row by row. What is not a number is dark.
fn lanes(picture: &Picture, row: usize, (wide, high): (usize, usize)) -> [Vec<f32>; 3] {
    let columns = picture.width.div_ceil(wide);
    let mut lanes = [(); 3].map(|()| alloc::vec![0.0; columns * wide * high]);
    for y in 0..high {
        let line = (row * high + y).min(picture.height() - 1) * picture.width;
        let line = &picture.pixels[line..][..picture.width];
        for column in 0..columns {
            for x in 0..wide {
                let pixel = line[(column * wide + x).min(picture.width - 1)];
                let at = (column * high + y) * wide + x;
                for (lane, channel) in lanes.iter_mut().zip([pixel.x, pixel.y, pixel.z]) {
                    lane[at] = clamp(channel, 0.0, 1.0) as f32;
                }
            }
        }
    }
    lanes
}

fn means(lane: &[f32], n: usize) -> Vec<f32> {
    lane.chunks_exact(n).map(|cell| cell.iter().sum::<f32>() / n as f32).collect()
}

/// The subpixels of a cell.
struct Points<const N: usize> {
    mean: Vec3,            // in OKLab
    off: [[f32; N]; 3],    // how far each is from that, by channel
    light: Light,          // the mean of their light
    place: (usize, usize), // the column and the row of the cell
}

impl<const N: usize> Points<N> {
    fn new(job: &Job<'_>, column: usize) -> Self {
        let mut off = [[0.0; N]; 3];
        let mut mean = [0.0; 3];
        for ((off, mean), lane) in off.iter_mut().zip(&mut mean).zip(&job.lanes) {
            off.copy_from_slice(&lane[column * N..][..N]);
            *mean = off.iter().sum::<f32>() / N as f32;
            for x in off {
                *x -= *mean;
            }
        }
        let light = job.lights.each_ref().map(|lights| lights.get(column).copied().unwrap_or(0.0));
        Self { mean: vector(mean), off, light: vector(light), place: (column, job.row) }
    }
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3 { x: x.into(), y: y.into(), z: z.into() }
}

fn squared(v: Vec3) -> f64 {
    v.dot(v)
}

/// A row of cells to be found.
struct Job<'a> {
    row: usize,
    family: Family,
    palette: &'a Palette,
    before: &'a [Cell],    // from this row on
    lanes: [Vec<f32>; 3],  // the subpixels in OKLab, cell after cell
    lights: [Vec<f32>; 3], // for a palette, the mean light of every cell
}

impl Job<'_> {
    fn blocks<const N: usize>(&self) -> Vec<Cell> {
        let mut pairs = palette::Pairs::<N>::new(self.palette, self.family);
        self.each(|points, before| {
            if self.palette.is_full() { split::cell(points, self.family, before) } else { pairs.cell(points, before) }
        })
    }

    fn letters(&self) -> Vec<Cell> {
        self.each(|points, before| letters::cell(points, self.palette, before))
    }

    /// Calls `cell` for every column with its subpixels and what was there before.
    fn each<const N: usize>(&self, mut cell: impl FnMut(&Points<N>, Option<Cell>) -> Cell) -> Vec<Cell> {
        let columns = 0..self.lanes[0].len() / N;
        columns.map(|column| cell(&Points::new(self, column), self.before.get(column).copied())).collect()
    }
}

/// The place of a square in the order in which B. Bayer (1973) fills a board of 4 x 4, so that at any time those that
/// are filled lie as far from each other as they can: the bits of its place, mixed and read backwards.
fn bayer(x: usize, y: usize) -> u8 {
    let mixed = x ^ y;
    ((mixed & 1) << 3 | (y & 1) << 2 | (mixed & 2) | (y >> 1 & 1)) as u8
}

#[cfg(test)]
mod tests;
