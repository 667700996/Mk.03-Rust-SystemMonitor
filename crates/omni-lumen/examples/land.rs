//! Draws a synthetic week-by-week load as a landscape, at several heights of the sun.
//!
//! `cargo run --release -p omni-lumen --example land -- <directory>` writes one binary PPM for each.

use omni_core::rng::fbm;
use omni_lumen::land::camera::Camera;
use omni_lumen::land::field::Field;
use omni_lumen::land::ground::{Ground, earth};
use omni_lumen::land::sky::{Air, Sky};
use omni_lumen::land::trace::{Mark, Marker, Matter, Scene, Spot};
use omni_lumen::light::{Light, srgb, tone};
use omni_maths::space::{Vec3, vec3};
use std::io::Write;
use std::path::Path;

const COLUMNS: usize = 144;
const ROWS: usize = 60;
/// How high the land is where the machine is full.
const HIGH: f64 = 13.0;
/// How rough the water is, in the sun.
const RIPPLE: f64 = 0.002;
/// Rays per pixel, along each side.
const FINE: usize = 3;

/// Sixty days of a machine, ten minutes per sample: nights, mornings, a lunch break, quiet weekends, a job after
/// midnight.
fn load(day: usize, step: usize) -> f64 {
    let (hour, day_) = (step as f64 / 6.0, day as f64);
    let bell = |at: f64, wide: f64| (-(hour - at) * (hour - at) / (2.0 * wide * wide)).exp();
    let mood = fbm(11, day_ * 0.29, 3);
    let work = 0.35 + 1.05 * mood;
    let shift = 2.4 * (fbm(5, day_ * 0.13, 2) - 0.5);
    let office = bell(10.0 + shift, 1.5) + 0.85 * bell(15.6 - shift, 2.0);
    let backup = 0.5 * bell(2.4 + 0.5 * shift, 0.6) * fbm(3, day_ * 0.3, 2);
    // Days that follow each other are alike: the noise of one runs over into that of the next.
    let (week, part) = (day as u64 / 3, (day % 3) as f64 / 3.0);
    let noise = |seed: u64| fbm(100 + seed, step as f64 * 0.17, 5);
    let rough = noise(week) + (noise(week + 1) - noise(week)) * part * part * (3.0 - 2.0 * part) - 0.4;
    (0.03 + work * office * (0.8 + 1.1 * rough) + backup + 0.06 * rough).max(0.012)
}

struct Shot {
    name: &'static str,
    /// The sun: height and turn, in degrees.
    sun: [f64; 2],
    haze: f64,
    camera: Camera,
    /// The moon, as a part of the full one.
    moon: f64,
    marker: bool,
    /// How bright the picture is to be, against what the scene proposes.
    bright: f64,
}

fn shots() -> [Shot; 5] {
    let camera = |target: Vec3, turn: f64, lift: f64, distance: f64, opening: f64| Camera {
        target,
        turn: turn.to_radians(),
        lift: lift.to_radians(),
        distance,
        opening: opening.to_radians(),
    };
    let front = vec3(0.0, 7.0, 0.0);
    [
        Shot {
            name: "dawn",
            sun: [2.2, 192.0],
            haze: 0.8,
            camera: camera(vec3(0.0, 5.0, 0.0), 6.0, 6.5, 114.0, 30.0),
            moon: 1.0,
            marker: true,
            bright: 0.45,
        },
        Shot {
            name: "morning",
            sun: [7.0, 75.0],
            haze: 1.5,
            camera: camera(vec3(0.0, 1.0, 4.0), -32.0, 24.0, 130.0, 32.0),
            moon: 1.0,
            marker: false,
            bright: 1.1,
        },
        Shot {
            name: "noon",
            sun: [34.0, -35.0],
            haze: 0.6,
            camera: camera(front, 22.0, 7.0, 122.0, 30.0),
            moon: 1.0,
            marker: false,
            bright: 1.1,
        },
        Shot {
            name: "dusk",
            sun: [-7.0, -8.0],
            haze: 0.8,
            camera: camera(vec3(-8.0, 7.0, 0.0), -16.0, 5.0, 118.0, 32.0),
            moon: 1.0,
            marker: true,
            bright: 0.8,
        },
        Shot {
            name: "night",
            sun: [-24.0, 150.0],
            haze: 0.5,
            camera: camera(vec3(0.0, 13.0, 0.0), 12.0, 0.5, 115.0, 36.0),
            moon: 0.01,
            marker: true,
            bright: 0.55,
        },
    ]
}

fn sky(shot: &Shot) -> Sky {
    let sun = Vec3::from_angles(shot.sun[1].to_radians(), shot.sun[0].to_radians());
    Sky::new(Air::new(shot.haze), sun, shot.moon, 7)
}

fn draw(shot: &Shot, ground: &Ground, sky: &Sky, [width, height]: [usize; 2]) -> Vec<u8> {
    let marker =
        shot.marker.then_some(Marker { mark: Mark::Row((ROWS - 1) as f64), light: vec3(3.0, 1.1, 0.25), width: 0.25 });
    let scene = Scene {
        field: ground.field(),
        sky,
        skylight: ground.skylight(),
        view: shot.camera.view(ground.field(), 0.0, 1.0, [width * FINE, height * FINE]),
        width: width * FINE,
        scale: 0.12,
        material: earth(HIGH),
        sea: 0.0,
        marker,
        ripple: if shot.sun[0] > 0.0 { RIPPLE } else { 0.0 },
    };
    let exposure = ground.skylight().exposure * shot.bright;
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let mut rows: Vec<(usize, Vec<u8>)> = std::thread::scope(|scope| {
        let work = (0..threads).map(|thread| {
            let scene = &scene;
            scope.spawn(move || {
                (thread..height).step_by(threads).map(|y| (y, pixels(scene, y, exposure))).collect::<Vec<_>>()
            })
        });
        let work: Vec<_> = work.collect();
        work.into_iter().flat_map(|thread| thread.join().expect("a row was drawn")).collect()
    });
    rows.sort_unstable_by_key(|(y, _)| *y);
    rows.into_iter().flat_map(|(_, row)| row).collect()
}

/// A row of pixels, each the mean of [`FINE`] times as many rays along both sides, as film would show them.
fn pixels<M: Fn(&Spot) -> Matter>(scene: &Scene<'_, M>, y: usize, exposure: f64) -> Vec<u8> {
    let fine: Vec<Vec<Light>> = (0..FINE).map(|part| scene.row(y * FINE + part)).collect();
    let mean = |x: usize| {
        let rays = fine.iter().flat_map(|row| &row[x * FINE..(x + 1) * FINE]);
        rays.fold(Light::ZERO, |sum, light| sum + tone(*light * exposure)) / (FINE * FINE) as f64
    };
    (0..scene.width / FINE).flat_map(|x| srgb(mean(x))).collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let directory = arguments.next().ok_or("say into which directory")?;
    let width: usize = arguments.next().map_or(Ok(1200), |width| width.parse())?;
    let size = [width, width * 5 / 8];
    let heights: Vec<f64> = (0..ROWS * COLUMNS).map(|i| HIGH * load(i / COLUMNS, i % COLUMNS)).collect();
    let field = Field::new(&heights, COLUMNS, [1.0, 1.2])?;
    let mut ground: Option<Ground> = None;
    for shot in shots() {
        let sky = sky(&shot);
        let lit = match ground.take() {
            Some(ground) => ground.under(&sky),
            None => Ground::new(field.clone(), &sky),
        };
        let mut file = std::fs::File::create(Path::new(&directory).join(shot.name).with_extension("ppm"))?;
        write!(file, "P6\n{} {}\n255\n", size[0], size[1])?;
        file.write_all(&draw(&shot, &lit, &sky, size))?;
        ground = Some(lit);
    }
    Ok(())
}
