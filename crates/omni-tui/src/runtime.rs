//! The event loop: the only place where messages, effects, threads and the
//! terminal meet.
//!
//! * Input is read on a dedicated thread and forwarded over a channel, so
//!   the loop is a single blocking `select!` over **input**, **samples** and
//!   a slow **ticker** — no polling, no busy-waiting, ~0 % CPU when idle.
//! * After waking, every message already queued is drained before drawing,
//!   so a burst of key repeats or a resize storm costs one frame, not fifty.
//! * Each frame's wall time (including terminal I/O) is fed back into the
//!   model, which is how the header can show the renderer's own p99.

use crate::app::{Effect, Model, Msg};
use crate::ui::theme::{ColorDepth, Theme};
use crate::ui::{self, ViewState};
use anyhow::{Result, bail};
use crossbeam_channel::{Receiver, RecvError, TryRecvError, bounded, select, tick};
use omni_collect::signal;
use omni_collect::{Sampler, SamplerEvent};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};
use std::time::{Duration, Instant};

/// Most messages handled between two frames.
const MAX_BATCH: usize = 256;

enum Wake {
    Input(Event),
    Sampler(SamplerEvent),
    Tick,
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

/// Runs the UI until the user quits.
pub fn run(
    terminal: &mut DefaultTerminal,
    sampler: &Sampler,
    mut model: Model,
    themes: &[Theme],
    depth: ColorDepth,
) -> Result<()> {
    let input = spawn_input_reader();
    let ticker = tick(Duration::from_millis(500));
    let mut view = ViewState::default();
    let mut dirty = true;

    loop {
        if dirty {
            let started = Instant::now();
            let theme = &themes[model.theme % themes.len()];
            terminal.draw(|f| ui::view(f, &model, theme, depth, &mut view))?;
            model.update(Msg::Rendered(started.elapsed()));
            dirty = false;
        }

        let first = select! {
            recv(input) -> ev => Wake::Input(ev?),
            recv(sampler.events()) -> ev => match ev {
                Ok(ev) => Wake::Sampler(ev),
                Err(RecvError) => bail!("the sampler thread stopped unexpectedly"),
            },
            recv(ticker) -> _ => Wake::Tick,
        };

        let mut pending = Some(first);
        for _ in 0..MAX_BATCH {
            let Some(wake) = pending.take() else { break };
            let msg = match wake {
                Wake::Input(Event::Key(k)) => Some(Msg::Key(k)),
                Wake::Input(Event::Mouse(m)) => view.hit_test(m),
                Wake::Input(Event::Resize(..)) => {
                    dirty = true;
                    None
                }
                Wake::Input(_) => None,
                Wake::Sampler(SamplerEvent::Snapshot { snapshot, recording }) => {
                    Some(Msg::Sample { snapshot, recording })
                }
                Wake::Sampler(SamplerEvent::Finished) => Some(Msg::SourceFinished),
                Wake::Sampler(SamplerEvent::RecorderFailed(e)) => Some(Msg::RecorderFailed(e)),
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
                    Some(Effect::Quit) => return Ok(()),
                    Some(Effect::SetInterval(d)) => sampler.set_interval(d),
                    Some(Effect::Signal(target, how)) => {
                        let outcome = signal::terminate(target.key, how);
                        model.update(Msg::Signalled(target, how, outcome));
                    }
                    None => {}
                }
            }
            // Drain whatever else is already waiting, without blocking.
            pending = match input.try_recv() {
                Ok(ev) => Some(Wake::Input(ev)),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => match sampler.events().try_recv() {
                    Ok(ev) => Some(Wake::Sampler(ev)),
                    Err(_) => None,
                },
            };
        }
    }
}
