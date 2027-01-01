//! How well a pulse is heard: the tables of `docs/beats.md`.
//!
//! ```text
//! cargo run --release -p omni-oracle --example hearing
//! ```

use omni_core::rng::Pcg32;
use omni_maths::real::{ln, sin_cos};
use omni_oracle::pulse::{Ear, Kind, Run, listen};
use std::time::Instant;

/// How often each pulse is tried.
const TRIES: usize = 200;
const KINDS: [Kind; 3] = [Kind::Clock, Kind::Timer, Kind::Rest];
/// Those who start without a clock: how long they wait from one start to the next.
type Gap = fn(&mut Pcg32) -> f64;
const STRANGERS: [(&str, Gap); 5] = [
    ("calls, 60 s on average", |rng| 2.0 - 60.0 * ln(1.0 - rng.next_f64())),
    ("30 to 90 s, evenly", |rng| 30.0 + 60.0 * rng.next_f64()),
    // A timer of 50 s that is late by up to 20 does the same.
    ("50 to 70 s, evenly", |rng| 50.0 + 20.0 * rng.next_f64()),
    ("bursts", |rng| if rng.below(5) > 0 { 5.0 } else { 6.0 + 300.0 * rng.next_f64() }),
    ("one of four gaps", |rng| 40.0 + 10.0 * f64::from(rng.below(4)) + 3.0 * rng.next_f64()),
];

/// What was at work from each of these moments on for so long, as samples a second apart show it.
fn seen(at: f64, long: f64) -> Run {
    Run { start: at.ceil(), end: (at + long).ceil() }
}

/// Starts of some kind, up to `late` seconds late. Of a hundred beats `missed` are left out, and as many starts come in
/// between that are none.
fn pulse(kind: Kind, count: usize, period: f64, late: f64, missed: u32, rng: &mut Pcg32) -> Vec<Run> {
    let (mut last, mut runs) = (0.0, Vec::new());
    for i in 0..count {
        let work = 2.0 + 8.0 * rng.next_f64();
        let error = late * rng.next_f64();
        let start = if kind == Kind::Clock { i as f64 * period + error } else { last + period + error };
        last = if kind == Kind::Rest { start + work } else { start };
        if rng.below(100) >= missed {
            runs.push(seen(start, work));
        }
        if rng.below(100) < missed {
            runs.push(seen(start + work + (period - 2.0 * work) * rng.next_f64(), 1.0));
        }
    }
    runs
}

/// So many starts of a stranger.
fn strange(gap: Gap, count: usize, rng: &mut Pcg32) -> Vec<Run> {
    let mut at = 0.0;
    let starts = core::iter::repeat_with(|| {
        at += gap(rng);
        seen(at, 1.0)
    });
    starts.take(count).collect()
}

fn main() {
    let mut rng = Pcg32::new(1, 1);
    how_well(&mut rng);
    strangers(&mut rng);
    how_likely(&mut rng);
    compare(&mut rng);
}

/// How often a planted pulse is told.
fn how_well(rng: &mut Pcg32) {
    // Of twenty signs of life the first that is told has to win this much.
    let bar = ln(20.0 / 0.01);
    println!("heard among 20 signs of life, in percent of {TRIES} tries, periods of 30 s to 10 min");
    println!("  kind    late up to  missed  after 6    8   10   15   25   50  100 beats");
    for kind in KINDS {
        for (late, missed) in [(0.01, 0), (0.05, 0), (0.1, 0), (0.05, 10), (0.2, 0)] {
            print!("  {:<8} {:>6.0} %  {missed:>4} %  ", format!("{kind:?}"), 100.0 * late);
            for beats in [6, 8, 10, 15, 25, 50, 100] {
                let heard = (0..TRIES).filter(|_| {
                    let period = 30.0 * power(20.0, rng.next_f64());
                    let runs = pulse(kind, beats, period, late * period, missed, rng);
                    listen(&runs, 1.0).is_some_and(|pulse| pulse.evidence >= bar)
                });
                print!("{:>5.0}", 100.0 * heard.count() as f64 / TRIES as f64);
            }
            println!();
        }
    }
}

/// How often chance wins.
fn strangers(rng: &mut Pcg32) {
    println!("\nstrangers that ever win so much within 60 starts, of 4000 each");
    println!("  gaps                      1 in 20  1 in 100  1 in 1000");
    for (name, gap) in STRANGERS {
        let mut won = [0; 3];
        for _ in 0..4_000 {
            let runs = strange(gap, 60, rng);
            let (mut ear, mut most) = (Ear::new(1.0), f64::NEG_INFINITY);
            for n in 2..=runs.len() {
                ear.hear(&runs[..n]);
                most = most.max(ear.evidence());
            }
            for (won, odds) in won.iter_mut().zip([20.0, 100.0, 1_000.0]) {
                *won += u32::from(most > ln(odds));
            }
        }
        println!("  {name:<24} {:>7} {:>9} {:>10}", won[0], won[1], won[2]);
    }
}

/// Whether what is said of the kinds can be relied on.
fn how_likely(rng: &mut Pcg32) {
    println!("\nhow likely a kind is said to be, and how often it was that one");
    println!("  beats   said below 25 %     25 to 50 %     50 to 75 %     above 75 %");
    for beats in [10, 25, 80] {
        let mut bins = [(0.0, 0.0, 0.0); 4];
        for i in 0..1_500 {
            let period = 30.0 + 270.0 * rng.next_f64();
            let late = 0.5 + 4.0 * rng.next_f64();
            let kind = KINDS[i % 3];
            let Some(pulse) = listen(&pulse(kind, beats, period, late, 0, rng), 1.0) else { continue };
            for (other, likely) in KINDS.into_iter().zip(pulse.likely) {
                let bin = &mut bins[((likely * 4.0) as usize).min(3)];
                *bin = (bin.0 + likely, bin.1 + f64::from(u8::from(other == kind)), bin.2 + 1.0);
            }
        }
        print!("  {beats:>5} ");
        for (said, were, all) in bins {
            print!("   {:>4.0} % → {:>3.0} %", 100.0 * said / all, 100.0 * were / all);
        }
        println!();
    }
}

/// The usual way to look for a period in the times of events, for comparison: wind the time up at every length from four
/// samples to a third of the past, and see how well the starts then point in one direction. What is given back is the
/// logarithm of how unlikely the best direction is if all starts fell anywhere (Rayleigh's test), over all lengths.
fn fold(runs: &[Run]) -> f64 {
    let span = runs[runs.len() - 1].start - runs[0].start;
    let (slowest, quickest, step) = (3.0 / span, 0.25, 0.25 / span);
    let lengths = ((quickest - slowest) / step) as u32;
    let best = (0..lengths).fold(0.0, |best: f64, i| {
        let turn = core::f64::consts::TAU * (slowest + f64::from(i) * step);
        let (x, y) = runs.iter().fold((0.0, 0.0), |(x, y), run| {
            let (sin, cos) = sin_cos(turn * run.start);
            (x + cos, y + sin)
        });
        best.max((x * x + y * y) / runs.len() as f64)
    });
    // Neighbouring lengths tell much the same: one in four is a new chance.
    best - ln(f64::from(lengths) / 4.0)
}

/// How omni and the usual way do on the same starts.
fn compare(rng: &mut Pcg32) {
    println!("\nbeside the usual way, late up to 5 %, told at 1 in 2000, in percent of 100 tries");
    println!("  starts of             beats     omni    folding");
    let mut taken = [0.0; 2];
    let mut judge = |runs: &[Run]| {
        let begun = Instant::now();
        let ours = listen(runs, 1.0).is_some_and(|pulse| pulse.evidence >= ln(2_000.0));
        let half = Instant::now();
        let theirs = fold(runs) >= ln(2_000.0);
        taken[0] += (half - begun).as_secs_f64();
        taken[1] += half.elapsed().as_secs_f64();
        [ours, theirs].map(u32::from)
    };
    let mut tell = |name: &str, beats: usize, make: &mut dyn FnMut() -> Vec<Run>| {
        let [ours, theirs] = (0..100).map(|_| judge(&make())).fold([0, 0], |[a, b], [x, y]| [a + x, b + y]);
        println!("  {name:<20} {beats:>6}  {ours:>6}   {theirs:>6}");
    };
    for kind in KINDS {
        for beats in [10, 15, 25, 100] {
            tell(&format!("{kind:?}"), beats, &mut || {
                let period = 30.0 * power(20.0, rng.next_f64());
                pulse(kind, beats, period, 0.05 * period, 0, rng)
            });
        }
    }
    for (name, gap) in STRANGERS {
        tell(name, 60, &mut || strange(gap, 60, rng));
    }
    println!("  time for all of them  {:>9.2} s {:>6.2} s", taken[0], taken[1]);
}

/// `base` to the power of `x`.
fn power(base: f64, x: f64) -> f64 {
    omni_maths::real::exp(x * ln(base))
}
