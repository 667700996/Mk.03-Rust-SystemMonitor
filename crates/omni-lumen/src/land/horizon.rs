//! How much of the sky the land hides, and the light that is left.
//!
//! From every sample the horizon is found in sixteen directions. All samples in line with a direction are swept in one
//! go, from the far end: what can be a horizon to anybody further on is the upper hull of the line so far, and a sample
//! that is added to it throws out for good what it hides[^h]. So a direction takes time in proportion to the samples,
//! nothing is left to chance, and nothing is out of reach.
//!
//! The horizons depend on the land only. Under a sky they become light: for every sample the vector sum of all light
//! that arrives over its horizons. The scalar product with a normal is then what falls on a surface. This is exact, not
//! an approximation, as long as the surface itself is part of the horizon, which it is.
//!
//! [^h]: V. Timonen, J. Westerholm, *Scalable height field self-shadowing*, Computer Graphics Forum 29, 2010.

use super::field::Field;
use super::sky::Sky;
use crate::light::Light;
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::TAU;
use omni_core::math::inverse_sqrt;
use omni_maths::real::{pow, sin_cos, sqrt};
use omni_maths::space::{Vec3, vec3};

/// In how many directions the horizon is known.
pub const DIRECTIONS: usize = 16;
const REACH: isize = 6; // the longest step: the longer, the closer it comes to the direction it stands for
const STEPS: usize = 32; // in which the light over a horizon is summed up, by the sine of the height

fn direction(number: usize) -> Vec3 {
    let (sin, cos) = sin_cos(number as f64 * TAU / DIRECTIONS as f64);
    vec3(cos, 0.0, sin)
}

/// The step in the grid, columns and rows, that comes closest to a direction in the world.
fn step(towards: Vec3, spacing: [f64; 2]) -> [isize; 2] {
    let sign = [towards.x, towards.z].map(f64::signum);
    let (mut best, mut step) = (0.0, [0, 0]);
    for size in 1..=2 * REACH {
        for across in (size - REACH).max(0)..=size.min(REACH) {
            let way = vec3(across as f64 * spacing[0] * sign[0], 0.0, (size - across) as f64 * spacing[1] * sign[1]);
            let closest = way.dot(towards) * inverse_sqrt(way.dot(way));
            // Of steps in the same direction the shortest came first.
            if closest > best + 1e-9 {
                (best, step) = (closest, [across * sign[0] as isize, (size - across) * sign[1] as isize]);
            }
        }
    }
    step
}

/// The horizon around every sample of a land.
#[derive(Clone, Debug, PartialEq)]
pub struct Horizons {
    sines: Vec<[f32; DIRECTIONS]>, // of the angles from the level to the horizon, for every sample
}

impl Horizons {
    /// Looks around from every sample.
    pub fn new(field: &Field) -> Self {
        let mut sines = vec![[0.0; DIRECTIONS]; field.rows() * field.columns()];
        for number in 0..DIRECTIONS {
            sweep(field, step(direction(number), field.spacing()), |sample, slope| {
                sines[sample][number] = (slope * inverse_sqrt(1.0 + slope * slope)) as f32;
            });
        }
        Self { sines }
    }
}

/// Tells for every sample how steeply the horizon rises in the direction of a step; zero where nothing does.
fn sweep(field: &Field, [across, down]: [isize; 2], mut tell: impl FnMut(usize, f64)) {
    let (columns, rows) = (field.columns() as isize, field.rows() as isize);
    // A step is walked in parts, so that no column is jumped over, or no row if it goes along the columns.
    let parts = across.abs().max(down.abs());
    let [wide, deep] = field.spacing();
    let (x, z) = (across as f64 * wide, down as f64 * deep);
    let stride = sqrt(x * x + z * z) / parts as f64;
    let inside = |column: isize, row: isize| (0..columns).contains(&column) && (0..rows).contains(&row);
    // Between two samples the line is as high as the chord.
    let height = |column: isize, row: isize, part: isize| {
        let (c, r) = (column * parts + across * part, row * parts + down * part);
        let (left, back) = (c.div_euclid(parts), r.div_euclid(parts));
        let (right, front) = (left + isize::from(c % parts != 0), back + isize::from(r % parts != 0));
        let share = (c.rem_euclid(parts) + r.rem_euclid(parts)) as f64 / parts as f64;
        let sample = |c: isize, r: isize| inside(c, r).then(|| field.sample(r as usize, c as usize)).flatten();
        Some(sample(left, back)? * (1.0 - share) + sample(right, front)? * share)
    };
    let mut hull: Vec<[f64; 2]> = Vec::new();
    for start in 0..columns * rows {
        let (mut column, mut row) = (start % columns, start / columns);
        if inside(column + across, row + down) {
            continue;
        }
        hull.clear();
        let mut walked = 0.0;
        let mut part = parts - 1;
        while inside(column, row) {
            if let Some(height) = height(column, row, part) {
                let slope = |from: &[f64; 2]| (from[1] - height) / (walked - from[0]);
                while hull.len() > 1 && slope(&hull[hull.len() - 2]) >= slope(&hull[hull.len() - 1]) {
                    hull.pop();
                }
                if part == 0 {
                    tell((row * columns + column) as usize, hull.last().map_or(0.0, slope).max(0.0));
                }
                hull.push([walked, height]);
            }
            walked += stride;
            if part == 0 {
                (column, row, part) = (column - across, row - down, parts);
            }
            part -= 1;
        }
    }
}

/// Light as a vector for each colour: what falls on a surface is the scalar product with its normal.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flow {
    x: Light,
    y: Light,
    z: Light,
}

impl Flow {
    fn plus(self, other: Self, times: f64) -> Self {
        Self { x: self.x + other.x * times, y: self.y + other.y * times, z: self.z + other.z * times }
    }

    /// What falls on a surface with this normal.
    pub fn on(&self, normal: Vec3) -> Light {
        (self.x * normal.x + self.y * normal.y + self.z * normal.z).map(|light| light.max(0.0))
    }
}

/// The light of the sky over all of the land.
#[derive(Clone, Debug, PartialEq)]
pub struct Skylight {
    flows: Vec<Flow>,
    columns: usize,
    /// What falls on level ground with nothing in the way, from the sun or the moon as well.
    pub level: Light,
    /// What light has to be multiplied with so that white ground is about as bright as the white of a screen. An eye
    /// does not adapt to the dark completely: a night with a moon comes out darker than a day.
    pub exposure: f64,
}

impl Skylight {
    /// The light of a sky. What is below the horizon shines as well, with the light that `ground` says.
    pub fn new(field: &Field, horizons: &Horizons, sky: &Sky, ground: Light) -> Self {
        let direct = sky.direct(0.0) * sky.lamp().y.max(0.0);
        Self::under(field, horizons, |towards| sky.glow(towards), direct, ground)
    }

    fn under(field: &Field, horizons: &Horizons, sky: impl Fn(Vec3) -> Light, direct: Light, ground: Light) -> Self {
        let sector = TAU / DIRECTIONS as f64;
        // For every direction and height of the horizon the light above it, and of the ground below: level and upright
        // part.
        let tables: Vec<[[Light; 2]; STEPS + 1]> = (0..DIRECTIONS)
            .map(|number| {
                let level = direction(number);
                let mut table = [[Light::ZERO; 2]; STEPS + 1];
                let slice = |step: usize, light: &dyn Fn(Vec3) -> Light| {
                    let sine = (step as f64 + 0.5) / STEPS as f64;
                    let cosine = sqrt(1.0 - sine * sine);
                    let light = light(level * cosine + Vec3::UP * sine) * (sector / STEPS as f64);
                    [light * cosine, light * sine]
                };
                for step in (0..STEPS).rev() {
                    let above = slice(step, &sky);
                    table[step] = [table[step + 1][0] + above[0], table[step + 1][1] + above[1]];
                }
                let mut below = [Light::ZERO; 2];
                for (step, entry) in table.iter_mut().enumerate() {
                    *entry = [entry[0] + below[0], entry[1] + below[1]];
                    let more = slice(step.min(STEPS - 1), &|_| ground);
                    below = [below[0] + more[0], below[1] + more[1]];
                }
                table
            })
            .collect();
        let flow = |sines: &[f32; DIRECTIONS]| {
            let mut sum = Flow::default();
            for (number, (table, sine)) in tables.iter().zip(sines).enumerate() {
                let at = f64::from(*sine) * STEPS as f64;
                let step = (at as usize).min(STEPS - 1);
                let [level, up] =
                    [0, 1].map(|part: usize| table[step][part].towards(table[step + 1][part], at - step as f64));
                let towards = direction(number);
                sum = sum.plus(Flow { x: level * towards.x, y: up, z: level * towards.z }, 1.0);
            }
            sum
        };
        let level = direct + flow(&[0.0; DIRECTIONS]).y;
        let exposure = 1.8 * pow(level.y.max(1e-12), -0.93);
        Self { flows: horizons.sines.iter().map(flow).collect(), columns: field.columns(), level, exposure }
    }

    /// The light at a place in the grid, column and row, which must be in it.
    pub fn at(&self, [column, row]: [f64; 2]) -> Flow {
        let (left, back) = (column as usize, row as usize);
        let (u, v) = (column - left as f64, row - back as f64);
        let mut sum = Flow::default();
        for (down, share) in [(0, 1.0 - v), (1, v)] {
            for (right, part) in [(0, 1.0 - u), (1, u)] {
                // On the last row and column the share of what would come next is zero.
                if share * part > 0.0 {
                    sum = sum.plus(self.flows[(back + down) * self.columns + left + right], share * part);
                }
            }
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::heights;
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// The oracle looks at every place on the line, from every sample anew.
        #[test]
        fn a_sweep_finds_the_steepest_look((heights, columns) in heights(), across in -4_isize..5, down in -4_isize..5) {
            prop_assume!(across != 0 || down != 0);
            let field = Field::new(&heights, columns, [1.0, 1.7]).unwrap();
            let rows = field.rows() as isize;
            let parts = across.abs().max(down.abs()) as f64;
            let mut found = vec![f64::NAN; heights.len()];
            sweep(&field, [across, down], |sample, slope| found[sample] = slope);
            for (i, height) in heights.iter().enumerate() {
                if height.is_nan() {
                    prop_assert!(found[i].is_nan());
                    continue;
                }
                let mut steepest: f64 = 0.0;
                for k in 1..60 {
                    let [x, z] = [(i % columns, across), (i / columns, down)].map(|(at, step)| at as f64 + (k * step) as f64 / parts);
                    let (left, back) = ((x + 1e-9).floor(), (z + 1e-9).floor());
                    let share = (x - left).max(z - back);
                    let sample = |c: f64, r: f64| {
                        let inside = c >= 0.0 && r >= 0.0 && c < columns as f64 && r < rows as f64;
                        if inside { heights[r as usize * columns + c as usize] } else { f64::NAN }
                    };
                    let there = if share < 1e-6 {
                        sample(left, back)
                    } else {
                        let next = [x, z].map(|at| (at - 1e-9).ceil());
                        sample(left, back) * (1.0 - share) + sample(next[0], next[1]) * share
                    };
                    let way = (x - (i % columns) as f64).hypot(1.7 * (z - (i / columns) as f64));
                    if there.is_finite() {
                        steepest = steepest.max((there - height) / way);
                    }
                }
                prop_assert!((found[i] - steepest).abs() < 1e-9, "sample {}: {} but {}", i, found[i], steepest);
            }
        }
    }

    /// In a round pit under an even sky the light is that of the cap that is open: pi times the square of its cosine.
    #[test]
    fn light_in_a_pit_has_a_closed_form() {
        let field = Field::new(&[0.0; 4], 2, [1.0, 1.0]).unwrap();
        for sine in [0.0_f32, 0.31, 0.75, 1.0] {
            let horizons = Horizons { sines: vec![[sine; DIRECTIONS]; 4] };
            let light = Skylight::under(&field, &horizons, |_| vec3(1.0, 2.0, 3.0), Light::ZERO, Light::ZERO);
            let expected = core::f64::consts::PI * (1.0 - f64::from(sine) * f64::from(sine));
            let on_level = light.at([0.4, 1.0]).on(Vec3::UP);
            assert!(
                (on_level.x - expected).abs() < 2e-3 && (on_level.z - 3.0 * expected).abs() < 6e-3,
                "{sine}: {on_level:?}"
            );
            assert!((light.level.x - core::f64::consts::PI).abs() < 1e-9);
        }
        // With half of the sky gone, a slope that faces the rest gets more than one that faces the wall.
        let sines = core::array::from_fn(|k| if direction(k).x > 0.01 { 1.0 } else { 0.0 });
        let light = Skylight::under(
            &field,
            &Horizons { sines: vec![sines; 4] },
            |_| vec3(1.0, 1.0, 1.0),
            Light::ZERO,
            Light::ZERO,
        );
        let [away, facing] = [-1.0, 1.0].map(|x| light.at([0.0, 0.0]).on(vec3(x, 1.0, 0.0).unit()).x);
        assert!(away > 2.0 * facing && facing >= 0.0, "{away} {facing}");
    }

    #[test]
    fn steps_come_close_to_the_directions_they_stand_for() {
        for spacing in [[1.0, 1.0], [1.0, 3.0], [2.5, 1.0]] {
            for number in 0..DIRECTIONS {
                let [across, down] = step(direction(number), spacing);
                let way = vec3(across as f64 * spacing[0], 0.0, down as f64 * spacing[1]).unit();
                assert!(way.dot(direction(number)) > 0.99, "{number} with {spacing:?}: {across} {down}");
            }
        }
    }
}
