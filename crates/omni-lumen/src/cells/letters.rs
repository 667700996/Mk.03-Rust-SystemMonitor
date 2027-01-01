//! Letters as block characters whose subpixels are partly drawn.
//!
//! If a character covers the share `a` of a subpixel, that one shows `b + a (f - b)` of its two colours. So the best
//! colours for a letter are the straight line through the subpixels over `a`, and the error that is left is
//! `|x|² - |S|²/V`, where `S` is the sum of the subpixels weighted by `a` less its mean and `V` the sum of its squares. For
//! an `a` of only noughts and ones this is the formula of [`super`]. A line may ask for an ink brighter than white.
//! Then the ink is the closest there is and the ground is fitted anew. That can only be worse than the line, so
//! letters are tried in the order of their lines, until a line is worse than the best letter so far.
//!
//! No font was measured, since every terminal has another one. [`STROKES`] says how a pen would write each letter,
//! and the compiler works out the coverage from that.

use super::palette::{Afar, Choice};
use super::{Cell, Family, Palette, Points, STEADY, squared, vector};
use crate::light::{from_oklab, into_gamut, oklab, srgb};
use omni_maths::space::Vec3;

pub(super) const WIDE: usize = 4;
pub(super) const HIGH: usize = 8;
const N: usize = WIDE * HIGH;

/// In every word a character and the strokes of a pen, with a comma where it is lifted. Each point is two digits,
/// across from 0 to 8 and down from 0 to g. Letters stand on c, and capitals begin at 3.
const STROKES: &[u8] = br#"
.3b4b4c3c3b ,4b4c3e '4346 `3244 "2326,6366 -2868 _0e8e =1777,1a7a +1878,454b :3747,3c4c ;3747,4b3e /1d72 \127d |414f
(51343b5e )31545b3e <64286c >24682c ^264366 ~19375977 *4349,1478,1874 #332c,635c,1676,1979
%731c,1333351513,5a7a7c5c5a @7c3d1a163363767a4a4777 o3656787a5c3c1a1836 c775636181a3c5c7b x167c,761c v164c76
u161b3c5c7b,767c n161c,183656787c r262c,284676 b121c5c7a785618 d727c3c1a183678 p1f1656787a5c1b q7f7636181a3c7b
O3353757a5c3c1a1533 X137c,731c V134c73 Y134873,484c T1373,434c L131c7c J636a4c2c1a H131c,737c,1777 N1c137c73
M1c1348737c W132c486c73 E73131c7c,1757 F73131c,1757 A1c437c,2969 U131a3c5c7a73 I2363,434c,2c6c 713733c
83353751a3c5c7a1533
"#;

const PEN: f64 = 0.6; // half its width, where a cell is 8 wide and 16 high
const FINE: usize = 3; // how many points are looked at along each side of a subpixel

#[derive(Clone, Copy)]
struct Sketch {
    glyph: u8,
    ink: [f32; N], // how much of every subpixel is drawn, less the mean of that
    share: f64,    // the mean
    spread: f64,   // the sum of the squares of `ink`
}

/// The empty cell, then every word.
const COUNT: usize = {
    let (mut words, mut at) = (1, 1);
    while at < STROKES.len() {
        words += (blank(STROKES[at - 1]) && !blank(STROKES[at])) as usize;
        at += 1;
    }
    words
};

static SKETCHES: [Sketch; COUNT] = {
    let mut out = [Sketch { glyph: b' ', ink: [0.0; N], share: 0.0, spread: 0.0 }; COUNT];
    let (mut number, mut at) = (1, 0);
    while number < COUNT {
        while blank(STROKES[at]) {
            at += 1;
        }
        let start = at;
        while !blank(STROKES[at]) {
            at += 1;
        }
        out[number] = sketch(start, at);
        number += 1;
    }
    out
};

const fn blank(byte: u8) -> bool {
    byte.is_ascii_whitespace()
}

const fn digit(byte: u8) -> f64 {
    (if byte.is_ascii_digit() { byte - b'0' } else { byte - b'a' + 10 }) as f64
}

/// Measures the word between two places.
const fn sketch(start: usize, end: usize) -> Sketch {
    let mut ink = [0.0; N];
    let (mut share, mut squares) = (0.0, 0.0);
    let mut i = 0;
    while i < N {
        let mut hits = 0;
        let mut point = 0;
        while point < FINE * FINE {
            let x = (i % WIDE) as f64 + ((point % FINE) as f64 + 0.5) / FINE as f64;
            let y = (i / WIDE) as f64 + ((point / FINE) as f64 + 0.5) / FINE as f64;
            hits += drawn(start + 1, end, 2.0 * x, 2.0 * y) as usize;
            point += 1;
        }
        let covered = hits as f64 / (FINE * FINE) as f64;
        ink[i] = covered as f32;
        share += covered / N as f64;
        squares += covered * covered;
        i += 1;
    }
    let mut i = 0;
    while i < N {
        ink[i] -= share as f32;
        i += 1;
    }
    Sketch { glyph: STROKES[start], ink, share, spread: squares - N as f64 * share * share }
}

/// Whether the pen comes over a point.
const fn drawn(mut at: usize, end: usize, x: f64, y: f64) -> bool {
    while at + 3 < end {
        if STROKES[at + 2] == b',' {
            at += 3;
            continue;
        }
        let (from_x, from_y) = (digit(STROKES[at]), digit(STROKES[at + 1]));
        let (way_x, way_y) = (digit(STROKES[at + 2]) - from_x, digit(STROKES[at + 3]) - from_y);
        let (x, y) = (x - from_x, y - from_y);
        let part = ((x * way_x + y * way_y) / (way_x * way_x + way_y * way_y)).clamp(0.0, 1.0);
        let (x, y) = (x - part * way_x, y - part * way_y);
        if x * x + y * y < PEN * PEN {
            return true;
        }
        at += 2;
    }
    false
}

pub(super) fn glyph(number: u8) -> char {
    SKETCHES.get(usize::from(number)).map_or(' ', |sketch| sketch.glyph.into())
}

pub(super) fn number(glyph: char) -> Option<u8> {
    SKETCHES.iter().position(|sketch| char::from(sketch.glyph) == glyph).map(|at| at as u8)
}

/// The sum of the products, eight at a time.
fn product(a: &[f32; N], b: &[f32; N]) -> f32 {
    let mut sums = [0.0; 8];
    for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for ((sum, a), b) in sums.iter_mut().zip(a).zip(b) {
            *sum += a * b;
        }
    }
    sums.iter().sum()
}

/// The closest colour that a screen has.
fn shown(lab: Vec3) -> Vec3 {
    let light = into_gamut(lab);
    if squared(from_oklab(lab) - light) < 1e-9 { lab } else { oklab(light) }
}

/// The subpixels of a cell, as each letter sees them.
struct View {
    mean: Vec3,
    sums: [Vec3; COUNT], // the sum of the subpixels, weighted by the ink of every letter
    flat: f64,           // the squared error of a cell of one colour
}

impl View {
    fn new(points: &Points<N>) -> Self {
        let [x, y, z] = &points.off;
        let mut sums = [Vec3::ZERO; COUNT];
        for (sum, Sketch { ink, .. }) in sums.iter_mut().zip(&SKETCHES) {
            *sum = vector([product(x, ink), product(y, ink), product(z, ink)]);
        }
        let flat = points.off.iter().map(|off| f64::from(product(off, off))).sum();
        Self { mean: points.mean, sums, flat }
    }

    /// The squared error of a letter in two colours.
    fn error(&self, number: usize, front: Vec3, back: Vec3) -> f64 {
        let (sketch, way) = (&SKETCHES[number], front - back);
        let mean = back + way * sketch.share;
        let shape = squared(way) * sketch.spread - 2.0 * way.dot(self.sums[number]);
        self.flat + shape + N as f64 * squared(self.mean - mean)
    }

    /// The best front and back for a letter, and their error.
    fn colours(&self, number: usize) -> (Vec3, Vec3, f64) {
        let Sketch { share, spread, .. } = SKETCHES[number];
        if spread == 0.0 {
            return (self.mean, self.mean, self.flat);
        }
        let front = shown(self.mean + self.sums[number] * ((1.0 - share) / spread));
        let n = N as f64;
        let squares = spread + n * share * share;
        let ground = self.mean * (n - n * share) - self.sums[number] - front * (n * share - squares);
        let back = shown(ground / (n - 2.0 * n * share + squares));
        (front, back, self.error(number, front, back))
    }

    /// The best letter when every colour can be had, with its front, back and error.
    fn best(&self) -> (usize, (Vec3, Vec3, f64)) {
        let mut lines: [f64; COUNT] =
            core::array::from_fn(|n| self.flat - squared(self.sums[n]) / SKETCHES[n].spread.max(1e-9));
        let mut best = (0, self.colours(0));
        loop {
            let next = (1..COUNT).fold(0, |least, n| if lines[n] < lines[least] { n } else { least });
            if lines[next] >= best.1.2 {
                return best;
            }
            lines[next] = f64::INFINITY;
            let colours = self.colours(next);
            if colours.2 < best.1.2 {
                best = (next, colours);
            }
        }
    }

    /// The best of all letters in any of these pairs, or of all colours without a letter.
    fn search(&self, afar: &Afar, palette: &Palette, pairs: &[(usize, usize)], aim: Vec3) -> Choice {
        let (n, eye) = (N as f64, palette.mix * N as f64);
        let mut best = (0, (0, 0), f64::INFINITY);
        for ground in 0..if palette.plain { 1 } else { palette.labs.len() } {
            let fine = self.flat + n * squared(self.mean - palette.labs[ground]);
            if fine < best.2 {
                let cost = fine + eye * squared(aim - afar.miss(palette.lights[ground]));
                best = if cost < best.2 { (0, (ground, ground), cost) } else { best };
            }
        }
        for &(front, back) in pairs {
            // The error of a letter in this pair, and that of its mean, are squares of its share.
            let (way, gap) = (palette.labs[front] - palette.labs[back], self.mean - palette.labs[back]);
            let behind = afar.miss(palette.lights[back]);
            let (far_way, far_gap) = (afar.miss(palette.lights[front]) - behind, aim - behind);
            let whole = self.flat + n * squared(gap) + eye * squared(far_gap);
            let once = -2.0 * (n * gap.dot(way) + eye * far_gap.dot(far_way));
            let twice = n * squared(way) + eye * squared(far_way);
            for (number, (sketch, sum)) in SKETCHES.iter().zip(&self.sums).enumerate() {
                let mean = whole + sketch.share * (once + sketch.share * twice);
                let cost = mean + squared(way) * sketch.spread - 2.0 * way.dot(*sum);
                best = if cost < best.2 { (number, (front, back), cost) } else { best };
            }
        }
        self.judge(afar, palette, best.0, best.1)
    }

    fn judge(&self, afar: &Afar, palette: &Palette, number: usize, (front, back): (usize, usize)) -> Choice {
        let fine = self.error(number, palette.labs[front], palette.labs[back]);
        let [behind, before] = [back, front].map(|at| afar.miss(palette.lights[at]));
        let miss = behind.towards(before, SKETCHES[number].share);
        Choice { shape: number as u8, front, back, fine, miss }
    }
}

/// The places of the four colours of a palette that are closest to one.
fn nearest(palette: &Palette, lab: Vec3) -> [usize; 4] {
    let mut near = [(f64::INFINITY, 0); 4];
    for (at, colour) in palette.labs.iter().enumerate() {
        let far = squared(*colour - lab);
        if far < near[3].0 {
            near[3] = (far, at);
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
    }
    near.map(|colour| colour.1)
}

/// The cell for these subpixels in the colours of a palette. Front and back are among the four that are closest to
/// those that would be best if every colour could be had.
fn in_palette(points: &Points<N>, view: &View, palette: &Palette, before: Option<Cell>) -> Cell {
    let afar = Afar::new(points);
    let held = before
        .and_then(|cell| palette.read(Family::Letters, cell))
        .map(|(number, front, back)| view.judge(&afar, palette, number.into(), (front, back)));
    let (_, (front, back, _)) = view.best();
    let (fronts, backs) = (nearest(palette, front), nearest(palette, back));
    let pairs: [_; 16] = core::array::from_fn(|i| (fronts[i / 4], backs[i % 4]));
    let pairs = if palette.plain { &[(1, 0)] } else { &pairs[..] };
    palette.paint(Family::Letters, &palette.settle(points, |aim| view.search(&afar, palette, pairs, aim), held))
}

/// The cell for these subpixels, with the letter it had `before` if that is nearly as good.
pub(super) fn cell(points: &Points<N>, palette: &Palette, before: Option<Cell>) -> Cell {
    let view = View::new(points);
    if !palette.is_full() {
        return in_palette(points, &view, palette, before);
    }
    let (mut number, mut colours) = view.best();
    if let Some(held) = before.and_then(|cell| self::number(cell.glyph)) {
        let old = view.colours(held.into());
        if old.2 - colours.2 <= STEADY * N as f64 {
            (number, colours) = (held.into(), old);
        }
    }
    let [front, back] = [colours.0, colours.1].map(|lab| srgb(from_oklab(lab)));
    Family::Letters.paint(number as u8, front, back)
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_core::Pcg32;
    use omni_maths::space::vec3;
    use proptest::prelude::*;

    fn sketch_of(glyph: char) -> &'static Sketch {
        &SKETCHES[usize::from(number(glyph).unwrap())]
    }

    fn drawn_with(sketch: &Sketch, front: Vec3, back: Vec3) -> Points<N> {
        let way = front - back;
        let ink = |way: f64| sketch.ink.map(|ink| ink * way as f32);
        Points {
            mean: back + way * sketch.share,
            off: [ink(way.x), ink(way.y), ink(way.z)],
            light: Vec3::ZERO,
            place: (0, 0),
        }
    }

    #[test]
    fn mirrored_letters_have_mirrored_ink() {
        for pair in ["/\\", "()", "<>", "||", "HH", "oo", "88"] {
            let mut pair = pair.chars().map(sketch_of);
            let (left, right) = (pair.next().unwrap(), pair.next().unwrap());
            let same = |i: usize| (left.ink[i] - right.ink[i / WIDE * WIDE + WIDE - 1 - i % WIDE]).abs() < 1e-6;
            assert!((0..N).all(same), "{}", char::from(left.glyph));
        }
    }

    /// A straight stroke covers a rectangle with a half circle at each end.
    #[test]
    fn the_pen_covers_as_much_as_it_should() {
        for (glyph, length) in [('/', 157.0), ('\\', 157.0)] {
            let area = 2.0 * PEN * omni_maths::real::sqrt(length) + core::f64::consts::PI * PEN * PEN;
            assert!((sketch_of(glyph).share * 128.0 / area - 1.0).abs() < 0.05, "{glyph}");
        }
        assert_eq!(glyph(0), ' ');
        assert_eq!((glyph(200), number('é')), (' ', None));
    }

    #[test]
    fn every_letter_is_read_back() {
        let (front, back) = (vec3(0.75, 0.05, 0.05), vec3(0.4, -0.03, -0.05));
        for sketch in &SKETCHES[1..] {
            for (front, back) in [(front, back), (back, front)] {
                let cell = cell(&drawn_with(sketch, front, back), &Palette::full(), None);
                assert_eq!(cell.glyph, char::from(sketch.glyph));
                assert_eq!((cell.front, cell.back), (Some(srgb(from_oklab(front))), Some(srgb(from_oklab(back)))));
            }
        }
    }

    proptest! {
        #[test]
        fn no_letter_is_better(seed: u64, contrast in 0.0..0.9f64) {
            let mut rng = Pcg32::new(seed, 4);
            let mut off = [(); 3].map(|()| [(); N].map(|()| ((rng.next_f64() - 0.5) * contrast) as f32));
            for off in &mut off {
                let mean = off.iter().sum::<f32>() / N as f32;
                off.iter_mut().for_each(|x| *x -= mean);
            }
            let points = Points { mean: vec3(0.6, 0.02, -0.03), off, light: Vec3::ZERO, place: (0, 0) };
            let view = View::new(&points);
            let (_, (front, back, error)) = view.best();
            prop_assert!((0..COUNT).all(|n| view.colours(n).2 >= error - 1e-9));
            // The short formula says what adding up all subpixels says.
            let (number, _) = view.best();
            let long: f64 = (0..N)
                .map(|i| {
                    let drawn = f64::from(SKETCHES[number].ink[i]) + SKETCHES[number].share;
                    squared(points.mean + vector(off.map(|off| off[i])) - back.towards(front, drawn))
                })
                .sum();
            prop_assert!((long - error).abs() < 1e-5, "{long} {error}");
        }
    }
}
