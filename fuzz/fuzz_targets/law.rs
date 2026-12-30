//! Any text is a law or an error, and a law survives being written out and any clock.
#![no_main]

use libfuzzer_sys::fuzz_target;
use omni_core::Law;

fuzz_target!(|input: (&str, Vec<(u16, i8)>)| {
    let (text, samples) = input;
    let law = match Law::parse(text) {
        Ok(law) => law,
        Err(e) => return assert!(text.is_char_boundary(e.at)),
    };
    let again = Law::parse(&law.to_string()).expect("a law reads back");
    assert_eq!(again.formula(), law.formula());

    let (mut monitor, mut verdicts, mut now) = (law.monitor(), Vec::new(), 0);
    for (step, x) in samples {
        now += u64::from(step);
        let readings: Vec<f64> = (1..).map(|k| f64::from(x) * f64::from(k)).take(law.signals().len()).collect();
        monitor.push(now, &readings, &mut verdicts);
    }
    let pending = monitor.pending();
    assert_eq!(verdicts.len() + pending.len(), monitor.taken() as usize);
    assert!(pending.iter().all(|(best, worst)| best.verdict.holds || !worst.verdict.holds));
});
