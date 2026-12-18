//! Throughput of the `.omni` codec on a realistic synthetic session.
#![allow(missing_docs)]

use criterion::{Criterion, Throughput, black_box, criterion_group, criterion_main};
use omni_collect::recording::{Decoder, Encoder, encode_all};
use omni_collect::{RecordingReader, Source, SyntheticSource};

fn codec(c: &mut Criterion) {
    let mut source = SyntheticSource::new(42);
    let frames: Vec<_> = (0..600).map(|_| source.sample().unwrap()).collect();
    let bytes = encode_all(source.host(), &frames);

    let mut g = c.benchmark_group("omni_codec");
    g.throughput(Throughput::Elements(frames.len() as u64));
    g.bench_function("encode_600_frames", |b| {
        let mut out = Vec::with_capacity(1 << 20);
        b.iter(|| {
            let mut enc = Encoder::new();
            out.clear();
            for f in &frames {
                enc.encode(black_box(f), &mut out);
            }
            out.len()
        });
    });
    g.bench_function("decode_600_frames", |b| {
        b.iter(|| RecordingReader::new(black_box(bytes.clone())).unwrap().count());
    });
    g.finish();
    let _ = Decoder::new();
    println!(
        "omni codec: {} frames → {} bytes ({:.0} B/frame)",
        frames.len(),
        bytes.len(),
        bytes.len() as f64 / frames.len() as f64
    );
}

criterion_group!(benches, codec);
criterion_main!(benches);
