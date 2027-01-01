//! Writes a synthetic session to a `.omni` file, without a terminal.
//!
//! ```text
//! cargo run -p omni-collect --example synth -- session.omni 600 [seed [version [chores]]]
//! omni --replay session.omni --speed 10
//! ```

use omni_collect::recording::RecordingWriter;
use omni_collect::{Source, SyntheticSource};
use std::fs::File;
use std::io::BufWriter;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "session.omni".into());
    let frames: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(600);
    let seed: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(42);

    let version = args.next();
    let mut source = SyntheticSource::new(seed);
    if args.next().as_deref() == Some("chores") {
        source = source.with_chores();
    }
    let file = BufWriter::new(File::create(&path)?);
    let mut writer = match version.as_deref() {
        Some("1") => RecordingWriter::first_version(file, source.host())?,
        _ => RecordingWriter::new(file, source.host())?,
    };
    for _ in 0..frames {
        let Some(snapshot) = source.sample() else { break };
        writer.write(&snapshot)?;
    }
    println!(
        "{path}: {} frames, {} bytes ({:.0} B/frame)",
        writer.frames(),
        writer.bytes_written(),
        writer.bytes_written() as f64 / writer.frames().max(1) as f64
    );
    Ok(())
}
