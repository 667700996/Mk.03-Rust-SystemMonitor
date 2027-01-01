//! Where the eye is, and what it sees from there.
//!
//! A camera looks at a point from a side, a height and a distance. To orbit is to change the first two, and
//! [`Camera::framed`] finds the third: the least distance from which a whole box is in the picture. The eye never goes
//! below the land: where a path would lead through a hill, [`Camera::view`] lifts it over, without a kink.

use super::field::Field;
use omni_core::math::clamp;
use omni_maths::real::tan;
use omni_maths::space::{Ray, Vec3, vec3};

/// An eye that looks at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// What it looks at.
    pub target: Vec3,
    /// From which side: the turn about the vertical in radians, zero from the front, where the last row is.
    pub turn: f64,
    /// From how high: the angle to the level in radians.
    pub lift: f64,
    /// From how far away.
    pub distance: f64,
    /// The angle in radians between the upper and the lower edge of the picture.
    pub opening: f64,
}

impl Camera {
    /// As far away as it takes to see all of a box, and no further. The box stands on the water around the middle of the
    /// land with the given width, height and depth; `room` is the part of the picture it may fill, across and upwards,
    /// and `aspect` how many times as wide as high the picture is.
    ///
    /// A corner at `c` from the point looked at is `d - c·e` before an eye at the distance `d` in the direction `e`. It is
    /// in the picture if it lies aside by no more than that times the slope of the picture's edge, so each corner and each
    /// edge ask for a least distance, and the largest of them does for all.
    #[must_use]
    pub fn framed(self, size: Vec3, aspect: f64, room: [f64; 2]) -> Self {
        let (towards, right) = (Vec3::from_angles(self.turn, self.lift), aside(self.turn));
        let up = towards.cross(right);
        let slope = tan(0.5 * clamp(self.opening, 1e-3, 3.0));
        let edges = [slope * aspect * room[0], slope * room[1]];
        let corners = (0..8u8).map(|i| {
            let side = |bit: u8, size: f64| if i & bit == 0 { -0.5 * size } else { 0.5 * size };
            vec3(side(1, size.x), side(2, size.y) + 0.5 * size.y, side(4, size.z)) - self.target
        });
        let distance = corners.fold(0.0_f64, |most, c| {
            let least = (c.dot(right).abs() / edges[0]).max(c.dot(up).abs() / edges[1]);
            most.max(c.dot(towards) + least)
        });
        Self { distance, ..self }
    }

    /// Where the eye would be if there were no land.
    pub fn eye(&self) -> Vec3 {
        self.target + Vec3::from_angles(self.turn, self.lift) * self.distance
    }

    /// The view on a picture of so many pixels, from at least `clearance` above the land and the water, which stands as
    /// high as `sea`.
    pub fn view(&self, field: &Field, sea: f64, clearance: f64, [width, height]: [usize; 2]) -> View {
        let mut eye = self.eye();
        // Close to the lowest height allowed a parabola leads over from the path to that height, without a kink.
        let lowest = field.above(eye.x, eye.z, clearance).max(sea + clearance);
        let below = ((lowest + clearance - eye.y) / (2.0 * clearance)).max(0.0);
        eye.y = if below < 1.0 { eye.y + clearance * below * below } else { lowest };
        self.from(eye, [width, height])
    }

    /// The view on a picture of so many pixels where nothing is in the way.
    pub fn look(&self, size: [usize; 2]) -> View {
        self.from(self.eye(), size)
    }

    fn from(&self, eye: Vec3, [width, height]: [usize; 2]) -> View {
        let ahead = (self.target - eye).unit();
        let right = aside(self.turn);
        let pixel = 2.0 * tan(0.5 * clamp(self.opening, 1e-3, 3.0)) / height.max(1) as f64;
        View { eye, ahead, right, up: right.cross(ahead), pixel, middle: [width, height].map(|n| n as f64 * 0.5) }
    }
}

/// What is to the right for an eye that looks from this side.
fn aside(turn: f64) -> Vec3 {
    let side = Vec3::from_angles(turn, 0.0);
    vec3(side.z, 0.0, -side.x)
}

/// What an eye sees, as a frame of three directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Where the eye is.
    pub eye: Vec3,
    ahead: Vec3,
    right: Vec3,
    up: Vec3,
    /// The size of a pixel at the distance one.
    pub pixel: f64,
    middle: [f64; 2],
}

impl View {
    /// The ray through a place in the picture, in pixels from its upper left corner.
    pub fn ray(&self, x: f64, y: f64) -> Ray {
        let (right, up) = ((x - self.middle[0]) * self.pixel, (self.middle[1] - y) * self.pixel);
        Ray { from: self.eye, along: (self.ahead + self.right * right + self.up * up).unit() }
    }

    /// Where in the picture a point is; nothing if it is behind the eye or outside.
    pub fn place(&self, point: Vec3) -> Option<(f64, f64)> {
        let way = point - self.eye;
        let depth = way.dot(self.ahead) * self.pixel;
        if depth.is_nan() || depth <= 0.0 {
            return None;
        }
        let x = self.middle[0] + way.dot(self.right) / depth;
        let y = self.middle[1] - way.dot(self.up) / depth;
        ([x, y].iter().zip(self.middle).all(|(at, middle)| (0.0..=2.0 * middle).contains(at))).then_some((x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::heights;
    use super::*;
    use proptest::prelude::*;

    fn camera() -> impl Strategy<Value = Camera> {
        let target = (-8.0..8.0, -1.0..4.0, -8.0..8.0).prop_map(|(x, y, z)| vec3(x, y, z));
        (target, -9.0..9.0, -0.3..1.5, 0.5..30.0, 0.2..1.5).prop_map(|(target, turn, lift, distance, opening)| Camera {
            target,
            turn,
            lift,
            distance,
            opening,
        })
    }

    proptest! {
        #[test]
        fn a_point_is_where_its_ray_goes_through(camera in camera(), x in 0.0..400.0, y in 0.0..240.0, distance in 0.1..50.0) {
            let view = camera.view(&Field::new(&[], 0, [1.0, 1.0]).unwrap(), 0.0, 0.5, [400, 240]);
            let (there_x, there_y) = view.place(view.ray(x, y).at(distance)).unwrap();
            prop_assert!((there_x - x).abs() < 1e-6 && (there_y - y).abs() < 1e-6);
            prop_assert_eq!(view.place(view.ray(x, y).at(-distance)), None);
        }

        #[test]
        fn a_framed_box_is_in_the_picture_and_only_just(
            camera in camera(),
            size in (1.0..150.0, 0.5..30.0, 1.0..90.0),
            (width, height) in (20usize..400, 20usize..400),
            room in (0.3..1.0, 0.3..1.0),
        ) {
            let size = vec3(size.0, size.1, size.2);
            let camera = Camera { lift: camera.lift.abs(), ..camera };
            let camera = camera.framed(size, width as f64 / height as f64, [room.0, room.1]);
            // How much of the room a corner takes at most, from a distance.
            let taken = |camera: Camera| {
                let view = camera.view(&Field::new(&[], 0, [1.0, 1.0]).unwrap(), 0.0, 0.0, [width, height]);
                let corners = (0..8u8).map(|i| {
                    let at = |bit: u8| if i & bit == 0 { -0.5 } else { 0.5 };
                    let way = vec3(size.x * at(1), size.y * (0.5 + at(2)), size.z * at(4)) - view.eye;
                    let depth = way.dot(view.ahead) * view.pixel;
                    let (x, y) = (way.dot(view.right) / depth, way.dot(view.up) / depth);
                    let part = (2.0 * x.abs() / width as f64 / room.0).max(2.0 * y.abs() / height as f64 / room.1);
                    if depth > 0.0 { part } else { f64::INFINITY }
                });
                (view.eye == camera.eye()).then(|| corners.fold(0.0, f64::max))
            };
            let (here, nearer) = (taken(camera), taken(Camera { distance: 0.99 * camera.distance, ..camera }));
            prop_assume!(here.is_some() && nearer.is_some());
            prop_assert!((here.unwrap() - 1.0).abs() < 1e-6, "{here:?}");
            prop_assert!(nearer.unwrap() > 1.0, "{nearer:?}");
        }

        #[test]
        fn no_way_goes_through_the_land(from in camera(), to in camera(), (heights, columns) in heights()) {
            let field = Field::new(&heights, columns, [1.0, 1.7]).unwrap();
            let way = |k: u32| {
                let mix = |a: f64, b: f64| a + (b - a) * f64::from(k) / 500.0;
                Camera {
                    target: from.target.towards(to.target, mix(0.0, 1.0)),
                    turn: mix(from.turn, to.turn),
                    lift: mix(from.lift, to.lift),
                    distance: mix(from.distance, to.distance),
                    opening: from.opening,
                }
            };
            let mut last: Option<View> = None;
            for k in 0..=500 {
                let view = way(k).view(&field, 0.0, 0.5, [40, 24]);
                let ground = field.lie(field.grid(view.eye)).map_or(0.0, |lie| lie.height.max(0.0));
                prop_assert!(view.eye.y >= ground + 0.5 - 1e-9, "{:?} over {}", view.eye, ground);
                // It never jumps either: up and down it goes no faster than the path does, and 1.2 times that aside.
                if let Some(last) = last {
                    let path = way(k).eye() - way(k - 1).eye();
                    prop_assert!((view.eye - last.eye).length() <= 2.3 * path.length() + 1e-9);
                }
                last = Some(view);
            }
        }
    }
}
