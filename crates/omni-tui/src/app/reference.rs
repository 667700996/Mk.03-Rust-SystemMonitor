//! The same story, told before: a second recording to compare a replay with.
//!
//! Two runs of a job never keep the same time, so the recordings are lined up by what
//! the CPU did, not by the clock ([`align`]). Every sample of the replay then has a
//! counterpart in the reference, and "what is different at this moment?" has an answer
//! wherever the cursor goes.

use super::history::History;
use super::outlook::by_name;
use anyhow::{Context, Result};
use omni_collect::Snapshot;
use omni_collect::recording::RecordingReader;
use omni_core::align::align;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Ten points of CPU: what it has to be worth to let one recording wait for the other.
const PATIENCE: u32 = 1_000;
/// Most pairs of samples compared. Longer recordings are lined up a few samples at a time.
const MOST_PAIRS: usize = 400_000_000;
/// Programs are compared over this many samples: a single one is mostly timing.
const SMOOTH: u64 = 10;
/// A gap in a recording is not work: a sample stands for at most this long.
const LONGEST_STEP_MS: u64 = 10_000;

/// One sample of the reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// Time since its first sample.
    pub elapsed_ms: u64,
    /// CPU, whole machine, percent.
    pub cpu: f32,
    /// Memory in use, percent.
    pub mem: f32,
    /// CPU time used up to here, in core-seconds.
    pub work: f64,
    /// CPU by program, percent of one core. Idle ones are left out.
    programs: Vec<(Arc<str>, f32)>,
}

/// A program that uses more or less CPU than in the reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    /// Program name; processes of the same name are added up.
    pub name: Arc<str>,
    /// Its CPU in the replay, percent of one core, averaged over a few samples.
    pub now: f32,
    /// The same at the matching moments of the reference.
    pub was: f32,
}

/// A recording lined up with the one being replayed.
#[derive(Debug)]
pub struct Reference {
    /// What to call it: its file name.
    pub name: String,
    moments: Vec<Moment>,
    /// Per sample of the replay: its counterpart, and the replay's own work so far.
    /// Shorter than the replay if the reference ended first.
    pairs: Vec<(u32, f64)>,
    /// Per zoom level from the first on, and per dot: the highest CPU and memory among its counterparts.
    peaks: Vec<Vec<(f32, f32)>>,
}

/// CPU time used so far.
#[derive(Default)]
struct Work {
    last_ms: Option<u64>,
    core_seconds: f64,
}

impl Work {
    fn add(&mut self, s: &Snapshot) -> f64 {
        let step = self.last_ms.map_or(0, |last| s.timestamp_ms.saturating_sub(last).min(LONGEST_STEP_MS));
        self.last_ms = Some(s.timestamp_ms);
        self.core_seconds += f64::from(s.cpu.total) / 100.0 * s.cpu.per_core.len() as f64 * step as f64 / 1_000.0;
        self.core_seconds
    }
}

/// The higher CPU and the higher memory of two.
fn higher(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0.max(b.0), a.1.max(b.1))
}

/// The means of every `group` values, in hundredths of a percent.
fn coarse(cpu: &[f32], group: usize) -> Vec<u16> {
    let mean = |g: &[f32]| (g.iter().sum::<f32>() / g.len() as f32 * 100.0).round() as u16;
    cpu.chunks(group).map(mean).collect()
}

/// Pairs the samples of `a` with those of `b` until either ends, comparing at most
/// `most` pairs or so.
fn line_up(a: &[f32], b: &[f32], most: usize) -> Vec<u32> {
    let group = ((a.len() as f64 * b.len() as f64 / most as f64).sqrt().ceil() as usize).max(1);
    let pairs = align(&coarse(a, group), &coarse(b, group), PATIENCE);
    let last = b.len().saturating_sub(1);
    // Within a group, one sample goes with one sample, but never back in time.
    let mut latest = 0;
    let pair = |i: usize| {
        let group_start = *pairs.get(i / group)? as usize * group;
        latest = latest.max((group_start + i % group).min(last));
        Some(latest as u32)
    };
    (0..a.len()).map_while(pair).collect()
}

impl Reference {
    /// Reads the recording at `path` and lines it up with the one at `replay`.
    pub fn open(path: &Path, replay: &Path) -> Result<Self> {
        let read = |path: &Path| std::fs::read(path).with_context(|| format!("reading {}", path.display()));
        let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        Self::from_bytes(name, read(path)?, read(replay)?).with_context(|| format!("comparing with {}", path.display()))
    }

    /// Lines up two recordings held in memory.
    pub fn from_bytes(name: String, reference: Vec<u8>, replay: Vec<u8>) -> Result<Self> {
        let frames = |bytes| RecordingReader::new(bytes).map_err(|e| anyhow::anyhow!("{e}"));
        let (mut work, mut start) = (Work::default(), None);
        let moment = |s: Snapshot| Moment {
            elapsed_ms: s.timestamp_ms.saturating_sub(*start.get_or_insert(s.timestamp_ms)),
            cpu: s.cpu.total,
            mem: s.memory.used_pct() as f32,
            work: work.add(&s),
            programs: by_name(&s).into_iter().map(|(name, cpu)| (Arc::clone(name), cpu)).collect(),
        };
        let moments: Vec<Moment> = frames(reference)?.map(moment).collect();
        anyhow::ensure!(!moments.is_empty(), "the recording has no intact frame");

        let mut work = Work::default();
        let (cpu, done): (Vec<f32>, Vec<f64>) = frames(replay)?.map(|s| (s.cpu.total, work.add(&s))).unzip();
        let was: Vec<f32> = moments.iter().map(|m| m.cpu).collect();
        let pairs: Vec<(u32, f64)> = line_up(&cpu, &was, MOST_PAIRS).into_iter().zip(done).collect();
        let first = pairs.iter().filter_map(|&(i, _)| moments.get(i as usize)).map(|m| (m.cpu, m.mem)).collect();
        let halve = |finer: &Vec<(f32, f32)>| {
            let pair = |p: &[(f32, f32)]| p.iter().copied().reduce(higher);
            (finer.len() > 1).then(|| finer.chunks(2).filter_map(pair).collect())
        };
        let peaks = std::iter::successors(Some(first), halve).skip(1).collect();
        Ok(Self { name, moments, pairs, peaks })
    }

    /// The highest CPU and memory at the counterparts of the `2^zoom` samples of dot `index` that come before `end`.
    #[must_use]
    pub fn dot(&self, zoom: u32, index: u64, end: u64) -> Option<(f32, f32)> {
        let samples = index << zoom..((index + 1) << zoom).min(end);
        if zoom > 0 && samples.end == (index + 1) << zoom {
            // Beyond the last level, everything is one dot.
            let level = (zoom as usize).min(self.peaks.len());
            if level > 0 {
                return self.peaks[level - 1].get(usize::try_from(index).ok()?).copied();
            }
        }
        samples.map_while(|seq| self.at(seq)).map(|m| (m.cpu, m.mem)).reduce(higher)
    }

    /// The moment of the reference that corresponds to sample `seq` of the replay.
    #[must_use]
    pub fn at(&self, seq: u64) -> Option<&Moment> {
        self.moments.get(self.pairs.get(usize::try_from(seq).ok()?)?.0 as usize)
    }

    /// CPU time in core-seconds up to sample `seq`: the replay's and the reference's.
    #[must_use]
    pub fn work(&self, seq: u64) -> Option<(f64, f64)> {
        Some((self.pairs.get(usize::try_from(seq).ok()?)?.1, self.at(seq)?.work))
    }

    /// Programs by how much their CPU differs around sample `seq`, most first, and over how many samples that is:
    /// further back, not every one is kept.
    #[must_use]
    pub fn differences(&self, history: &History, seq: u64) -> (Vec<Difference>, usize) {
        let mut sums: BTreeMap<Arc<str>, (f32, f32)> = BTreeMap::new();
        let mut count = 0u8;
        for seq in seq.saturating_sub(SMOOTH - 1)..=seq {
            let (Some(now), Some(was)) = (history.snapshot(seq), self.at(seq)) else { continue };
            count += 1;
            for (name, cpu) in by_name(now) {
                sums.entry(Arc::clone(name)).or_default().0 += cpu;
            }
            for (name, cpu) in &was.programs {
                sums.entry(Arc::clone(name)).or_default().1 += cpu;
            }
        }
        let samples = f32::from(count);
        let mean = |(name, (now, was))| Difference { name, now: now / samples, was: was / samples };
        let mut list: Vec<Difference> = sums.into_iter().map(mean).collect();
        list.sort_by(|a, b| (b.now - b.was).abs().total_cmp(&(a.now - a.was).abs()));
        (list, usize::from(count))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use omni_collect::recording::encode_all;
    use omni_collect::{Source, SyntheticSource};

    /// The same demo session twice. In the second one the first `late` samples are
    /// waited out, and every process called `slower` uses twice the CPU.
    pub(crate) fn two_runs(late: usize, slower: &str) -> (Vec<u8>, Vec<Snapshot>, Vec<u8>) {
        let mut source = SyntheticSource::new(42);
        let before: Vec<Snapshot> = (0..300).map(|_| source.sample().unwrap()).collect();
        let mut after = vec![before[0].clone(); late];
        after.extend(before.iter().cloned());
        for (s, i) in after.iter_mut().zip(0..) {
            s.timestamp_ms = before[0].timestamp_ms + i * 1_000;
            s.processes.iter_mut().filter(|p| &*p.name == slower).for_each(|p| p.cpu *= 2.0);
        }
        let bytes = encode_all(source.host(), &after);
        (encode_all(source.host(), &before), after, bytes)
    }

    #[test]
    fn a_late_start_is_seen_through_and_the_slower_program_is_named() {
        let (before, after, bytes) = two_runs(17, "rustc");
        let reference = Reference::from_bytes("before.omni".into(), before, bytes).unwrap();
        let mut history = History::new(600);
        for s in after {
            history.push(Arc::new(s));
        }
        // From the first storm on, every sample has found its own.
        for seq in 60..317 {
            assert_eq!(reference.at(seq).unwrap().elapsed_ms, (seq - 17) * 1_000, "sample {seq}");
        }
        assert_eq!(reference.at(317), None);
        // A dot of many samples stands for the highest of them, wherever it ends.
        for (zoom, end) in (0..12).flat_map(|zoom| [(zoom, 200), (zoom, 317), (zoom, 900)]) {
            for index in 0..=320u64 >> zoom {
                let samples = (index << zoom..((index + 1) << zoom).min(end)).map_while(|seq| reference.at(seq));
                let peak = samples.map(|m| (m.cpu, m.mem)).reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)));
                assert_eq!(reference.dot(zoom, index, end), peak, "{zoom} {index} {end}");
            }
        }
        // Sample 192 lies ten samples and more into a storm; elsewhere nothing differs.
        let (list, samples) = reference.differences(&history, 192 + 17);
        assert_eq!(samples, 10);
        assert_eq!(&*list[0].name, "rustc");
        assert!(list[0].was > 100.0 && (list[0].now / list[0].was - 2.0).abs() < 0.01, "{:?}", list[0]);
        assert!(list[1..].iter().all(|d| d.now == d.was), "{:?}", list[1]);
        // The machine as a whole did the same, apart from the wait.
        let (now, was) = reference.work(316).unwrap();
        let wait = f64::from(history.snapshot(0).unwrap().cpu.total) / 100.0 * 12.0 * 17.0;
        assert!((now - was - wait).abs() < 0.01, "{now} core-seconds, {was} before");
    }

    #[test]
    fn long_recordings_are_lined_up_in_groups() {
        let load = |i: usize| if i % 90 < 30 { 90.0 } else { 10.0 };
        let b: Vec<f32> = (0..2_000).map(load).collect();
        let a: Vec<f32> = (0..2_000).map(|i: usize| load(i.saturating_sub(40))).collect();
        for most in [usize::MAX, 400_000, 50_000] {
            let pairs = line_up(&a, &b, most);
            assert!(pairs.windows(2).all(|w| w[0] <= w[1]), "{most} pairs: back in time");
            let off = (200..1_900).map(|i| pairs[i].abs_diff(i as u32 - 40)).max().unwrap();
            assert!(off <= if most == usize::MAX { 0 } else { 10 }, "{most} pairs: off by {off}");
        }
        assert_eq!(line_up(&a, &[10.0], 100)[0], 0);
    }

    #[test]
    fn a_run_that_was_stopped_early_is_compared_as_far_as_it_goes() {
        let mut source = SyntheticSource::new(42);
        let run: Vec<f32> = (0..600).map(|_| source.sample().unwrap().cpu.total).collect();
        for (n, m) in [(300, 600), (500, 600), (580, 600), (600, 300), (600, 500), (300, 299)] {
            let pairs = line_up(&run[..n], &run[..m], MOST_PAIRS);
            assert_eq!(pairs, (0..n.min(m) as u32).collect::<Vec<_>>(), "{n} samples against {m}");
        }
    }

    #[test]
    fn what_is_not_a_recording_is_refused() {
        let (before, _, _) = two_runs(0, "");
        assert!(Reference::from_bytes(String::new(), b"junk".to_vec(), before.clone()).is_err());
        assert!(Reference::from_bytes(String::new(), before, b"junk".to_vec()).is_err());
        let empty = encode_all(&omni_collect::HostInfo::default(), &[]);
        assert!(Reference::from_bytes(String::new(), empty.clone(), empty).is_err());
    }
}
