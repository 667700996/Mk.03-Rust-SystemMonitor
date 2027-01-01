//! From land, sky and eye to a picture.
//!
//! Every pixel is a ray of its own, and a row can be asked for alone: a [`Scene`] does not change while it is looked
//! at, so any number of threads can share the work. What a ray meets is lit by the sky, as far as the
//! [horizons](super::horizon) leave it open, and by the sun, as far as its disc is above the land. As land has no
//! overhangs, a ray that passes leaves room for every steeper one, so a few halvings find where the horizon cuts the
//! disc, and that is the penumbra. In between lies air. Along a level line of sight the light of the sky is that of the
//! air up to any distance and then, through that air, the light of the same sky. So the veil before a hill is the sky
//! at the horizon, times what the air before the hill takes away: no other sum is needed, and nothing shows where the
//! sea ends and the sky begins.
//!
//! The sea may stand as high as one likes. What it covers is still seen, through the water: a ray that goes in is bent
//! by Snell's law, and of what it meets only as much comes back as the water lets through, by the law of Beer and
//! Lambert, the red first. Which way leads from the eye to a place under water is the inverse question, and that has one
//! answer, for the way that light takes is the quickest one.

use super::camera::View;
use super::field::{Field, Hit, TOLERANCE};
use super::horizon::Skylight;
use super::sky::{DISC, Sky};
use crate::light::Light;
use alloc::vec::Vec;
use core::f64::consts::PI;
use omni_maths::real::asin;
use omni_maths::real::swift::{exp, sqrt};
use omni_maths::space::{Ray, Vec3, vec3};

const WATER: f64 = 1.333; // how much it bends light
const DEEP: Light = vec3(0.004, 0.016, 0.024); // the part of the light that comes back out of deep water
const CLEAR: Light = vec3(0.150, 0.026, 0.012); // what a unit of clear sea water swallows, if that is 30 cm deep
const DAZZLE: f64 = 0.5; // the brightest that the sun's path on the water gets, where white paper in the open is at one
const REACH: f64 = 6.0; // widths of a marker, to where the light it throws on the land is half as strong

/// A place on the land, as a material sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The place in the grid: column and row.
    pub grid: [f64; 2],
    /// The height, in the unit of the land.
    pub height: f64,
    /// Upright on the surface.
    pub normal: Vec3,
    /// Whether it is a side of the land instead of its surface.
    pub wall: bool,
    /// How many columns and rows of samples a pixel covers here, and how much height.
    pub pixel: [f64; 3],
}

/// What the land is made of at a spot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matter {
    /// The part of the light that it throws back.
    pub part: Light,
    /// Light of its own, where a surface that is as bright as white paper in the open has one.
    pub glow: Light,
}

impl From<Light> for Matter {
    fn from(part: Light) -> Self {
        Self { part, glow: Light::ZERO }
    }
}

/// What a marker marks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A whole row, from one end to the other.
    Row(f64),
    /// A place: column and row.
    Point([f64; 2]),
}

/// Something on the land that glows by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// What it marks.
    pub mark: Mark,
    /// Its light, where a surface that is as bright as white paper in the open has one.
    pub light: Light,
    /// Its width in the unit of the land; it is never thinner than a pixel.
    pub width: f64,
}

/// A land under a sky, seen by an eye.
#[derive(Clone, Debug)]
pub struct Scene<'a, M> {
    /// The land.
    pub field: &'a Field,
    /// The sky over it.
    pub sky: &'a Sky,
    /// The light of that sky on that land.
    pub skylight: &'a Skylight,
    /// The eye.
    pub view: View,
    /// How many pixels a row has.
    pub width: usize,
    /// How many kilometres of air the unit of the land stands for.
    pub scale: f64,
    /// What the land is made of.
    pub material: M,
    /// How high the water stands, in the unit of the land. The eye has to be above it.
    pub sea: f64,
    /// The present.
    pub marker: Option<Marker>,
    /// How rough the water is: the variance of its slopes. At zero it is a mirror; at 0.002 the sun draws a path on it.
    pub ripple: f64,
}

/// The part of light that water reflects, by the cosine of the angle to its normal: Fresnel's equations.
fn reflected(cosine: f64) -> f64 {
    let g = sqrt(WATER * WATER - 1.0 + cosine * cosine);
    let (less, more) = (g - cosine, g + cosine);
    let other = (cosine * more - 1.0) / (cosine * less + 1.0);
    0.5 * (less / more) * (less / more) * (1.0 + other * other)
}

fn above_line(line: f64) -> f64 {
    0.5 - (line * sqrt(1.0 - line * line) + asin(line)) / PI
}

/// The direction in which light goes on that enters the water in the direction `along`: Snell's law.
fn bent(along: Vec3) -> Vec3 {
    let steep = -along.y;
    along / WATER + Vec3::UP * (steep / WATER - sqrt(1.0 - (1.0 - steep * steep) / (WATER * WATER)))
}

/// How far it is along a ray to water that stands so high.
fn surface(sea: f64, ray: &Ray) -> f64 {
    if ray.along.y < 0.0 { (sea - ray.from.y) / ray.along.y } else { f64::INFINITY }
}

/// The sample, row and column, nearest to where a ray from above the water meets the land, and whether that is under it.
#[must_use]
pub fn sample_under(field: &Field, sea: f64, ray: &Ray) -> Option<((usize, usize), bool)> {
    let far = surface(sea, ray);
    if sea <= 0.0 || field.cast(ray).is_some_and(|hit| hit.distance <= far) {
        return Some((field.sample_on(ray)?, false));
    }
    let below = (far < f64::INFINITY).then(|| Ray { from: ray.at(far), along: bent(ray.along) })?;
    Some((field.sample_on(&below)?, true))
}

impl<M: Fn(&Spot) -> Matter> Scene<'_, M> {
    /// A row of the picture, counted from the top.
    pub fn row(&self, y: usize) -> Vec<Light> {
        (0..self.width).map(|x| self.seen(x as f64 + 0.5, y as f64 + 0.5)).collect()
    }

    /// What is seen at a place in the picture, in pixels from its upper left corner.
    pub fn seen(&self, x: f64, y: f64) -> Light {
        self.light(&self.view.ray(x, y), true)
    }

    /// The sample, row and column, nearest to what is seen at a place in the picture; nothing if that is not land.
    pub fn pick(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        sample_under(self.field, self.sea, &self.view.ray(x, y)).map(|(sample, _)| sample)
    }

    /// The same, but nothing where water covers it.
    pub fn pick_dry(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        sample_under(self.field, self.sea, &self.view.ray(x, y)).filter(|(_, wet)| !wet).map(|(sample, _)| sample)
    }

    /// How far it is along a ray to the water.
    fn surface(&self, ray: &Ray) -> f64 {
        surface(self.sea, ray)
    }

    /// Where the eye sees through the surface what is under it at `point`. The sines before and behind it have to be as
    /// `WATER` to one, and the further away the place is, the more the first grows and the other falls.
    fn window(&self, point: Vec3) -> Vec3 {
        let (eye, high, deep) = (self.view.eye, self.view.eye.y - self.sea, self.sea - point.y);
        let way = vec3(point.x - eye.x, 0.0, point.z - eye.z);
        let far = way.length();
        let sine = |across: f64, down: f64| across / sqrt(across * across + down * down);
        let (mut near, mut beyond) = (0.0, 1.0);
        for _ in 0..48 {
            let middle = f64::midpoint(near, beyond);
            if sine(middle * far, high) < WATER * sine((1.0 - middle) * far, deep) {
                near = middle;
            } else {
                beyond = middle;
            }
        }
        vec3(eye.x, self.sea, eye.z) + way * near
    }

    /// Where in the picture a sample is seen; nothing if it is a hole, out of the picture or hidden.
    pub fn place(&self, row: usize, column: usize) -> Option<(f64, f64)> {
        let point =
            self.field.world([column as f64, row as f64], self.field.sample(row, column).filter(|h| *h >= 0.0)?);
        // The ray may graze the slope before the point, so a small part of a cell does not count.
        let near = 0.1 * self.field.spacing()[0].min(self.field.spacing()[1]);
        let free = |from: Vec3, to: Vec3| {
            let way = to - from;
            self.field.cast(&Ray { from, along: way.unit() }).is_none_or(|hit| hit.distance >= way.length() - near)
        };
        if point.y >= self.sea {
            return free(self.view.eye, point).then(|| self.view.place(point))?;
        }
        let window = self.window(point);
        (free(self.view.eye, window) && free(window, point)).then(|| self.view.place(window))?
    }

    fn light(&self, ray: &Ray, mirror: bool) -> Light {
        let sea = self.surface(ray);
        let glow = self.sky.glow(ray.along);
        let (at, light, way, glow) = match self.field.cast(ray) {
            Some(hit) if hit.distance <= sea => (hit.at, self.land(ray, &hit), hit.distance, self.shaded(glow)),
            _ if sea < f64::INFINITY && mirror => (ray.at(sea), self.water(ray, sea), sea, glow),
            _ => return self.sky.light(ray.along, self.view.pixel),
        };
        let clear = self.sky.air.veil(ray.from.y * self.scale, at.y * self.scale, way * self.scale);
        light.times(clear) + glow.times(clear.map(|part| 1.0 - part))
    }

    /// The glow of the air in front of land. Around the sun the air is brightest, but where land hides the sun, the air
    /// before it lies in its shadow: there it is no brighter than the air at right angles to the sun.
    fn shaded(&self, glow: Light) -> Light {
        let lamp = self.sky.lamp();
        let aside = self.sky.glow(vec3(-lamp.z, 0.0, lamp.x)).y;
        glow * (aside / glow.y.max(aside))
    }

    /// The part of the sun's disc that is seen from a point just above the land.
    fn sunshine(&self, from: Vec3) -> f64 {
        let lamp = self.sky.lamp();
        let steeper = (Vec3::UP - lamp * lamp.y).unit() * DISC;
        let free = |line: f64| self.field.cast(&Ray { from, along: lamp + steeper * line }).is_none();
        if free(-1.0) {
            return 1.0;
        }
        if !free(1.0) {
            return 0.0;
        }
        let (mut low, mut high) = (-1.0, 1.0);
        for _ in 0..5 {
            let line = f64::midpoint(low, high);
            if free(line) { high = line } else { low = line }
        }
        above_line(f64::midpoint(low, high))
    }

    /// How much one coordinate of what is seen changes from a pixel to the next.
    fn per_pixel(&self, axis: Vec3, along: Vec3, normal: Vec3, distance: f64) -> f64 {
        let facing = normal.dot(along).min(-1e-3);
        (axis - normal * (along.dot(axis) / facing)).length() * distance * self.view.pixel
    }

    fn land(&self, ray: &Ray, hit: &Hit) -> Light {
        let Hit { at, grid, normal, wall, .. } = *hit;
        let [wide, deep] = self.field.spacing();
        let pixel = [(vec3(1.0, 0.0, 0.0), wide), (vec3(0.0, 0.0, 1.0), deep), (Vec3::UP, 1.0)]
            .map(|(axis, spacing)| self.per_pixel(axis, ray.along, normal, hit.distance) / spacing);
        let Matter { part, glow } = (self.material)(&Spot { grid, height: at.y, normal, wall, pixel });
        let flow = self.skylight.at(grid);
        // The samples know nothing of the land behind a wall: it sees half of the open sky.
        let mut light = if wall { flow.on(Vec3::UP) * 0.5 } else { flow.on(normal) };
        let facing = normal.dot(self.sky.lamp());
        if facing > 0.0 {
            let shine = self.sunshine(at + normal * (100.0 * TOLERANCE));
            if shine > 0.0 {
                light += self.sky.direct(at.y.max(self.sea) * self.scale) * (facing * shine);
            }
        }
        light = part.times(light) / PI + glow / self.skylight.exposure;
        light + self.marker.as_ref().map_or(Light::ZERO, |marker| self.glowing(marker, ray, hit, part))
    }

    fn glowing(&self, marker: &Marker, ray: &Ray, hit: &Hit, part: Light) -> Light {
        let place = match marker.mark {
            Mark::Row(row) => [hit.grid[0], row],
            Mark::Point(place) => place,
        };
        let Some(lie) = self.field.lie(place) else { return Light::ZERO };
        let away = (hit.at - self.field.world(place, lie.height)).length();
        let pixel = self.per_pixel(vec3(0.0, 0.0, 1.0), ray.along, hit.normal, hit.distance);
        let width = marker.width.max(0.8 * pixel);
        let near = away / width;
        let spill = 0.1 / (1.0 + near * near * width * width / (REACH * REACH * marker.width * marker.width));
        let shine = marker.light * (exp(-near * near) * marker.width / width) + marker.light.times(part) * spill;
        shine / self.skylight.exposure
    }

    fn water(&self, ray: &Ray, distance: f64) -> Light {
        let cosine = -ray.along.y;
        let at = ray.at(distance);
        let from = vec3(at.x, self.sea, at.z);
        let up = Ray { from, along: vec3(ray.along.x, cosine, ray.along.z) };
        let mut mirrored = self.light(&up, false) * reflected(cosine);
        let direct = self.sky.direct(self.sea * self.scale);
        let lamp = self.sky.lamp();
        if self.ripple > 0.0 && lamp.y > 0.0 {
            // How many of the small waves mirror the sun: C. Cox, W. Munk, J. Opt. Soc. Am. 44, 1954.
            let tilt = (lamp - ray.along).unit();
            let flat = tilt.y * tilt.y;
            let many = exp((1.0 - 1.0 / flat) / self.ripple) / (PI * self.ripple * flat * flat);
            let bright = reflected(tilt.dot(lamp)) * many / (4.0 * cosine.max(sqrt(self.ripple)));
            if bright > 1e-6 {
                // The path of a low sun is a thousand times as bright as all around it. An eye, or a film, gives way.
                let path = direct * (bright * self.sunshine(from));
                mirrored += path / (1.0 + path.y * self.skylight.exposure / DAZZLE);
            }
        }
        mirrored + self.below(&Ray { from, along: bent(ray.along) }) * (1.0 - reflected(cosine))
    }

    /// What comes up out of the water against a ray that went in: the light of the deep, and before that the land.
    fn below(&self, ray: &Ray) -> Light {
        let deep = self.skylight.level.times(DEEP) / PI;
        let hit = if self.sea > 0.0 { self.field.cast(ray) } else { None };
        let Some(hit) = hit else { return deep };
        // The light has come down through all the water above the place, and goes up along the ray. Then it spreads: what
        // was in one steradian of water fills more of them in air.
        let water = hit.distance + (self.sea - hit.at.y).max(0.0);
        let through = CLEAR.map(|swallowed| exp(-swallowed * water));
        self.land(ray, &hit).times(through) / (WATER * WATER) + deep.times(through.map(|part| 1.0 - part))
    }
}

#[cfg(test)]
mod tests {
    use super::super::camera::Camera;
    use super::super::field::tests::heights;
    use super::super::horizon::Horizons;
    use super::super::sky::Air;
    use super::*;
    use alloc::vec;
    use proptest::prelude::*;

    /// Runs a test in a scene of 30 by 20 pixels with the sun in the direction of x, at a height in degrees, and the
    /// water at another height.
    fn with_scene<R>(
        field: &Field,
        (sun, sea): (f64, f64),
        camera: &Camera,
        test: impl FnOnce(&Scene<'_, fn(&Spot) -> Matter>) -> R,
    ) -> R {
        let sky = Sky::new(Air::new(1.0), Vec3::from_angles(0.5 * PI, sun.to_radians()), 1.0, 3);
        let skylight = Skylight::new(field, &Horizons::new(field), &sky, Light::ZERO);
        test(&Scene {
            field,
            sky: &sky,
            skylight: &skylight,
            view: camera.view(field, sea, 0.5, [30, 20]),
            width: 30,
            scale: 0.2,
            material: |spot| (vec3(0.5, 0.4, 0.3) * spot.normal.y.max(0.5)).into(),
            sea,
            marker: Some(Marker { mark: Mark::Row(1.0), light: vec3(2.0, 1.0, 0.5), width: 0.2 }),
            ripple: 0.002,
        })
    }

    const CAMERA: Camera = Camera { target: Vec3::ZERO, turn: 0.4, lift: 0.4, distance: 16.0, opening: 0.8 };

    #[test]
    fn water_reflects_as_fresnel_says() {
        assert!((reflected(1.0) - (0.333_f64 / 2.333).powi(2)).abs() < 1e-9);
        assert!((reflected(0.0) - 1.0).abs() < 1e-9);
        // At Brewster's angle one of the two polarisations is gone, and the other is ((n² - 1) / (n² + 1))².
        let square = WATER * WATER;
        let brewster = reflected((1.0 / (1.0 + square)).sqrt());
        assert!((brewster - 0.5 * ((square - 1.0) / (square + 1.0)).powi(2)).abs() < 1e-9);
    }

    /// Of all ways from the eye to a place under water light takes the quickest one, and it goes on there as Snell says.
    #[test]
    fn light_goes_into_the_water_by_the_quickest_way() {
        let field = Field::new(&vec![1.0; 90 * 90], 90, [1.0, 1.0]).unwrap();
        with_scene(&field, (30.0, 4.0), &CAMERA, |scene| {
            let eye = scene.view.eye;
            for point in [vec3(3.0, 1.0, 5.0), vec3(-40.0, 3.9, 2.0), vec3(eye.x, 1.0, eye.z)] {
                let window = scene.window(point);
                let time = |by: Vec3| (by - eye).length() + WATER * (point - by).length();
                for (x, z) in [(0.01, 0.0), (-0.01, 0.0), (0.0, 0.01), (0.0, -0.01)] {
                    assert!(time(window) < time(window + vec3(x, 0.0, z)), "{window:?} is not the quickest way");
                }
                let after = bent((window - eye).unit());
                assert!((after - (point - window).unit()).length() < 1e-9, "{after:?}");
            }
        });
    }

    /// Where a sample is seen, a ray through that place finds it, however deep it lies.
    #[test]
    fn what_lies_deep_is_drawn_where_it_is_seen() {
        let field = Field::new(&vec![1.0; 60 * 60], 60, [1.0, 1.0]).unwrap();
        let mut seen = 0;
        with_scene(&field, (30.0, 9.0), &Camera { lift: 0.7, distance: 90.0, ..CAMERA }, |scene| {
            for (row, column) in (5..55).step_by(7).flat_map(|row| (5..55).step_by(7).map(move |column| (row, column)))
            {
                let Some((x, y)) = scene.place(row, column) else { continue };
                assert_eq!(scene.pick(x, y), Some((row, column)));
                assert_eq!(scene.pick_dry(x, y), None, "it is under water");
                seen += 1;
            }
        });
        assert!(seen > 20, "{seen}");
    }

    /// Out of the shallowest water comes the light of the ground, thinned out as it spreads.
    #[test]
    fn a_film_of_water_only_spreads_the_light() {
        let field = Field::new(&[1.0; 9 * 9], 9, [1.0, 1.0]).unwrap();
        with_scene(&field, (40.0, 1.0 + 1e-9), &CAMERA, |scene| {
            let down = Ray { from: vec3(0.5, 2.0, 0.5), along: vec3(0.0, -1.0, 0.0) };
            let ground = scene.land(&down, &scene.field.cast(&down).unwrap());
            let through = scene.below(&Ray { from: vec3(0.5, 1.0 + 1e-9, 0.5), ..down });
            assert!(
                (through * (WATER * WATER) - ground).length() < 1e-6 * ground.length(),
                "{through:?} of {ground:?}"
            );
        });
    }

    /// Straight down the light goes through the same water twice, and every metre of it swallows the same part.
    #[test]
    fn the_deeper_the_land_the_less_of_it_is_seen_and_the_red_goes_first() {
        let field = Field::new(&[1.0; 9 * 9], 9, [1.0, 1.0]).unwrap();
        let [air, one, two, abyss] = [1.0, 2.0, 3.0, 900.0].map(|sea| {
            with_scene(&field, (40.0, sea), &CAMERA, |scene| {
                scene.below(&Ray { from: vec3(0.5, sea + 1e-6, 0.5), along: vec3(0.0, -1.0, 0.0) })
            })
        });
        let left = |light: Light| (light - abyss).times(CLEAR.map(|k| (2.0 * k).exp()));
        let first = air - abyss;
        // Above a higher sea there is a little less air before the sun.
        assert!((left(one) - first).length() < 0.01 * first.length(), "{:?} but {first:?}", left(one));
        assert!((left(two) - (one - abyss)).length() < 0.01 * first.length());
        assert!(two.x / air.x < 0.8 * two.y / air.y && two.y / air.y < two.z / air.z, "{two:?} of {air:?}");
    }

    /// Behind an edge the middle of the sun comes out at a distance of height over tangent, and its parts one by one.
    #[test]
    fn a_shadow_ends_where_the_sun_says_and_softly() {
        let heights: Vec<f64> = (0..3 * 80).map(|i| if i % 80 > 70 { 5.0 } else { 0.0 }).collect();
        let field = Field::new(&heights, 80, [1.0, 1.0]).unwrap();
        let elevation = 12.0_f64.to_radians();
        with_scene(&field, (12.0, 0.0), &CAMERA, |scene| {
            let edge = field.world([71.0, 1.0], 5.0);
            let sunshine = |angle: f64| scene.sunshine(vec3(edge.x - 5.0 / angle.tan(), TOLERANCE, 0.0));
            assert_eq!([sunshine(elevation + 1.1 * DISC), sunshine(elevation - 1.1 * DISC)], [0.0, 1.0]);
            for part in [-0.8, -0.3, 0.0, 0.5, 0.9_f64] {
                let strips = (0..10_000).map(|k| part + (1.0 - part) * (f64::from(k) + 0.5) / 10_000.0);
                let expected = strips.map(|y| 2.0 * (1.0 - y * y).sqrt()).sum::<f64>() * (1.0 - part) / 10_000.0 / PI;
                let seen = sunshine(elevation + part * DISC);
                assert!((seen - expected).abs() < 0.025, "{part}: {seen} but {expected}");
            }
        });
    }

    #[test]
    fn nothing_shows_where_the_sea_ends() {
        let field = Field::new(&[], 0, [1.0, 1.0]).unwrap();
        for sun in [1.0, 30.0, -10.0] {
            with_scene(&field, (sun, 0.0), &CAMERA, |scene| {
                for turn in 0..16 {
                    let light = |lift: f64| {
                        scene.light(
                            &Ray { from: Vec3::UP, along: Vec3::from_angles(0.2 + 0.39 * f64::from(turn), lift) },
                            true,
                        )
                    };
                    let (above, below) = (light(1e-5), light(-1e-5));
                    assert!((above - below).length() < 0.03 * above.length(), "{sun} {turn}: {above:?} over {below:?}");
                }
            });
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(12))]
        #[test]
        fn every_scene_is_light_and_every_label_finds_its_sample(
            (heights, columns) in heights(), sun in -90.0..90.0, sea in -1.0..4.0f64,
            turn in 0.0..6.0, lift in 0.0..1.5,
        ) {
            let field = Field::new(&heights, columns, [1.0, 1.7]).unwrap();
            let sea = sea.max(0.0);
            with_scene(&field, (sun, sea), &Camera { turn, lift, ..CAMERA }, |scene| {
                let light: Vec<Light> = (0..20).flat_map(|y| scene.row(y)).collect();
                prop_assert!(light.iter().all(|l| l.x >= 0.0 && l.y >= 0.0 && l.z >= 0.0 && l.dot(*l).is_finite()));
                let samples = (0..field.rows()).flat_map(|row| (0..columns).map(move |column| (row, column)));
                for (row, column) in samples {
                    // Through a sample on a border, or at the water, the ray may pass outside by the last digit.
                    let around = (0..9).map(|k| field.sample((row + k / 3).wrapping_sub(1), (column + k % 3).wrapping_sub(1)));
                    let shore = field.sample(row, column).is_some_and(|h| (h - sea).abs() < 0.01);
                    if around.min_by(|a, b| a.partial_cmp(b).unwrap()) <= Some(Some(0.01)) || shore {
                        continue;
                    }
                    if let Some((x, y)) = scene.place(row, column) {
                        prop_assert_eq!(scene.pick(x, y), Some((row, column)));
                    }
                }
                Ok(())
            })?;
        }
    }

    #[test]
    fn a_hidden_sample_has_no_label() {
        let mut heights = vec![1.0; 9 * 9];
        heights[4 * 9..5 * 9].fill(6.0);
        let field = Field::new(&heights, 9, [1.0, 1.0]).unwrap();
        with_scene(&field, (30.0, 0.0), &Camera { turn: 0.0, lift: 0.1, ..CAMERA }, |scene| {
            assert_eq!(scene.place(1, 4), None, "behind the wall");
            assert!(scene.place(4, 4).is_some() && scene.place(7, 4).is_some());
            assert_eq!(scene.pick(1.0, 1.0), None, "the sky is no sample");
        });
    }
}
