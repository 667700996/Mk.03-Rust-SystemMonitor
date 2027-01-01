//! The best pair out of a given set of colours, together with the groups.
//!
//! With the pair fixed, each subpixel takes the closer colour. But the 240 colours of xterm make 28,680 pairs. Let `m` be
//! the error if every subpixel had its closest colour of all. A colour that is used at all costs some subpixel at least
//! `e = min (distance to this colour - distance to the closest)` more. In a pair where both are used it is two different
//! subpixels that pay, so no pair costs less than `m + e₁ + e₂`. Colours are taken in the order of `e`, and as soon as
//! that sum reaches the best pair so far, so do all sums after it.
//!
//! **Dithering.** From a distance only the mean light of a cell is left. So the error has a second part: [`EYE`] times
//! that of the mean, for every subpixel. Light adds up in linear numbers, but how much a difference shows is a question
//! for OKLab, so it is measured by the derivative of OKLab at the place of the cell. That keeps it a squared length, and
//! the mean depends only on *how many* subpixels take each colour. For every number the best choice is those that lose
//! least by it, so one sort finds the best groups for both parts together. Bayer's order says who goes first among
//! those that lose about the same: a loss has to be larger by [`TEXTURE`] of the squared contrast to outweigh all of
//! it. Only there is the result not the best of all: where the area is not flat, each exchange may cost so much.
//!
//! In a flat area dithering never brings the mean of a cell farther from the truth. For if `F` is the fine error and `M`
//! that of the mean, the choice with it has `F₁ + wM₁ ≤ F₀ + wM₀`, the one without has `F₀ ≤ F₁`, so `M₁ ≤ M₀`.
//!
//! What a cell still lacks is made up among its neighbours, without asking them. It looks for a second choice that aims
//! as far beyond the truth as the first fell short. Between both means lies a point closest to the truth, a part `f` of
//! the way; the second is taken in that share of all places, in Bayer's order again. Over 4 x 4 cells of one colour the
//! share is `f` rounded to sixteenths, never more than `2f`, so their mean is as close as that of the first choice or
//! closer. A lack too small to be seen is left, so a colour that the palette has stays as it is.

use super::{Cell, Family, Points, STEADY, bayer, squared, vector};
use crate::light::{Light, Matrix, from_srgb, oklab, slope, through};
use alloc::vec::Vec;
use omni_maths::space::Vec3;

/// How much more the mean of a cell counts than one of its subpixels.
pub(super) const EYE: f64 = 4.0;
/// The same with ink and paper alone, where there is no closer colour to be had, only the right number of dots.
const EYE_FOR_INK: f64 = 64.0;
/// How large a difference in loss Bayer's order may overrule, as a share of the squared contrast of the pair.
const TEXTURE: f32 = 0.5;
/// How much more than the best a cell from before may cost before it is given up, besides [`STEADY`]. A palette has
/// large steps, and which of two poor choices is the better one changes easily.
const LOYALTY: f64 = 1.25;

/// The colours that a terminal can show.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    colours: Vec<[u8; 3]>,
    pub(super) labs: Vec<Vec3>, // the same in OKLab
    narrow: Vec<[f32; 3]>,      // the same again, for comparing many at once
    pub(super) lights: Vec<Light>,
    pub(super) plain: bool, // the terminal knows no colours but its own two: paper first, then ink
    /// How freely colours it lacks are mixed from those it has: how much more the mean of a cell counts than one of its
    /// subpixels. A small number mixes only colours that are close to each other, 0 none at all. No pattern moves with
    /// time, so animations keep still.
    pub mix: f64,
    /// How much farther apart, in OKLab, the two colours of a cell may be than its own subpixels are. Without a limit a
    /// dark blue is best made of violet and green, which is right from a distance and restless from nearby. With a
    /// limit, cells do not take turns for the sake of their neighbours either.
    pub reach: f64,
}

impl Palette {
    /// Every colour.
    #[must_use]
    pub fn full() -> Self {
        Self::of(&[])
    }

    /// Only these colours, the first 256 of them. None at all means that there is no limit, as in [`Palette::full`].
    #[must_use]
    pub fn of(colours: &[[u8; 3]]) -> Self {
        let colours = colours[..colours.len().min(256)].to_vec();
        let lights: Vec<Light> = colours.iter().map(|&colour| from_srgb(colour)).collect();
        let labs: Vec<Vec3> = lights.iter().map(|&light| oklab(light)).collect();
        let narrow = labs.iter().map(|&lab| narrow(lab)).collect();
        Self { colours, labs, narrow, lights, plain: false, mix: EYE, reach: f64::INFINITY }
    }

    /// The colours 16 to 255 of xterm: a cube of 6 x 6 x 6 and 24 greys. The first 16 differ among terminals.
    #[must_use]
    pub fn xterm() -> Self {
        let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
        let cube = (0..216).map(|i| [i / 36, i / 6 % 6, i % 6].map(level));
        let greys = (0..24).map(|i| [8 + 10 * i; 3]);
        Self::of(&cube.chain(greys).collect::<Vec<_>>())
    }

    /// No colours at all, on a terminal that writes in `ink` on `paper`. The cells say nothing of either.
    #[must_use]
    pub fn plain(ink: [u8; 3], paper: [u8; 3]) -> Self {
        Self { plain: true, mix: EYE_FOR_INK, ..Self::of(&[paper, ink]) }
    }

    /// The same colours, but only such are mixed as go together: see `mix` and `reach`.
    #[must_use]
    pub fn calm(self, mix: f64, reach: f64) -> Self {
        Self { mix, reach, ..self }
    }

    /// The place of a colour in the palette. For [`Palette::xterm`] add 16 to get its number.
    pub fn index(&self, colour: [u8; 3]) -> Option<usize> {
        self.colours.iter().position(|&c| c == colour)
    }

    pub(super) fn is_full(&self) -> bool {
        self.colours.is_empty()
    }

    pub(super) fn paint(&self, family: Family, choice: &Choice) -> Cell {
        if self.plain {
            return Cell { glyph: family.glyph(choice.shape), front: None, back: None };
        }
        family.paint(choice.shape, self.colours[choice.front], self.colours[choice.back])
    }

    /// The shape and the places of front and back of a cell, if it can have come from this palette.
    pub(super) fn read(&self, family: Family, cell: Cell) -> Option<(u8, usize, usize)> {
        let shape = family.pattern(cell.glyph)?;
        if self.plain {
            return Some((shape, 1, 0));
        }
        let back = self.index(cell.back?)?;
        Some((shape, cell.front.map_or(Some(back), |front| self.index(front))?, back))
    }

    /// Settles on a cell: the best one that `search` finds for an aim, or for the sake of its neighbours a second
    /// one, or the one that was `held`, if that is nearly as good as either.
    pub(super) fn settle<const N: usize>(
        &self,
        points: &Points<N>,
        mut search: impl FnMut(Vec3) -> Choice,
        held: Option<Choice>,
    ) -> Choice {
        let eye = self.mix;
        let near = |best: &Choice, aim: Vec3| {
            held.filter(|held| held.cost::<N>(aim, eye) <= LOYALTY * best.cost::<N>(aim, eye) + STEADY * N as f64)
        };
        let first = search(Vec3::ZERO);
        if let Some(held) = near(&first, Vec3::ZERO) {
            return held;
        }
        let beyond = -first.miss;
        if self.mix <= 0.0 || self.reach.is_finite() || squared(beyond) < STEADY / 4.0 {
            return first;
        }
        let second = search(beyond);
        let way = second.miss - first.miss;
        let (column, row) = points.place;
        let phase = (f64::from(bayer(column, row)) + 0.5) / 16.0;
        let choice = if beyond.dot(way) > phase * squared(way) { second } else { first };
        near(&second, beyond).or(near(&choice, Vec3::ZERO)).unwrap_or(choice)
    }
}

/// How light looks from a distance, in the place of a cell.
pub(super) struct Afar {
    light: Light,
    slope: Matrix,
}

impl Afar {
    pub(super) fn new<const N: usize>(points: &Points<N>) -> Self {
        Self { light: points.light, slope: slope(points.mean) }
    }

    /// By how much a light misses that of the cell.
    pub(super) fn miss(&self, light: Light) -> Vec3 {
        through(&self.slope, light - self.light)
    }
}

/// A character in two colours of a palette.
#[derive(Clone, Copy, Debug)]
pub(super) struct Choice {
    pub(super) shape: u8, // the pattern, or the number of the letter
    pub(super) front: usize,
    pub(super) back: usize,
    pub(super) fine: f64,  // the squared error over the subpixels
    pub(super) miss: Vec3, // by how much it misses the light of the cell from a distance
}

impl Choice {
    pub(super) fn cost<const N: usize>(&self, aim: Vec3, eye: f64) -> f64 {
        self.fine + eye * N as f64 * squared(aim - self.miss)
    }
}

/// A colour that may be part of the best pair.
#[derive(Clone, Copy)]
struct Hope {
    at: usize,
    extra: f32,     // what it costs at least if it is used: `e` above
    miss: [f32; 3], // by how much it misses the aim…
    gap: f32,       // …and the square of that
}

/// Two colours, a pattern, and what that costs.
type Pair = (f32, u8, usize, usize);

/// Looks for the best pair, cell after cell. What it keeps for every colour lies in lanes, to be compared side by side.
pub(super) struct Pairs<'a, const N: usize> {
    palette: &'a Palette,
    family: Family,
    order: [f32; N],     // when each subpixel is filled if nothing else decides, from 0 to `TEXTURE`
    far: Vec<f32>,       // how far the colours are from the first subpixel, squared, then from the next
    miss: Vec<[f32; 3]>, // by how much each colour misses the light of the cell
    alone: Vec<f32>,     // the squared error of each colour alone
    extra: Vec<f32>,     // what each costs at least in a pair: `e` above
    floor: f32,          // the error if every subpixel had its closest colour: `m` above
    most: f32,           // the squared distance that two colours may have
}

impl<'a, const N: usize> Pairs<'a, N> {
    pub(super) fn new(palette: &'a Palette, family: Family) -> Self {
        let colours = palette.colours.len();
        let lane = |n: usize| alloc::vec![0.0; n * colours];
        let miss = alloc::vec![[0.0; 3]; colours];
        Self {
            palette,
            family,
            order: [0.0; N],
            far: lane(N),
            miss,
            alone: lane(1),
            extra: lane(1),
            floor: 0.0,
            most: 0.0,
        }
    }

    pub(super) fn cell(&mut self, points: &Points<N>, before: Option<Cell>) -> Cell {
        self.measure(points);
        let held = before.and_then(|cell| self.palette.read(self.family, cell));
        let held = held.filter(|(_, front, back)| self.together(*front, *back));
        let held = held.map(|(shape, front, back)| self.judge(shape, front, back));
        self.palette.paint(self.family, &self.palette.settle(points, |aim| self.search(aim), held))
    }

    /// Gets everything ready that does not depend on an aim.
    fn measure(&mut self, points: &Points<N>) {
        let ((wide, high), (column, row)) = (self.family.grid(), points.place);
        self.order = core::array::from_fn(|i| {
            TEXTURE / 16.0 * f32::from(bayer(column * wide + i % wide, row * high + i / wide))
        });
        let afar = Afar::new(points);
        for (miss, light) in self.miss.iter_mut().zip(&self.palette.lights) {
            *miss = narrow(afar.miss(*light));
        }
        self.alone.fill(0.0);
        self.extra.fill(f32::INFINITY);
        self.floor = 0.0;
        self.most = most(points, self.palette.reach);
        let mean = narrow(points.mean);
        for (i, far) in self.far.chunks_exact_mut(self.palette.colours.len()).enumerate() {
            let point = [0, 1, 2].map(|c| mean[c] + points.off[c][i]);
            for (far, lab) in far.iter_mut().zip(&self.palette.narrow) {
                *far = apart(*lab, point);
            }
            let least = least(far);
            self.floor += least;
            for ((alone, extra), far) in self.alone.iter_mut().zip(&mut self.extra).zip(far) {
                *alone += *far;
                *extra = lower(*extra, *far - least);
            }
        }
    }

    fn far(&self, colour: usize) -> [f32; N] {
        core::array::from_fn(|i| self.far[i * self.palette.colours.len() + colour])
    }

    fn hope(&self, at: usize, aim: [f32; 3]) -> Hope {
        let miss = [0, 1, 2].map(|c| self.miss[at][c] - aim[c]);
        Hope { at, extra: self.extra[at], miss, gap: miss.iter().map(|x| x * x).sum() }
    }

    fn judge(&self, shape: u8, front: usize, back: usize) -> Choice {
        let (in_front, behind) = (self.far(front), self.far(back));
        let fine = (0..N).map(|i| f64::from(if shape >> i & 1 == 1 { in_front[i] } else { behind[i] })).sum();
        let share = f64::from(shape.count_ones()) / N as f64;
        Choice { shape, front, back, fine, miss: vector(self.miss[back]).towards(vector(self.miss[front]), share) }
    }

    /// The best choice that misses the light of the cell by about `aim`.
    fn search(&self, aim: Vec3) -> Choice {
        let (aim, eye) = (narrow(aim), (self.palette.mix * N as f64) as f32);
        if self.palette.plain {
            let (_, shape, front, back) = self.divide(&self.hope(1, aim), &self.hope(0, aim), eye);
            return self.judge(shape, front, back);
        }
        let costs: Vec<f32> =
            self.alone.iter().zip(&self.miss).map(|(alone, miss)| alone + eye * apart(aim, *miss)).collect();
        let cost = least(&costs);
        let single = costs.iter().position(|c| *c == cost).unwrap_or(0);
        let mut best = (cost, 0, single, single);
        // No cost is negative, so their bits are in the same order as they are.
        let mut order: Vec<u64> = (self.extra.iter().zip(0..))
            .filter(|(extra, _)| self.floor + **extra < cost)
            .map(|(extra, at)| u64::from(extra.to_bits()) << 32 | at)
            .collect();
        order.sort_unstable();
        let hopes: Vec<Hope> = order.into_iter().map(|key| self.hope(key as u32 as usize, aim)).collect();
        for (i, front) in hopes.iter().enumerate() {
            if self.floor + front.extra >= best.0 {
                break;
            }
            for back in &hopes[..i] {
                if self.floor + front.extra + back.extra >= best.0 {
                    break;
                }
                if self.together(front.at, back.at) && !self.hopeless(front, back, eye, best.0) {
                    let pair = self.divide(front, back, eye);
                    best = if pair.0 < best.0 { pair } else { best };
                }
            }
        }
        let (_, shape, front, back) = best;
        if self.turned(shape, front, back) {
            return self.judge(shape ^ (u8::MAX >> (8 - N)), back, front);
        }
        self.judge(shape, front, back)
    }

    /// Whether two colours may share a cell.
    fn together(&self, front: usize, back: usize) -> bool {
        apart(self.palette.narrow[front], self.palette.narrow[back]) <= self.most
    }

    /// Whether front and back should change places: of two ways to say the same there is to be one.
    fn turned(&self, shape: u8, front: usize, back: usize) -> bool {
        if self.family == Family::Braille {
            return self.palette.labs[front].x < self.palette.labs[back].x;
        }
        shape >> (N - 1) & 1 == 1
    }

    /// Whether a pair costs at least `bound`, by its extra and by how close the line between both means comes to the
    /// aim. With a part `s` in front that is at the squared distance `gap - 2 s along + s² way`, least where `s` is
    /// `along / way`.
    #[inline]
    fn hopeless(&self, front: &Hope, back: &Hope, eye: f32, bound: f32) -> bool {
        let spare = bound - self.floor - front.extra - back.extra;
        let (along, way) = lengths(front, back);
        let inside = along > 0.0 && along < way && eye * along * along > (eye * back.gap - spare) * way;
        eye * lower(front.gap, back.gap) >= spare && !inside
    }

    /// The best groups for a pair.
    fn divide(&self, front: &Hope, back: &Hope, eye: f32) -> Pair {
        let (along, way) = lengths(front, back);
        let (in_front, behind) = (self.far(front.at), self.far(back.at));
        let contrast = apart(self.palette.narrow[front.at], self.palette.narrow[back.at]);
        let texture = if self.palette.mix > 0.0 { contrast } else { 0.0 };
        let mut queue = [(0.0, 0); N];
        for i in 0..N {
            let turn = in_front[i] - behind[i] + self.order[i] * texture;
            let mut at = i;
            while at > 0 && turn < queue[at - 1].0 {
                queue[at] = queue[at - 1];
                at -= 1;
            }
            queue[at] = (turn, i);
        }
        let mut fine: f32 = behind.iter().sum();
        let mut best = (fine + eye * back.gap, 0, front.at, back.at);
        let mut shape = 0;
        for (taken, (_, i)) in queue.into_iter().enumerate() {
            shape |= 1 << i;
            fine += in_front[i] - behind[i];
            let part = (taken + 1) as f32 / N as f32;
            let cost = fine + eye * (back.gap + part * (part * way - 2.0 * along));
            if cost < best.0 {
                (best.0, best.1) = (cost, shape);
            }
        }
        best
    }
}

/// The squared distance that the two colours of a cell may have: how far its subpixels are apart at most, and `reach`.
fn most<const N: usize>(points: &Points<N>, reach: f64) -> f32 {
    let far = (0..N).map(|i| squared(vector(points.off.map(|off| off[i])))).fold(0.0, f64::max);
    let most = 2.0 * omni_maths::real::sqrt(far) + reach;
    (most * most) as f32
}

fn narrow(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

/// The product of the ways from `back` to the aim and to `front`, and the square of the latter.
#[inline]
fn lengths(front: &Hope, back: &Hope) -> (f32, f32) {
    let across: f32 = front.miss.iter().zip(&back.miss).map(|(front, back)| front * back).sum();
    (back.gap - across, front.gap + back.gap - 2.0 * across)
}

/// The squared distance of two places.
fn apart([x, y, z]: [f32; 3], [a, b, c]: [f32; 3]) -> f32 {
    (x - a) * (x - a) + (y - b) * (y - b) + (z - c) * (z - c)
}

fn lower(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

/// The least of many numbers, eight at a time.
fn least(numbers: &[f32]) -> f32 {
    let blocks = numbers.chunks_exact(8);
    let rest = blocks.remainder().iter().fold(f32::INFINITY, |a, b| lower(a, *b));
    let mut least = [rest; 8];
    for block in blocks {
        for (least, number) in least.iter_mut().zip(block) {
            *least = lower(*least, *number);
        }
    }
    least.into_iter().fold(rest, lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_core::Pcg32;
    use proptest::prelude::*;

    /// The least cost of all pairs and patterns by definition, and the same with what the order of filling may add.
    fn least_cost<const N: usize>(points: &Points<N>, palette: &Palette, aim: Vec3) -> (f64, f64) {
        let point = |i: usize| points.mean + vector(points.off.map(|off| off[i]));
        let afar = Afar::new(points);
        let colours: Vec<(Vec3, Vec3)> =
            palette.labs.iter().zip(&palette.lights).map(|(lab, light)| (*lab, afar.miss(*light))).collect();
        let within = f64::from(most(points, palette.reach));
        let (mut least, mut most) = (f64::INFINITY, f64::INFINITY);
        for front in &colours {
            for back in colours.iter().filter(|back| squared(front.0 - back.0) <= within) {
                let swaps = if palette.mix > 0.0 { f64::from(TEXTURE) * (N / 2) as f64 } else { 0.0 };
                for pattern in 0..1u32 << N {
                    let shown = |i: usize| if pattern >> i & 1 == 1 { front } else { back };
                    let fine: f64 = (0..N).map(|i| squared(point(i) - shown(i).0)).sum();
                    let mean = (0..N).map(|i| shown(i).1).fold(Vec3::ZERO, |a, b| a + b) / N as f64;
                    let cost = fine + palette.mix * N as f64 * squared(mean - aim);
                    least = least.min(cost);
                    most = most.min(cost + swaps * squared(front.0 - back.0));
                }
            }
        }
        (least, most)
    }

    fn check<const N: usize>(
        family: Family,
        seed: u64,
        noise: f64,
        (mix, reach): (f64, f64),
    ) -> Result<(), TestCaseError> {
        let mut rng = Pcg32::new(seed, 3);
        let mut colours = |n: usize| -> Vec<_> { (0..n).map(|_| [(); 3].map(|()| rng.next_u32() as u8)).collect() };
        let mut palette = Palette::of(&colours(8));
        (palette.mix, palette.reach) = (mix, reach);
        let light = from_srgb(colours(1)[0]);
        let mut off = [(); 3].map(|()| [(); N].map(|()| ((rng.next_f64() - 0.5) * noise) as f32));
        off.iter_mut().for_each(|off| off[N - 1] = -off[..N - 1].iter().sum::<f32>());
        let points = Points::<N> { mean: oklab(light), off, light, place: (seed as usize % 7, 1) };
        let mut pairs = Pairs::<N>::new(&palette, family);
        pairs.measure(&points);
        for aim in [Vec3::ZERO, Vec3::UP * 0.05] {
            let choice = pairs.search(aim);
            let cost = choice.cost::<N>(aim, palette.mix);
            let (least, most) = least_cost(&points, &palette, aim);
            let most = if noise == 0.0 { least } else { most };
            // The search counts in floats of 32 bits.
            let off = 1e-5 + 1e-6 * least;
            prop_assert!(least - off < cost && cost < most + off, "{choice:?} {cost} {least} {most}");
        }
        let bare = palette.clone().calm(0.0, reach);
        let mut plain = Pairs::<N>::new(&bare, family);
        plain.measure(&points);
        let closer = squared(pairs.search(Vec3::ZERO).miss) <= squared(plain.search(Vec3::ZERO).miss) + 1e-6;
        prop_assert!(closer || noise > 0.0);
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]
        #[test]
        fn no_pair_and_no_pattern_is_better(seed: u64, noise in 0.0..0.5f64, flat: bool, near: bool, mix in 0..4u8) {
            let noise = if flat { 0.0 } else { noise };
            let mix = ([0.0, 0.5, 1.0, EYE][usize::from(mix)], if near { 0.15 } else { f64::INFINITY });
            check::<2>(Family::Half, seed, noise, mix)?;
            check::<4>(Family::Quadrant, seed, noise, mix)?;
            check::<6>(Family::Sextant, seed, noise, mix)?;
            check::<8>(Family::Octant, seed, noise, mix)?;
            check::<8>(Family::Braille, seed, noise, mix)?;
        }
    }
}
