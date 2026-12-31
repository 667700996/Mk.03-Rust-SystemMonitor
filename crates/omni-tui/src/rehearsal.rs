//! `omni --rehearse`: what would have become of a job that waits for lulls, had it been given to omni at some moments
//! of a recording, and what of the simpler ways to go about it.

use crate::app::lull::{ASLEEP, Errand, Habits, Pilot};
use crate::headless;
use anyhow::{Result, ensure};
use omni_core::Forecaster;
use omni_core::fmt::Uptime;
use std::fmt::Write as _;
use std::path::Path;

/// From so many moments of the recording the job is begun.
const BEGINNINGS: usize = 12;
/// What somebody might write into a script: run whenever the others use less than this.
const QUIET: f64 = 0.2;
/// The pieces of time, in milliseconds, in which the best that could have been done is looked for.
const PIECE: u64 = 5_000;
/// What an interruption costs then, in pieces of a machine that is all in use, as it does the [`Pilot`].
const SWITCH: f64 = 0.1;
const MEMORY: usize = 600;

/// How a way of doing it turned out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Score {
    /// The share of the machine that others used meanwhile, on average.
    pub met: f64,
    /// How often it was interrupted.
    pub breaks: f64,
    /// When it was done, in milliseconds after the beginning.
    pub done: f64,
}

/// One way of doing it, by a rule that is asked at every sample.
struct Way {
    running: bool,
    worked: u64,
    met: f64,
    starts: usize,
    done: u64,
    /// Whether there was no more time to spare once.
    hurried: bool,
}

impl Way {
    const fn new() -> Self {
        Self { running: false, worked: 0, met: 0.0, starts: 0, done: 0, hurried: false }
    }

    fn pass(&mut self, errand: &Errand, passed: u64, ms: u64, share: f64) {
        if self.running {
            self.worked += ms;
            self.met += share * ms as f64;
            self.done = if self.worked >= errand.takes_ms && self.done == 0 { passed } else { self.done };
            self.running = self.worked < errand.takes_ms;
        }
    }

    /// Does as the rule says, unless the job is `whole` and has begun.
    fn set(&mut self, run: bool, whole: bool) {
        let run = run || (whole && self.running);
        self.starts += usize::from(run && !self.running);
        self.running = run;
    }

    fn score(&self, errand: &Errand) -> Score {
        // What was not done in time, for the machine slept, counts as if everything had been in use meanwhile.
        let undone = errand.takes_ms.saturating_sub(self.worked) as f64;
        Score {
            met: (self.met + undone) / (self.worked as f64 + undone).max(1.0),
            breaks: self.starts.saturating_sub(1) as f64,
            done: if self.done > 0 { self.done } else { errand.within_ms } as f64,
        }
    }
}

/// The job as it is begun at one moment of the recording.
struct Rehearsal {
    pilot: Pilot,
    /// At once, at the last moment, whenever it is quiet, and omni.
    ways: [Way; 4],
    /// The load of the others in every piece of time, and how much of the last one there is.
    pieces: Vec<(f64, u64)>,
}

impl Rehearsal {
    /// The machine slept, and nobody did anything.
    fn sleep(&mut self, ms: u64) {
        self.pilot.sleep(ms);
        // Nor could the best have: to them it is as if everything had been in use.
        self.pieces.extend((0..ms / PIECE).map(|_| (PIECE as f64, PIECE)));
    }

    fn pass(&mut self, ms: u64, share: f64) {
        let errand = self.pilot.errand;
        self.pilot.pass(ms, share);
        for way in &mut self.ways {
            way.pass(&errand, self.pilot.passed_ms, ms, share);
        }
        let mut rest = ms;
        while rest > 0 {
            if self.pieces.last().is_none_or(|(_, long)| *long >= PIECE) {
                self.pieces.push((0.0, 0));
            }
            if let Some((load, long)) = self.pieces.last_mut() {
                let ms = rest.min(PIECE - *long);
                (*load, *long) = (*load + share * ms as f64, *long + ms);
                rest -= ms;
            }
        }
    }

    fn decide(&mut self, share: f64, sample: u64, fan: Option<&omni_core::forecast::Fan>) {
        let (errand, passed) = (self.pilot.errand, self.pilot.passed_ms);
        let left = errand.within_ms.saturating_sub(passed);
        let omni = self.pilot.work_ms() > 0 && self.pilot.decide(fan);
        let rules = [true, false, share < QUIET, omni];
        for (way, rule) in self.ways.iter_mut().zip(rules) {
            let work = errand.takes_ms.saturating_sub(way.worked);
            way.hurried |= work + 2 * sample > left;
            way.set(work > 0 && (rule || way.hurried), errand.whole);
        }
    }

    /// The least that could have been met, by somebody who had known everything before.
    fn best(&self) -> Score {
        let loads: Vec<f64> = self.pieces.iter().map(|(load, long)| load / (*long).max(1) as f64).collect();
        let work = (self.pilot.errand.takes_ms.div_ceil(PIECE) as usize).min(loads.len());
        // By the work done, at rest and running: the price, and the way there in load, beginnings and the end of it.
        let nobody = (f64::INFINITY, Score::default());
        let mut all = vec![[nobody; 2]; work + 1];
        all[0][0].0 = 0.0;
        for (at, load) in loads.iter().enumerate() {
            for done in (0..=work).rev() {
                let better = |a: (f64, Score), b: (f64, Score)| if b.0 < a.0 { b } else { a };
                let [rest, run] = all[done];
                let pause = match (done < work, self.pilot.errand.whole) {
                    (false, _) => 0.0,
                    (true, false) => SWITCH,
                    (true, true) => f64::INFINITY,
                };
                let resting = better(rest, (run.0 + pause, run.1));
                let running = done.checked_sub(1).map_or(nobody, |before| {
                    let [mut fresh, going] = all[before];
                    fresh.0 += SWITCH;
                    fresh.1.breaks += 1.0;
                    let mut way = better(going, fresh);
                    way.0 += load;
                    way.1.met += load;
                    way.1.done = ((at + 1) as u64 * PIECE) as f64;
                    way
                });
                all[done] = [resting, running];
            }
        }
        let [rest, run] = all[work];
        let (_, score) = if run.0 < rest.0 { run } else { rest };
        Score { met: score.met / work.max(1) as f64, breaks: (score.breaks - 1.0).max(0.0), done: score.done }
    }
}

/// What came of every way: at once, at the last moment, whenever others used little, omni, and the best there was.
/// `samples` are the time in milliseconds and the share of the machine that was in use. None if there is too little time.
#[must_use]
pub fn rehearse(samples: &[(u64, f64)], errand: Errand) -> Option<([Score; 5], usize)> {
    let (first, last) = (samples.first()?.0, samples.last()?.0);
    let room = last.checked_sub(first)?.checked_sub(errand.within_ms)?;
    // Not all of them fit in, if they would be less than a minute apart.
    let count = BEGINNINGS.min(1 + (room / 60_000) as usize);
    // Half a second of grace: the last one has to be done before the recording ends.
    let begin = |i: usize| first + room.saturating_sub(500) * i as u64 / (count.max(2) - 1) as u64;
    let mut waiting = (0..count).map(begin).peekable();
    let (mut oracle, mut habits) = (Forecaster::new(MEMORY), Habits::new(&errand));
    let mut open: Vec<Rehearsal> = Vec::new();
    let mut totals = [Score::default(); 5];
    let mut close = |r: &Rehearsal| {
        let [once, last, rule, omni] = r.ways.each_ref().map(|way| way.score(&errand));
        let scores = [once, last, rule, omni, r.best()];
        for (total, score) in totals.iter_mut().zip(scores) {
            total.met += score.met / count as f64;
            total.breaks += score.breaks / count as f64;
            total.done += score.done / count as f64;
        }
    };
    let (mut before, mut usual) = (first, 1_000);
    for &(at, share) in samples {
        let mut ms = at.saturating_sub(before);
        before = at.max(before);
        // As the job itself has it: a long gap is sleep, unless the one before was as long.
        let asleep = if ms > ASLEEP * usual { ms - usual } else { 0 };
        usual = ms.max(1_000);
        ms -= asleep;
        if asleep > 0 {
            habits.pause();
            open.iter_mut().for_each(|r| r.sleep(asleep));
        }
        oracle.push((share.clamp(0.0, 1.0) * 10_000.0).round() as u16);
        habits.learn(ms, share);
        for rehearsal in &mut open {
            rehearsal.pass(ms, share);
        }
        open.retain(|r| {
            let done = r.ways.iter().all(|way| way.worked >= errand.takes_ms);
            // The last sample may end a little after the deadline.
            let over = r.pilot.passed_ms >= errand.within_ms + if done { 0 } else { usual };
            if over {
                close(r);
            }
            !over
        });
        while waiting.next_if(|begin| *begin <= at).is_some() {
            let mut pilot = Pilot::new(errand, habits.clone());
            // It knows what the sample said on which it sets out.
            pilot.set_out(ms, share);
            open.push(Rehearsal { pilot, ways: std::array::from_fn(|_| Way::new()), pieces: Vec::new() });
        }
        for rehearsal in &mut open {
            rehearsal.decide(share, ms, oracle.fan());
        }
    }
    open.iter().for_each(&mut close);
    Some((totals, count))
}

/// The report on the recording at `path`.
pub fn report(path: &Path, errand: Errand) -> Result<String> {
    let (mut reader, _) = headless::open(path)?;
    let samples: Vec<(u64, f64)> = reader.by_ref().map(|s| (s.timestamp_ms, f64::from(s.cpu.total) / 100.0)).collect();
    let [takes, within] = [errand.takes_ms, errand.within_ms].map(|ms| Uptime(ms / 1_000));
    let span = samples.last().map_or(0, |last| last.0.saturating_sub(samples[0].0));
    let found = rehearse(&samples, errand);
    ensure!(found.is_some(), "{}: {} are not enough for a job that has {within}", path.display(), Uptime(span / 1_000));
    let (scores, count) = found.unwrap_or_default();
    let mut out = format!("{}\n", path.display());
    let moments = if count == 1 { "one moment".to_owned() } else { format!("{count} moments") };
    let _ = writeln!(out, "  {takes} of work with {within} for it, begun at {moments} of {}", Uptime(span / 1_000));
    let _ = writeln!(out, "\n  {:<22}{:>16}{:>13}{:>13}", "", "others then used", "interrupted", "done after");
    let names = ["at once", "at the last moment", "whenever below 20%", "omni", "the best there was"];
    for (name, score) in names.iter().zip(scores) {
        let done = Uptime((score.done / 1_000.0) as u64).to_string();
        let breaks = format!("{:.1}×", score.breaks);
        let _ = writeln!(out, "  {name:<22}{:>15.1}%{breaks:>13}{done:>13}", score.met * 100.0);
    }
    if let Some(damage) = reader.damage() {
        let _ = writeln!(out, "\n  warning: the recording is {damage}");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::{Snapshot, Source, SyntheticSource};
    use omni_core::Pcg32;

    /// A machine without any rhythm: others come and go when they like, for as long as they like, and take what they
    /// like. `usual` is how long they stay or are away on average, in seconds.
    fn world(seed: u64, hours: usize, usual: f64) -> Vec<(u64, f64)> {
        let mut rng = Pcg32::new(seed, 7);
        let (mut left, mut load, mut busy) = (0.0, 0.0, false);
        let one = |t: usize| {
            if left <= 0.0 {
                left = -usual * (1.0 - rng.next_f64()).ln();
                busy = !busy;
                load = if busy { 0.3 + 0.7 * rng.next_f64() } else { 0.25 * rng.next_f64() };
            }
            left -= 1.0;
            (t as u64 * 1_000, (load + 0.04 * (rng.next_f64() - 0.5)).clamp(0.0, 1.0))
        };
        (0..hours * 3_600).map(one).collect()
    }

    fn errand(takes: u64, within: u64) -> Errand {
        Errand { takes_ms: takes * 1_000, within_ms: within * 1_000, whole: false }
    }

    #[test]
    fn waiting_pays_and_nobody_is_better_than_the_best() {
        let (scores, count) = rehearse(&world(1, 2, 120.0), errand(300, 1_800)).unwrap();
        let [once, last, rule, omni, best] = scores;
        assert_eq!((count, once.done, once.breaks), (BEGINNINGS, 300_000.0, 0.0));
        assert!((last.done - 1_800_000.0).abs() <= 1_000.0);
        assert!(omni.met < 0.6 * once.met.min(last.met), "{omni:?} {once:?} {last:?}");
        for way in [once, last, rule, omni] {
            // The best counts the breaks as well, and can only choose whole pieces of time.
            assert!(best.met + 0.002 * best.breaks < way.met + 0.002 * way.breaks + 0.01, "{way:?} {best:?}");
            assert!(way.done <= 1_801_000.0);
        }
    }

    #[test]
    fn where_it_is_never_quiet_the_rule_waits_in_vain() {
        let steady: Vec<(u64, f64)> = (0..7_200).map(|t| (t * 1_000, 0.5)).collect();
        let ([once, _, rule, omni, _], _) = rehearse(&steady, errand(60, 300)).unwrap();
        // omni gives up hoping, but only after it has seen this for a while.
        assert!(rule.done > 298_000.0 && omni.done < 0.5 * rule.done, "{once:?} {rule:?} {omni:?}");
        for way in [once, rule, omni] {
            assert!((way.met - 0.5).abs() < 1e-9);
        }
    }

    #[test]
    fn a_whole_job_is_interrupted_by_nobody_and_never_better_off() {
        let (world, some) = (world(5, 2, 120.0), errand(200, 1_800));
        let (scores, _) = rehearse(&world, Errand { whole: true, ..some }).unwrap();
        let (parted, _) = rehearse(&world, some).unwrap();
        assert!(scores.iter().all(|way| way.breaks == 0.0), "{scores:?}");
        assert!(scores[4].met > parted[4].met && scores[4].met < scores[0].met, "{scores:?} {parted:?}");
    }

    #[test]
    fn the_best_is_the_best_at_every_pace() {
        let fast = world(7, 3, 120.0);
        for pace in [1, 30, 60] {
            let slow: Vec<(u64, f64)> = fast.iter().step_by(pace).copied().collect();
            let (scores, _) = rehearse(&slow, errand(300, 1_800)).unwrap();
            let least = scores[..4].iter().map(|way| way.met).fold(1.0, f64::min);
            assert!(scores[4].met <= least + 0.01 && scores[4].done >= 300_000.0, "{pace}: {scores:?}");
        }
    }

    #[test]
    fn nobody_works_while_the_machine_sleeps() {
        // Ten minutes of quiet, an hour of sleep, and quiet again.
        let awake = (0..600).chain(4_200..9_000).map(|t: u64| (t * 1_000, 0.1)).collect::<Vec<_>>();
        let (scores, count) = rehearse(&awake, errand(700, 7_200)).unwrap();
        assert_eq!(count, BEGINNINGS);
        // Four of the twelve beginnings lie before the sleep: there it takes an hour longer.
        let once = scores[0].done / 1_000.0;
        assert!((once - 700.0 - 3_600.0 / 3.0).abs() < 30.0, "{once}");
        assert!([0, 2, 3, 4].iter().all(|way| (scores[*way].met - 0.1).abs() < 1e-6), "{scores:?}");
        // Whoever puts it off to the last moment may sleep through it.
        assert!(scores[1].met > 0.5, "{scores:?}");
    }

    #[test]
    fn a_recording_that_is_too_short_is_said_to_be() {
        assert_eq!(rehearse(&world(1, 1, 60.0), errand(60, 3_601)), None);
        assert_eq!(rehearse(&[], errand(60, 100)), None);
        assert_eq!(rehearse(&world(1, 1, 60.0), errand(60, 3_590)).unwrap().1, 1);
    }

    /// `OMNI_WORLDS=1 cargo test --release -p omni-tui --lib -- lulls_of_many --nocapture`: the figures of the README, for
    /// a job of ten minutes that has an hour.
    #[test]
    fn lulls_of_many_worlds() {
        let many = std::env::var_os("OMNI_WORLDS").is_some();
        // Six hours each, or two that do not keep anybody waiting.
        let (count, hours) = if many { (20, 6) } else { (1, 2) };
        let demo = |seed| -> Vec<(u64, f64)> {
            let mut source = SyntheticSource::new(seed);
            let one = |shot: Snapshot| (shot.timestamp_ms, f64::from(shot.cpu.total) / 100.0);
            (0..hours * 3_600).map(|_| one(source.sample().unwrap())).collect()
        };
        for usual in if many { &[30.0, 120.0, 600.0, 0.0][..] } else { &[120.0] } {
            let one = |seed| {
                let samples = if *usual > 0.0 { world(seed, hours, *usual) } else { demo(seed) };
                rehearse(&samples, errand(600, 3_600)).unwrap().0
            };
            let scores: Vec<[Score; 5]> = std::thread::scope(|scope| {
                let all: Vec<_> = (400..400 + count).map(|seed| scope.spawn(move || one(seed))).collect();
                all.into_iter().map(|one| one.join().unwrap()).collect()
            });
            let mean =
                |way: usize, of: fn(&Score) -> f64| scores.iter().map(|s| of(&s[way])).sum::<f64>() / count as f64;
            assert!(mean(3, |s| s.met) < 0.6 * mean(0, |s| s.met), "{scores:?}");
            let line: Vec<String> = (0..5)
                .map(|w| {
                    let (met, breaks, done) = (mean(w, |s| s.met), mean(w, |s| s.breaks), mean(w, |s| s.done));
                    format!("{:.1}% {breaks:.1}× {:.0}m", met * 100.0, done / 60_000.0)
                })
                .collect();
            let beaten = scores.iter().filter(|s| s[3].met < s[2].met).count();
            println!("others come and go every {usual} s: {} | better than the rule in {beaten}", line.join(" | "));
        }
    }
}
