//! How long a picture takes to become cells, against the plain way of trying every group.
#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use omni_core::rng::Pcg32;
use omni_lumen::cells::{Family, Palette, fit};
use omni_lumen::light::{Light, Picture, oklab};
use omni_maths::space::Vec3;

/// Hills under a sky, with some grain: smooth parts, edges and noise.
fn landscape(width: usize, height: usize) -> Picture {
    let mut rng = Pcg32::new(3, 3);
    let mut picture = Picture::dark(width, height);
    for (i, pixel) in picture.pixels.iter_mut().enumerate() {
        let (x, y) = ((i % width) as f64 / width as f64, (i / width) as f64 / height as f64);
        let hill = 0.6 + 0.15 * (x * 9.0).sin() + 0.05 * (x * 41.0).sin();
        let light = if y < hill { [0.2 + y, 0.3 + 0.5 * y, 0.9 - 0.6 * y] } else { [0.05, 0.2 * y, 0.03 + 0.1 * x] };
        *pixel = Light { x: light[0], y: light[1], z: light[2] } * (0.9 + 0.2 * rng.next_f64());
    }
    picture
}

/// Every group of eight subpixels in the order of Gray's code, one subpixel changing sides at a time.
fn walk(points: &[Vec3]) -> (u8, f64) {
    let mean = points.iter().fold(Vec3::ZERO, |a, b| a + *b) / 8.0;
    let (mut sum, mut group, mut best) = (Vec3::ZERO, 0u8, (0, 0.0));
    for step in 1..128u32 {
        let bit = step.trailing_zeros();
        group ^= 1 << bit;
        let off = points[bit as usize] - mean;
        sum = if group >> bit & 1 == 1 { sum + off } else { sum - off };
        let k = f64::from(group.count_ones());
        let gain = sum.dot(sum) * 8.0 / (k * (8.0 - k));
        if gain > best.1 {
            best = (group, gain);
        }
    }
    best
}

/// The same straight from the definition: every way to part them, the mean of either side, and every distance to it.
fn plainly(points: &[Vec3]) -> f64 {
    let error = |group: u32| {
        [0, 1].map(|side| {
            let side = || (0..8).filter(|i| group >> i & 1 == side).map(|i| points[i]);
            let mean = side().fold(Vec3::ZERO, |a, b| a + b) / side().count().max(1) as f64;
            side().map(|p| (p - mean).dot(p - mean)).sum::<f64>()
        })
    };
    (0..128).map(|group| error(group).iter().sum()).fold(f64::INFINITY, f64::min)
}

fn cells(c: &mut Criterion) {
    let mut g = c.benchmark_group("cells_200x60");
    for (family, name) in [
        (Family::Half, "half"),
        (Family::Quadrant, "quadrant"),
        (Family::Sextant, "sextant"),
        (Family::Octant, "octant"),
        (Family::Letters, "letters"),
    ] {
        let (wide, high) = family.grid();
        let picture = landscape(200 * wide, 60 * high);
        for (palette, colours) in [(Palette::full(), "full"), (Palette::xterm(), "xterm")] {
            g.bench_function(format!("{name}_{colours}"), |b| {
                b.iter(|| fit(black_box(&picture), family, &palette, None));
            });
        }
    }
    let picture = landscape(400, 240);
    let before = fit(&picture, Family::Octant, &Palette::full(), None);
    g.bench_function("octant_full_with_before", |b| {
        b.iter(|| fit(black_box(&picture), Family::Octant, &Palette::full(), Some(&before)));
    });
    let labs: Vec<Vec3> = picture.pixels.iter().map(|&light| oklab(light)).collect();
    g.bench_function("octant_groups_alone_by_gray_code", |b| {
        b.iter(|| black_box(&labs).chunks_exact(8).map(walk).fold(0.0, |all, best| all + best.1));
    });
    g.bench_function("octant_groups_alone_by_definition", |b| {
        b.iter(|| black_box(&labs).chunks_exact(8).map(plainly).sum::<f64>());
    });
    g.finish();
}

criterion_group!(benches, cells);
criterion_main!(benches);
