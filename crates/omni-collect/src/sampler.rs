//! The sampler thread.
//!
//! The sampler owns a [`Source`] and an optional recorder, and turns them
//! into a stream of [`SamplerEvent`]s on a **bounded** channel:
//!
//! * *Backpressure, not bloat* — if the UI stalls, the sampler blocks on the
//!   channel instead of queueing snapshots without bound.
//! * *Never deadlocks on shutdown* — every blocking point (`send`, the sleep
//!   between samples) is a `select!` that also listens to the control
//!   channel, so `Drop` can always stop and join the thread.
//! * *Deadline-based pacing* — the next sample is scheduled relative to when
//!   the previous one *started*, so collection cost does not accumulate into
//!   drift, and an interval change takes effect immediately rather than after
//!   the current (possibly 10 s) wait.

use crate::model::{HostInfo, Snapshot};
use crate::recording::RecordingWriter;
use crate::source::{Source, SourceKind};
use crossbeam_channel::{Receiver, Sender, bounded, select, unbounded};
use std::io::Write;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Messages from the UI to the sampler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Change the sampling interval (live and synthetic sources).
    SetInterval(Duration),
    /// Stop as soon as possible.
    Shutdown,
}

/// Progress of an active recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecordingStats {
    /// Frames written.
    pub frames: u64,
    /// Bytes written, header included.
    pub bytes: u64,
}

/// Messages from the sampler to the UI.
#[derive(Debug)]
pub enum SamplerEvent {
    /// A new measurement.
    Snapshot {
        /// The measurement.
        snapshot: Box<Snapshot>,
        /// Recorder progress, if recording.
        recording: Option<RecordingStats>,
    },
    /// The recorder failed and was disabled; sampling continues.
    RecorderFailed(String),
    /// A finite source (replay) has no more data.
    Finished,
}

/// Handle to a running sampler thread. Dropping it stops and joins the thread.
pub struct Sampler {
    events: Receiver<SamplerEvent>,
    control: Sender<Control>,
    thread: Option<JoinHandle<()>>,
    host: HostInfo,
    kind: SourceKind,
}

impl Sampler {
    /// Starts sampling `source` every `interval`, optionally recording every
    /// snapshot through `recorder`.
    ///
    /// # Panics
    ///
    /// Panics if the OS refuses to create a thread.
    pub fn spawn<W>(mut source: Box<dyn Source>, interval: Duration, recorder: Option<RecordingWriter<W>>) -> Self
    where
        W: Write + Send + 'static,
    {
        let host = source.host().clone();
        let kind = source.kind();
        let (events_tx, events) = bounded(2);
        let (control, control_rx) = unbounded();
        let thread = std::thread::Builder::new()
            .name("omni-sampler".into())
            .spawn(move || run(source.as_mut(), interval, recorder, &events_tx, &control_rx))
            .expect("failed to spawn the sampler thread");
        Self { events, control, thread: Some(thread), host, kind }
    }

    /// The event stream.
    pub fn events(&self) -> &Receiver<SamplerEvent> {
        &self.events
    }

    /// Requests a new sampling interval.
    pub fn set_interval(&self, interval: Duration) {
        let _ = self.control.send(Control::SetInterval(interval));
    }

    /// Facts about the observed machine.
    pub fn host(&self) -> &HostInfo {
        &self.host
    }

    /// What kind of source is being sampled.
    pub fn kind(&self) -> SourceKind {
        self.kind
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Sleeps until `deadline`, applying interval changes as they arrive: the
/// new deadline is `started + pace(new_interval)`, so shortening a long
/// interval takes effect at once. Returns `false` if the sampler should stop.
fn wait_until(
    deadline: &mut Instant,
    started: Instant,
    interval: &mut Duration,
    control: &Receiver<Control>,
    pace: &dyn Fn(Duration) -> Duration,
) -> bool {
    loop {
        let timeout = deadline.saturating_duration_since(Instant::now());
        select! {
            recv(control) -> msg => match msg {
                Ok(Control::SetInterval(d)) => {
                    *interval = d;
                    *deadline = started + pace(d);
                }
                Ok(Control::Shutdown) | Err(_) => return false,
            },
            default(timeout) => return true,
        }
    }
}

/// Sends `event`, staying responsive to the control channel while blocked.
/// Returns `false` if the sampler should stop.
///
/// `select!` evaluates a send arm's message only when that arm is chosen, so
/// a control message that wins the race leaves `event` untouched for the
/// next attempt.
fn send(
    events: &Sender<SamplerEvent>,
    event: SamplerEvent,
    control: &Receiver<Control>,
    interval: &mut Duration,
) -> bool {
    loop {
        select! {
            send(events, event) -> res => return res.is_ok(),
            recv(control) -> msg => match msg {
                Ok(Control::SetInterval(d)) => *interval = d,
                Ok(Control::Shutdown) | Err(_) => return false,
            },
        }
    }
}

fn run<W: Write>(
    source: &mut dyn Source,
    mut interval: Duration,
    mut recorder: Option<RecordingWriter<W>>,
    events: &Sender<SamplerEvent>,
    control: &Receiver<Control>,
) {
    let now = Instant::now();
    let warmup = source.warmup();
    let mut deadline = now + warmup;
    if !wait_until(&mut deadline, now, &mut interval, control, &|_| warmup) {
        return;
    }
    loop {
        let started = Instant::now();
        let Some(snapshot) = source.sample() else {
            if send(events, SamplerEvent::Finished, control, &mut interval) {
                // Idle until told to stop, so the UI can keep browsing history.
                while let Ok(Control::SetInterval(_)) = control.recv() {}
            }
            return;
        };

        let mut recording = None;
        if let Some(w) = recorder.as_mut() {
            match w.write(&snapshot) {
                Ok(_) => recording = Some(RecordingStats { frames: w.frames(), bytes: w.bytes_written() }),
                Err(e) => {
                    recorder = None;
                    if !send(events, SamplerEvent::RecorderFailed(e.to_string()), control, &mut interval) {
                        return;
                    }
                }
            }
        }

        let event = SamplerEvent::Snapshot { snapshot: Box::new(snapshot), recording };
        if !send(events, event, control, &mut interval) {
            return;
        }
        deadline = started + source.next_delay(interval);
        if !wait_until(&mut deadline, started, &mut interval, control, &|d| source.next_delay(d)) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::RecordingReader;
    use crate::synthetic::SyntheticSource;
    use std::sync::{Arc, Mutex};

    fn next_snapshot(s: &Sampler) -> Box<Snapshot> {
        match s.events().recv_timeout(Duration::from_secs(10)).expect("sampler stalled") {
            SamplerEvent::Snapshot { snapshot, .. } => snapshot,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn interval_changes_apply_immediately() {
        let s = Sampler::spawn::<Vec<u8>>(Box::new(SyntheticSource::new(1)), Duration::from_secs(60), None);
        next_snapshot(&s);
        assert!(s.events().recv_timeout(Duration::from_millis(300)).is_err(), "60 s interval must not resample");
        s.set_interval(Duration::from_millis(20));
        next_snapshot(&s);
        next_snapshot(&s);
    }

    #[test]
    fn drop_never_deadlocks_even_when_the_ui_stops_reading() {
        let s = Sampler::spawn::<Vec<u8>>(Box::new(SyntheticSource::new(1)), Duration::from_millis(1), None);
        std::thread::sleep(Duration::from_millis(50)); // channel is now full and the sampler blocked
        let started = Instant::now();
        drop(s);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[derive(Clone, Default)]
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);

    impl Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn records_what_it_emits() {
        let source = SyntheticSource::new(4);
        let buf = SharedBuf::default();
        let writer = RecordingWriter::new(buf.clone(), source.host()).unwrap();
        let s = Sampler::spawn(Box::new(source), Duration::from_millis(5), Some(writer));
        let emitted: Vec<_> = (0..5).map(|_| *next_snapshot(&s)).collect();
        drop(s);
        let bytes = buf.0.lock().unwrap().clone();
        let recorded: Vec<_> = RecordingReader::new(bytes).unwrap().take(5).collect();
        assert_eq!(recorded, emitted);
    }
}
