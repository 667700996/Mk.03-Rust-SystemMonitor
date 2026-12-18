//! Playback of `.omni` recordings at their original cadence.

use crate::model::{HostInfo, Snapshot};
use crate::recording::{OpenError, RecordingReader, Tail};
use crate::source::{Source, SourceKind};
use std::path::Path;
use std::time::Duration;

/// Plays a recording back, reproducing the recorded inter-frame timing
/// (optionally sped up or slowed down).
pub struct ReplaySource {
    reader: RecordingReader,
    /// Decoded one frame ahead so the delay *until* it is known.
    pending: Option<Snapshot>,
    last_ts: Option<u64>,
    speed: f64,
}

/// Why a replay could not start.
#[derive(Debug)]
pub enum ReplayError {
    /// The file could not be read.
    Io(std::io::Error),
    /// The file is not a valid recording.
    Format(OpenError),
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => e.fmt(f),
            Self::Format(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ReplayError {}

impl ReplaySource {
    /// Opens `path`, playing at `speed`× real time.
    pub fn open(path: &Path, speed: f64) -> Result<Self, ReplayError> {
        let bytes = std::fs::read(path).map_err(ReplayError::Io)?;
        Self::from_bytes(bytes, speed)
    }

    /// Plays an in-memory recording.
    pub fn from_bytes(bytes: Vec<u8>, speed: f64) -> Result<Self, ReplayError> {
        let mut reader = RecordingReader::new(bytes).map_err(ReplayError::Format)?;
        let pending = reader.next_frame();
        Ok(Self { reader, pending, last_ts: None, speed: if speed > 0.0 { speed } else { 1.0 } })
    }

    /// How the underlying recording ended (known once playback finishes).
    pub fn tail(&self) -> Option<Tail> {
        self.reader.tail()
    }
}

impl Source for ReplaySource {
    fn host(&self) -> &HostInfo {
        self.reader.host()
    }

    fn sample(&mut self) -> Option<Snapshot> {
        let current = self.pending.take()?;
        self.last_ts = Some(current.timestamp_ms);
        self.pending = self.reader.next_frame();
        Some(current)
    }

    fn next_delay(&self, _requested: Duration) -> Duration {
        let gap_ms = match (&self.pending, self.last_ts) {
            (Some(next), Some(last)) => next.timestamp_ms.saturating_sub(last),
            _ => 0,
        };
        Duration::from_secs_f64(gap_ms as f64 / 1000.0 / self.speed)
            .clamp(Duration::from_millis(10), Duration::from_secs(10))
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Replay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::encode_all;
    use crate::synthetic::SyntheticSource;

    #[test]
    fn replays_frames_with_recorded_cadence() {
        let mut synth = SyntheticSource::new(2);
        let frames: Vec<_> = (0..10).map(|_| synth.sample().unwrap()).collect();
        let bytes = encode_all(synth.host(), &frames);

        let mut replay = ReplaySource::from_bytes(bytes, 4.0).unwrap();
        assert_eq!(replay.kind(), SourceKind::Replay);
        assert_eq!(replay.host().hostname, "omni-demo");
        let mut out = Vec::new();
        while let Some(s) = replay.sample() {
            if out.len() < 9 {
                // Synthetic frames are 1 s apart; at 4× that is 250 ms.
                assert_eq!(replay.next_delay(Duration::from_secs(5)), Duration::from_millis(250));
            }
            out.push(s);
        }
        assert_eq!(out, frames);
        assert_eq!(replay.tail(), Some(Tail::Clean));
    }
}
