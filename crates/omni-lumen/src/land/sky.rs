//! The air, and the light in it.
//!
//! Sunlight on its way through the air is scattered: by the molecules, blue more than five times as much as red, evenly
//! to all sides; by haze, all colours alike and mostly onwards; and ozone takes some of the yellow. A sky is what is
//! scattered into the eye, summed up along the line of sight through a round shell of air that thins out
//! exponentially[^n]; what was scattered before is added as light from all sides. So the colours are not chosen: a low
//! sun is red because its light has come through forty times as much air, and the zenith stays blue in dusk because of
//! the ozone. Opposite the sun stands the moon, and behind both are stars. All light is in units of the sunlight
//! outside the air, and white is what the sun looks like from the ground, halfway up on a clear day.
//! [^n]: T. Nishita et al., *Display of the earth taking into account atmospheric scattering*, SIGGRAPH 1993; for haze,
//! ozone and repeated scattering S. Hillaire, *A scalable and production ready sky and atmosphere rendering technique*,
//! EGSR 2020.

use crate::light::Light;
use alloc::vec::Vec;
use core::f64::consts::{PI, SQRT_2};
use omni_core::math::{clamp, floor, inverse_sqrt};
use omni_core::rng::mix64;
use omni_maths::real::swift::{exp, sqrt};
use omni_maths::real::{asin, cos, pow};
use omni_maths::space::{Vec3, vec3};

const EARTH: f64 = 6371.0; // the radius, in kilometres
const TOP: f64 = 100.0; // where the air ends: only a hundred thousandth of it is left above
const WAVES: [f64; 3] = [0.680, 0.550, 0.440]; // red, green and blue, in micrometres
const HAZE_SCALE: f64 = 1.2; // the height in kilometres at which 1/e of the haze is left
const HAZE: [f64; 2] = [3.996e-3, 0.444e-3]; // what a kilometre of it scatters on a clear day, and what it swallows
const ONWARDS: f64 = 0.8; // how much of that goes onwards rather than to all sides
const OZONE: Light = vec3(0.650e-3, 1.881e-3, 0.085e-3); // what a kilometre swallows in the middle of its layer
const OZONE_LAYER: [f64; 2] = [25.0, 15.0]; // the height of that, and how far above and below there is none
const GROUND: f64 = 0.1; // the part of the light that the ground, most of it water, sends back up
/// The angle in radians from the middle of the sun to its edge. That of the moon is the same, as eclipses show.
pub const DISC: f64 = 0.004_65;
const MOON: f64 = 2.4e-6; // the full moon, as a part of the sun
const FAINTEST: f64 = 5e-14; // a star of magnitude 6.5, which an eye can just see, as a part of the sun
const AIRGLOW: Light = vec3(0.8e-9, 1.1e-9, 1.5e-9); // what shines in the darkest night: the air itself…
const GALAXY: Light = vec3(6.0e-9, 5.0e-9, 5.0e-9); // …and the Milky Way, where it is brightest

/// The height in kilometres at which only 1/e of the molecules is left: k T / m g, at 15 degrees.
fn air_scale() -> f64 {
    1.380_649e-23 * 288.15 / (28.9647 * 1.660_539e-27 * 9.806_65) / 1000.0
}

fn molecules() -> Light {
    // Rayleigh's law, for a kilometre of them at the ground.
    let colour = |wave: f64| {
        // How much the air bends light: E. Peck, K. Reeder, J. Opt. Soc. Am. 62, 1972.
        let wavenumber = 1.0 / (wave * wave);
        let bend = 5_791_817e-8 / (238.0185 - wavenumber) + 167_909e-8 / (57.362 - wavenumber);
        let squared = (1.0 + bend) * (1.0 + bend) - 1.0;
        // Molecules in a cubic metre at the ground, and what they scatter more for not being round.
        let number = 101_325.0 / (1.380_649e-23 * 288.15);
        let uneven = (6.0 + 3.0 * 0.0279) / (6.0 - 7.0 * 0.0279);
        let metres = wave * 1e-6;
        8.0 * PI * PI * PI * squared * squared * uneven / (3.0 * number * metres * metres * metres * metres) * 1000.0
    };
    vec3(colour(WAVES[0]), colour(WAVES[1]), colour(WAVES[2]))
}

type Column = [f64; 3]; // molecules and haze on a way, as kilometres of those at the ground, and ozone as of its layer

fn density(height: f64, scale: f64) -> Column {
    [exp(-height / scale), exp(-height / HAZE_SCALE), (1.0 - (height - OZONE_LAYER[0]).abs() / OZONE_LAYER[1]).max(0.0)]
}

fn way_out(height: f64, up: f64) -> f64 {
    let from = EARTH + height;
    let rise = from * up;
    sqrt(rise * rise + (EARTH + TOP) * (EARTH + TOP) - from * from) - rise
}

fn height_after(height: f64, up: f64, way: f64) -> f64 {
    let from = EARTH + height;
    sqrt(from * from + way * way + 2.0 * from * up * way) - EARTH
}

/// The coordinates from 0 to 1 of the entries of a table, row by row, as [`between`] reads it.
fn entries(rows: usize, columns: usize) -> impl Iterator<Item = [f64; 2]> {
    (0..=rows).flat_map(move |i| (0..=columns).map(move |j| [i as f64 / rows as f64, j as f64 / columns as f64]))
}

fn between<T: Copy>(table: &[T], [rows, columns]: [usize; 2], at: [f64; 2], mix: impl Fn(T, T, f64) -> T) -> T {
    let (x, y) = (clamp(at[0], 0.0, 1.0) * rows as f64, clamp(at[1], 0.0, 1.0) * columns as f64);
    let (i, j) = ((x as usize).min(rows - 1), (y as usize).min(columns - 1));
    let row = |i: usize| {
        let entry = i * (columns + 1) + j;
        mix(table[entry], table[entry + 1], y - j as f64)
    };
    mix(row(i), row(i + 1), x - i as f64)
}

fn blend<T: Copy>(from: [T; 3], to: [T; 3], one: impl Fn(T, T) -> T) -> [T; 3] {
    core::array::from_fn(|k| one(from[k], to[k]))
}

/// Air over a round earth, with its columns worked out in advance.
#[derive(Clone, Debug, PartialEq)]
pub struct Air {
    scale: f64,
    scatter: Light,
    haze: f64,
    columns: Vec<Column>, // to the end of the air, molecules and haze over the density where they begin
    again: Vec<Light>,    // the light scattered twice or more, by height and by the height of the sun
}

impl Air {
    const COLUMNS: [usize; 2] = [32, 64];
    const AGAIN: [usize; 2] = [6, 24];
    const LOFT: f64 = 30.0; // kilometres: what little air is higher up scatters as that here

    /// Air with `haze` times as much haze as on a clear day.
    pub fn new(haze: f64) -> Self {
        let scale = air_scale();
        let columns = entries(Self::COLUMNS[0], Self::COLUMNS[1]).map(|[height, slant]| {
            let height = height * height * TOP;
            let ([air, haze, ozone], here) = (column(height, slant * slant, scale), density(height, scale));
            [air / here[0], haze / here[1], ozone]
        });
        let (scatter, haze, columns) = (molecules(), clamp(haze, 0.0, 1e3), columns.collect());
        let mut air = Self { scale, scatter, haze, columns, again: Vec::new() };
        air.again = entries(Self::AGAIN[0], Self::AGAIN[1])
            .map(|[floor, sun]| (floor * floor * Self::LOFT, 1.5 * sun - 0.5))
            .map(|(height, sun)| air.repeated(height, sun * sun.abs()))
            .collect();
        air
    }

    /// The light that arrives at a height after two scatterings or more, as if from all sides alike. What arrives after
    /// two is summed up over all directions, and which part of any light is scattered again: the rest is a geometric
    /// series.
    fn repeated(&self, height: f64, sun: f64) -> Light {
        const LIFTS: usize = 10;
        const TURNS: usize = 4;
        let from = EARTH + height;
        let (mut twice, mut part) = (Light::ZERO, Light::ZERO);
        for i in 0..LIFTS * TURNS {
            let up = 2.0 * ((i / TURNS) as f64 + 0.5) / LIFTS as f64 - 1.0;
            let turn = cos(PI * ((i % TURNS) as f64 + 0.5) / TURNS as f64);
            let cosine = up * sun + sqrt((1.0 - up * up) * (1.0 - sun * sun)) * turn;
            let under = from * from * up * up - height * (2.0 * EARTH + height);
            let ground = up < 0.0 && under >= 0.0;
            let end = if ground { -from * up - sqrt(under) } else { way_out(height, up) };
            let walk = Walk { height, up, end, steps: 14 };
            let left = walk.through(self, sun, cosine, |step| {
                let scattered = step.passed.times(self.scatters(step.here)) * step.size;
                part += scattered;
                twice += scattered.times(step.sun) / (4.0 * PI);
            });
            if ground {
                let there = (from * sun + end * cosine) / EARTH;
                twice += left.times(self.sunlight(0.0, there)) * (there.max(0.0) * GROUND / PI);
            }
        }
        let all = (LIFTS * TURNS) as f64;
        (twice / all).times((part / all).map(|part| 1.0 / (1.0 - part)))
    }

    fn again(&self, height: f64, sun: f64) -> Light {
        let at = [sqrt(height / Self::LOFT), (sqrt(sun.abs()).copysign(sun) + 0.5) / 1.5];
        between(&self.again, Self::AGAIN, at, Light::towards)
    }

    fn scatters(&self, here: Column) -> Light {
        self.scatter * here[0] + vec3(1.0, 1.0, 1.0) * (HAZE[0] * self.haze * here[1])
    }

    /// The column from a height to the end of the air; `up`, the sine of the angle to the level, must not be negative.
    fn upwards(&self, height: f64, up: f64) -> Column {
        let mix = |a: Column, b: Column, t: f64| blend(a, b, |a, b| a + (b - a) * t);
        let mass = between(&self.columns, Self::COLUMNS, [sqrt(height / TOP), sqrt(up)], mix);
        let here = density(height, self.scale);
        [mass[0] * here[0], mass[1] * here[1], mass[2]]
    }

    /// The part of the light that passes a column.
    fn passes(&self, [air, haze, ozone]: Column) -> Light {
        let hazy = haze * (HAZE[0] + HAZE[1]) * self.haze;
        (self.scatter * air + OZONE * ozone).map(|depth| exp(-(depth + hazy)))
    }

    /// The part of the light of a disc of the size of the sun that reaches a height in kilometres, where `up` is the
    /// sine of the angle from the level to its middle.
    pub fn sunlight(&self, height: f64, up: f64) -> Light {
        let from = EARTH + height;
        let horizon = -sqrt((1.0 - EARTH / from) * (1.0 + EARTH / from));
        let risen = ((up - horizon) / (2.0 * DISC) + 0.5).clamp(0.0, 1.0);
        if risen == 0.0 {
            return Light::ZERO;
        }
        let up = up.max(horizon);
        let column = if up >= 0.0 {
            self.upwards(height, up)
        } else {
            // Down to the lowest point and up again: twice the way from there, less what is behind.
            let lowest = (from * sqrt(1.0 - up * up) - EARTH).max(0.0);
            let (there, behind) = (self.upwards(lowest, 0.0), self.upwards(height, -up));
            [0, 1, 2].map(|k: usize| 2.0 * there[k] - behind[k])
        };
        self.passes(column) * (risen * risen * (3.0 - 2.0 * risen))
    }

    /// The part of the light that is left after `way` kilometres between two heights, near the ground.
    pub fn veil(&self, from: f64, to: f64, way: f64) -> Light {
        let mean = |scale: f64| {
            let (a, b) = (from / scale, to / scale);
            if (b - a).abs() < 1e-3 { exp(-f64::midpoint(a, b)) } else { (exp(-a) - exp(-b)) / (b - a) }
        };
        self.passes([way * mean(self.scale), way * mean(HAZE_SCALE), 0.0])
    }
}

/// A straight way through the air, cut into steps that grow with the distance, for near the eye the air changes most.
struct Walk {
    height: f64,
    up: f64, // the sine of the angle to the level
    end: f64,
    steps: usize,
}

struct Step {
    height: f64,
    here: Column,
    size: f64,
    passed: Light, // the part of the light that gets from here to the beginning
    lamp: f64,     // the sine of its height, for what is up is another direction here than there
    sun: Light,    // the part of its light that gets here
}

impl Walk {
    /// Visits all steps under a lamp at a height and at an angle to the way, and tells what gets through all of it.
    fn through(&self, air: &Air, lamp: f64, cosine: f64, mut visit: impl FnMut(&Step)) -> Light {
        let mut passed = [0.0; 3];
        for step in 0..self.steps {
            let part = (step as f64 + 0.5) / self.steps as f64;
            let (way, size) = (self.end * part * part, self.end * 2.0 * part / self.steps as f64);
            let height = height_after(self.height, self.up, way).max(0.0);
            let here = density(height, air.scale);
            let halfway = core::array::from_fn(|k| passed[k] + 0.5 * size * here[k]);
            let lamp = ((EARTH + self.height) * lamp + way * cosine) / (EARTH + height);
            visit(&Step { height, here, size, passed: air.passes(halfway), lamp, sun: air.sunlight(height, lamp) });
            passed = core::array::from_fn(|k| passed[k] + size * here[k]);
        }
        air.passes(passed)
    }
}

/// The column along a way out of the air, summed up in steps that grow with the distance.
fn column(height: f64, up: f64, scale: f64) -> Column {
    const STEPS: usize = 64;
    let all = way_out(height, up);
    let mut sum = [0.0; 3];
    for step in 0..STEPS {
        let part = (step as f64 + 0.5) / STEPS as f64;
        let here = density(height_after(height, up, all * part * part), scale);
        for (sum, here) in sum.iter_mut().zip(here) {
            *sum += here * all * 2.0 * part / STEPS as f64;
        }
    }
    sum
}

/// How much of what molecules scatter goes into a direction, by the cosine of the angle: per unit of solid angle.
fn evenly(cosine: f64) -> f64 {
    3.0 / (16.0 * PI) * (1.0 + cosine * cosine)
}

/// The same for haze: W. Cornette, J. Shanks, Applied Optics 31, 1992.
fn onwards(cosine: f64) -> f64 {
    let g = ONWARDS;
    let inverse = inverse_sqrt(1.0 + g * g - 2.0 * g * cosine);
    let size = 3.0 / (8.0 * PI) * (1.0 - g * g) / (2.0 + g * g);
    size * (1.0 + cosine * cosine) * inverse * inverse * inverse
}

fn cloud(seed: u64, at: Vec3) -> f64 {
    let corner = at.map(floor);
    let part = (at - corner).map(|t| t * t * (3.0 - 2.0 * t));
    let mut sum = 0.0;
    for k in 0..8 {
        let [x, y, z] = [k & 1, k >> 1 & 1, k >> 2].map(f64::from);
        let hash =
            [corner.x + x, corner.y + y, corner.z + z].iter().fold(seed, |hash, c| mix64(hash ^ *c as i64 as u64));
        let near = [(x, part.x), (y, part.y), (z, part.z)].map(|(side, t)| if side > 0.0 { t } else { 1.0 - t });
        sum += near[0] * near[1] * near[2] * hash as f64 / u64::MAX as f64;
    }
    sum
}

#[derive(Clone, Debug, PartialEq)]
struct Lamp {
    towards: Vec3,
    level: Vec3,           // the level part of the direction, of length one
    light: Light,          // outside the air
    glow: Vec<[Light; 3]>, // see `scattered`, by the height of the line of sight and its turn away from the lamp
}

impl Lamp {
    const GLOW: [usize; 2] = [40, 12];

    fn new(air: &Air, towards: Vec3, light: Light) -> Self {
        let size = towards.x * towards.x + towards.z * towards.z;
        let level =
            if size > 1e-12 { vec3(towards.x, 0.0, towards.z) * inverse_sqrt(size) } else { vec3(1.0, 0.0, 0.0) };
        let glow = entries(Self::GLOW[0], Self::GLOW[1])
            .map(|[lift, turn]| scattered(air, lift * lift, 2.0 * turn - 1.0, towards.y).map(|part| part.times(light)));
        Self { towards, level, light, glow: glow.collect() }
    }

    fn glow(&self, towards: Vec3) -> Light {
        let up = towards.y.clamp(0.0, 1.0);
        let flat = towards.x * towards.x + towards.z * towards.z;
        let turn = if flat > 1e-12 { towards.dot(self.level) * inverse_sqrt(flat) } else { 0.0 };
        let mix = |a, b, t: f64| blend(a, b, |a: Light, b| a.towards(b, t));
        let [air, haze, again] = between(&self.glow, Self::GLOW, [sqrt(up), 0.5 * turn + 0.5], mix);
        let cosine = towards.dot(self.towards);
        air * evenly(cosine) + haze * onwards(cosine) + again
    }

    fn disc(&self, air: &Air, towards: Vec3, pixel: f64) -> Light {
        let away = towards - self.towards;
        let away = away.dot(away);
        let edge = DISC + pixel;
        if away > edge * edge || towards.y < 0.0 {
            return Light::ZERO;
        }
        let inside = ((DISC - sqrt(away)) / pixel + 0.5).clamp(0.0, 1.0);
        let depth = sqrt((1.0 - away / (DISC * DISC)).max(0.0));
        let bright = if self.light.y < 0.5 { 1.0 } else { (0.4 + 0.6 * depth) / 0.8 }; // the edge is darker
        air.passes(air.upwards(0.0, towards.y)).times(self.light) * (inside * bright / (PI * DISC * DISC))
    }
}

/// What molecules, haze, and both after the first time scatter into an eye at the ground, not yet divided among the
/// directions: by the sine of its look, the cosine of its turn away from the lamp, and the sine of the height of that.
fn scattered(air: &Air, up: f64, turn: f64, lamp: f64) -> [Light; 3] {
    let level = sqrt((1.0 - up * up) * (1.0 - lamp * lamp)) * turn;
    let mut sums = [Light::ZERO; 3];
    Walk { height: 0.0, up, end: way_out(0.0, up), steps: 24 }.through(air, lamp, up * lamp + level, |step| {
        let light = step.passed.times(step.sun) * step.size;
        sums[0] += light.times(air.scatter) * step.here[0];
        sums[1] += light * (HAZE[0] * air.haze * step.here[1]);
        sums[2] += step.passed.times(air.scatters(step.here)).times(air.again(step.height, step.lamp)) * step.size;
    });
    sums
}

/// A sky with the sun at a place, the moon opposite, and stars.
#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    /// What it is made of.
    pub air: Air,
    lamps: Vec<Lamp>, // the sun and the moon, as far as they matter
    main: usize,      // which of them lights the land
    seed: u64,
}

impl Sky {
    /// The sky with the sun in a direction, above the level or below. The moon shines with a part of the light it has
    /// when it is full, and the seed places the stars.
    pub fn new(air: Air, sun: Vec3, moon: f64, seed: u64) -> Self {
        let sun = if sun.dot(sun).is_normal() { sun.unit() } else { Vec3::UP };
        // Haze dims all colours alike, so it has no part in what is white.
        let halfway = air.passes([SQRT_2 * air.scale, 0.0, SQRT_2 * OZONE_LAYER[1]]);
        let white = halfway.map(|part| halfway.y / part);
        // From 18 degrees below the level nothing reaches the air above any more.
        let lamps = [(sun, white), (-sun, white * (MOON * clamp(moon, 0.0, 1.0)))]
            .into_iter()
            .filter(|(towards, _)| towards.y > -0.31);
        let lamps: Vec<Lamp> = lamps.map(|(towards, light)| Lamp::new(&air, towards, light)).collect();
        let bright = |lamp: &Lamp| air.sunlight(2.0, lamp.towards.y).y * lamp.light.y;
        let main = usize::from(lamps.len() > 1 && bright(&lamps[1]) > bright(&lamps[0]));
        Self { air, lamps, main, seed }
    }

    /// Towards what lights the land: the sun, or the moon when the sun is down.
    pub fn lamp(&self) -> Vec3 {
        self.lamps[self.main].towards
    }

    /// Its light at a height in kilometres, on what faces it.
    pub fn direct(&self, height: f64) -> Light {
        let lamp = &self.lamps[self.main];
        self.air.sunlight(height, lamp.towards.y).times(lamp.light)
    }

    /// The light of the air alone from a direction; from below the level that of the horizon.
    pub fn glow(&self, towards: Vec3) -> Light {
        self.lamps.iter().fold(AIRGLOW, |sum, lamp| sum + lamp.glow(towards))
    }

    /// Everything there is to see in a direction, through a pixel of an angular size: air, sun, moon and stars.
    pub fn light(&self, towards: Vec3, pixel: f64) -> Light {
        let air = self.glow(towards);
        let discs = self.lamps.iter().fold(air, |sum, lamp| sum + lamp.disc(&self.air, towards, pixel));
        if air.y > 1e-3 || towards.y <= 0.0 {
            return discs;
        }
        let behind = self.star(towards, pixel) + self.galaxy(towards);
        discs + behind.times(self.air.passes(self.air.upwards(0.0, towards.y)))
    }

    /// The Milky Way: a band around the sky, patchy as the dust in it.
    fn galaxy(&self, towards: Vec3) -> Light {
        let [turn, lift] = [1, 2].map(|k| mix64(self.seed ^ k) as f64 / u64::MAX as f64);
        let pole = Vec3::from_angles(turn * 2.0 * PI, asin(2.0 * lift - 1.0));
        let away = towards.dot(pole) / 0.2;
        if away.abs() > 3.0 {
            return Light::ZERO;
        }
        let patches = (0..4).map(|octave| cloud(self.seed, towards * f64::from(5 << octave)) / f64::from(1 << octave));
        let patches = patches.sum::<f64>() / 1.875;
        GALAXY * (exp(-away * away) * patches * patches * patches * 5.0)
    }

    fn star(&self, towards: Vec3, pixel: f64) -> Light {
        let axes = [towards.x, towards.y, towards.z];
        let face = (1..3).fold(0, |best, k| if axes[k].abs() > axes[best].abs() { k } else { best });
        let place = [1, 2].map(|k| (axes[(face + k) % 3] / axes[face].abs() + 1.0) * 0.5 * f64::from(Self::CELLS));
        let cell = place.map(|at| (at as u32).min(Self::CELLS - 1));
        let Some((star, light)) = self.star_in(face, axes[face].signum(), cell) else { return Light::ZERO };
        let (away, spread) = (towards - star, pixel * 0.6);
        let near = away.dot(away) / (2.0 * spread * spread);
        if near > 12.0 { Light::ZERO } else { light * (exp(-near) / (2.0 * PI * spread * spread)) }
    }

    const CELLS: u32 = 40; // into which each side of a cube around the eye is divided, both ways

    /// The star in a cell: its direction and its light. There is one more often the larger the cell is seen from the
    /// middle, so stars are spread evenly over the sphere.
    fn star_in(&self, face: usize, side: f64, [a, b]: [u32; 2]) -> Option<(Vec3, Light)> {
        let name = [face as u64 * 2 + u64::from(side > 0.0), u64::from(a), u64::from(b)];
        let first = name.iter().fold(self.seed, |hash, part| mix64(hash.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ part));
        let chance = |k: u32| ((first >> (16 * k)) & 0xFFFF) as f64 / 65_536.0;
        // Away from the edges of its cell, or it would be cut in two.
        let place = |cell: u32, k: u32| (f64::from(cell) + 0.1 + 0.8 * chance(k)) / f64::from(Self::CELLS) * 2.0 - 1.0;
        let (p, q) = (place(a, 0), place(b, 1));
        let shrink = inverse_sqrt(1.0 + p * p + q * q);
        if mix64(first) as f64 / u64::MAX as f64 > shrink * shrink * shrink {
            return None;
        }
        let mut star = [0.0; 3];
        (star[face], star[(face + 1) % 3], star[(face + 2) % 3]) = (side, p, q);
        // Space is filled evenly, so there are eight times as many stars with a quarter of the light.
        let light = FAINTEST * pow(chance(2) + 1e-5, -2.0 / 3.0);
        let colour = vec3(1.0, 0.72, 0.5).towards(vec3(0.72, 0.84, 1.1), chance(3));
        Some((vec3(star[0], star[1], star[2]) * shrink, colour * light))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: Vec3 = vec3(1.0, 0.0, 0.0);

    fn lifted(degrees: f64) -> Vec3 {
        Vec3::from_angles(0.5 * PI, degrees.to_radians())
    }

    /// J. Hansen, L. Travis, Space Sci. Rev. 16, 1974: a fit to measured air, from the ground to space.
    #[test]
    fn molecules_scatter_what_was_measured() {
        let depth = molecules() * air_scale();
        for (wave, depth) in WAVES.into_iter().zip([depth.x, depth.y, depth.z]) {
            let square = 1.0 / (wave * wave);
            let measured = 0.008_569 * square * square * (1.0 + 0.0113 * square + 0.000_13 * square * square);
            assert!((depth / measured - 1.0).abs() < 0.015, "{wave}: {depth} but {measured}");
        }
    }

    /// Straight up the column of exponential air is its scale height. Along the level it is S. Chapman's function,
    /// which is x exp(x) K1(x) scale heights with x the radius of the earth in them; K1 by its series for large x.
    #[test]
    fn columns_agree_with_closed_forms() {
        let air = Air::new(1.0);
        for (kind, scale) in [(0, air.scale), (1, HAZE_SCALE)] {
            let x = EARTH / scale;
            let level = (0.5 * PI * x).sqrt() * (1.0 + 3.0 / (8.0 * x) - 15.0 / (128.0 * x * x)) * scale;
            for (up, expected) in [(1.0, scale), (0.0, level)] {
                let summed = column(0.0, up, air.scale)[kind];
                assert!((summed / expected - 1.0).abs() < 2e-3, "{kind} {up}: {summed} but {expected}");
            }
        }
        assert!((column(0.0, 1.0, air.scale)[2] - 15.0).abs() < 0.05);
    }

    #[test]
    fn the_table_agrees_with_the_sum() {
        let air = Air::new(1.0);
        for i in 0..400 {
            let (height, up) = (f64::from(i % 20) * 0.7, f64::from(i / 20) / 19.0);
            for (table, sum) in air.upwards(height, up).into_iter().zip(column(height, up, air.scale)) {
                assert!((table - sum).abs() < 0.01 * sum + 1e-3, "{height} km, {up}: {table} but {sum}");
            }
        }
    }

    #[test]
    fn scattering_loses_nothing_among_the_directions() {
        for phase in [evenly, onwards] {
            let sum: f64 = (0..20_000).map(|k| phase((f64::from(k) + 0.5) / 10_000.0 - 1.0)).sum();
            assert!((sum * 2.0 * PI / 10_000.0 - 1.0).abs() < 1e-4, "{sum}");
        }
    }

    /// What the sky sends down was taken from the sun before, and about half of it comes down.
    #[test]
    fn a_sky_gives_no_more_than_the_sun_lost() {
        for (haze, degrees) in [(0.0, 60.0), (0.0, 20.0), (1.0, 40.0), (5.0, 80.0)] {
            let sky = Sky::new(Air::new(haze), lifted(degrees), 1.0, 0);
            let mut down = Light::ZERO;
            for i in 0..32 * 48 {
                let (up, turn) = ((f64::from(i / 48) + 0.5) / 32.0, f64::from(i % 48) / 24.0 * PI);
                let level = (1.0 - up * up).sqrt();
                down += sky.glow(vec3(turn.cos() * level, up, turn.sin() * level)) * (up * PI / (16.0 * 48.0));
            }
            let up = sky.lamps[0].towards.y;
            let lost = (sky.lamps[0].light - sky.direct(0.0)) * up;
            for (down, lost) in [(down.x, lost.x), (down.y, lost.y), (down.z, lost.z)] {
                assert!(down < lost && down > 0.2 * lost, "haze {haze}, {degrees} degrees: {down} of {lost}");
            }
        }
    }

    #[test]
    fn the_sky_between_the_entries_of_its_table_is_right() {
        let air = Air::new(1.0);
        for sun in [2.0, 30.0] {
            let lamp = Lamp::new(&air, lifted(sun), vec3(1.0, 1.0, 1.0));
            for i in 0..100 {
                let towards = Vec3::from_angles(f64::from(i % 10) * 0.33, (0.3 + 8.9 * f64::from(i / 10)).to_radians());
                let turn = towards.dot(LEVEL) / (1.0 - towards.y * towards.y).sqrt();
                let cosine = towards.dot(lamp.towards);
                let [air, haze, again] = scattered(&air, towards.y, turn, lamp.towards.y);
                let (table, sum) = (lamp.glow(towards), air * evenly(cosine) + haze * onwards(cosine) + again);
                assert!((table - sum).length() < 0.02 * sum.length(), "{towards:?}: {table:?} but {sum:?}");
            }
        }
    }

    #[test]
    fn a_veil_is_the_same_in_one_piece_or_in_two() {
        let air = Air::new(2.0);
        let whole = air.veil(0.2, 5.0, 30.0);
        let pieces = air.veil(0.2, 1.4, 7.5).times(air.veil(1.4, 5.0, 22.5));
        assert!((whole - pieces).length() < 1e-7);
        assert!(
            (air.veil(0.0, 0.0, 10.0).x - (-10.0 * (air.scatter.x + 2.0 * (HAZE[0] + HAZE[1]))).exp()).abs() < 1e-7
        );
    }

    #[test]
    fn the_sun_sets_behind_the_earth_and_later_for_a_summit() {
        let air = Air::new(1.0);
        let light = |height: f64, degrees: f64| air.sunlight(height, lifted(degrees).y);
        assert_eq!(light(0.0, -0.3), Light::ZERO);
        // From five kilometres the horizon is 2.27 degrees below the level.
        assert!(light(5.0, -1.8).x > 1e-3 && light(5.0, -2.6) == Light::ZERO);
        let low = light(0.0, 0.5);
        assert!(low.x > 5.0 * low.y && low.y > 5.0 * low.z, "a low sun is red: {low:?}");
        assert!(Sky::new(air, -Vec3::UP, 0.0, 1).glow(LEVEL).y < 2.0 * AIRGLOW.y);
    }

    #[test]
    fn stars_are_spread_evenly_and_most_are_faint() {
        let sky = Sky::new(Air::new(1.0), -Vec3::UP, 0.0, 42);
        let (mut octants, mut brighter) = ([0.0_f64; 8], [0.0_f64; 2]);
        for i in 0..6 * Sky::CELLS * Sky::CELLS {
            let (face, cell) = (i / (Sky::CELLS * Sky::CELLS), [i / Sky::CELLS % Sky::CELLS, i % Sky::CELLS]);
            let side = if face % 2 == 0 { 1.0 } else { -1.0 };
            let Some((star, light)) = sky.star_in(face as usize / 2, side, cell) else { continue };
            assert!((star.length() - 1.0).abs() < 1e-9);
            assert!(
                sky.star(star, 0.002).y > 0.9 * light.y / (2.0 * PI * 0.0012 * 0.0012),
                "it is where it is said to be"
            );
            octants[usize::from(star.x > 0.0) + 2 * usize::from(star.y > 0.0) + 4 * usize::from(star.z > 0.0)] += 1.0;
            for (count, times) in brighter.iter_mut().zip([4.0, 16.0]) {
                *count += f64::from(u8::from(light.x.max(light.y) > times * FAINTEST));
            }
        }
        let all: f64 = octants.iter().sum();
        assert!(octants.iter().all(|n| (n - all / 8.0).abs() < 4.0 * (all / 8.0).sqrt()), "{octants:?}");
        assert!((brighter[0] / brighter[1] - 8.0).abs() < 3.0, "{brighter:?} of {all}");
    }
}
