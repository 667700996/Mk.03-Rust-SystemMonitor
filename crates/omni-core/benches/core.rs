//! Micro-benchmarks for the hot paths of a frame: every one of these runs
//! once per sample or once per rendered cell.
#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, Throughput, black_box, criterion_group, criterion_main};
use omni_core::{BrailleCanvas, FuzzyMatcher, P2Quantile, Pcg32, Ring, SlidingMax, SpikeDetector, Welford};

const NAMES: &[&str] = &[
    "WindowServer",
    "kernel_task",
    "launchd",
    "mds_stores",
    "Google Chrome Helper (Renderer)",
    "com.apple.WebKit.WebContent",
    "rust-analyzer",
    "cargo",
    "zsh",
    "Finder",
    "Spotlight",
    "coreaudiod",
    "bluetoothd",
    "Slack Helper (GPU)",
    "node",
    "postgres",
    "Docker Desktop",
];

fn stream(c: &mut Criterion) {
    let mut g = c.benchmark_group("streaming");
    let mut rng = Pcg32::new(1, 1);
    let xs: Vec<f64> = (0..10_000).map(|_| rng.next_f64() * 100.0).collect();
    g.throughput(Throughput::Elements(xs.len() as u64));

    g.bench_function("ring_push", |b| {
        let mut ring = Ring::with_capacity(600);
        b.iter(|| xs.iter().for_each(|&x| _ = ring.push(black_box(x))));
    });
    g.bench_function("sliding_max_600", |b| {
        let mut w = SlidingMax::new(600);
        b.iter(|| xs.iter().for_each(|&x| _ = w.push(black_box(x))));
    });
    g.bench_function("welford", |b| {
        let mut w = Welford::new();
        b.iter(|| xs.iter().for_each(|&x| w.push(black_box(x))));
    });
    g.bench_function("p2_quantile_p99", |b| {
        let mut q = P2Quantile::new(0.99);
        b.iter(|| xs.iter().for_each(|&x| q.push(black_box(x))));
    });
    g.bench_function("spike_detector", |b| {
        let mut d = SpikeDetector::new(60, 4.0);
        b.iter(|| xs.iter().for_each(|&x| _ = black_box(d.observe(x))));
    });
    g.finish();
}

fn fuzzy(c: &mut Criterion) {
    let mut g = c.benchmark_group("fuzzy");
    let corpus: Vec<String> = (0..1000).map(|i| format!("{}-{i}", NAMES[i % NAMES.len()])).collect();
    g.throughput(Throughput::Elements(corpus.len() as u64));
    for needle in ["c", "chr", "gchrnd"] {
        g.bench_with_input(BenchmarkId::new("score_1000_names", needle), needle, |b, needle| {
            let mut m = FuzzyMatcher::new(needle);
            b.iter(|| corpus.iter().filter_map(|s| m.score(black_box(s))).count());
        });
    }
    g.finish();
}

fn braille(c: &mut Criterion) {
    let mut g = c.benchmark_group("braille");
    let mut rng = Pcg32::new(5, 5);
    let series: Vec<f64> = (0..400).map(|_| rng.next_f64()).collect();
    // A 200×20-cell chart: 400×80 pixels, typical for a wide terminal.
    g.throughput(Throughput::Elements(200 * 20));
    g.bench_function("area_chart_200x20", |b| {
        let mut canvas = BrailleCanvas::new(200, 20);
        b.iter(|| {
            canvas.clear();
            let h = canvas.height() - 1;
            let mut prev = None;
            for (x, v) in series.iter().enumerate() {
                let y = h - (v * h as f64) as usize;
                canvas.vline(x, y, h);
                if let Some((px, py)) = prev {
                    canvas.line(px, py, x as isize, y as isize);
                }
                prev = Some((x as isize, y as isize));
            }
            (0..canvas.rows()).map(|r| canvas.row_string(r).len()).sum::<usize>()
        });
    });
    g.finish();
}

criterion_group!(benches, stream, fuzzy, braille);
criterion_main!(benches);
