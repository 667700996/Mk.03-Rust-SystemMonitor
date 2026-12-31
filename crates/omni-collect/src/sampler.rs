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
//!   the previous one was *due*, so neither what collecting takes nor how late
//!   the thread wakes up accumulates into drift, and an interval change takes
//!   effect immediately rather than after the current (possibly 60 s) wait.

use crate::hold::HoldError;
use crate::model::{HostInfo, ProcessKey, Snapshot};
use crate::recording::RecordingWriter;
use crate::source::{Source, SourceKind};
use crossbeam_channel::{Receiver, RecvError, Sender, bounded, select, unbounded};
use std::collections::VecDeque;
use std::io::Write;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Messages from the UI to the sampler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// Change the sampling interval (live and synthetic sources).
    SetInterval(Duration),
    /// Pause processes for at most this long, or let go; see [`Source::hold`].
    Hold(Vec<ProcessKey>, Duration),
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
    /// The answer to a request to pause processes, or to let go.
    Held(Result<usize, HoldError>),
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
            .spawn(move || {
                let (events, control, answers) = (events_tx, control_rx, VecDeque::new());
                Pace { source: source.as_mut(), interval, events, control, answers }.run(recorder);
            })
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

    /// Asks for processes to be paused; [`SamplerEvent::Held`] is the answer.
    pub fn hold(&self, keys: Vec<ProcessKey>, limit: Duration) {
        let _ = self.control.send(Control::Hold(keys, limit));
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

/// The sampler thread's state between two samples.
struct Pace<'a> {
    source: &'a mut dyn Source,
    interval: Duration,
    events: Sender<SamplerEvent>,
    control: Receiver<Control>,
    /// Answers the UI has not been given yet.
    answers: VecDeque<SamplerEvent>,
}

/// The moment from which the next sample is due, if this one was due at `due` and began at `started`.
///
/// Nobody wakes up to the microsecond. Counting from when a sample was due keeps those delays from adding up. But two
/// samples must not come much closer than was asked for, so only a little is made up for at a time.
fn on_time(due: Instant, started: Instant, pace: Duration) -> Instant {
    let late = started.saturating_duration_since(due).min(pace / 16);
    started.checked_sub(late).unwrap_or(started)
}

impl Pace<'_> {
    /// Does what a message asks for. Returns `false` if the sampler should stop.
    fn obey(&mut self, msg: Result<Control, RecvError>) -> bool {
        match msg {
            Ok(Control::SetInterval(d)) => self.interval = d,
            Ok(Control::Hold(keys, limit)) => {
                self.answers.push_back(SamplerEvent::Held(self.source.hold(&keys, limit)));
            }
            Ok(Control::Shutdown) | Err(_) => return false,
        }
        true
    }

    /// Sleeps until `pace` after `started`, applying interval changes as they
    /// arrive, so shortening a long interval takes effect at once.
    /// Returns `false` if the sampler should stop.
    fn wait(&mut self, started: Instant, pace: impl Fn(&Self) -> Duration) -> bool {
        loop {
            while let Some(answer) = self.answers.pop_front() {
                if !self.send(answer) {
                    return false;
                }
            }
            let timeout = (started + pace(self)).saturating_duration_since(Instant::now());
            select! {
                recv(self.control) -> msg => if !self.obey(msg) {
                    return false;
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
    fn send(&mut self, event: SamplerEvent) -> bool {
        loop {
            select! {
                send(self.events, event) -> res => return res.is_ok(),
                recv(self.control) -> msg => if !self.obey(msg) {
                    return false;
                },
            }
        }
    }

    fn run<W: Write>(mut self, mut recorder: Option<RecordingWriter<W>>) {
        if !self.wait(Instant::now(), |this| this.source.warmup()) {
            return;
        }
        let mut due = Instant::now();
        loop {
            let started = Instant::now();
            let Some(snapshot) = self.source.sample() else {
                if self.send(SamplerEvent::Finished) {
                    // Idle until told to stop, so the UI can keep browsing history.
                    while !matches!(self.control.recv(), Ok(Control::Shutdown) | Err(_)) {}
                }
                return;
            };

            let mut recording = None;
            if let Some(w) = recorder.as_mut() {
                match w.write(&snapshot) {
                    Ok(_) => recording = Some(RecordingStats { frames: w.frames(), bytes: w.bytes_written() }),
                    Err(e) => {
                        recorder = None;
                        if !self.send(SamplerEvent::RecorderFailed(e.to_string())) {
                            return;
                        }
                    }
                }
            }

            let event = SamplerEvent::Snapshot { snapshot: Box::new(snapshot), recording };
            if !self.send(event) {
                return;
            }
            let from = on_time(due, started, self.source.next_delay(self.interval));
            if !self.wait(from, |this| this.source.next_delay(this.interval)) {
                return;
            }
            due = from + self.source.next_delay(self.interval);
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
    fn small_delays_do_not_add_up_and_large_ones_are_not_caught_up_with() {
        let (begin, pace) = (Instant::now(), Duration::from_secs(1));
        let ms = Duration::from_millis;
        // Always ten milliseconds late: after a hundred samples, still ten.
        let mut due = begin;
        for _ in 0..100 {
            due = on_time(due, due + ms(10), pace) + pace;
        }
        assert_eq!(due, begin + pace * 100);
        // Five seconds late, once: the next is not due at once, let alone five of them.
        let started = begin + ms(5_000);
        assert_eq!(on_time(begin, started, pace) + pace / 16, started);
        assert_eq!(on_time(begin, begin, pace), begin);
    }

    /// Fails after a few writes, as a full disk would.
    struct Full(usize);

    impl Write for Full {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0 = self.0.checked_sub(1).ok_or(std::io::ErrorKind::StorageFull)?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn sampling_goes_on_without_a_recorder_that_fails() {
        let source = SyntheticSource::new(4);
        let writer = RecordingWriter::new(Full(3), source.host()).unwrap();
        let s = Sampler::spawn(Box::new(source), Duration::from_millis(1), Some(writer));
        let (mut frames, mut failed, mut after) = (Vec::new(), 0, 0);
        while after < 5 {
            match s.events().recv_timeout(Duration::from_secs(10)).unwrap() {
                SamplerEvent::Snapshot { recording: Some(stats), .. } => frames.push(stats.frames),
                SamplerEvent::Snapshot { recording: None, .. } => after += 1,
                SamplerEvent::RecorderFailed(why) => failed += usize::from(!why.is_empty()),
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!((frames, failed), (vec![1, 2], 1));
    }

    #[test]
    fn a_paused_program_stands_still_between_two_samples() {
        let s = Sampler::spawn::<Vec<u8>>(Box::new(SyntheticSource::new(1)), Duration::from_millis(20), None);
        let cpu = |shot: &Snapshot| shot.processes.iter().find(|p| &*p.name == "node").map(|p| p.cpu).unwrap();
        let before = next_snapshot(&s);
        assert!(cpu(&before) > 0.0);
        let node = before.processes.iter().find(|p| &*p.name == "node").unwrap().key();
        let answer = |s: &Sampler| loop {
            match s.events().recv_timeout(Duration::from_secs(10)).unwrap() {
                SamplerEvent::Held(answer) => return answer,
                SamplerEvent::Snapshot { .. } => {}
                other => panic!("unexpected {other:?}"),
            }
        };
        s.hold(vec![node], Duration::from_secs(9));
        assert_eq!(answer(&s), Ok(1));
        assert_eq!(cpu(&next_snapshot(&s)), 0.0);
        s.hold(Vec::new(), Duration::ZERO);
        assert_eq!(answer(&s), Ok(1));
        assert!(cpu(&next_snapshot(&s)) > 0.0);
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
