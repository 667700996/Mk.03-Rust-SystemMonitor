//! What a frame of the landscape costs: 400 by 240 pixels over 60 rows of 144 samples.
#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use omni_core::rng::{Pcg32, fbm};
use omni_lumen::land::camera::Camera;
use omni_lumen::land::field::Field;
use omni_lumen::land::horizon::{Horizons, Skylight};
use omni_lumen::land::sky::{Air, Sky};
use omni_lumen::land::trace::{Mark, Marker, Matter, Scene, Spot};
use omni_lumen::light::Light;
use omni_maths::space::{Ray, Vec3, vec3};

const COLUMNS: usize = 144;
const ROWS: usize = 60;
const SIZE: [usize; 2] = [400, 240];

fn land() -> Vec<f64> {
    let height = |i: usize| 14.0 * (fbm(i as u64 / 720, (i % COLUMNS) as f64 * 0.09, 5) - 0.3).max(0.02);
    (0..ROWS * COLUMNS).map(height).collect()
}

fn land_and_sky(c: &mut Criterion) {
    let mut g = c.benchmark_group("land");
    g.sample_size(10);
    let heights = land();
    let field = Field::new(&heights, COLUMNS, [1.0, 1.2]).unwrap();
    g.bench_function("field", |b| b.iter(|| Field::new(black_box(&heights), COLUMNS, [1.0, 1.2])));
    g.bench_function("horizons", |b| b.iter(|| Horizons::new(black_box(&field))));
    g.bench_function("air", |b| b.iter(|| Air::new(black_box(1.0))));
    let air = Air::new(1.0);
    g.bench_function("sky", |b| b.iter(|| Sky::new(air.clone(), Vec3::from_angles(2.0, black_box(0.2)), 1.0, 1)));

    let mut rng = Pcg32::new(1, 1);
    let mut point = |up: f64| vec3(144.0 * rng.next_f64() - 72.0, up, 72.0 * rng.next_f64() - 36.0);
    let rays: Vec<Ray> =
        (0..1000).map(|_| (point(12.0), point(2.0))).map(|(a, b)| Ray { from: a, along: (b - a).unit() }).collect();
    g.bench_function("thousand_rays", |b| b.iter(|| rays.iter().filter(|ray| field.cast(ray).is_some()).count()));
    // The same without the pyramid: a march in steps of a tenth of a cell, which may still miss a ridge.
    let march = |ray: &Ray| {
        (0..2000)
            .map(|k| ray.at(f64::from(k) * 0.1))
            .any(|at| field.lie(field.grid(at)).is_some_and(|lie| lie.height > at.y))
    };
    g.bench_function("thousand_rays_marched", |b| b.iter(|| rays.iter().filter(|ray| march(ray)).count()));

    let horizons = Horizons::new(&field);
    for (name, sun) in [("frame_day", 0.35), ("frame_dusk", -0.1)] {
        let sky = Sky::new(air.clone(), Vec3::from_angles(2.6, sun), 1.0, 1);
        g.bench_function(format!("{name}_skylight"), |b| {
            b.iter(|| Skylight::new(&field, &horizons, &sky, Light::ZERO));
        });
        let skylight = Skylight::new(&field, &horizons, &sky, Light::ZERO);
        let camera = Camera { target: vec3(0.0, 5.0, 0.0), turn: 0.2, lift: 0.15, distance: 115.0, opening: 0.55 };
        let scene = Scene {
            field: &field,
            sky: &sky,
            skylight: &skylight,
            view: camera.view(&field, 0.0, 1.0, SIZE),
            width: SIZE[0],
            scale: 0.12,
            material: |_: &Spot| Matter::from(vec3(0.4, 0.35, 0.3)),
            sea: 0.0,
            marker: Some(Marker { mark: Mark::Row(59.0), light: vec3(2.0, 1.0, 0.5), width: 0.2 }),
            ripple: 0.001,
        };
        g.bench_function(name, |b| b.iter(|| (0..SIZE[1]).map(|y| scene.row(y).len()).sum::<usize>()));
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        g.bench_function(format!("{name}_on_all_cores"), |b| {
            b.iter(|| {
                std::thread::scope(|scope| {
                    for thread in 0..threads {
                        let scene = &scene;
                        scope.spawn(move || {
                            (thread..SIZE[1]).step_by(threads).for_each(|y| _ = black_box(scene.row(y)));
                        });
                    }
                });
            });
        });
    }
    g.finish();
}

criterion_group!(benches, land_and_sky);
criterion_main!(benches);
