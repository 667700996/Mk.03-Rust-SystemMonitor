//! Arbitrary bytes must never panic, hang or over-allocate the `.omni` decoder.
#![no_main]

use libfuzzer_sys::fuzz_target;
use omni_collect::recording::{MAGIC, RecordingReader, VERSION};

fuzz_target!(|data: &[u8]| {
    // Half the inputs get a valid signature so the fuzzer reaches frame decoding.
    let mut bytes = Vec::with_capacity(data.len() + 9);
    if let Some(b) = data.first().filter(|&b| b & 1 == 0) {
        bytes.extend_from_slice(&MAGIC);
        bytes.push(if b & 2 == 0 { VERSION } else { 1 });
        bytes.extend_from_slice(&data[1..]);
    } else {
        bytes.extend_from_slice(data);
    }
    if let Ok(mut reader) = RecordingReader::new(bytes) {
        while reader.next_frame().is_some() {}
        assert!(reader.tail().is_some());
    }
});
