//! `omni --rehearse`: what would have become of a job that waits for lulls, had it been given to omni at some moments
//! of a recording, and what of the simpler ways to go about it.

use crate::app::lull::{Errand, Habits, Pilot};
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
const SWITCH: f64 = 0.5;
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
}

impl Way {
    const fn new() -> Self {
        Self { running: false, worked: 0, met: 0.0, starts: 0, done: 0 }
    }

    fn pass(&mut self, errand: &Errand, passed: u64, ms: u64, share: f64) {
        if self.running {
            self.worked += ms;
            self.met += share * ms as f64;
            self.done = if self.worked >= errand.takes_ms && self.done == 0 { passed } else { self.done };
            self.running = self.worked < errand.takes_ms;
        }
    }

    fn set(&mut self, run: bool) {
        self.starts += usize::from(run && !self.running);
        self.running = run;
    }

    fn score(&self) -> Score {
        Score {
            met: self.met / self.worked.max(1) as f64,
            breaks: self.starts.saturating_sub(1) as f64,
            done: self.done as f64,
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
    fn pass(&mut self, ms: u64, share: f64) {
        let errand = self.pilot.errand;
        self.pilot.pass(ms, share);
        for way in &mut self.ways {
            way.pass(&errand, self.pilot.passed_ms, ms, share);
        }
        if self.pieces.last().is_none_or(|(_, long)| *long >= PIECE) {
            self.pieces.push((0.0, 0));
        }
        if let Some((load, long)) = self.pieces.last_mut() {
            (*load, *long) = (*load + share * ms as f64, *long + ms);
        }
    }

    fn decide(&mut self, share: f64, sample: u64, fan: Option<&omni_core::forecast::Fan>) {
        let (errand, passed) = (self.pilot.errand, self.pilot.passed_ms);
        let left = errand.within_ms.saturating_sub(passed);
        let omni = self.pilot.work_ms() > 0 && self.pilot.decide(fan);
        let rules = [true, false, share < QUIET, omni];
        for (way, rule) in self.ways.iter_mut().zip(rules) {
            let work = errand.takes_ms.saturating_sub(way.worked);
            way.set(work > 0 && (rule || work + sample > left));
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
                let resting = better(rest, (run.0 + if done < work { SWITCH } else { 0.0 }, run.1));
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
    let begin = |i: usize| first + room * i as u64 / (count.max(2) - 1) as u64;
    let mut waiting = (0..count).map(begin).peekable();
    let (mut oracle, mut habits) = (Forecaster::new(MEMORY), Habits::new(&errand));
    let mut open: Vec<Rehearsal> = Vec::new();
    let mut totals = [Score::default(); 5];
    let mut close = |r: &Rehearsal| {
        let scores = [r.ways[0].score(), r.ways[1].score(), r.ways[2].score(), r.ways[3].score(), r.best()];
        for (total, score) in totals.iter_mut().zip(scores) {
            total.met += score.met / count as f64;
            total.breaks += score.breaks / count as f64;
            total.done += score.done / count as f64;
        }
    };
    let mut before = first;
    for &(at, share) in samples {
        let ms = at.saturating_sub(before);
        before = at.max(before);
        oracle.push((share.clamp(0.0, 1.0) * 10_000.0).round() as u16);
        habits.learn(ms, share);
        for rehearsal in &mut open {
            rehearsal.pass(ms, share);
        }
        open.retain(|r| {
            let over = r.pilot.passed_ms >= errand.within_ms;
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
