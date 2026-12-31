//! The job of `--lull` without a screen: for scripts, for `cron`, and for whoever has left the screen while the job was
//! not done.
//!
//! What omni has to say goes to the standard error, a line whenever something changes, for the standard output belongs to the job.

use crate::app::lull::{Lull, Stage};
use crate::job::{Job, now_ms};
use crate::runtime::Exit;
use crate::signals::ExitSignals;
use crate::ui::lull::{account, state};
use anyhow::{Result, bail};
use crossbeam_channel::{RecvError, select};
use omni_collect::{Sampler, SamplerEvent};
use omni_core::fmt::{Clock, Uptime};
use std::io::{self, Write};
use std::time::{Duration, Instant};

/// How often it is looked whether everything has been said, and for how long the end of a job is waited for.
const LOOK: Duration = Duration::from_millis(20);
const GRACE: Duration = Duration::from_secs(5);
/// The status of a job that could not begin, as shells have it.
const NOT_BEGUN: u8 = 127;

/// What to tell when, and only once.
#[derive(Default)]
struct Told {
    line: Option<(Stage, bool)>,
}

impl Told {
    /// The next line, if there is something new.
    fn next(&mut self, lull: &Lull) -> Option<String> {
        let now = (lull.stage.clone(), lull.pilot.running);
        // That it is about to begin is said when it has begun.
        let between = lull.stage == Stage::Waiting && lull.pilot.running;
        if between || self.line.as_ref() == Some(&now) || lull.last_ms().is_none() {
            return None;
        }
        self.line = Some(now);
        let (what, account) = (state(lull), account(lull));
        if lull.ended() {
            return Some(account.map_or_else(|| what.clone(), |account| format!("{what} · {account}")));
        }
        let (pilot, spare) = (&lull.pilot, lull.choice_ms());
        let [done, all, spare] = [pilot.worked_ms, pilot.errand.takes_ms, spare].map(|ms| Uptime(ms / 1_000));
        let spare = if lull.choice_ms() > 0 { spare.to_string() } else { "no time".to_owned() };
        Some(format!("{what} · {done} of {all} done, {spare} to spare"))
    }
}

/// Goes on until the job is done or a signal comes. There is a sample every `interval`.
pub fn attend(
    sampler: &Sampler,
    signals: &ExitSignals,
    lull: &mut Lull,
    job: &mut Job,
    interval: Duration,
) -> Result<Exit> {
    let (mut told, mut seq) = (Told::default(), 0);
    let say = |lull: &Lull, text: &str| {
        let at = Clock(lull.last_ms().unwrap_or(0) / 1_000);
        // Whoever has closed the standard error does not want to know.
        let _ = writeln!(io::stderr(), "omni {at}Z: {text}");
    };
    while !lull.ended() {
        select! {
            recv(sampler.events()) -> event => match event {
                Ok(SamplerEvent::Snapshot { snapshot, .. }) => {
                    seq += 1;
                    lull.observe(seq, &snapshot, interval);
                    job.wish(lull.pilot.running, lull.family(), lull.spare(now_ms()));
                }
                Ok(SamplerEvent::RecorderFailed(e)) => say(lull, &format!("recording stopped: {e}")),
                Ok(_) => {}
                Err(RecvError) => bail!("the sampler thread stopped unexpectedly"),
            },
            recv(job.news()) -> news => match news {
                Ok(news) => lull.hear(news, now_ms()),
                Err(RecvError) => bail!("nobody looks after the job any more"),
            },
            recv(signals.received()) -> signal => return Ok(Exit::Signal(signal?)),
        }
        if let Some(text) = told.next(lull) {
            say(lull, &text);
        }
    }
    // Whatever it has written has to come out, however slowly it is read.
    while !job.is_shown() {
        select! {
            recv(signals.received()) -> signal => return Ok(Exit::Signal(signal?)),
            default(LOOK) => {}
        }
    }
    Ok(Exit::Quit)
}

/// Has asked the job to end, and waits a little for that, for what it says at the end should not be lost.
pub fn farewell(signals: &ExitSignals, lull: &mut Lull, job: &mut Job) {
    // One that has not begun never will.
    if lull.ended() || (lull.stage == Stage::Waiting && !lull.pilot.running) {
        return;
    }
    let until = Instant::now() + GRACE;
    while !(lull.ended() && job.is_shown()) && Instant::now() < until {
        select! {
            recv(job.news()) -> news => match news {
                Ok(news) => lull.hear(news, now_ms()),
                Err(RecvError) => std::thread::sleep(LOOK),
            },
            // Whoever asks twice does not want to wait.
            recv(signals.received()) -> _ => break,
            default(LOOK) => {}
        }
    }
    if !lull.ended() {
        let _ = writeln!(
            io::stderr(),
            "omni: {} was asked to end and has not done so yet; it goes on without omni",
            lull.name
        );
    }
}

/// The status omni ends with: that of the job, or what a shell would make of it.
#[must_use]
pub fn status(lull: &Lull) -> u8 {
    match &lull.stage {
        Stage::Done(status) => status.map_or(0, |status| status as u8),
        Stage::Killed(signal) => 128u8.wrapping_add(*signal as u8),
        Stage::Failed(_) => NOT_BEGUN,
        Stage::Waiting | Stage::Begun => 1,
    }
}
