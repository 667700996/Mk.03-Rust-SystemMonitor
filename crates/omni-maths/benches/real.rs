//! What an elementary function costs, beside that of the platform's library: a thousand arguments at a time.
#![allow(missing_docs)]

use criterion::{Criterion, Throughput, black_box, criterion_group, criterion_main};
use omni_maths::real::{self, swift};

type Function = fn(f64) -> f64;

fn functions(c: &mut Criterion) {
    let table: [(&str, Function, Function, f64); 13] = [
        ("exp", real::exp, f64::exp, 20.0),
        ("exp_m1", real::exp_m1, f64::exp_m1, 2.0),
        ("ln", real::ln, f64::ln, 20.0),
        ("pow", |x| real::pow(x, 2.2), |x| x.powf(2.2), 20.0),
        ("sin_cos", |x| real::sin_cos(x).0, |x| x.sin_cos().0, 20.0),
        ("sin_huge", |x| real::sin_cos(x).0, f64::sin, 1e200),
        ("tan", real::tan, f64::tan, 20.0),
        ("cbrt", real::cbrt, f64::cbrt, 20.0),
        ("sqrt", real::sqrt, f64::sqrt, 20.0),
        ("swift_exp", swift::exp, f64::exp, 20.0),
        ("swift_pow", |x| swift::pow(x, 2.2), |x| x.powf(2.2), 20.0),
        ("swift_sin_cos", |x| swift::sin_cos(x).0, |x| x.sin_cos().0, 20.0),
        ("swift_sqrt", swift::sqrt, f64::sqrt, 20.0),
    ];
    for (name, ours, theirs, up_to) in table {
        let arguments: Vec<f64> = (1..=1000).map(|i| up_to * f64::from(i) / 1000.0).collect();
        let mut group = c.benchmark_group(name);
        group.throughput(Throughput::Elements(1000));
        for (whose, function) in [("ours", ours), ("platform", theirs)] {
            group.bench_function(whose, |b| b.iter(|| arguments.iter().map(|x| function(black_box(*x))).sum::<f64>()));
        }
        group.finish();
    }
}

criterion_group!(benches, functions);
criterion_main!(benches);
