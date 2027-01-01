//! Land under a sky.
//!
//! The light on the land depends on both, but how much of the sky a hill hides from a valley is up to the land alone,
//! and that is the larger part of the work. So it is kept when the hour changes.

use super::field::Field;
use super::horizon::{Horizons, Skylight};
use super::sky::Sky;
use super::trace::{Matter, Spot};
use core::f64::consts::PI;
use omni_core::math::clamp;
use omni_core::rng::{fbm, value_noise};
use omni_maths::real::exp;
use omni_maths::space::vec3;

const PALE: f64 = 0.2; // the part of the light that open land throws back

/// A land and the light of a sky on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    field: Field,
    horizons: Horizons,
    skylight: Skylight,
}

impl Ground {
    /// Lights a land.
    #[must_use]
    pub fn new(field: Field, sky: &Sky) -> Self {
        let horizons = Horizons::new(&field);
        Self { skylight: light(&field, &horizons, sky), field, horizons }
    }

    /// The same land under another sky.
    #[must_use]
    pub fn under(self, sky: &Sky) -> Self {
        Self { skylight: light(&self.field, &self.horizons, sky), ..self }
    }

    /// The land.
    pub fn field(&self) -> &Field {
        &self.field
    }

    /// The light of the sky on it.
    pub fn skylight(&self) -> &Skylight {
        &self.skylight
    }
}

/// The light on a land, with what the land around it throws back of the sun.
fn light(field: &Field, horizons: &Horizons, sky: &Sky) -> Skylight {
    Skylight::new(field, horizons, sky, sky.direct(0.0) * (PALE / PI * sky.lamp().y.max(0.0)))
}

/// From 0 to 1 while `x` goes from one place to another, at rest at both.
fn rise(from: f64, to: f64, x: f64) -> f64 {
    let part = clamp((x - from) / (to - from), 0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// How far the cracks in glowing land are open at a spot, from 0 for the crust between them to 1 in the middle of one.
#[must_use]
pub fn cracks(spot: &Spot) -> f64 {
    let [across, along] = if spot.wall { [spot.grid[0] + spot.grid[1], spot.height * 0.8] } else { spot.grid };
    // Two families of lines, each bent by the other, so that they meet at all angles.
    let line = |seed: u64, at: f64, by: f64| {
        let off = value_noise(seed, at + 2.5 * fbm(seed + 1, by, 2)) - 0.5;
        exp(-(off * off) / 0.006)
    };
    line(21, across * 0.45, along * 0.35).max(line(31, along * 0.6, across * 0.21))
}

/// What land is made of whose summits are `high`: meadows in the plain, rock above them and wherever it is steep, and
/// snow near the top where it can lie.
pub fn earth(high: f64) -> impl Fn(&Spot) -> Matter {
    move |spot| {
        let along = if spot.wall { spot.height * 1.7 } else { spot.grid[1] * 0.4 };
        let grain = fbm(9, along + 1.5 * fbm(4, spot.grid[0] * 0.13, 3), 3);
        let rock = vec3(0.24, 0.16, 0.12).towards(vec3(0.40, 0.29, 0.22), grain);
        if spot.wall {
            return (rock * 0.6).into();
        }
        let height = spot.height / high;
        let meadow = vec3(0.05, 0.10, 0.05).towards(vec3(0.24, 0.20, 0.08), rise(0.05, 0.35, height));
        let ground = rock.towards(meadow, rise(0.62, 0.86, spot.normal.y) * (1.0 - rise(0.3, 0.6, height)));
        ground.towards(vec3(0.88, 0.90, 0.94), rise(0.6, 0.85, height) * rise(0.35, 0.80, spot.normal.y)).into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::sky::Air;
    use super::*;
    use omni_maths::space::Vec3;

    #[test]
    fn glowing_land_is_mostly_crust_with_cracks_all_over_it() {
        let normal = Vec3::UP;
        for wall in [false, true] {
            let spot = |x: u32, y: u32| Spot {
                grid: [f64::from(x) / 5.0, f64::from(y) / 5.0],
                height: f64::from(y) / 5.0,
                normal,
                wall,
                pixel: [0.1; 3],
            };
            let open = |x: u32, y: u32| cracks(&spot(x, y));
            let part = (0..10_000).filter(|i| open(i % 100, i / 100) > 0.5).count();
            assert!((800..4_000).contains(&part), "{part} of 10000 are open");
            // Wherever one looks there is one.
            for i in 0..25 {
                let near = (0..400).map(|k| open(i % 5 * 20 + k % 20, i / 5 * 20 + k / 20));
                assert!(near.fold(0.0, f64::max) > 0.5, "none around {i}");
            }
        }
    }

    #[test]
    fn another_hour_is_as_if_it_had_been_that_hour_at_first() {
        let heights: alloc::vec::Vec<f64> = (0..96).map(|i| 1.0 + 3.0 * fbm(3, f64::from(i) * 0.31, 3)).collect();
        let field = Field::new(&heights, 12, [1.0, 1.5]).unwrap();
        let [noon, night] = [0.9, -0.5].map(|lift| Sky::new(Air::new(1.0), Vec3::from_angles(0.4, lift), 0.5, 1));
        let at_noon = Ground::new(field.clone(), &noon);
        assert_ne!(at_noon, Ground::new(field.clone(), &night));
        assert_eq!(at_noon.under(&night), Ground::new(field, &night));
    }

    #[test]
    fn snow_lies_high_and_flat_rock_is_steep_and_meadows_are_green() {
        let earth = earth(10.0);
        let spot = |height: f64, normal: Vec3| Spot {
            grid: [3.0, 4.0],
            height,
            normal: normal.unit(),
            wall: false,
            pixel: [0.1; 3],
        };
        let [summit, cliff, plain] = [spot(9.0, Vec3::UP), spot(9.0, vec3(1.0, 0.1, 0.0)), spot(0.3, Vec3::UP)];
        let [snow, rock, grass] = [summit, cliff, plain].map(|spot| earth(&spot).part);
        assert!(snow.x > 0.85 && snow.z > snow.x, "{snow:?}");
        assert!(rock.x < 0.45 && rock.x > rock.y && rock.y > rock.z, "{rock:?}");
        assert!(grass.y > grass.x && grass.y > grass.z, "{grass:?}");
        assert!(earth(&Spot { wall: true, ..cliff }).part.x < rock.x, "a side of the land is dark");
    }
}
