extern crate std;
use super::*;
use crate::light::{from_oklab, from_srgb, oklab, slope, srgb, through};
use alloc::vec;
use omni_core::Pcg32;
use omni_maths::space::vec3;
use proptest::prelude::*;

/// The first colours of xterm: few, and far apart.
fn sixteen() -> Palette {
    let of = |i: u8, on: u8| [i & 1, i >> 1 & 1, i >> 2].map(|bit| bit * on);
    let mut colours: Vec<_> = (0..8).map(|i| of(i, 205)).chain((0..8).map(|i| of(i, 255))).collect();
    (colours[4], colours[7], colours[8], colours[12]) = ([0, 0, 238], [229; 3], [127; 3], [92, 92, 255]);
    Palette::of(&colours)
}

const BLOCKS: [Family; 5] = [Family::Half, Family::Quadrant, Family::Sextant, Family::Octant, Family::Braille];

fn family() -> impl Strategy<Value = Family> {
    (0usize..5).prop_map(|i| BLOCKS[i])
}

/// A colour of middling strength, which every screen has.
fn colour(rng: &mut Pcg32) -> Vec3 {
    let mut part = |from: f64, to: f64| from + (to - from) * rng.next_f64();
    vec3(part(0.35, 0.85), part(-0.06, 0.06), part(-0.06, 0.06))
}

/// A step of at most half the size in every channel.
fn noise(rng: &mut Pcg32, size: f64) -> Vec3 {
    let mut part = || (rng.next_f64() - 0.5) * size;
    vec3(part(), part(), part())
}

/// `columns` cells of three colours, laid out at random, under some noise.
fn motley(seed: u64, family: Family, columns: usize, grain: f64) -> Picture {
    let mut rng = Pcg32::new(seed, 1);
    let (wide, high) = family.grid();
    let colours = [colour(&mut rng), colour(&mut rng), colour(&mut rng)];
    let mut pixel = |_| {
        let base = colours[rng.next_u32() as usize % 3];
        from_oklab(base + noise(&mut rng, grain)).map(|c| c.clamp(0.0, 1.0))
    };
    Picture { width: wide * columns, pixels: (0..wide * columns * high).map(&mut pixel).collect() }
}

/// The subpixels of a cell in the first row, in OKLab.
fn subpixels(picture: &Picture, family: Family, column: usize) -> Vec<Vec3> {
    let (wide, high) = family.grid();
    let at = |i: usize| i / wide * picture.width + column * wide + i % wide;
    (0..wide * high).map(|i| oklab(picture.pixels[at(i)])).collect()
}

/// The squared error of a pattern if each group has its mean, straight from the definition.
fn error(points: &[Vec3], pattern: u8) -> f64 {
    [0, 1].map(|side| {
        let group = || points.iter().enumerate().filter(move |(i, _)| pattern >> i & 1 == side).map(|(_, p)| *p);
        let mean = group().fold(Vec3::ZERO, |a, b| a + b) / group().count().max(1) as f64;
        group().map(|p| squared(p - mean)).sum::<f64>()
    })[0..]
        .iter()
        .sum()
}

fn least_error(points: &[Vec3]) -> f64 {
    (0..1u32 << points.len()).map(|pattern| error(points, pattern as u8)).fold(f64::INFINITY, f64::min)
}

/// The light of a screen of cells, from a distance.
fn from_afar(cells: &Cells, family: Family) -> Light {
    let light = |colour: Option<[u8; 3]>| from_srgb(colour.unwrap_or([0; 3]));
    let one = |cell: &Cell| {
        let drawn = family.pattern(cell.glyph).map_or(0, u8::count_ones);
        let (wide, high) = family.grid();
        light(cell.back).towards(light(cell.front.or(cell.back)), f64::from(drawn) / (wide * high) as f64)
    };
    cells.cells.iter().map(one).fold(Vec3::ZERO, |a, b| a + b) / cells.cells.len() as f64
}

/// Rounding to bytes and to `f32` may cost this much.
const ROUNDING: f64 = 5e-5;

proptest! {
    #[test]
    fn no_grouping_is_better(seed: u64, family in family(), grain in 0.0..0.3f64) {
        let picture = motley(seed, family, 3, grain);
        for (column, cell) in fit(&picture, family, &Palette::full(), None).cells.iter().enumerate() {
            let points = subpixels(&picture, family, column);
            let pattern = family.pattern(cell.glyph).unwrap();
            let least = least_error(&points);
            prop_assert!(error(&points, pattern) <= least + ROUNDING, "{cell:?}: {} {least}", error(&points, pattern));
            // The colours are those of the groups.
            let shown = |i: usize| if pattern >> i & 1 == 1 { cell.front } else { cell.back }.unwrap();
            let seen = points.iter().enumerate().map(|(i, p)| squared(*p - oklab(from_srgb(shown(i))))).sum::<f64>();
            prop_assert!(seen <= least + 8.0 * ROUNDING, "{cell:?}: {seen} {least}");
        }
    }

    #[test]
    fn a_glyph_changes_if_and_only_if_it_pays(seed: u64, family in family(), grain in 0.0..0.1f64) {
        let (old, new) = (motley(seed, family, 6, 0.0), motley(seed, family, 6, grain));
        let before = fit(&old, family, &Palette::full(), None);
        let after = fit(&new, family, &Palette::full(), Some(&before));
        for (column, (was, is)) in before.cells.iter().zip(&after.cells).enumerate() {
            let points = subpixels(&new, family, column);
            let price = |cell: &Cell| error(&points, family.pattern(cell.glyph).unwrap()) - least_error(&points);
            let steady = STEADY * points.len() as f64;
            prop_assert!(price(is) <= steady + ROUNDING);
            // Dots may trade places with their ground, to stay the lighter ones.
            prop_assert!(is.glyph == was.glyph || price(was) > steady - ROUNDING || family == Family::Braille);
        }
    }

    #[test]
    fn neighbours_mix_what_a_palette_lacks(seed: u64, family in family(), xterm: bool) {
        let (wide, high) = family.grid();
        let light = from_oklab(colour(&mut Pcg32::new(seed, 2)));
        let picture = Picture { width: 4 * wide, pixels: vec![light; 16 * wide * high] };
        let mixed = if xterm { Palette::xterm() } else { sixteen() };
        let mut bare = mixed.clone();
        bare.mix = 0.0;
        let [with, without] = [mixed, bare].map(|palette| {
            through(&slope(oklab(light)), from_afar(&fit(&picture, family, &palette, None), family) - light).length()
        });
        prop_assert!(with <= without + 1e-6, "{with} {without}");
    }

    #[test]
    fn with_a_limit_only_what_goes_together_shares_a_cell(seed: u64, family in family(), reach in 0.0..0.3f64) {
        let picture = motley(seed, family, 6, 0.1);
        let (wild, calm) = (Palette::xterm(), Palette::xterm().calm(0.5, reach));
        let before = fit(&picture, family, &wild, None);
        for (column, cell) in fit(&picture, family, &calm, Some(&before)).cells.iter().enumerate() {
            let points = subpixels(&picture, family, column);
            let mean = points.iter().fold(Vec3::ZERO, |a, b| a + *b) / points.len() as f64;
            let own = points.iter().map(|p| (*p - mean).length()).fold(0.0, f64::max);
            let [front, back] = [cell.front.or(cell.back), cell.back].map(|c| oklab(from_srgb(c.unwrap())));
            prop_assert!((front - back).length() <= 2.0 * own + reach + 1e-4, "{cell:?} {own} {reach}");
        }
        // Where there is nothing to see there is no pattern larger than a cell.
        let (wide, high) = family.grid();
        let even = Picture { width: 4 * wide, pixels: vec![picture.pixels[0]; 16 * wide * high] };
        let pair = |cell: &Cell| cell.front.max(cell.back).zip(cell.front.or(cell.back).min(cell.back));
        let cells = fit(&even, family, &calm, None).cells;
        prop_assert!(cells.iter().all(|cell| pair(cell) == pair(&cells[0])));
    }

    #[test]
    fn a_colour_that_the_palette_has_is_left_alone(at in 0usize..240, family in family()) {
        let palette = Palette::xterm();
        let level = |step: usize| if step == 0 { 0 } else { 55 + 40 * step as u8 };
        let colour = if at < 216 { [at / 36, at / 6 % 6, at % 6].map(level) } else { [8 + 10 * (at - 216) as u8; 3] };
        prop_assert_eq!(palette.index(colour), Some(at));
        let picture = Picture { width: 8, pixels: vec![from_srgb(colour); 8 * 12] };
        let cells = fit(&picture, family, &palette, None).cells;
        let plain = Cell { glyph: ' ', front: None, back: Some(colour) };
        prop_assert!(cells.iter().all(|cell| *cell == plain));
    }
}

/// However close together the colours of a cell must be, an edge is an edge.
#[test]
fn no_limit_blurs_an_edge() {
    let pixels = [[0; 3], [255; 3]].map(from_srgb).repeat(4);
    let cells = fit(&Picture { width: 2, pixels }, Family::Octant, &Palette::xterm().calm(0.5, 0.0), None).cells;
    let mut colours = [cells[0].front, cells[0].back];
    colours.sort_unstable();
    assert_eq!(colours, [Some([0; 3]), Some([255; 3])]);
}

/// Every character, drawn in two colours, is found again; where the groups are the same the colours may be exchanged.
#[test]
fn what_was_drawn_with_characters_is_read_back() {
    let (light, dark) = ([240, 200, 90], [20, 60, 130]);
    for family in BLOCKS {
        let (wide, high) = family.grid();
        for pattern in 1..((1u32 << (wide * high)) - 1) as u8 {
            let paint = |i: usize| from_srgb(if pattern >> i & 1 == 1 { light } else { dark });
            let picture = Picture { width: wide, pixels: (0..wide * high).map(paint).collect() };
            for palette in [Palette::full(), Palette::of(&[dark, [90; 3], light])] {
                let cell = fit(&picture, family, &palette, None).cells[0];
                let found = family.pattern(cell.glyph).unwrap();
                if cell.front == Some(light) {
                    assert_eq!((found, cell.back), (pattern, Some(dark)), "{family:?}");
                } else {
                    let rest = family.pattern(family.glyph(!pattern & (u8::MAX >> (8 - wide * high))));
                    assert_eq!((Some(found), cell.front, cell.back), (rest, Some(dark), Some(light)), "{family:?}");
                }
            }
        }
    }
}

#[test]
fn noise_that_nobody_sees_moves_nothing() {
    let grain = |seed| {
        let mut rng = Pcg32::new(seed, 5);
        let light = |_| from_oklab(vec3(0.6, 0.03, -0.05) + noise(&mut rng, 0.02));
        Picture { width: 80, pixels: (0..80 * 40).map(light).collect() }
    };
    let glyphs = |cells: &Cells| cells.cells.iter().map(|cell| cell.glyph).collect::<Vec<_>>();
    for (family, palette, most) in [
        (Family::Octant, Palette::full(), 0),
        (Family::Letters, Palette::full(), 0),
        (Family::Octant, Palette::xterm(), 10),
        (Family::Sextant, sixteen(), 10),
    ] {
        let first = fit(&grain(1), family, &palette, None);
        let changed = |before| {
            let now = glyphs(&fit(&grain(2), family, &palette, before));
            now.iter().zip(glyphs(&first)).filter(|(now, was)| *now != was).count()
        };
        let (held, free) = (changed(Some(&first)), changed(None));
        assert!(free * 5 > first.cells.len() && held * 100 <= first.cells.len() * most, "{family:?} {held} {free}");
    }
}

#[test]
fn ink_and_paper_give_every_shade_its_share_of_dots() {
    let palette = Palette::plain([255; 3], [0; 3]);
    for (family, close) in
        [(Family::Half, 0.2), (Family::Sextant, 0.1), (Family::Octant, 0.06), (Family::Braille, 0.06)]
    {
        let (wide, high) = family.grid();
        for step in 0..=20 {
            let shade = f64::from(step) / 20.0;
            let picture = Picture { width: 4 * wide, pixels: vec![vec3(shade, shade, shade); 16 * wide * high] };
            let cells = fit(&picture, family, &palette, None).cells;
            assert!(cells.iter().all(|cell| (cell.front, cell.back) == (None, None)));
            let drawn: u32 = cells.iter().map(|cell| family.pattern(cell.glyph).unwrap().count_ones()).sum();
            let share = f64::from(drawn) / (16 * wide * high) as f64;
            assert!((share - shade).abs() < close, "{family:?} {shade} {share}");
        }
    }
}

#[test]
fn every_size_and_every_light_has_cells() {
    let odd = [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e300, 0.5];
    for family in BLOCKS.into_iter().chain([Family::Letters]) {
        let (wide, high) = family.grid();
        for palette in [Palette::full(), sixteen(), Palette::plain([9; 3], [250; 3]), Palette::of(&[[1; 3]])] {
            for (width, height) in [(0, 0), (1, 1), (5, 13), (9, 3)] {
                let light = |i: usize| vec3(odd[i % 6], odd[i / 6 % 6], odd[(i * 5 + 1) % 6]);
                let picture = Picture { width, pixels: (0..width * height).map(light).collect() };
                let cells = fit(&picture, family, &palette, None);
                assert_eq!(cells.cells.len(), width.div_ceil(wide) * height.div_ceil(high));
                assert_eq!(cells.width, width.div_ceil(wide));
                let rows = (0..99).flat_map(|row| fit_row(&picture, row, family, &palette, None));
                assert_eq!(rows.collect::<Vec<_>>(), cells.cells);
                // Another screen, or one that was cut short, is no help and no harm.
                let other = Cells { width: 77, cells: cells.cells.clone() };
                assert_eq!(fit(&picture, family, &palette, Some(&other)), cells);
                let short = Cells { width: cells.width, cells: cells.cells.iter().take(1).copied().collect() };
                assert_eq!(fit(&picture, family, &palette, Some(&short)), cells);
            }
        }
    }
}

#[test]
fn edges_go_on_beyond_the_picture() {
    let mut picture = Picture::dark(3, 5);
    picture.pixels.fill(from_srgb([200, 10, 10]));
    let cells = fit(&picture, Family::Octant, &Palette::full(), None);
    assert!(cells.cells.iter().all(|cell| cell.back == Some([200, 10, 10]) && cell.glyph == ' '), "{cells:?}");
    assert_eq!(srgb(picture.pixels[0]), [200, 10, 10]);
}
