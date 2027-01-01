//! Points, directions and turns in three dimensions.

use crate::real::{sin_cos, sqrt};
use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

/// A point or a direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    /// To the right.
    pub x: f64,
    /// Up.
    pub y: f64,
    /// Towards the viewer.
    pub z: f64,
}

/// Short for [`Vec3`] in formulas.
pub const fn vec3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    /// Nowhere.
    pub const ZERO: Self = vec3(0.0, 0.0, 0.0);
    /// Straight up.
    pub const UP: Self = vec3(0.0, 1.0, 0.0);

    /// The product that says how far two directions agree.
    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    /// The direction that stands upright on both.
    #[must_use]
    pub fn cross(self, o: Self) -> Self {
        vec3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }

    /// How long it is.
    pub fn length(self) -> f64 {
        sqrt(self.dot(self))
    }

    /// The same direction with length one; nowhere stays nowhere.
    #[must_use]
    pub fn unit(self) -> Self {
        let length = self.length();
        if length > 0.0 { self / length } else { Self::ZERO }
    }

    /// The way from here (0) to there (1).
    #[must_use]
    pub fn towards(self, there: Self, part: f64) -> Self {
        self + (there - self) * part
    }

    /// Component by component.
    #[must_use]
    pub fn map(self, f: impl Fn(f64) -> f64) -> Self {
        vec3(f(self.x), f(self.y), f(self.z))
    }

    /// Component times component: light through a filter.
    #[must_use]
    pub fn times(self, o: Self) -> Self {
        vec3(self.x * o.x, self.y * o.y, self.z * o.z)
    }

    /// Turned about the vertical by an angle in radians, and lifted by another.
    pub fn from_angles(turn: f64, lift: f64) -> Self {
        let ((sin_t, cos_t), (sin_l, cos_l)) = (sin_cos(turn), sin_cos(lift));
        vec3(sin_t * cos_l, sin_l, cos_t * cos_l)
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        vec3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        vec3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, by: f64) -> Self {
        vec3(self.x * by, self.y * by, self.z * by)
    }
}

impl Div<f64> for Vec3 {
    type Output = Self;
    fn div(self, by: f64) -> Self {
        vec3(self.x / by, self.y / by, self.z / by)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        vec3(-self.x, -self.y, -self.z)
    }
}

/// A line that begins somewhere and never ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// Where it begins.
    pub from: Vec3,
    /// Where it goes: length one.
    pub along: Vec3,
}

impl Ray {
    /// Where it is after some distance.
    pub fn at(&self, distance: f64) -> Vec3 {
        self.from + self.along * distance
    }
}
