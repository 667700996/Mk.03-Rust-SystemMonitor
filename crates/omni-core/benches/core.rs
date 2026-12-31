//! Micro-benchmarks for the hot paths of a frame: every one of these runs
//! once per sample or once per rendered cell.
#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, Throughput, black_box, criterion_group, criterion_main};
use omni_core::trial::judge;
use omni_core::{
    AnalogSearch, BrailleCanvas, Forecaster, FuzzyMatcher, Law, P2Quantile, Pcg32, Ring, SlidingMax, SpikeDetector,
    Welford,
};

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
    let mut deep = omni_core::Pyramid::new(512);
    (0..100_000).for_each(|i| deep.push(omni_core::pyramid::Extent::from(i as f32)));
    g.bench_function("pyramid_push", |b| b.iter(|| deep.push(black_box(1.0f32).into())));
    g.bench_function("pyramid_finest", |b| b.iter(|| deep.finest(black_box(0), black_box(5_000))));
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

fn forecast(c: &mut Criterion) {
    let mut g = c.benchmark_group("forecast");
    let mut rng = Pcg32::new(7, 7);
    // A busy third of every minute and a half, with noise: twins to be found.
    let load: Vec<u16> =
        (0..9_000).map(|i| (if i % 90 < 30 { 8_000 } else { 1_000 }) + rng.below(500) as u16).collect();
    let mut next = load.iter().copied().cycle();
    let mut search = AnalogSearch::new(599, 40);
    load.iter().for_each(|&x| search.push(x));
    let mut twins = Vec::new();
    g.bench_function("twins_of_600", |b| {
        b.iter(|| {
            search.push(next.next().unwrap_or_default());
            search.nearest(12, 60, &mut twins);
            black_box(twins.len())
        });
    });
    let mut f = Forecaster::new(600);
    load.iter().take(1_200).for_each(|&x| f.push(x));
    g.bench_function("push_600", |b| b.iter(|| f.push(black_box(next.next().unwrap_or_default()))));
    g.finish();
}

fn law(c: &mut Criterion) {
    let mut g = c.benchmark_group("law");
    // A minute of memory in one, a minute of waiting in the other; both cost the same per sample.
    for (name, text) in [("past_1m", "avg(x, 1m) < 90 and x < 95 for 1m"), ("future_1m", "x > 80 -> x < 50 within 1m")]
    {
        let mut monitor = Law::parse(text).unwrap().monitor();
        let (mut rng, mut now, mut out) = (Pcg32::new(3, 3), 0, Vec::new());
        g.bench_function(name, |b| {
            b.iter(|| {
                now += 1_000;
                out.clear();
                monitor.push(now, &[f64::from(rng.below(100))], &mut out);
                black_box(out.len())
            });
        });
        g.bench_function(format!("{name}_pending"), |b| b.iter(|| black_box(monitor.pending()).len()));
    }
    g.finish();
}

fn trial(c: &mut Criterion) {
    let mut g = c.benchmark_group("trial");
    let mut rng = Pcg32::new(7, 7);
    for outcomes in [25, 105] {
        let pairs: Vec<Vec<f64>> = (0..outcomes).map(|_| (0..10).map(|_| rng.next_f64() - 0.4).collect()).collect();
        g.bench_with_input(BenchmarkId::new("judge_10_pairs", outcomes), &pairs, |b, pairs| {
            b.iter(|| judge(black_box(pairs), 0.05).len());
        });
    }
    g.finish();
}

fn lull(c: &mut Criterion) {
    use omni_core::lull::{Chain, Plan};
    let mut chain = Chain::new();
    (0..5_000).for_each(|t| chain.learn(if t / 9 % 3 == 0 { 0.9 } else { 0.04 + f64::from(t % 7) / 20.0 }));
    let mut g = c.benchmark_group("lull");
    // The most there can be: half of all the time is work.
    g.bench_function("plan_256_steps_128_work", |b| b.iter(|| Plan::solve(black_box(&chain), 256, 128, 0.1, false)));
    let plan = Plan::solve(&chain, 256, 128, 0.1, false);
    let near: Vec<f64> = (0..60).map(|t| f64::from(t % 13) / 13.0).collect();
    g.bench_function("decide", |b| {
        b.iter(|| plan.decide(black_box(200.3), 57.7, 0.05, &near, &[0.05, 0.2, 0.7], true));
    });
    g.finish();
}

fn story(c: &mut Criterion) {
    use omni_core::law::{Law, Nature};
    let percent = Nature { low: 0.0, high: 100.0, whole: false, unit: 1.0 };
    let mut g = c.benchmark_group("story");
    for (name, text) in [
        ("implication", "cpu > 80 for 10s -> cpu < 50 within 1m"),
        ("a_day", "avg(cpu, 12h) < 80 or mem < 50 in last 12h"),
        ("in_vain", "(cpu - mem * 0.5 < 50) or (mem < 50 within 1m) or (cpu > 20 in last 1m) or cpu < 50"),
    ] {
        let law = Law::parse(text).unwrap();
        let natures = vec![percent; law.signals().len()];
        g.bench_function(BenchmarkId::new("imagine", name), |b| b.iter(|| black_box(&law).imagine(&natures, 1_000)));
    }
    let law = Law::parse("cpu > 80 for 10s -> cpu < 50 within 5s").unwrap();
    let times: Vec<u64> = (0..600).map(|t| t * 1_000).collect();
    let cpu: Vec<f64> = (0..600).map(|t| if t / 20 % 3 == 0 { 90.0 } else { 10.0 }).collect();
    g.bench_function("excerpt_of_600", |b| b.iter(|| law.excerpt(black_box(&times), &cpu)));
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

criterion_group!(benches, stream, forecast, law, trial, lull, story, fuzzy, braille);
criterion_main!(benches);
