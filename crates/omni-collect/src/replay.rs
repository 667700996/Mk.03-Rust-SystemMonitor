//! Playback of `.omni` recordings at their original cadence.

use crate::model::{HostInfo, Snapshot};
use crate::recording::{Damage, Key, OpenError, RecordingReader, Tail};
use crate::source::{Source, SourceKind};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

/// Plays a recording back, reproducing the recorded inter-frame timing
/// (optionally sped up or slowed down).
pub struct ReplaySource {
    reader: RecordingReader,
    /// Decoded one frame ahead so the delay *until* it is known.
    pending: Option<Snapshot>,
    last_ts: Option<u64>,
    speed: f64,
    /// How many snapshots are history, played back at once.
    ahead: u64,
}

/// A place in a recording, as somebody would say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// So many seconds after the recording began.
    After(u64),
    /// The first time the clock (UTC) shows this many seconds since midnight.
    Clock(u64),
}

impl Moment {
    /// The time this means in a recording that began at `start`, both in Unix milliseconds.
    fn within(self, start: u64) -> u64 {
        const DAY: u64 = 86_400_000;
        match self {
            Self::After(secs) => start.saturating_add(secs.saturating_mul(1000)),
            Self::Clock(secs) => {
                let today = start - start % DAY + secs * 1000;
                // Up to a second late: the clock on the screen shows whole seconds.
                if today + 1000 > start { today } else { today + DAY }
            }
        }
    }
}

impl FromStr for Moment {
    type Err = String;

    /// Reads `14:30`, `14:30:05`, or a time since the beginning such as `1h20m`, `90s` or `90`.
    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("'{text}' is neither a time of day (14:30) nor a time since the beginning (1h20m)");
        if text.contains(':') {
            let parts: Vec<u64> = text.split(':').map(str::parse).collect::<Result<_, _>>().map_err(|_| wrong())?;
            return match parts[..] {
                [h @ 0..24, m @ 0..60] => Ok(Self::Clock(h * 3600 + m * 60)),
                [h @ 0..24, m @ 0..60, s @ 0..60] => Ok(Self::Clock(h * 3600 + m * 60 + s)),
                _ => Err(wrong()),
            };
        }
        let (mut total, mut digits, mut largest) = (0u64, String::new(), u64::MAX);
        for c in text.chars() {
            if c.is_ascii_digit() {
                digits.push(c);
                continue;
            }
            let unit = match c {
                'd' => 86_400,
                'h' => 3600,
                'm' => 60,
                's' => 1,
                _ => return Err(wrong()),
            };
            let n: u64 = digits.parse().map_err(|_| wrong())?;
            if unit >= largest {
                return Err(wrong());
            }
            total = n.checked_mul(unit).and_then(|n| total.checked_add(n)).ok_or_else(wrong)?;
            largest = unit;
            digits.clear();
        }
        match (digits.parse::<u64>(), largest) {
            // Bare seconds.
            (Ok(n), u64::MAX) => Ok(Self::After(n)),
            (Err(_), 1..=86_400) if digits.is_empty() => Ok(Self::After(total)),
            _ => Err(wrong()),
        }
    }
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
        Ok(Self { reader, pending, last_ts: None, speed: if speed > 0.0 { speed } else { 1.0 }, ahead: 0 })
    }

    /// Goes to the first time the recording gets to `moment`, with the `past` snapshots before it to look back on.
    /// Returns how many snapshots there are up to and including that moment, or `None` if the recording ends
    /// before it.
    ///
    /// The key frames of a file are found without decoding, so this takes about as long at the end of a
    /// week as at its beginning. A file of version 1 has none and is read from its start.
    pub fn go_to(&mut self, moment: Moment, past: u64) -> Option<u64> {
        let when = moment.within(self.pending.as_ref()?.timestamp_ms);
        let keys = self.reader.keys();
        let there = self.stretch(&keys, when)?;
        // Far enough before that key for all the past that is wanted. (Damage makes that less.)
        let far = |k: &&Key| k.frame + past <= keys[there].frame;
        let start = keys.get(..there).and_then(|before| before.iter().rev().find(far).or(keys.first())).copied();
        let start = start.or(keys.get(there).copied());
        self.reader.seek(start);
        let mut count = 1u64;
        while self.reader.next_frame()?.timestamp_ms < when {
            count += 1;
        }
        let skipped = count.saturating_sub(past + 1);
        self.reader.seek(start);
        for _ in 0..skipped {
            self.reader.next_frame();
        }
        self.pending = self.reader.next_frame();
        self.last_ts = None;
        self.ahead = count - skipped;
        Some(self.ahead)
    }

    /// The first of `keys` with the time `when` between it and the next one; 0 if there are none.
    fn stretch(&mut self, keys: &[Key], when: u64) -> Option<usize> {
        for (i, key) in keys.iter().enumerate() {
            let next = keys.get(i + 1);
            if next.is_some_and(|next| (key.timestamp_ms..=when).contains(&next.timestamp_ms)) {
                continue;
            }
            // It may end before that, if the clock was set back in between.
            self.reader.seek(Some(*key));
            while let Some(s) = self.reader.next_frame() {
                if s.timestamp_ms >= when {
                    return Some(i);
                }
                if next.is_some_and(|next| next.timestamp_ms <= when && self.reader.is_past(next)) {
                    break;
                }
            }
        }
        keys.is_empty().then_some(0)
    }

    /// What cannot be read of the recording.
    pub fn damage(&self) -> Option<Damage> {
        self.reader.foresee()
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
        self.ahead = self.ahead.saturating_sub(1);
        self.pending = self.reader.next_frame();
        Some(current)
    }

    fn next_delay(&self, _requested: Duration) -> Duration {
        if self.ahead > 0 {
            return Duration::ZERO;
        }
        let gap_ms = match (&self.pending, self.last_ts) {
            (Some(next), Some(last)) => next.timestamp_ms.saturating_sub(last),
            _ => 0,
        };
        // Clamped before the conversion: a tiny speed makes the quotient larger
        // than a `Duration` can hold, which `from_secs_f64` answers with a panic.
        Duration::from_secs_f64((gap_ms as f64 / 1000.0 / self.speed).clamp(0.01, 10.0))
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

    #[test]
    fn a_replay_begins_at_any_moment_with_the_past_before_it() {
        use crate::recording::encode_first_version;
        let mut synth = SyntheticSource::new(2);
        let frames: Vec<_> = (0..1_500).map(|_| synth.sample().unwrap()).collect();
        for encode in [encode_all, encode_first_version] {
            let bytes = encode(synth.host(), &frames);
            for (at, past) in [(0usize, 50u64), (30, 50), (700, 50), (1_210, 50), (1_499, 2_000)] {
                let mut replay = ReplaySource::from_bytes(bytes.clone(), 1.0).unwrap();
                let first = at.saturating_sub(past as usize);
                assert_eq!(replay.go_to(Moment::After(at as u64), past), Some((at - first + 1) as u64));
                for (i, frame) in frames.iter().enumerate().skip(first) {
                    assert_eq!(replay.sample().as_ref(), Some(frame), "{at} {past}: {i}");
                    // What is past is there at once, the rest at its own pace.
                    let pause = if i < at { 0 } else { 1_000 };
                    if i + 1 < frames.len() {
                        assert_eq!(replay.next_delay(Duration::ZERO), Duration::from_millis(pause), "{at} {past}: {i}");
                    }
                }
            }
            let mut replay = ReplaySource::from_bytes(bytes, 1.0).unwrap();
            assert_eq!(replay.go_to(Moment::After(1_500), 50), None);
        }
    }

    #[test]
    fn neither_damage_nor_a_clock_set_back_lead_to_another_moment() {
        let mut synth = SyntheticSource::new(2);
        let frames: Vec<_> = (0..2_000).map(|_| synth.sample().unwrap()).collect();
        let shown = |bytes: &[u8], secs: u64, past: u64| {
            let mut replay = ReplaySource::from_bytes(bytes.to_vec(), 1.0).unwrap();
            let n = replay.go_to(Moment::After(secs), past)?;
            let last = (0..n).filter_map(|_| replay.sample()).reduce(|_, newer| newer)?;
            assert!(replay.next_delay(Duration::ZERO) > Duration::ZERO, "that was all of the past");
            Some((last, n))
        };
        // Frame 100 is damaged: nothing is left until 600.
        let mut holed = encode_all(synth.host(), &frames);
        holed[encode_all(synth.host(), &frames[..100]).len() + 20] ^= 4;
        for past in [10, 300, 599, 5_000] {
            let (at, n) = shown(&holed, 700, past).unwrap();
            assert_eq!((&at, n), (&frames[700], (past + 1).min(201)), "{past}");
        }
        assert_eq!(shown(&holed, 300, 10).unwrap().0, frames[600], "the first there is after a moment that is lost");
        // After 1,000 samples the clock goes back by 1,000 seconds.
        let mut again = frames.clone();
        again[1_000..].iter_mut().for_each(|s| s.timestamp_ms -= 1_000_000);
        let again = encode_all(synth.host(), &again);
        assert_eq!(shown(&again, 250, 20).unwrap(), (frames[250].clone(), 21));
        assert_eq!(shown(&again, 999, 20).unwrap(), (frames[999].clone(), 21));
        assert_eq!(shown(&again, 1_000, 20), None);
    }

    #[test]
    fn moments_are_read_as_people_say_them() {
        let read = |text: &str| text.parse::<Moment>().ok();
        for (text, secs) in [("90", 90), ("90s", 90), ("1h20m", 4_800), ("2d1s", 172_801), ("0", 0), ("5m", 300)] {
            assert_eq!(read(text), Some(Moment::After(secs)), "{text}");
        }
        assert_eq!(read("14:30"), Some(Moment::Clock(52_200)));
        assert_eq!(read("00:00:07"), Some(Moment::Clock(7)));
        for wrong in
            ["", "h", "20m1h", "1m1m", "1h20", "24:00", "12:60", "1:2:3:4", "-5", "1x", "99999999999999999999d", ":"]
        {
            assert_eq!(read(wrong), None, "{wrong}");
        }
        // Half a second past nine: "09:00" is that second, not tomorrow's.
        let nine = 20_000 * 86_400_000 + 9 * 3_600_000;
        assert_eq!(Moment::Clock(9 * 3_600).within(nine + 500), nine);
        assert_eq!(Moment::Clock(8 * 3_600).within(nine + 500), nine + 23 * 3_600_000);
        assert_eq!(Moment::Clock(10 * 3_600).within(nine + 500), nine + 3_600_000);
        assert_eq!(Moment::After(u64::MAX).within(nine), u64::MAX);
    }

    #[test]
    fn extreme_speeds_are_clamped_instead_of_panicking() {
        let mut synth = SyntheticSource::new(2);
        let frames: Vec<_> = (0..2).map(|_| synth.sample().unwrap()).collect();
        let bytes = encode_all(synth.host(), &frames);
        let delay = |speed: f64| {
            let mut replay = ReplaySource::from_bytes(bytes.clone(), speed).unwrap();
            replay.sample();
            replay.next_delay(Duration::ZERO)
        };
        for slow in [0.001, 1e-20, f64::MIN_POSITIVE, f64::from_bits(1)] {
            assert_eq!(delay(slow), Duration::from_secs(10), "speed {slow:e}");
        }
        for fast in [1e6, f64::MAX, f64::INFINITY] {
            assert_eq!(delay(fast), Duration::from_millis(10), "speed {fast:e}");
        }
        for ignored in [0.0, -2.0, f64::NAN] {
            assert_eq!(delay(ignored), Duration::from_secs(1), "speed {ignored} means 1");
        }
    }
}
