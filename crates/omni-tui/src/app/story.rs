//! The smallest story that breaks a law: the shortest stretch of the past that shows it, or one made up.
//!
//! [`omni_core::law`] finds them among numbers. Here they get names, and a recording of their own that holds nothing
//! but what the law speaks of: no other program, no other reading, and not the name of the machine.

use super::history::History;
pub use super::laws::is_broken;
use super::laws::{Facet, Kind, Reading, as_written};
use omni_collect::model::{MemorySample, SensorSample, quantize_celsius, quantize_pct};
use omni_collect::{HostInfo, ProcState, ProcessSample, Snapshot};
use omni_core::fmt::{Bytes, Rate, Uptime};
use omni_core::law::{Excerpt, Imagined, Law, Nature};
use std::ops::Range;
use std::sync::Arc;

/// One reading of a story.
#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    /// How the law calls it.
    pub name: String,
    /// Its value at every sample; not a number where nothing was measured.
    pub values: Vec<f64>,
    /// What it is held against.
    pub limits: Vec<f64>,
    kind: Kind,
}

impl Lane {
    /// A value, written the way it is elsewhere.
    #[must_use]
    pub fn say(&self, value: f64) -> String {
        let short = |v: f64| format!("{}", (v * 10.0).round() / 10.0);
        match self.kind {
            _ if !value.is_finite() => "—".to_owned(),
            Kind::Percent => format!("{}%", short(value)),
            Kind::Bytes => Bytes(value as u64).to_string(),
            Kind::Rate => Rate(value as u64).to_string(),
            Kind::Degrees => format!("{}°C", short(value)),
            Kind::Any | Kind::Count => short(value),
        }
    }

    /// The highest value that is worth a place on a chart, limits included.
    #[must_use]
    pub fn top(&self) -> f64 {
        let highest = self.values.iter().chain(&self.limits).copied().filter(|v| v.is_finite()).fold(0.0, f64::max);
        if self.kind == Kind::Percent && highest <= 100.0 { 100.0 } else { (highest * 1.2).max(f64::MIN_POSITIVE) }
    }

    /// "90% for 10s, then 60% for 1m", if that can be said in three parts.
    fn tale(&self, times: &[u64], pace: u64) -> Option<String> {
        let mut parts: Vec<(f64, usize)> = Vec::new();
        for value in &self.values {
            match parts.last_mut() {
                Some((v, count)) if v.to_bits() == value.to_bits() => *count += 1,
                _ => parts.push((*value, 1)),
            }
        }
        if parts.len() > 3 || times.is_empty() {
            return None;
        }
        // From the first of its samples to the first of the next part.
        let mut from = 0;
        let mut told = Vec::new();
        for (value, count) in &parts {
            let to = from + count;
            let end =
                times.get(to).copied().unwrap_or_else(|| times[times.len() - 1] + if to - from > 1 { 0 } else { pace });
            let span = end.saturating_sub(times[from]);
            // One look needs no time.
            told.push(if parts.len() == 1 && self.values.len() == 1 {
                self.say(*value)
            } else {
                format!("{} for {}", self.say(*value), brief(span))
            });
            from = to;
        }
        Some(told.join(", then "))
    }
}

/// A stretch of time as in a law: `10s`, `1m 10s`, `250ms`.
#[must_use]
pub fn brief(ms: u64) -> String {
    match ms {
        0..1_000 => format!("{ms}ms"),
        1_000..60_000 if ms % 1_000 != 0 => format!("{:.1}s", ms as f64 / 1e3),
        1_000..60_000 => format!("{}s", ms / 1_000),
        _ => Uptime((ms + 500) / 1_000).to_string(),
    }
}

/// What is needed to see a law broken, and nothing more.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// The readings that matter.
    pub lanes: Vec<Lane>,
    /// The samples' times, in milliseconds.
    pub times: Vec<u64>,
    /// The sample at which the law is broken.
    pub about: usize,
    /// The stretches of time that the law speaks of: in its words, and between which times they lie.
    pub spans: Vec<(String, u64, u64)>,
}

impl Scene {
    fn new(law: &Law, readings: &[Reading], times: Vec<u64>, values: &[f64], about: usize) -> Self {
        let width = readings.len();
        let needed = law.needed(&times, values);
        let limits = law.limits();
        let lane = |(i, reading): (usize, &Reading)| Lane {
            name: as_written(law, i),
            values: values.iter().skip(i).step_by(width).copied().collect(),
            limits: limits.iter().filter(|(signal, _)| *signal == i).map(|(_, limit)| *limit).collect(),
            kind: reading.kind(),
        };
        let lanes = readings.iter().enumerate().filter(|(i, _)| needed[*i]).map(lane).collect();
        // Those that lie in it: the others are about what does not matter here.
        let (first, last) = (times.first().copied().unwrap_or(0), times.last().copied().unwrap_or(0));
        let spans = law.spans().into_iter().filter_map(|(words, before, after)| {
            let span = (times[about].checked_sub(before)?, times[about] + after);
            (span.0 >= first && span.1 <= last).then_some((words, span.0, span.1))
        });
        let spans = spans.collect();
        Self { lanes, times, about, spans }
    }

    /// From its first sample to its last, in milliseconds.
    #[must_use]
    pub fn span(&self) -> u64 {
        self.times.last().zip(self.times.first()).map_or(0, |(last, first)| last.saturating_sub(*first))
    }

    /// Usual time between two samples.
    fn pace(&self) -> u64 {
        self.span().checked_div(self.times.len().saturating_sub(1) as u64).unwrap_or(0)
    }

    /// What a reading does in it, in words: all of it, if that is short, or the least and the largest value.
    #[must_use]
    pub fn tale(&self, lane: usize) -> String {
        let lane = &self.lanes[lane];
        lane.tale(&self.times, self.pace()).unwrap_or_else(|| {
            let known = || lane.values.iter().copied().filter(|v| v.is_finite());
            let (low, high) = (known().fold(f64::INFINITY, f64::min), known().fold(f64::NEG_INFINITY, f64::max));
            format!("{} to {}", lane.say(low), lane.say(high))
        })
    }
}

/// What is possible for a reading on a machine with so many `cores`.
fn nature(reading: &Reading, cores: usize) -> Nature {
    let free = Nature { low: 0.0, high: f64::INFINITY, whole: false, unit: 1.0 };
    match reading {
        Reading::Cpu | Reading::Core | Reading::Memory | Reading::Swap => Nature { high: 100.0, ..free },
        Reading::Received | Reading::Sent => Nature { unit: 1_048_576.0, ..free },
        // Nobody knows how cold it can get, but nothing runs below that.
        Reading::Temperature => Nature { low: -273.0, ..free },
        Reading::Load => free,
        Reading::Processes => Nature { whole: true, ..free },
        Reading::Program { facet, .. } => match facet {
            Facet::Cpu => Nature { high: 100.0 * cores.max(1) as f64, ..free },
            Facet::Memory => Nature { unit: 1_048_576.0, ..free },
            Facet::Count => Nature { whole: true, ..free },
        },
    }
}

/// What it would take to break a law.
#[derive(Clone, Debug, PartialEq)]
pub enum Breaking {
    /// This, for example.
    So(Arc<Scene>),
    /// Nothing can that is looked at this many milliseconds apart.
    Never(u64),
    /// Nothing was found.
    Unknown,
}

/// Makes up a small story that breaks `law` on a machine with so many `cores` that is looked at every `pace`
/// milliseconds.
#[must_use]
pub fn imagine(law: &Law, cores: usize, pace: u64) -> Breaking {
    let readings: Vec<Reading> = law.signals().iter().map(|s| Reading::of(s)).collect();
    let natures: Vec<Nature> = readings.iter().map(|r| nature(r, cores)).collect();
    match law.imagine(&natures, pace) {
        Imagined::Broken(story) => {
            let times = (0..story.samples.len() as u64).map(|i| i * story.pace).collect();
            Breaking::So(Arc::new(Scene::new(law, &readings, times, &story.samples.concat(), story.about)))
        }
        Imagined::Never(pace) => Breaking::Never(pace),
        Imagined::Unknown => Breaking::Unknown,
    }
}

/// Fewer samples than that are not worth a thread of their own.
const LEAST: usize = 2_000;

/// The readings of a past that a law speaks of.
pub struct Extract {
    readings: Vec<Reading>,
    /// When the samples were taken.
    pub times: Vec<u64>,
    values: Vec<f64>,
}

impl Extract {
    /// Nothing yet.
    #[must_use]
    pub fn new(law: &Law) -> Self {
        let readings = law.signals().iter().map(|s| Reading::of(s)).collect();
        Self { readings, times: Vec::new(), values: Vec::new() }
    }

    /// Takes in one sample.
    pub fn push(&mut self, s: &Snapshot) {
        self.times.push(s.timestamp_ms);
        self.values.extend(self.readings.iter().map(|r| r.read(s).0));
    }

    /// The shortest stretch of it that shows a break at one of the samples `about`.
    #[must_use]
    pub fn shortest(&self, law: &Law, about: Range<usize>) -> Option<Excerpt> {
        let (times, values) = (&self.times[..], &self.values[..]);
        // The first one will do to begin with. Then several look for a better one, each in a part of the past.
        let first = law.excerpt_from(times, values, about.clone(), 0..0, None)?;
        let parts = std::thread::available_parallelism().map_or(1, usize::from).min(times.len().div_ceil(LEAST));
        let better = |a: Excerpt, b: Excerpt| {
            let worth = |e: &Excerpt| (e.samples.len(), e.verdict.margin, e.samples.start);
            if worth(&b) < worth(&a) { b } else { a }
        };
        std::thread::scope(|scope| {
            let look = |part: usize| {
                let (first, about) = (&first, about.clone());
                let starts = times.len() * part / parts..times.len() * (part + 1) / parts;
                scope.spawn(move || law.excerpt_from(times, values, about, starts, Some(first)))
            };
            let found: Vec<_> = (0..parts).map(look).collect();
            found.into_iter().filter_map(|part| part.join().ok().flatten()).reduce(better)
        })
    }

    /// What is to be seen in `excerpt`.
    #[must_use]
    pub fn scene(&self, law: &Law, excerpt: &Excerpt) -> Scene {
        let Range { start, end } = excerpt.samples;
        let width = self.readings.len();
        let values = &self.values[start * width..end * width];
        Scene::new(law, &self.readings, self.times[start..end].to_vec(), values, excerpt.about - start)
    }
}

/// Why a law was broken: the shortest stretch that shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Proof {
    /// The number of the law.
    pub number: usize,
    /// The law.
    pub law: String,
    /// What there is to see.
    pub scene: Scene,
    /// The samples it consists of.
    pub samples: Range<u64>,
}

/// Looks for the shortest stretch that shows the break of `law` at the samples from `seq` on. The error says why there
/// is none.
pub fn prove(law: &Law, number: usize, history: &History, seq: u64, samples: u64) -> Result<Proof, String> {
    let (first, last) = (history.first_seq(), history.latest_seq().unwrap_or(0));
    let mut extract = Extract::new(law);
    (first..=last).filter_map(|seq| history.snapshot(seq)).for_each(|s| extract.push(s));
    let place = |seq: u64| seq.clamp(first, last + 1).saturating_sub(first) as usize;
    let excerpt = extract
        .shortest(law, place(seq)..place(seq + samples))
        .ok_or("the samples that show it are not kept any more")?;
    let samples = first + excerpt.samples.start as u64..first + excerpt.samples.end as u64;
    Ok(Proof { number, law: law.text().to_owned(), scene: extract.scene(law, &excerpt), samples })
}

/// A machine that nobody can recognise, for recordings that hold `law` and nothing else.
#[must_use]
pub fn anybody(law: &Law, made_up: bool) -> HostInfo {
    let names: Vec<String> = (0..law.signals().len()).map(|i| as_written(law, i)).collect();
    HostInfo {
        hostname: if made_up { "made-up" } else { "excerpt" }.to_owned(),
        os: format!("only {}", names.join(", ")),
        ..HostInfo::default()
    }
}

/// The names under which programs go into an excerpt.
struct Masks<'a> {
    readings: &'a [Reading],
}

impl Masks<'_> {
    /// What a program is called there: as the law calls it, and nothing if it does not.
    fn of(&self, name: &str) -> Option<Arc<str>> {
        let mut longest: Option<&str> = None;
        for reading in self.readings.iter().filter(|r| r.names(name)) {
            let Reading::Program { name: pattern, begins, .. } = reading else { continue };
            if !begins {
                return Some(name.into());
            }
            longest = longest.filter(|l| l.len() >= pattern.len()).or(Some(pattern));
        }
        let longest = longest?;
        // Another reading may be about a program that is called just that.
        let taken = |r: &Reading| matches!(r, Reading::Program { name, begins: false, .. } if name == longest);
        Some(if self.readings.iter().any(taken) { format!("{longest}…") } else { longest.to_owned() }.into())
    }
}

/// A sample with nothing in it but what `law` speaks of.
#[must_use]
pub fn strip(law: &Law, s: &Snapshot) -> Snapshot {
    let readings: Vec<Reading> = law.signals().iter().map(|s| Reading::of(s)).collect();
    let speaks = |of: &Reading| readings.contains(of);
    let mut out = Snapshot { timestamp_ms: s.timestamp_ms, ..Snapshot::default() };
    if speaks(&Reading::Cpu) {
        out.cpu.total = s.cpu.total;
    }
    if speaks(&Reading::Core) {
        // The busiest one, wherever it is.
        out.cpu.per_core = s.cpu.per_core.iter().copied().reduce(f32::max).into_iter().collect();
    }
    if speaks(&Reading::Load) {
        out.cpu.load[0] = s.cpu.load[0];
    }
    if speaks(&Reading::Memory) {
        (out.memory.used, out.memory.total) = (s.memory.used, s.memory.total);
    }
    if speaks(&Reading::Swap) {
        (out.memory.swap_used, out.memory.swap_total) = (s.memory.swap_used, s.memory.swap_total);
    }
    if speaks(&Reading::Received) {
        out.network.rx_rate = s.network.rx_rate;
    }
    if speaks(&Reading::Sent) {
        out.network.tx_rate = s.network.tx_rate;
    }
    if speaks(&Reading::Temperature) {
        out.sensors =
            s.max_temperature().map(|celsius| SensorSample { label: "hottest".into(), celsius }).into_iter().collect();
    }
    let masks = Masks { readings: &readings };
    let asked = |who: &str, facet: Facet| {
        readings.iter().any(|r| r.names(who) && matches!(r, Reading::Program { facet: f, .. } if *f == facet))
    };
    for p in &s.processes {
        // How many there are is told by as many without a name.
        let name = masks.of(&p.name).or_else(|| speaks(&Reading::Processes).then(|| "·".into()));
        let Some(name) = name else { continue };
        out.processes.push(ProcessSample {
            pid: out.processes.len() as u32 + 1,
            parent: None,
            name,
            cpu: if asked(&p.name, Facet::Cpu) { p.cpu } else { 0.0 },
            memory: if asked(&p.name, Facet::Memory) { p.memory } else { 0 },
            start_time: 0,
            state: ProcState::Unknown,
        });
    }
    out
}

/// The samples of a machine that does what `scene` tells. What it does not tell is zero.
#[must_use]
pub fn stage(law: &Law, scene: &Scene) -> Vec<Snapshot> {
    /// 2025-01-01.
    const BEGIN: u64 = 1_735_689_600_000;
    /// A hundred of anything is easy to take a share of.
    const TOTAL: u64 = 100 << 30;
    let share = |pct: f64| (pct / 100.0 * TOTAL as f64).round() as u64;
    let lanes: Vec<(Reading, &Lane)> = (0..law.signals().len())
        .filter_map(|i| {
            let name = as_written(law, i);
            Some((Reading::of(&law.signals()[i]), scene.lanes.iter().find(|lane| lane.name == name)?))
        })
        .collect();
    let mut out = Vec::new();
    for (i, time) in scene.times.iter().enumerate() {
        let mut s = Snapshot { timestamp_ms: BEGIN + time, ..Snapshot::default() };
        // For every program its CPU, its memory and how many there are of it.
        let mut programs: Vec<(String, f64, f64, Option<f64>)> = Vec::new();
        let mut processes = 0;
        for (reading, lane) in &lanes {
            let v = lane.values[i];
            match reading {
                _ if !v.is_finite() => {}
                Reading::Cpu => s.cpu.total = quantize_pct(v as f32),
                Reading::Core => s.cpu.per_core = vec![quantize_pct(v as f32)],
                Reading::Load => s.cpu.load[0] = quantize_pct(v as f32),
                Reading::Memory => s.memory = MemorySample { used: share(v), total: TOTAL, ..s.memory },
                Reading::Swap => s.memory = MemorySample { swap_used: share(v), swap_total: TOTAL, ..s.memory },
                Reading::Received => s.network.rx_rate = v as u64,
                Reading::Sent => s.network.tx_rate = v as u64,
                Reading::Temperature => {
                    s.sensors = vec![SensorSample { label: "hottest".into(), celsius: quantize_celsius(v as f32) }];
                }
                Reading::Processes => processes = v as usize,
                Reading::Program { name, facet, .. } => {
                    let place = programs.iter().position(|p| p.0 == *name).unwrap_or_else(|| {
                        programs.push((name.clone(), 0.0, 0.0, None));
                        programs.len() - 1
                    });
                    match facet {
                        Facet::Cpu => programs[place].1 = v,
                        Facet::Memory => programs[place].2 = v,
                        Facet::Count => programs[place].3 = Some(v),
                    }
                }
            }
        }
        let mut join = |name: &str, cpu: f64, memory: f64| {
            s.processes.push(ProcessSample {
                pid: s.processes.len() as u32 + 1,
                parent: None,
                name: name.into(),
                cpu: quantize_pct(cpu as f32),
                memory: memory as u64,
                start_time: 0,
                state: ProcState::Unknown,
            });
        };
        for (name, cpu, memory, count) in &programs {
            // The first of them does everything.
            let count = count.map_or(1, |n| n as usize).min(MOST_PROCESSES);
            (0..count).for_each(|n| if n == 0 { join(name, *cpu, *memory) } else { join(name, 0.0, 0.0) });
        }
        while s.processes.len() < processes.min(MOST_PROCESSES) {
            s.processes.push(ProcessSample {
                pid: s.processes.len() as u32 + 1,
                parent: None,
                name: "·".into(),
                cpu: 0.0,
                memory: 0,
                start_time: 0,
                state: ProcState::Unknown,
            });
        }
        out.push(s);
    }
    out
}

/// Nobody has to make up more of them than that.
const MOST_PROCESSES: usize = 10_000;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::laws;
    use omni_collect::recording::{RecordingReader, encode_all};
    use omni_collect::{Source, SyntheticSource};

    fn past(count: usize) -> Vec<Snapshot> {
        let mut source = SyntheticSource::new(3);
        (0..count).map(|_| source.sample().unwrap()).collect()
    }

    /// Cut out, written down and read again, it still says that the law was broken, and whose it was nobody can tell.
    #[test]
    fn an_excerpt_holds_the_break_and_nothing_else() {
        let past = past(600);
        let judges = [
            "cpu > 80 for 10s -> cpu < 50 within 5s",
            "avg(rustc, 10s) < 400 or mem > 90",
            "\"rus*\" < 800",
            "\"rus*.count\" < 8 or load < 0.1",
            "core < 90 and temp < 70 and swap < 5",
            "rx < 1MB/s and tx < 1MB/s and procs < 41",
            "rustc.mem < 2GiB",
        ];
        for text in judges {
            let law = laws::read(text).unwrap();
            let mut extract = Extract::new(&law);
            past.iter().for_each(|s| extract.push(s));
            let excerpt = extract.shortest(&law, 0..past.len()).unwrap_or_else(|| panic!("{text} was never broken"));
            let cut: Vec<Snapshot> = past[excerpt.samples.clone()].iter().map(|s| strip(&law, s)).collect();
            let bytes = encode_all(&anybody(&law, false), &cut);
            let again: Vec<Snapshot> = RecordingReader::new(bytes.clone()).unwrap().collect();
            assert!(cut == again && is_broken(&law, again.iter()), "{text}");
            // One sample less, at either end, and nothing is shown.
            let judge = |samples: &[Snapshot]| {
                let mut extract = Extract::new(&law);
                samples.iter().for_each(|s| extract.push(s));
                extract.shortest(&law, 0..samples.len()).is_some()
            };
            assert!(judge(&cut) && !judge(&cut[1..]) && !judge(&cut[..cut.len() - 1]), "{text}");
            // Neither the machine nor any program that the law does not name is in there.
            let text_of = String::from_utf8_lossy(&bytes);
            for name in ["omni-demo", "Synthetic", "firefox", "gnome-shell", "postgres"] {
                assert!(!text_of.contains(name), "{text} gives {name} away");
            }
            assert!(cut.iter().flat_map(|s| &s.processes).all(|p| p.start_time == 0 && p.parent.is_none()));
        }
    }

    /// Of a program that the law names no more is told than what the law asks about it.
    #[test]
    fn what_is_asked_about_one_is_not_told_of_another() {
        let law = laws::read("firefox < 0.001 or gnome-shell.mem < 1KB or \"post*.count\" < 1").unwrap();
        for s in past(5) {
            for p in strip(&law, &s).processes {
                let told = (p.cpu > 0.0, p.memory > 0);
                assert!(if &*p.name == "firefox" { !told.1 } else { !told.0 }, "{p:?}");
                assert!(&*p.name == "gnome-shell" || !told.1, "{p:?}");
            }
        }
    }

    #[test]
    fn programs_are_called_what_the_law_calls_them() {
        let mask = |names: &[&str], name: &str| {
            let readings: Vec<Reading> = names.iter().map(|n| Reading::of(n)).collect();
            Masks { readings: &readings }.of(name).map(|n| n.to_string())
        };
        assert_eq!(mask(&["rustc"], "rustc"), Some("rustc".into()));
        assert_eq!(mask(&["rustc"], "secret"), None);
        // Of a name that only begins like that, no more is told than that.
        assert_eq!(mask(&["my*"], "my-secret-tool"), Some("my".into()));
        assert_eq!(mask(&["my*", "my-s*.mem"], "my-secret-tool"), Some("my-s".into()));
        // But it must not be taken for another program.
        assert_eq!(mask(&["my*", "my"], "my-secret-tool"), Some("my…".into()));
    }

    /// What is made up can be written down as well.
    #[test]
    fn a_made_up_story_can_be_recorded() {
        for text in [
            "cpu > 80 for 10s -> cpu < 50 within 1m",
            "mem < 85 and swap < 20",
            "rustc.count < 5 or rustc.mem < 8GiB or rustc < 300",
            "rx > 10MB/s for 30s -> tx < 1MB/s in last 5s",
            "temp < 80 and core < 90 and load < 12 and procs < 500",
            "avg(cpu, 30s) < 85 and not (rustc > 300 for 5m)",
            "cpu > 50 within 3h",
        ] {
            let law = laws::read(text).unwrap();
            let Breaking::So(scene) = imagine(&law, 12, 1_000) else { panic!("{text}") };
            let samples = stage(&law, &scene);
            let bytes = encode_all(&anybody(&law, true), &samples);
            let again: Vec<Snapshot> = RecordingReader::new(bytes).unwrap().collect();
            assert!(is_broken(&law, again.iter()), "{text}");
            assert!(scene.lanes.iter().all(|lane| lane.values.len() == samples.len()));
        }
        let never = |text: &str| imagine(&laws::read(text).unwrap(), 12, 1_000);
        assert_eq!(never("cpu <= 100"), Breaking::Never(1_000));
        assert_eq!(never("rustc <= 1200"), Breaking::Never(1_000));
        assert!(matches!(never("rustc < 1200"), Breaking::So(_)));
    }

    #[test]
    fn a_story_is_told_in_words_if_it_is_short() {
        let law = laws::read("cpu > 80 for 10s -> cpu > 90 for next 1m").unwrap();
        let Breaking::So(scene) = imagine(&law, 1, 1_000) else { panic!() };
        assert_eq!(scene.tale(0), "90% for 10s");
        let mut extract = Extract::new(&law);
        let mut samples = past(200);
        samples
            .iter_mut()
            .enumerate()
            .for_each(|(i, s)| s.cpu.total = if i % 7 < 3 { 95.0 } else { 20.0 + i as f32 / 10.0 });
        samples.iter().for_each(|s| extract.push(s));
        let whole = Excerpt {
            samples: 0..200,
            about: 5,
            verdict: law
                .excerpt(&[0], &[1.0])
                .map_or_else(|| omni_core::law::Verdict { holds: false, margin: -1.0, witness: None }, |e| e.verdict),
        };
        assert_eq!(extract.scene(&law, &whole).tale(0), "20.3% to 95%");
        assert_eq!([0, 250, 1_000, 2_500, 70_000].map(brief), ["0ms", "250ms", "1s", "2.5s", "1m 10s"]);
    }
}
