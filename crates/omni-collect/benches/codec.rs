//! Throughput of both versions of the `.omni` codec on a realistic synthetic session.
#![allow(missing_docs)]

use criterion::{Criterion, Throughput, black_box, criterion_group, criterion_main};
use omni_collect::recording::{encode_all, encode_first_version};
use omni_collect::{RecordingReader, Source, SyntheticSource};

fn codec(c: &mut Criterion) {
    let mut source = SyntheticSource::new(42);
    let frames: Vec<_> = (0..600).map(|_| source.sample().unwrap()).collect();

    let mut g = c.benchmark_group("omni_codec");
    g.throughput(Throughput::Elements(frames.len() as u64));
    for (version, encode) in [(1, encode_first_version as fn(&_, &[_]) -> Vec<u8>), (2, encode_all)] {
        let bytes = encode(source.host(), &frames);
        g.bench_function(format!("encode_600_frames_v{version}"), |b| {
            b.iter(|| encode(source.host(), black_box(&frames)));
        });
        g.bench_function(format!("decode_600_frames_v{version}"), |b| {
            b.iter(|| RecordingReader::new(black_box(bytes.clone())).unwrap().count());
        });
        println!("version {version}: {} frames → {} bytes", frames.len(), bytes.len());
    }
    g.finish();
}

criterion_group!(benches, codec);
criterion_main!(benches);
