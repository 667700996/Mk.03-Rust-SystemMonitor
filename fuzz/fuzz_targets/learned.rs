//! Arbitrary bits must never panic, hang or over-allocate the learnt model behind `.omni` version 2,
//! and what it makes of them must survive being written again.
#![no_main]

use libfuzzer_sys::fuzz_target;
use omni_collect::learned::Learner;
use omni_core::entropy::{BitReader, BitWriter};

fuzz_target!(|data: &[u8]| {
    let (mut there, mut back, mut again) = (Learner::default(), Learner::default(), Learner::default());
    for frame in data.split(|&b| b == 0xA5).take(4) {
        let Ok(snapshot) = there.read(&mut BitReader::new(frame)) else { return };
        // Shares are kept in hundredths, and beyond this a float has no room for them.
        let shares = snapshot.cpu.per_core.iter().chain(&snapshot.cpu.load).chain([&snapshot.cpu.total]);
        if shares.chain(snapshot.processes.iter().map(|p| &p.cpu)).any(|&share| share > 131_072.0) {
            return;
        }
        let mut bytes = Vec::new();
        let mut writer = BitWriter::new(&mut bytes);
        back.write(&mut writer, &snapshot).expect("what was read can be written");
        writer.finish();
        assert_eq!(again.read(&mut BitReader::new(&bytes)).as_ref(), Ok(&snapshot));
    }
});
