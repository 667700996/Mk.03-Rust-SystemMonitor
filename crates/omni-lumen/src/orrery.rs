//! A model of a small solar system: a sun, bodies on rings around it, dust between them, and stars behind.
//!
//! Everything lies in one plane or is a ball on it, so what a ray meets is found by a formula, not by a search. The sun
//! lights the bodies, and these throw shadows on the dust. What is thinner than a pixel is not left to chance: a ring is
//! as bright as the part of the pixel that it covers, whatever the angle under which it is seen.
//!
//! Angles go round as the hands of a clock do for somebody who looks down on it, and begin in front.
//!
//! ```
//! use omni_lumen::orrery::{Ball, Orrery, on_ring};
//! use omni_maths::space::vec3;
//!
//! let front = on_ring(2.0, 0.0);
//! assert!((front - vec3(0.0, 0.0, 2.0)).length() < 1e-12);
//! assert!(on_ring(2.0, 1.0).x < 0.0, "from the front it goes to the left");
//! let sun = Ball { at: vec3(0.0, 0.0, 0.0), size: 0.5, colour: vec3(1.0, 0.8, 0.5), glow: 4.0 };
//! let model = Orrery { sun, balls: vec![], rings: vec![], space: vec3(0.0, 0.0, 0.0), dust: 0.0, extent: 3.0, stars: 0.0, paper: false };
//! assert_eq!(model.balls.len(), 0);
//! ```

use crate::land::camera::View;
use crate::light::Light;
use alloc::vec::Vec;
use core::f64::consts::TAU;
use omni_core::math::{abs, clamp, floor};
use omni_maths::real::swift::{exp, sin_cos, sqrt};
use omni_maths::space::{Ray, Vec3, vec3};

/// Light that comes to a body from everywhere, as a part of its colour.
const AROUND: f64 = 0.05;
/// How far a ball that shines lights up what is around it, in its own size.
const HALO: f64 = 2.2;
/// How far from its middle a ball that shines lights up nothing any more, in its own size.
const DARK: f64 = 1.0 + 9.0 * HALO;
/// Stars: how many cells the sky has from its middle to its edge, and one of so many has a star.
const CELLS: f64 = 38.0;
const SPARSE: u64 = 14;

/// A ball in the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    /// Its middle.
    pub at: Vec3,
    /// Its radius.
    pub size: f64,
    /// The colour that it throws back.
    pub colour: Light,
    /// How much light of that colour is its own.
    pub glow: f64,
}

/// A part of a ring that is brighter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    /// Where it begins and how long it is, in radians.
    pub from: f64,
    /// See `from`.
    pub long: f64,
    /// How bright it is at the beginning and at the end.
    pub bright: [f64; 2],
}

/// A ring of light around the sun.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    /// How far it is from the middle of the sun.
    pub radius: f64,
    /// Half of its width.
    pub width: f64,
    /// Its colour.
    pub colour: Light,
    /// How bright it is all around, and what comes on top of that.
    pub bright: f64,
    /// See `bright`.
    pub arcs: Vec<Arc>,
}

/// The whole model.
#[derive(Clone, Debug, PartialEq)]
pub struct Orrery {
    /// The sun, in the middle.
    pub sun: Ball,
    /// What goes round it.
    pub balls: Vec<Ball>,
    /// Where it goes round.
    pub rings: Vec<Ring>,
    /// The light from where there is nothing.
    pub space: Light,
    /// How dense the dust is that lies in the plane, and how far it reaches.
    pub dust: f64,
    /// See `dust`.
    pub extent: f64,
    /// How bright the stars are.
    pub stars: f64,
    /// Whether the plane is a sheet of paper: then rings are ink, and shine throws light on it.
    pub paper: bool,
}

/// Between two dots of a ring that is drawn with ink lie so many pixels.
const DOTTED: f64 = 4.0;
/// Rings whose lines are fewer pixels apart are too many.
const CROWDED: f64 = 7.0;
/// An arc of a ring that is brighter than this is a thick line in ink.
const THICK: f64 = 1.5;
/// From so many pixels on a ball has a dark side in ink, and from so many on what shines has rays.
const LARGE: f64 = 3.0;
const RAYED: f64 = 1.6;

/// The place on a ring at an angle in radians: 0 is in front, and a quarter of a turn on is to the left.
#[must_use]
pub fn on_ring(radius: f64, angle: f64) -> Vec3 {
    let (sin, cos) = sin_cos(angle);
    vec3(-radius * sin, 0.0, radius * cos)
}

/// The angle at which a place in the plane lies, from 0 to a whole turn.
fn angle(at: Vec3) -> f64 {
    let (x, z) = (-at.x, at.z);
    // The tangent of what is left after the nearest quarter, by a polynomial that is off by a five-thousandth at most
    // (S. Rajan and others, 2006).
    let (small, large) = (abs(x).min(abs(z)), abs(x).max(abs(z)));
    let t = if large > 0.0 { small / large } else { 0.0 };
    let part = t * (core::f64::consts::FRAC_PI_4 + (1.0 - t) * (0.2447 + 0.0663 * t));
    let from_front = if abs(x) > abs(z) { TAU / 4.0 - part } else { part };
    let half = if z < 0.0 { TAU / 2.0 - from_front } else { from_front };
    if x < 0.0 { TAU - half } else { half }
}

impl Ball {
    /// How far along a ray it is met first.
    fn met(&self, ray: &Ray) -> Option<f64> {
        let way = self.at - ray.from;
        let along = way.dot(ray.along);
        let aside = way.dot(way) - along * along;
        let deep = self.size * self.size - aside;
        (deep > 0.0 && along > 0.0).then(|| along - sqrt(deep))
    }
}

impl Ring {
    /// How bright it is at an angle.
    fn at(&self, angle: f64) -> f64 {
        let arcs = self.arcs.iter().filter_map(|arc| {
            let turn = (angle - arc.from) / TAU;
            let on = (turn - floor(turn)) * TAU;
            (on <= arc.long).then(|| arc.bright[0] + (arc.bright[1] - arc.bright[0]) * on / arc.long)
        });
        self.bright + arcs.sum::<f64>()
    }
}

/// How far a pixel reaches outwards on the plane: seen from the side it is long in the direction of the eye.
fn stretched(at: Vec3, radius: f64, ray: &Ray, pixel: f64) -> f64 {
    let level = vec3(ray.along.x, 0.0, ray.along.z);
    let steep = abs(ray.along.y).max(1e-3);
    let towards = at.dot(level) / (radius * sqrt(level.dot(level))).max(1e-9);
    pixel * sqrt(1.0 + towards * towards * (1.0 / (steep * steep) - 1.0))
}

/// A number from 0 to 1 that belongs to a cell, and others for other `which`.
fn chance(cell: [i64; 3], which: u64) -> f64 {
    (hash(cell, which) >> 11) as f64 / (1u64 << 53) as f64
}

fn hash([x, y, z]: [i64; 3], which: u64) -> u64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= (z as u64).wrapping_mul(0x1656_67B1_9E37_79F9) ^ which.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h = (h ^ (h >> 32)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h = (h ^ (h >> 32)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h ^ (h >> 32)
}

/// A star, if there is one in this direction: a few are bright, most are not, some are bluish and some are not.
fn star(towards: Vec3, pixel: f64) -> Light {
    let far = towards * CELLS;
    let cell = [far.x, far.y, far.z].map(|c| floor(c) as i64);
    if hash(cell, 0) % SPARSE != 0 {
        return Light::ZERO;
    }
    let inside = |i: usize| cell[i] as f64 + 0.2 + 0.6 * chance(cell, 1 + i as u64);
    let off = (vec3(inside(0), inside(1), inside(2)).unit() - towards).length() / (0.42 * pixel);
    if off > 2.0 {
        return Light::ZERO;
    }
    let (size, warm) = (chance(cell, 5), chance(cell, 6));
    let bright = 0.08 + 1.6 * size * size * size * size * size * size;
    vec3(0.75 + 0.25 * warm, 0.85, 1.0 - 0.25 * warm) * (bright * exp(-off * off))
}

impl Orrery {
    /// The light that comes from a place in the picture.
    #[must_use]
    pub fn seen(&self, view: &View, x: f64, y: f64) -> Light {
        let ray = view.ray(x, y);
        let met = self.balls.iter().chain([&self.sun]).filter_map(|ball| Some((ball.met(&ray)?, ball)));
        let met = met.min_by(|a, b| a.0.total_cmp(&b.0));
        // The plane is before a ball only where that is halfway below it.
        let plane = Some(-ray.from.y / ray.along.y).filter(|at| *at > 0.0 && met.is_none_or(|(ball, _)| *at < ball));
        let mut light = match met {
            Some((at, ball)) => self.on_ball(ball, ray.at(at), ray.along),
            None => self.space + star(ray.along, view.pixel) * self.stars,
        };
        if let Some(at) = plane {
            light = self.on_plane(ray.at(at), &ray, at * view.pixel, light);
        }
        light + self.shine(&ray, met.map_or(f64::INFINITY, |(at, _)| at))
    }

    /// The model as an engraving: which pixels of a picture have ink. They are `high` times as high as they are wide.
    ///
    /// Rings are dots that lie equally far apart, and that with the number `whole` is a line. Where a ring is bright it is
    /// a thick one. Balls are white by day and dark by night, and what shines has rays.
    #[must_use]
    pub fn engraved(&self, view: &View, [width, height]: [usize; 2], high: f64, whole: usize) -> Vec<bool> {
        let mut ink = alloc::vec![false; width * height];
        let mut put = |(x, y): (f64, f64), on: bool| {
            let (x, y) = (floor(x), floor(y / high));
            if x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64 {
                ink[y as usize * width + x as usize] = on;
            }
        };
        // Where rings lie close together their dots would run into one another: then the outermost stands for all.
        let near = CROWDED * view.eye.length() * view.pixel;
        let crowded = self.rings.windows(2).any(|two| two[1].radius - two[0].radius < near);
        for (i, ring) in self.rings.iter().enumerate() {
            let dotted = !crowded || i + 1 == self.rings.len();
            let steps = 6 * width.max(height);
            let way = |radius: f64| {
                (0..=steps).map(move |step| {
                    let turn = TAU * step as f64 / steps as f64;
                    (turn, view.place(on_ring(radius, turn)))
                })
            };
            let apart = |a: (f64, f64), b: (f64, f64)| sqrt((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1));
            let long = |gone: &mut (f64, Option<(f64, f64)>), at: (f64, f64)| {
                gone.0 += gone.1.map_or(0.0, |last| apart(last, at));
                gone.1 = Some(at);
                gone.0
            };
            let mut gone = (0.0, None);
            let all = way(ring.radius).filter_map(|(_, at)| at).fold(0.0, |_, at| long(&mut gone, at));
            // So many dots that the last one is as far from the first as from the one before.
            let gap = all / floor(all / DOTTED + 0.5).max(1.0);
            let mut gone = (0.0, None);
            let mut dots = -1.0;
            for (turn, at) in way(ring.radius) {
                let Some(at) = at else { continue };
                let dot = floor(long(&mut gone, at) / gap);
                let thick = ring.at(turn) > THICK;
                if (dot > dots && dotted) || i == whole || thick {
                    put(at, true);
                }
                dots = dot.max(dots);
                if thick {
                    put((at.0, at.1 + 1.0_f64.max(high)), true);
                }
            }
        }
        // What is further away first, for what is nearer covers it.
        let mut balls: Vec<&Ball> = self.balls.iter().chain([&self.sun]).collect();
        balls.sort_by(|a, b| (b.at - view.eye).length().total_cmp(&(a.at - view.eye).length()));
        for ball in balls {
            let Some((x, y)) = view.place(ball.at) else { continue };
            let size = ball.size / ((ball.at - view.eye).length() * view.pixel);
            let sun = core::ptr::eq(ball, &self.sun);
            let reach = floor(size + 3.0) as i64;
            for (right, down) in (-reach..=reach).flat_map(|down| (-reach..=reach).map(move |right| (right, down))) {
                let at = (floor(x) + right as f64 + 0.5, floor(y) + down as f64 + 0.5);
                let far = sqrt((at.0 - x) * (at.0 - x) + (at.1 - y) * (at.1 - y));
                // Around it is a narrow gap, so that lines seem to go on behind it.
                if far < size + 1.5 {
                    let day = sun || size < LARGE || far > size - 1.0 || self.is_day(ball, &view.ray(at.0, at.1));
                    put(at, far < size.max(0.8) && day);
                }
            }
            if size >= RAYED && ball.glow > 1.0 {
                let rays = if sun { 16 } else { 8 };
                // The more light, the longer they are.
                let long = ((0.12 * ball.glow).clamp(0.2, 0.5) * size).max(1.0);
                for ray in 0..rays {
                    let (sin, cos) = sin_cos(TAU * (f64::from(ray) + 0.5) / f64::from(rays));
                    let mut far = size + 2.5;
                    while far < size + 3.0 + long {
                        put((x + sin * far, y + cos * far), true);
                        far += 0.5;
                    }
                }
            }
        }
        ink
    }

    /// Whether the sun shines on what a ray meets of a ball.
    fn is_day(&self, ball: &Ball, ray: &Ray) -> bool {
        ball.met(ray).is_some_and(|far| {
            let at = ray.at(far);
            (at - ball.at).dot(self.sun.at - at) > 0.0
        })
    }

    /// The light from a ball, which the sun shines on from the middle.
    fn on_ball(&self, ball: &Ball, at: Vec3, along: Vec3) -> Light {
        let out = (at - ball.at) / ball.size;
        let facing = -out.dot(along);
        if core::ptr::eq(ball, &self.sun) {
            // The edge of a sun is darker, for one sees less deep into it.
            return ball.colour * (ball.glow * (0.45 + 0.55 * sqrt(facing.max(0.0))));
        }
        let sun = (self.sun.at - at).unit();
        // The sun is no point, so night does not fall at once.
        let day = clamp((out.dot(sun) + 0.12) / 1.12, 0.0, 1.0);
        let back = (sun - along).unit();
        let gloss = exp(-60.0 * (1.0 - out.dot(back)).max(0.0)) * day;
        let rim = (1.0 - facing).max(0.0);
        let around = if self.paper { 0.45 } else { AROUND };
        let lit = ball.colour * (around + 1.5 * day + 0.25 * rim * rim * rim + ball.glow);
        lit + vec3(1.0, 1.0, 1.0) * (0.5 * gloss)
    }

    /// The plane before what is seen through it: dust or paper, the shadows on it, and the rings. `pixel` is how large
    /// one is there.
    fn on_plane(&self, at: Vec3, ray: &Ray, pixel: f64, behind: Light) -> Light {
        let radius = sqrt(at.x * at.x + at.z * at.z);
        let mut light = behind;
        // It ends softly.
        let edge = clamp((self.extent - radius) / (0.5 * self.extent), 0.0, 1.0);
        let edge = edge * edge * (3.0 - 2.0 * edge);
        if edge > 0.0 && self.dust > 0.0 {
            let sun = self.sun.glow * self.shadow(at, radius);
            if self.paper {
                let near = 1.0 / (1.0 + radius * radius / (0.4 * self.extent * self.extent));
                light = light * (1.0 - 0.16 * edge * (1.0 - self.shadow(at, radius)) - 0.05 * edge)
                    + self.sun.colour * (0.1 * self.dust * edge * near);
            } else {
                let bands = 0.62 + 0.24 * wave(radius * 9.1) + 0.14 * wave(radius * 23.7 + 1.0);
                let far = radius / self.sun.size;
                light += self.sun.colour * (self.dust * edge * bands * sun / (7.0 + far * far));
            }
        }
        if radius <= 0.0 {
            return light;
        }
        let long = 0.6 * stretched(at, radius, ray, pixel);
        let mut turn = None;
        for ring in &self.rings {
            let wide = sqrt(ring.width * ring.width + long * long);
            let off = (radius - ring.radius) / wide;
            if off * off > 9.0 {
                continue;
            }
            let bright = ring.at(*turn.get_or_insert_with(|| angle(at)));
            let cover = ring.width / wide * exp(-off * off) * bright;
            light = light * (1.0 - cover.min(1.0)) + ring.colour * cover;
        }
        light
    }

    /// The part of the sun that is seen from a place in the plane, past all the balls.
    fn shadow(&self, at: Vec3, radius: f64) -> f64 {
        let towards = at / radius.max(1e-9);
        self.balls.iter().fold(1.0, |lit, ball| {
            let along = ball.at.dot(towards);
            if along <= 0.0 || along >= radius {
                return lit;
            }
            let aside = ball.at - towards * along;
            let aside = aside.dot(aside) / (ball.size * ball.size);
            // Most places lie in no shadow at all, and for that no root is needed.
            if aside >= 1.44 { lit } else { lit * clamp((sqrt(aside) - 0.6) / 0.6, 0.0, 1.0) }
        })
    }

    /// The light around all that shines and is not behind something else.
    fn shine(&self, ray: &Ray, until: f64) -> Light {
        if self.paper {
            return Light::ZERO;
        }
        self.balls.iter().chain([&self.sun]).filter(|ball| ball.glow > 0.0).fold(Light::ZERO, |sum, ball| {
            let way = ball.at - ray.from;
            let along = way.dot(ray.along);
            if along <= 0.0 || along - ball.size > until + 1e-6 {
                return sum;
            }
            let aside = (way.dot(way) - along * along).max(0.0) / (ball.size * ball.size);
            // So far away no screen shows it any more.
            if aside > DARK * DARK {
                return sum;
            }
            let far = (sqrt(aside) - 1.0).max(0.0) / HALO;
            sum + ball.colour * (ball.glow * 0.16 * exp(-far) / (1.0 + far * far))
        })
    }
}

/// A sine without its sign: from 0 to 1.
fn wave(x: f64) -> f64 {
    0.5 + 0.5 * sin_cos(x).0
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::land::camera::Camera;
    use alloc::vec;

    const WHITE: Light = vec3(1.0, 1.0, 1.0);

    fn model(balls: Vec<Ball>, rings: Vec<Ring>) -> Orrery {
        let sun = Ball { at: Vec3::ZERO, size: 0.4, colour: vec3(1.0, 0.8, 0.5), glow: 5.0 };
        Orrery { sun, balls, rings, space: Light::ZERO, dust: 0.0, extent: 4.0, stars: 0.0, paper: false }
    }

    fn view(lift: f64, size: [usize; 2]) -> View {
        let camera = Camera { target: Vec3::ZERO, turn: 0.0, lift, distance: 12.0, opening: 0.6 };
        camera.look(size)
    }

    #[test]
    fn angles_and_places_belong_together() {
        for i in 0..720 {
            let turn = f64::from(i) * TAU / 720.0;
            let off = angle(on_ring(3.0, turn)) - turn;
            assert!(off.abs() < 2e-3 || (off.abs() - TAU).abs() < 2e-3, "{turn}: {off}");
        }
    }

    /// The light of a ring is the same whether a pixel is wider than it or not: only so it does not flicker or break.
    #[test]
    fn a_ring_is_as_bright_in_a_coarse_picture_as_in_a_fine_one() {
        let ring = Ring { radius: 3.0, width: 0.02, colour: WHITE, bright: 1.0, arcs: vec![] };
        let mut model = model(vec![], vec![ring]);
        model.sun.glow = 0.0;
        model.sun.size = 1e-3;
        let sum = |pixels: usize, lift| {
            let view = view(lift, [pixels, pixels]);
            let all =
                (0..pixels * pixels).map(|i| model.seen(&view, (i % pixels) as f64 + 0.5, (i / pixels) as f64 + 0.5).x);
            all.sum::<f64>() / (pixels * pixels) as f64
        };
        for lift in [0.35, 0.9, 1.4] {
            let (fine, coarse) = (sum(900, lift), sum(60, lift));
            assert!((coarse / fine - 1.0).abs() < 0.06, "from {lift}: {coarse} for {fine}");
        }
    }

    #[test]
    fn the_side_towards_the_sun_is_lit_and_what_is_behind_is_in_its_shadow() {
        let ball = Ball { at: on_ring(2.0, TAU * 0.75), size: 0.5, colour: WHITE, glow: 0.0 };
        assert!(ball.at.x > 1.9, "to the right");
        let mut model = model(vec![ball], vec![]);
        let view = view(1.2, [400, 400]);
        let at = |point: Vec3| {
            let (x, y) = view.place(point).unwrap();
            model.seen(&view, x, y).y
        };
        let (day, night) = (at(ball.at + vec3(-0.3, 0.35, 0.0)), at(ball.at + vec3(0.4, 0.25, 0.0)));
        assert!(day > 4.0 * night && night > 0.0, "{day} and {night}");
        model.dust = 1.0;
        let dust = |angle: f64| model.on_plane(on_ring(3.2, angle), &view.ray(200.0, 200.0), 0.01, Light::ZERO).y;
        assert!(dust(TAU * 0.75) < 0.01 * dust(TAU * 0.25), "{} and {}", dust(TAU * 0.75), dust(TAU * 0.25));
    }

    #[test]
    fn what_is_nearer_hides_what_is_behind_it() {
        let red = Ball { at: on_ring(2.0, 0.0), size: 0.6, colour: vec3(1.0, 0.0, 0.0), glow: 1.0 };
        let ring = Ring { radius: 2.0, width: 0.1, colour: vec3(0.0, 1.0, 0.0), bright: 1.0, arcs: vec![] };
        let model = model(vec![red], vec![ring]);
        let view = view(0.2, [300, 300]);
        let at = |point: Vec3| {
            let (x, y) = view.place(point).unwrap();
            model.seen(&view, x, y)
        };
        assert!(at(red.at + vec3(0.0, 0.3, 0.3)).y < 0.6, "the ball stands before the ring");
        assert!(at(on_ring(2.0, 1.2)).y > 0.8, "elsewhere the ring is seen");
        // Of the sun, which is behind the ball from here, only the shine is left.
        assert!(at(red.at + vec3(0.0, 0.1, 0.0)).z < 0.2);
    }

    #[test]
    fn an_arc_is_bright_where_it_is_and_goes_over_the_front() {
        let arc = Arc { from: TAU - 0.2, long: 0.4, bright: [0.0, 1.0] };
        let ring = Ring { radius: 1.0, width: 0.1, colour: WHITE, bright: 0.1, arcs: vec![arc] };
        assert_eq!([1.0, 3.0, 6.0].map(|angle| ring.at(angle)), [0.1; 3]);
        assert!((ring.at(0.0) - 0.6).abs() < 1e-9 && ring.at(0.19) > 1.0 && ring.at(TAU - 0.19) < 0.13);
    }

    /// Seen from the side a ring is so thin in front and behind that it could slip through between the pixels.
    #[test]
    fn a_ring_has_no_gaps_where_it_is_seen_from_the_side() {
        let ring = Ring { radius: 2.0, width: 0.01, colour: WHITE, bright: 1.0, arcs: vec![] };
        let mut model = model(vec![], vec![ring]);
        (model.sun.glow, model.sun.size) = (0.0, 1e-3);
        for lift in [0.15, 0.3, 0.6] {
            let view = view(lift, [240, 240]);
            let columns = (100..140)
                .map(|x| (0..240).map(|y| model.seen(&view, f64::from(x) + 0.5, f64::from(y) + 0.5).x).sum::<f64>());
            let (dark, bright) = columns.fold((f64::MAX, 0.0), |(dark, bright), sum| (sum.min(dark), sum.max(bright)));
            assert!(dark > 0.8 * bright, "from {lift}: {dark} to {bright}");
        }
    }

    #[test]
    fn light_falls_on_a_body_as_it_does_on_a_moon() {
        let ball = Ball { at: on_ring(2.0, TAU * 0.75), size: 0.5, colour: vec3(0.5, 0.0, 0.0), glow: 0.0 };
        let model = model(vec![ball], vec![]);
        let from = ball.at + vec3(0.0, 9.0, 0.0);
        // The sun is to the left: what faces it, what is turned away by more and more, and the night.
        let at = |turn: f64| {
            let (sin, cos) = sin_cos(turn);
            let out = vec3(-cos, sin, 0.0);
            let point = ball.at + out * ball.size;
            model.on_ball(&ball, point, (point - from).unit())
        };
        let lit = [0.3, 0.8, 1.3, 1.5].map(|turn| at(turn).x);
        assert!(lit.windows(2).all(|two| two[0] > two[1]), "{lit:?}");
        assert!(at(2.0).x < 0.3 * lit[0], "past the edge of the day it is night: {} of {}", at(2.0).x, lit[0]);
        // Half way to the eye it gleams white, whatever its colour is.
        let gleam = at(0.5 * TAU / 4.0).z;
        assert!(gleam > 0.2 && at(1.5).z < 0.01, "{gleam}");
    }

    #[test]
    fn the_sun_is_darker_at_its_edge() {
        let model = model(vec![], vec![]);
        let down = vec3(0.0, -1.0, 0.0);
        let at = |aside: f64| model.on_ball(&model.sun, vec3(aside, sqrt(0.16 - aside * aside), 0.0), down).x;
        assert!(at(0.0) > at(0.2) && at(0.2) > at(0.35) && at(0.39) < 0.75 * at(0.0) && at(0.39) > 0.4 * at(0.0));
    }

    #[test]
    fn nobody_sees_what_is_behind_them() {
        let ball = Ball { at: vec3(0.0, 0.0, 5.0), size: 1.0, colour: WHITE, glow: 0.0 };
        let ray = |along: f64| Ray { from: Vec3::ZERO, along: vec3(0.0, 0.0, along) };
        assert_eq!((ball.met(&ray(1.0)), ball.met(&ray(-1.0))), (Some(4.0), None));
    }

    #[test]
    fn dust_lies_in_bands_and_a_shadow_falls_on_paper_too() {
        let ball = Ball { at: on_ring(1.5, 0.0), size: 0.4, colour: WHITE, glow: 0.0 };
        let mut model = model(vec![ball], vec![]);
        model.dust = 1.0;
        let above = Ray { from: vec3(0.0, 9.0, 0.0), along: vec3(0.0, -1.0, 0.0) };
        // Without bands the dust would only ever grow darker outwards.
        let out: Vec<f64> =
            (50..200).map(|i| model.on_plane(on_ring(f64::from(i) * 0.01, 2.0), &above, 0.01, Light::ZERO).y).collect();
        assert!(out.windows(2).filter(|two| two[1] > two[0]).count() > 10, "{out:?}");
        model.paper = true;
        let paper = |turn: f64| model.on_plane(on_ring(2.4, turn), &above, 0.01, WHITE).y;
        assert!(paper(0.0) < 0.95 * paper(2.0) && paper(0.0) > 0.7, "{} and {}", paper(0.0), paper(2.0));
    }

    #[test]
    fn light_around_what_shines_fades_and_does_not_end() {
        let mut model = model(vec![], vec![]);
        model.sun.size = 0.1;
        let view = view(1.2, [900, 900]);
        let beside = |sizes: f64| {
            let (x, y) = view.place(vec3(0.1 * sizes, 0.0, 0.0)).unwrap();
            model.seen(&view, x, y).x
        };
        let lights: Vec<f64> = (2..18).map(|sizes| beside(f64::from(sizes))).collect();
        assert!(lights.windows(2).all(|two| two[0] > two[1] && two[1] > 0.0), "{lights:?}");
        // Where it is cut off nobody sees a step any more.
        assert!(lights.last().unwrap() < &(0.002 * lights[0]), "{lights:?}");
    }

    #[test]
    fn there_are_stars_and_few_of_them_are_bright() {
        let mut model = model(vec![], vec![]);
        (model.sun.glow, model.stars) = (0.0, 1.0);
        // Up into the sky.
        let sky: Vec<f64> = (0..8)
            .flat_map(|side| {
                let (target, turn) = (vec3(0.0, 40.0, 0.0), f64::from(side) * TAU / 8.0);
                let view = Camera { target, turn, lift: -1.0, distance: 12.0, opening: 0.6 }.look([300, 300]);
                let model = &model;
                (0..90_000).map(move |i| model.seen(&view, f64::from(i % 300) + 0.5, f64::from(i / 300) + 0.5).y)
            })
            .filter(|light| *light > 0.01)
            .collect();
        let bright = sky.iter().filter(|light| **light > 0.5).count();
        assert!((200..24_000).contains(&sky.len()), "{} dots of 720000", sky.len());
        assert!(bright > 0 && bright * 8 < sky.len(), "{bright} of {}", sky.len());
    }

    #[test]
    fn with_ink_alone_rings_are_dots_planets_have_a_night_and_what_shines_has_rays() {
        let bright = Arc { from: TAU - 0.3, long: 0.6, bright: [3.0; 2] };
        let ring = |radius: f64, arcs| Ring { radius, width: 0.01, colour: WHITE, bright: 0.5, arcs };
        let ball = Ball { at: on_ring(2.0, TAU * 0.75), size: 0.3, colour: WHITE, glow: 0.0 };
        let mut model = model(vec![ball], vec![ring(1.0, vec![]), ring(2.0, vec![bright]), ring(3.0, vec![])]);
        let size = [300, 300];
        let view = view(1.2, size);
        let draw = |model: &Orrery| model.engraved(&view, size, 1.0, 0);
        let ink = draw(&model);
        let at = |point: Vec3| {
            let (x, y) = view.place(point).unwrap();
            (x as usize, y as usize)
        };
        // How many of the places along a ring have ink: all of a line, and a quarter of the dots.
        let share = |radius: f64, from: f64, to: f64| {
            let places = (0..1_000).map(|i| at(on_ring(radius, from + (to - from) * f64::from(i) / 1_000.0)));
            places.filter(|(x, y)| ink[y * 300 + x]).count() as f64 / 1_000.0
        };
        assert!(share(1.0, 0.0, TAU) > 0.99, "{}", share(1.0, 0.0, TAU));
        assert!((0.15..0.4).contains(&share(3.0, 0.0, TAU)), "{}", share(3.0, 0.0, TAU));
        assert!(share(2.0, -0.25, 0.25) > 0.99 && share(2.0, 1.0, 3.0) < 0.4, "where it is bright it is a line");
        // To the right of the sun it is day on the left half of a planet.
        let (x, y) = at(ball.at + vec3(0.0, 0.3, 0.0));
        assert!(ink[y * 300 + x - 6] && !ink[y * 300 + x + 6]);
        // A line goes on behind a planet, and stops a little before it.
        let line = model.engraved(&view, size, 1.0, 1);
        let wide = ball.size / ((ball.at - view.eye).length() * view.pixel);
        let along = |off: f64| {
            let (from, to) = (TAU * 0.75, off / (2.0 / ((ball.at - view.eye).length() * view.pixel)));
            let (x, y) = at(on_ring(2.0, from + to));
            line[y * 300 + x]
        };
        assert!(along(wide + 5.0) && !along(wide + 1.7), "{wide}");
        let black = |ink: &[bool]| ink.iter().filter(|on| **on).count();
        model.balls[0].glow = 1.6;
        let (shines, dark) = (black(&draw(&model)), black(&ink));
        assert!(shines > dark + 20, "{dark} and {shines}");
        // On a small picture only the outermost ring is dotted.
        let small = Camera { target: Vec3::ZERO, turn: 0.0, lift: 1.2, distance: 12.0, opening: 0.6 }.look([40, 40]);
        let few = model.engraved(&small, [40, 40], 1.0, 0);
        let between = (0..40).filter(|i| few[20 * 40 + i]).count();
        assert!(between < 12, "{between} dots across the middle");
        // Pixels that are twice as high cover twice as much, and there are half as many.
        assert_eq!(model.engraved(&view, [300, 150], 2.0, 0).len(), 45_000);
    }
}
