//! The event loop: the only place where messages, effects, threads and the
//! terminal meet.
//!
//! * Input is read on a dedicated thread and forwarded over a channel, so
//!   the loop is a single blocking `select!` over **input**, **samples**,
//!   **termination signals** and a slow **ticker** — no polling, no
//!   busy-waiting, ~0 % CPU when idle.
//! * After waking, every message already queued is drained before drawing,
//!   so a burst of key repeats or a resize storm costs one frame, not fifty.
//! * Each frame's wall time (including terminal I/O) is fed back into the
//!   model, which is how the header can show the renderer's own p99.

use crate::app::constellation::{Constellation, Signal};
use crate::app::{Effect, Model, Msg};
use crate::job::{Job, now_ms};
use crate::signals::ExitSignals;
use crate::ui::theme::{ColorDepth, Theme};
use crate::ui::{self, ViewState};
use anyhow::{Result, bail};
use crossbeam_channel::{Receiver, RecvError, bounded, never, select, tick};
use omni_collect::signal;
use omni_collect::{Fleet, Sampler, SamplerEvent};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};
use std::iter;
use std::time::{Duration, Instant};

/// Most messages handled between two frames.
const MAX_BATCH: usize = 256;

/// Why the event loop ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// The user quit.
    Quit,
    /// This signal asked the process to terminate.
    Signal(i32),
}

/// What wakes the loop: `N` is what there is to tell about what is watched.
#[derive(Debug)]
enum Wake<N> {
    Input(Event),
    News(N),
    Tick,
}

/// `first` and whatever else is already waiting, without blocking: at most
/// [`MAX_BATCH`] messages. A message is taken off its channel only when it is
/// yielded, so whatever exceeds the batch stays queued for the next one.
fn batch<'a, N>(
    first: Wake<N>,
    input: &'a Receiver<Event>,
    news: &'a Receiver<N>,
) -> impl Iterator<Item = Wake<N>> + 'a {
    let waiting = || input.try_recv().map(Wake::Input).or_else(|_| news.try_recv().map(Wake::News)).ok();
    iter::once(first).chain(iter::from_fn(waiting)).take(MAX_BATCH)
}

fn spawn_input_reader() -> Receiver<Event> {
    let (tx, rx) = bounded(128);
    std::thread::Builder::new()
        .name("omni-input".into())
        .spawn(move || {
            while let Ok(ev) = event::read() {
                if tx.send(ev).is_err() {
                    break;
                }
            }
        })
        .expect("failed to spawn the input thread");
    rx
}

/// Runs the UI until the user quits or a signal ends it.
pub fn run(
    terminal: &mut DefaultTerminal,
    sampler: &Sampler,
    signals: &ExitSignals,
    model: &mut Model,
    themes: &[Theme],
    depth: ColorDepth,
    mut job: Option<&mut Job>,
) -> Result<Exit> {
    let input = spawn_input_reader();
    let mut news = job.as_ref().map_or_else(never, |job| job.news().clone());
    let ticker = tick(Duration::from_millis(500));
    let mut view = ViewState::default();
    let mut dirty = true;

    loop {
        if dirty {
            let started = Instant::now();
            let theme = &themes[model.theme % themes.len()];
            terminal.draw(|f| ui::view(f, model, theme, depth, &mut view))?;
            model.update(Msg::Rendered(started.elapsed()));
            dirty = false;
        }

        let first = select! {
            recv(input) -> ev => Wake::Input(ev?),
            recv(sampler.events()) -> ev => match ev {
                Ok(ev) => Wake::News(ev),
                Err(RecvError) => bail!("the sampler thread stopped unexpectedly"),
            },
            recv(news) -> heard => {
                match heard {
                    // It may have a lot to say.
                    Ok(first) => {
                        for heard in iter::once(first).chain(news.try_iter()).take(MAX_BATCH) {
                            model.update(Msg::Job(heard, now_ms()));
                        }
                    }
                    // It has said its last.
                    Err(RecvError) => news = never(),
                }
                dirty = true;
                continue;
            }
            recv(signals.received()) -> signal => return Ok(Exit::Signal(signal?)),
            recv(ticker) -> _ => Wake::Tick,
        };

        for wake in batch(first, &input, sampler.events()) {
            let msg = match wake {
                Wake::Input(Event::Key(k)) => Some(Msg::Key(k)),
                Wake::Input(Event::Mouse(m)) => view.hit_test(m),
                Wake::Input(Event::Resize(..)) => {
                    dirty = true;
                    None
                }
                Wake::Input(_) => None,
                Wake::News(SamplerEvent::Snapshot { snapshot, recording }) => Some(Msg::Sample { snapshot, recording }),
                Wake::News(SamplerEvent::Finished) => Some(Msg::SourceFinished),
                Wake::News(SamplerEvent::RecorderFailed(e)) => Some(Msg::RecorderFailed(e)),
                Wake::News(SamplerEvent::Held(answer)) => Some(Msg::Held(answer)),
                Wake::Tick => {
                    // Only the transient footer message is time-based.
                    dirty |= model.flash.is_some();
                    Some(Msg::Tick)
                }
            };
            if let Some(msg) = msg {
                let is_tick = matches!(msg, Msg::Tick);
                dirty |= !is_tick;
                match model.update(msg) {
                    Some(Effect::Quit) => return Ok(Exit::Quit),
                    Some(Effect::SetInterval(d)) => sampler.set_interval(d),
                    Some(Effect::Hold(hold)) => sampler.hold(hold.keys, hold.limit),
                    Some(Effect::Signal(target, how)) => {
                        let outcome = signal::terminate(target.key, how);
                        model.update(Msg::Signalled(target, how, outcome));
                    }
                    None => {}
                }
            }
        }
        if let (Some(job), Some(lull)) = (&mut job, &model.lull) {
            job.wish(lull.pilot.running, lull.family(), lull.spare(now_ms()));
        }
    }
}

/// The same for several machines, which are only watched: whatever effect would touch one has no way out of here.
pub fn run_all(
    terminal: &mut DefaultTerminal,
    fleet: &Fleet,
    signals: &ExitSignals,
    mut sky: Constellation,
    themes: &[Theme],
    depth: ColorDepth,
) -> Result<Exit> {
    let input = spawn_input_reader();
    let ticker = tick(Duration::from_millis(500));
    let mut view = ViewState::default();
    let mut dirty = true;

    loop {
        if dirty {
            let started = Instant::now();
            let theme = &themes[sky.theme % themes.len()];
            terminal.draw(|f| ui::view_all(f, &sky, theme, depth, &mut view))?;
            sky.update(Signal::Rendered(started.elapsed()));
            dirty = false;
        }
        let first = select! {
            recv(input) -> ev => Wake::Input(ev?),
            recv(fleet.news()) -> news => match news {
                Ok(news) => Wake::News(news),
                Err(RecvError) => bail!("nobody asks the machines any more"),
            },
            recv(signals.received()) -> signal => return Ok(Exit::Signal(signal?)),
            recv(ticker) -> _ => Wake::Tick,
        };
        for wake in batch(first, &input, fleet.news()) {
            let signal = match wake {
                Wake::Input(Event::Key(key)) => Some(Signal::Key(key)),
                Wake::Input(Event::Mouse(m)) if sky.focus.is_some() => view.hit_test(m).map(Signal::Model),
                Wake::Input(Event::Mouse(m)) => view.hit_test_all(m),
                Wake::Input(Event::Resize(..)) => {
                    dirty = true;
                    None
                }
                Wake::Input(_) => None,
                Wake::News(news) => Some(Signal::News(news)),
                Wake::Tick => {
                    let below = sky.focus.and_then(|i| sky.members[i].model.as_ref());
                    dirty |= sky.flash.is_some() || below.is_some_and(|model| model.flash.is_some());
                    Some(Signal::Tick)
                }
            };
            let Some(signal) = signal else { continue };
            dirty |= !matches!(signal, Signal::Tick);
            match sky.update(signal) {
                Some(Effect::Quit) => return Ok(Exit::Quit),
                Some(Effect::SetInterval(interval)) => fleet.set_interval(interval),
                Some(Effect::Signal(..) | Effect::Hold(_)) | None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::unbounded;

    #[test]
    fn a_full_batch_loses_no_message() {
        // Regression: the message after a full batch was taken off its channel
        // and then dropped.
        let (input_tx, input) = unbounded();
        let (sampler_tx, sampler) = unbounded();
        let sent = 2 * MAX_BATCH as u16 + 10;
        for i in 0..sent {
            input_tx.send(Event::Resize(i, 0)).unwrap();
        }
        sampler_tx.send(SamplerEvent::Finished).unwrap();

        let (mut sizes, mut seen, mut finished) = (Vec::new(), Vec::new(), 0);
        while let Ok(first) = input.try_recv() {
            let wakes: Vec<Wake<SamplerEvent>> = batch(Wake::Input(first), &input, &sampler).collect();
            sizes.push(wakes.len());
            for wake in wakes {
                match wake {
                    Wake::Input(Event::Resize(i, _)) => seen.push(i),
                    Wake::News(SamplerEvent::Finished) => finished += 1,
                    other => panic!("unexpected {other:?}"),
                }
            }
        }
        assert_eq!(sizes, [MAX_BATCH, MAX_BATCH, 11], "ten inputs and the sampler's message are left");
        assert_eq!(seen, (0..sent).collect::<Vec<_>>());
        assert_eq!(finished, 1);
    }
}
