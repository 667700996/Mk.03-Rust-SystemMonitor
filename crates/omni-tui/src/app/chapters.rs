//! The past as a book: chapters in which the same programs were at work, and the activities that come back.
//!
//! Each sample becomes a point: how many cores every program used, on a logarithmic scale, and how busy the
//! network was. [`omni_core::chapters`] cuts the stream of points where a new centre is worth it, and says
//! which cuts are certain. Here every chapter then gets a name, from the programs that set it apart, and is
//! compared with the ones before: a chapter around the same centre is the same *activity*, and an activity
//! that has come back a few times has a usual length to be measured by.

use super::events::Severity;
use super::pace::Pace;
use omni_collect::Snapshot;
use omni_core::chapters::{Chapters, Stretch};
use omni_core::fmt::Uptime;
use omni_maths::real::{exp_m1, ln_1p};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// A chapter lasts at least so many seconds.
const LEAST: f64 = 6.0;
/// What a new chapter has to be worth. Work that interrupts a quiet time makes two of them, so it has to go on for
/// 20 / ln²(1 + cores) seconds: 42 for one core, 10 for three. Shorter work belongs to what is around it.
const PENALTY: f64 = 10.0;
/// Programs that are told apart at a time, the network among them. A new one takes the place of whoever did
/// nothing for the longest time; if all are busy, those that are left count as one.
const PROGRAMS: usize = 256;
/// A program needs this many cores to be told apart.
const NOTABLE: f32 = 0.05;
/// Chapters that are remembered.
const REMEMBERED: usize = 4_096;
/// Activities that are told apart. A new one takes the place of the one not seen for the longest time.
const ACTIVITIES: usize = 128;
/// So often an activity must have been seen from beginning to end before it has a usual length.
const OFTEN: usize = 4;

/// A stretch of time in which the same programs were at work.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    /// The first sample, and the first one after it.
    pub start: u64,
    /// See [`start`](Self::start).
    pub end: u64,
    /// When it began, in milliseconds since the epoch: one interval before its first sample was taken.
    pub from_ms: u64,
    /// How long it lasted, in seconds.
    pub secs: f64,
    /// Which activity it is; `None` while it is not certain and like nothing before, and if the activity has been
    /// forgotten.
    pub activity: Option<usize>,
    /// What to call it as long as it is none.
    unlike: Option<Arc<str>>,
    /// Whether nobody was looking just before it.
    pub after_gap: bool,
}

impl Chapter {
    /// How long it had lasted at a time in it, in seconds.
    #[must_use]
    pub fn so_far(&self, now_ms: u64) -> f64 {
        self.secs.min(now_ms.saturating_sub(self.from_ms) as f64 / 1_000.0)
    }
}

/// Something the machine does now and again.
#[derive(Clone, Debug)]
struct Activity {
    /// The weighted sum of all its points, and their weight.
    sums: Vec<f64>,
    secs: f64,
    /// The sum of the squares of `sums`.
    square: f64,
    name: Arc<str>,
    /// The first sample after its last chapter.
    seen: u64,
    /// The longest of its chapters that are not remembered any more.
    longest: f64,
}

/// An activity, as far as it was known at some moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Which one.
    pub activity: usize,
    /// How often it came.
    pub times: usize,
    /// For how long in all, in seconds.
    pub secs: f64,
    /// Its usual length in seconds (the median of the chapters seen from beginning to end), the shortest of those,
    /// and the longest of all.
    pub usual: Option<(f64, f64, f64)>,
    /// The longest chapter, usual or not.
    pub longest: f64,
    /// What came next most often: which, how often, and of how many times.
    pub next: Option<(usize, usize, usize)>,
}

/// The chapters of the past.
#[derive(Debug)]
pub struct Book {
    chapters: Chapters,
    ids: HashMap<Arc<str>, usize>,
    names: Vec<Arc<str>>,
    /// The last sample in which each of them did something.
    active: Vec<u64>,
    len: u64,
    pace: Pace,
    /// omni itself does not count: a watcher should not be a chapter.
    own: Option<u32>,
    /// Certain ones, the oldest first.
    certain: VecDeque<Chapter>,
    /// What may still move, the present one last.
    open: Vec<Chapter>,
    /// Whether the first of those goes on with the last certain one, and contains it.
    joined: bool,
    /// The activity that is going on, the certain chapters there were when it was looked up, and how long it
    /// usually and at most took if that was often enough.
    watched: (Option<usize>, usize, Option<(f64, f64)>),
    /// What the journal was told of last, and the sample at which it was.
    told: Option<(usize, u64)>,
    activities: Vec<Activity>,
    /// When the samples since the last certain cut were taken, and how long each stands for, in milliseconds.
    times: VecDeque<(u64, u64)>,
    /// Whether the open chapters begin where nobody was looking, or at the very beginning.
    after_gap: bool,
    /// The weighted sum of all points, and their weight.
    all: (Vec<f64>, f64),
}

impl Book {
    /// An empty book. `own` is the process ID of omni itself.
    #[must_use]
    pub fn new(own: Option<u32>) -> Self {
        Self {
            chapters: Chapters::new(LEAST, PENALTY),
            ids: HashMap::new(),
            names: vec!["network".into(), "many others".into()],
            active: vec![0; 2],
            len: 0,
            pace: Pace::default(),
            own,
            certain: VecDeque::new(),
            open: Vec::new(),
            joined: false,
            watched: (None, 0, None),
            told: None,
            activities: Vec::new(),
            times: VecDeque::new(),
            after_gap: true,
            all: (Vec::new(), 0.0),
        }
    }

    /// Takes the next sample. If something has now been going on for far longer than ever, says so for the journal.
    pub fn observe(&mut self, s: &Snapshot) -> Option<(Severity, String, String)> {
        let step = self.pace.step(s.timestamp_ms);
        if step.is_none() {
            // Whatever went on when nobody looked, it was not one chapter with what came before.
            let rest = self.chapters.end();
            self.settle(rest);
            self.after_gap = true;
        }
        let point = self.point(s);
        let step = step.unwrap_or(1_000).max(1);
        self.times.push_back((s.timestamp_ms, step));
        self.len += 1;
        let settled = self.chapters.push(step as f64 / 1_000.0, &point);
        self.settle(settled);
        self.read_open();
        self.judge()
    }

    /// Ends the last chapter, because no more samples will come.
    pub fn close(&mut self) {
        let rest = self.chapters.end();
        self.settle(rest);
        self.open.clear();
        (self.joined, self.after_gap) = (false, true);
    }

    /// Reads the chapters that may still move.
    fn read_open(&mut self) {
        let open = self.chapters.open();
        let mut at = self.times.len() - open.iter().map(|c| (c.end - c.start) as usize).sum::<usize>();
        self.open.clear();
        self.joined = false;
        for (i, c) in open.iter().enumerate() {
            let activity = self.recognise(c);
            let from_ms = self.times[at].0.saturating_sub(self.times[at].1);
            at += (c.end - c.start) as usize;
            let before = if i == 0 { self.certain.back().filter(|_| !self.after_gap) } else { self.open.last() };
            let same = |before: &&Chapter| match activity {
                None => i > 0 && before.activity.is_none() && alike(&open[i - 1], c),
                known => before.activity == known,
            };
            if let Some(before) = before.filter(same) {
                let longer = Chapter { end: c.end, secs: before.secs + c.weight, ..before.clone() };
                self.joined |= i == 0;
                self.open.pop();
                self.open.push(longer);
                continue;
            }
            let after_gap = i == 0 && self.after_gap;
            let unlike = activity.is_none().then(|| self.name(&c.sums, c.weight));
            let (start, end, secs) = (c.start, c.end, c.weight);
            self.open.push(Chapter { start, end, from_ms, secs, activity, unlike, after_gap });
        }
    }

    /// What a program is called without the hash that cargo and others append to it, which changes with every build.
    fn stem(name: &str) -> &str {
        match name.rsplit_once('-') {
            Some((stem, hash)) if hash.len() >= 12 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => stem,
            _ => name,
        }
    }

    /// What the machine was doing, as a point.
    fn point(&mut self, s: &Snapshot) -> Vec<(usize, f32)> {
        let mut cores: HashMap<&str, f32> = HashMap::new();
        for p in s.processes.iter().filter(|p| p.cpu > 0.0 && Some(p.pid) != self.own) {
            *cores.entry(Self::stem(&p.name)).or_default() += p.cpu / 100.0;
        }
        let mut cores: Vec<(&str, f32)> = cores.into_iter().filter(|(_, sum)| *sum >= NOTABLE).collect();
        // Numbers are given in this order, and no two runs may differ.
        cores.sort_unstable_by_key(|(name, _)| *name);
        let network = (s.network.rx_rate + s.network.tx_rate) as f32 / 1_048_576.0;
        let mut point = vec![(0, network)];
        let mut others = 0.0;
        for (name, sum) in cores {
            match self.ids.get(name).copied().or_else(|| self.introduce(name)) {
                Some(id) => {
                    self.active[id] = self.len;
                    point.push((id, sum));
                }
                None => others += sum,
            }
        }
        point.push((1, others));
        point.retain(|(_, c)| *c > 0.0);
        point.iter_mut().for_each(|(_, c)| *c = ln_1p(f64::from(*c)) as f32);
        point
    }

    /// Finds a number for a new program: a fresh one, or that of whoever did nothing for the longest time.
    fn introduce(&mut self, name: &str) -> Option<usize> {
        let id = if self.names.len() < PROGRAMS {
            self.names.push("".into());
            self.active.push(0);
            self.names.len() - 1
        } else {
            // Not of one that the open chapters are about.
            let open = self.len - self.times.len() as u64;
            let id = (2..PROGRAMS).min_by_key(|&id| self.active[id]).filter(|&id| self.active[id] < open)?;
            self.ids.remove(&self.names[id]);
            for a in 0..self.activities.len() {
                let known = &mut self.activities[a];
                let Some(sum) = known.sums.get_mut(id) else { continue };
                // What an activity was about cannot be taken from it.
                let lost = std::mem::take(sum);
                known.square = known.sums.iter().map(|s| s * s).sum();
                if lost > 0.1 * known.secs {
                    self.forget(a);
                }
            }
            if let Some(sum) = self.all.0.get_mut(id) {
                *sum = 0.0;
            }
            id
        };
        self.names[id] = name.into();
        self.ids.insert(Arc::clone(&self.names[id]), id);
        Some(id)
    }

    /// Forgets an activity: its chapters keep the name, and its letter is free.
    fn forget(&mut self, activity: usize) {
        let new = Activity { sums: Vec::new(), secs: 0.0, square: 0.0, name: "".into(), seen: 0, longest: 0.0 };
        let old = std::mem::replace(&mut self.activities[activity], new);
        for c in self.certain.iter_mut().filter(|c| c.activity == Some(activity)) {
            (c.activity, c.unlike) = (None, Some(Arc::clone(&old.name)));
        }
        (self.watched.0, self.told) = (None, None);
    }

    /// A letter for a new activity: a free one, or that of the one not seen for the longest time.
    fn found(&mut self) -> usize {
        if let Some(free) = self.activities.iter().position(|a| a.secs == 0.0) {
            return free;
        }
        if self.activities.len() == ACTIVITIES {
            let oldest = (0..ACTIVITIES).min_by_key(|&a| self.activities[a].seen).unwrap_or(0);
            self.forget(oldest);
            return oldest;
        }
        self.activities.push(Activity {
            sums: Vec::new(),
            secs: 0.0,
            square: 0.0,
            name: "".into(),
            seen: 0,
            longest: 0.0,
        });
        self.activities.len() - 1
    }

    /// Enters stretches that will not change any more. Those that follow each other and are the same activity
    /// make one chapter.
    fn settle(&mut self, stretches: Vec<Stretch>) {
        for c in stretches {
            let from_ms = self.times[0].0.saturating_sub(self.times[0].1);
            self.times.drain(..(c.end - c.start) as usize);
            add(&mut self.all.0, &c.sums);
            self.all.1 += c.weight;
            let activity = self.recognise(&c).unwrap_or_else(|| self.found());
            let known = &mut self.activities[activity];
            add(&mut known.sums, &c.sums);
            known.secs += c.weight;
            known.square = known.sums.iter().map(|s| s * s).sum();
            known.seen = c.end;
            let (sums, secs) = (std::mem::take(&mut known.sums), known.secs);
            self.activities[activity].name = self.name(&sums, secs);
            self.activities[activity].sums = sums;

            let after_gap = std::mem::take(&mut self.after_gap);
            match self.certain.back_mut() {
                Some(last) if last.activity == Some(activity) && !after_gap => {
                    last.end = c.end;
                    last.secs += c.weight;
                    continue;
                }
                _ => {}
            }
            if self.certain.len() == REMEMBERED {
                let oldest = self.certain.pop_front();
                if let Some((a, secs)) = oldest.and_then(|c| Some((c.activity?, c.secs))) {
                    self.activities[a].longest = self.activities[a].longest.max(secs);
                }
            }
            let (start, end, secs) = (c.start, c.end, c.weight);
            self.certain.push_back(Chapter {
                start,
                end,
                from_ms,
                secs,
                activity: Some(activity),
                unlike: None,
                after_gap,
            });
        }
    }

    /// Whether what is going on has just taken longer than it ever did, by far. That it is quiet can take forever.
    fn judge(&mut self) -> Option<(Severity, String, String)> {
        let present = self.open.last()?;
        let (activity, secs, start) = (present.activity?, present.secs, present.start);
        if self.watched.0 != Some(activity) {
            self.watched = (Some(activity), usize::MAX, None);
        }
        if self.watched.1 != self.certain.len() {
            let rows = start.checked_sub(1).map_or_else(Vec::new, |before| self.table(Some((before, u64::MAX))));
            let usual = rows.iter().find(|row| row.activity == activity).and_then(|row| row.usual);
            // The beginning of a build may be more like the end of others: its programs are what counts.
            let akin = rows.iter().filter(|row| self.name_of(row.activity) == self.name_of(activity));
            let most = akin.map(|row| row.longest).fold(0.0, f64::max);
            self.watched.1 = self.certain.len();
            self.watched.2 = usual.map(|(usual, ..)| (usual, most));
        }
        let (usual, most) = self.watched.2?;
        // Once for a chapter, even if for a moment it looked as if it were over.
        let again = self.told.is_some_and(|(what, when)| what == activity && start <= when);
        // As long as a new chapter would be too short, what is new still counts as this one.
        let longer = secs - LEAST > 1.25 * most;
        if again || present.after_gap || !longer || self.name_of(activity) == "quiet" {
            return None;
        }
        self.told = Some((activity, self.len));
        let [now, usual, most] = [secs, usual, most].map(length);
        let detail = format!("{} for {now} now, usually {usual}, never more than {most}", self.title(activity));
        Some((Severity::Info, "Longer than ever".to_owned(), detail))
    }

    /// The activity that a stretch is like, if any.
    fn recognise(&self, c: &Stretch) -> Option<usize> {
        // Most programs do nothing most of the time, so the few that do are all that has to be gone through.
        let busy: Vec<(usize, f64)> =
            c.sums.iter().map(|sum| sum / c.weight).enumerate().filter(|(_, x)| x.abs() > 1e-9).collect();
        let here: f64 = busy.iter().map(|(_, x)| x * x).sum();
        let distance = |a: &Activity| {
            let there = a.square / (a.secs * a.secs);
            let both: f64 = busy.iter().map(|&(i, x)| x * a.sums.get(i).map_or(0.0, |sum| sum / a.secs)).sum();
            (here + there - 2.0 * both, room(here + there))
        };
        let known = self.activities.iter().enumerate().filter(|(_, a)| a.secs > 0.0);
        let near = known.map(|(i, a)| (i, distance(a))).filter(|(_, (apart, room))| apart < room);
        near.min_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|(i, _)| i)
    }

    /// The programs that set a stretch apart from all the time there was.
    fn name(&self, sums: &[f64], secs: f64) -> Arc<str> {
        let (all, whole) = &self.all;
        let usual = |i: usize| if *whole > 0.0 { all.get(i).map_or(0.0, |s| s / whole) } else { 0.0 };
        let apart = |(i, s): (usize, &f64)| (s / secs - usual(i) / 2.0, i);
        let mut order: Vec<(f64, usize)> = sums.iter().enumerate().map(apart).filter(|(more, _)| *more > 0.1).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        order.truncate(2);
        order.retain({
            let most = order.first().map_or(0.0, |o| o.0);
            move |o| o.0 > most * 0.4
        });
        if order.is_empty() {
            let cores: f64 = sums.iter().skip(1).map(|s| exp_m1(s / secs)).sum();
            return if cores < 0.75 { "quiet".into() } else { "nothing special".into() };
        }
        let names: Vec<&str> = order.iter().map(|&(_, i)| &*self.names[i]).collect();
        names.join(" + ").into()
    }

    /// All chapters, the oldest first; the last ones may still move, and the very last is going on.
    pub fn chapters(&self) -> impl DoubleEndedIterator<Item = &Chapter> {
        let certain = self.certain.len() - usize::from(self.joined);
        self.certain.range(..certain).chain(&self.open)
    }

    /// The chapter a sample belongs to, and whether its beginning is certain, as it is where nobody looked before.
    #[must_use]
    pub fn at(&self, seq: u64) -> Option<(&Chapter, bool)> {
        let (chapters, certain) = if self.open.first().is_some_and(|c| c.start <= seq) {
            (
                &self.open[self.open.partition_point(|c| c.end <= seq)..],
                self.open[0].end > seq && (self.joined || self.open[0].after_gap),
            )
        } else {
            let i = self.certain.partition_point(|c| c.end <= seq);
            return self.certain.get(i).filter(|c| c.start <= seq).map(|c| (c, true));
        };
        chapters.first().map(|c| (c, certain))
    }

    /// The letters an activity goes by: A to Z, then AA and so on.
    #[must_use]
    pub fn letter(activity: usize) -> String {
        let last = char::from(b'A' + (activity % 26) as u8);
        if activity < 26 { last.to_string() } else { format!("{}{last}", Self::letter(activity / 26 - 1)) }
    }

    /// What an activity is called, without its letter.
    #[must_use]
    pub fn name_of(&self, activity: usize) -> &str {
        self.activities.get(activity).map_or("", |a| &a.name)
    }

    /// What goes on in a chapter, without the letter.
    #[must_use]
    pub fn name_in<'a>(&'a self, c: &'a Chapter) -> &'a str {
        c.unlike.as_deref().unwrap_or_else(|| c.activity.map_or("", |a| self.name_of(a)))
    }

    /// Its letter and its name.
    #[must_use]
    pub fn title(&self, activity: usize) -> String {
        format!("{} {}", Self::letter(activity), self.name_of(activity))
    }

    /// How many activities there are.
    #[must_use]
    pub fn activities(&self) -> usize {
        self.activities.iter().filter(|a| a.secs > 0.0).count()
    }

    /// What is known about every activity, or was when the sample `until` (its number and its time) was taken; those
    /// that took most of the time first.
    #[must_use]
    pub fn table(&self, until: Option<(u64, u64)>) -> Vec<Row> {
        let new = |activity| Row { activity, times: 0, secs: 0.0, usual: None, longest: 0.0, next: None };
        let mut rows: Vec<Row> = (0..self.activities.len()).map(new).collect();
        let mut lengths: Vec<Vec<f64>> = vec![Vec::new(); rows.len()];
        let mut longest: Vec<f64> = self.activities.iter().map(|a| a.longest).collect();
        let mut nexts: HashMap<(usize, usize), usize> = HashMap::new();
        let (seq, now) = until.unwrap_or((u64::MAX, u64::MAX));
        let mut before: Option<(usize, &Chapter)> = None;
        for c in self.chapters().take_while(|c| c.start <= seq) {
            let ended = before.take();
            if let Some((last, chapter)) = ended {
                longest[last] = longest[last].max(chapter.secs);
                // Only what began and ended because the machine did something else has a length of its own.
                if !chapter.after_gap && !c.after_gap {
                    lengths[last].push(chapter.secs);
                }
            }
            let Some(activity) = c.activity else { continue };
            if let Some((last, _)) = ended.filter(|_| !c.after_gap) {
                *nexts.entry((last, activity)).or_default() += 1;
            }
            rows[activity].times += 1;
            rows[activity].secs += c.so_far(now);
            before = Some((activity, c));
        }
        for (row, lengths) in rows.iter_mut().zip(&mut lengths) {
            lengths.sort_by(f64::total_cmp);
            row.longest = longest[row.activity];
            if lengths.len() >= OFTEN {
                row.usual = Some((lengths[lengths.len() / 2], lengths[0], row.longest));
            }
            let after = nexts.iter().filter(|((from, _), _)| *from == row.activity);
            let all: usize = after.clone().map(|(_, n)| n).sum();
            let most = after.max_by_key(|((_, to), n)| (**n, usize::MAX - to));
            row.next = most.map(|((_, to), n)| (*to, *n, all));
        }
        rows.retain(|row| row.times > 0);
        rows.sort_by(|a, b| b.secs.total_cmp(&a.secs));
        rows
    }
}

/// A length of time in words.
#[must_use]
pub fn length(secs: f64) -> String {
    Uptime(secs.round() as u64).to_string()
}

/// How far (squared) two centres of the same activity may be apart, if `size` is the sum of their squared lengths:
/// large loads vary by more than small ones.
fn room(size: f64) -> f64 {
    0.3 + 0.2 * size
}

/// Whether two stretches that are like no activity are like each other.
fn alike(a: &Stretch, b: &Stretch) -> bool {
    let (mut apart, mut size) = (0.0, 0.0);
    for i in 0..a.sums.len().max(b.sums.len()) {
        let [x, y] = [a, b].map(|c| c.sums.get(i).map_or(0.0, |sum| sum / c.weight));
        apart += (x - y) * (x - y);
        size += x * x + y * y;
    }
    apart < room(size)
}

fn add(sums: &mut Vec<f64>, more: &[f64]) {
    if sums.len() < more.len() {
        sums.resize(more.len(), 0.0);
    }
    sums.iter_mut().zip(more).for_each(|(sum, more)| *sum += more);
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::{ProcState, ProcessSample, Source, SyntheticSource};

    fn job(pid: u32, name: &str, cores: f32) -> ProcessSample {
        ProcessSample {
            pid,
            parent: None,
            name: name.into(),
            cpu: cores * 100.0,
            memory: 1,
            start_time: 1,
            state: ProcState::Running,
        }
    }

    /// One sample a second in which only these programs work.
    fn work(book: &mut Book, clock: &mut u64, secs: u64, jobs: &[ProcessSample]) -> Vec<String> {
        let mut quiet = SyntheticSource::new(1).sample().unwrap();
        (quiet.network.rx_rate, quiet.network.tx_rate) = (0, 0);
        quiet.processes = jobs.to_vec();
        let mut said = Vec::new();
        for _ in 0..secs {
            *clock += 1_000;
            quiet.timestamp_ms = *clock;
            said.extend(book.observe(&quiet).map(|(_, title, detail)| format!("{title}: {detail}")));
        }
        said
    }

    fn letters(book: &Book) -> String {
        book.chapters().map(|c| c.activity.map_or_else(|| "?".into(), Book::letter)).collect()
    }

    #[test]
    fn the_builds_of_the_demo_are_one_activity_that_begins_and_ends_on_time() {
        for seed in 1..=4 {
            let (mut book, mut source, mut building) = (Book::new(None), SyntheticSource::new(seed), Vec::new());
            for _ in 0..1_800 {
                let s = source.sample().unwrap();
                let cpu: f32 = s.processes.iter().filter(|p| &*p.name == "rustc").map(|p| p.cpu).sum();
                building.push(cpu > 300.0);
                book.observe(&s);
            }
            let edges: Vec<u64> = (1..1_800).filter(|&i| building[i] != building[i - 1]).map(|i| i as u64).collect();
            let starts: Vec<u64> = book.chapters().map(|c| c.start).collect();
            let mut off: Vec<u64> =
                edges.iter().map(|&e| starts.iter().map(|s| s.abs_diff(e)).min().unwrap()).collect();
            off.sort_unstable();
            assert!(edges.len() > 40 && off[off.len() / 2] <= 1 && off[off.len() - 1] <= 8, "{off:?}");

            // The middle of a build is in the chapters of the same activity, unless there was a download too.
            let middles = edges.windows(2).filter(|w| building[w[0] as usize]).map(|w| w[0].midpoint(w[1]));
            let found: Vec<&str> = middles.map(|m| book.name_in(book.at(m).unwrap().0)).collect();
            let right = found.iter().filter(|name| **name == "rustc").count();
            assert!(right * 100 >= found.len() * 85, "{found:?}");
            assert!(found.iter().all(|name| ["rustc", "network", "network + rustc"].contains(name)), "{found:?}");
            let table = book.table(None);
            assert!(table.len() <= 5 && book.name_of(table[0].activity) == "quiet", "{table:?}");
            let (usual, ..) = table[1].usual.unwrap();
            assert!((17.0..23.0).contains(&usual), "{table:?}");
        }
    }

    #[test]
    fn chapters_are_seamless_and_the_certain_ones_stay() {
        let (mut book, mut source) = (Book::new(None), SyntheticSource::new(5));
        let mut kept: Vec<(u64, Option<usize>)> = Vec::new();
        let mut secs = 0.0;
        let mut resumed = false;
        for i in 0..1_200u64 {
            let mut s = source.sample().unwrap();
            // Ten minutes in which nobody looked.
            s.timestamp_ms += if i >= 700 { 600_000 } else { 0 };
            book.observe(&s);
            secs += 1.0;
            let chapters: Vec<&Chapter> = book.chapters().collect();
            assert_eq!((chapters[0].start, chapters[chapters.len() - 1].end), (0, i + 1));
            for w in chapters.windows(2) {
                assert_eq!(w[0].end, w[1].start);
                assert!(w[1].after_gap || w[0].activity.is_none() || w[0].activity != w[1].activity, "{w:?}");
                assert_eq!(w[1].after_gap, w[1].start == 700, "{w:?}");
                assert!(book.at(w[1].start).unwrap().1 || w[1].start >= book.certain.back().map_or(0, |c| c.end));
            }
            resumed |= chapters.iter().any(|c| c.start == 700);
            assert!((chapters.iter().map(|c| c.secs).sum::<f64>() - secs).abs() < 0.01);
            for c in &chapters {
                for seq in [c.start, c.end - 1] {
                    assert_eq!(book.at(seq).unwrap().0, *c, "{seq}");
                }
            }
            assert!(book.at(i + 1).is_none());
            let certain: Vec<_> = book.certain.iter().map(|c| (c.start, c.activity)).collect();
            assert!(certain.starts_with(&kept), "{kept:?} {certain:?}");
            assert!(certain.iter().all(|&(start, _)| book.at(start).unwrap().1), "{certain:?}");
            kept = certain;
        }
        assert!(kept.len() > 30 && resumed);
        assert!(book.times.len() < 200, "{} samples are still open", book.times.len());
    }

    #[test]
    fn what_comes_back_is_known_and_measured() {
        let (mut book, mut clock) = (Book::new(Some(9)), 1_000_000);
        let me = job(9, "omni", 6.0);
        let (tests, train) = (job(1, "tests-0123456789abcdef", 3.0), job(2, "train", 5.0));
        let mut said = Vec::new();
        for i in 0..5 {
            said.extend(work(&mut book, &mut clock, 60, &[me.clone()]));
            let tests = ProcessSample { name: format!("tests-{i:016x}").into(), ..tests.clone() };
            said.extend(work(&mut book, &mut clock, 20 + i, &[me.clone(), tests]));
            said.extend(work(&mut book, &mut clock, 30, &[train.clone()]));
        }
        assert_eq!(letters(&book), "ABC".repeat(5));
        assert_eq!(["quiet", "tests", "train"].map(|n| (0..3).any(|a| book.name_of(a) == n)), [true; 3]);
        assert!(said.is_empty(), "{said:?}");
        let table = book.table(None);
        let row = |a| table.iter().find(|row| row.activity == a).unwrap();
        assert_eq!((row(1).times, row(1).usual, row(1).next), (5, Some((22.0, 20.0, 24.0)), Some((2, 5, 5))));
        assert_eq!(row(2).usual, Some((30.0, 30.0, 30.0)), "the one that is going on is not over");
        assert_eq!(row(0).times, 5);

        // As it was known earlier: the second build had only begun.
        let then = book.table(book.chapters().nth(4).map(|c| (c.start, c.from_ms + 1_000)));
        let row = then.iter().find(|row| row.activity == 1).unwrap();
        assert_eq!((row.times, row.usual, row.next, row.secs), (2, None, Some((2, 1, 1)), 21.0));

        said.extend(work(&mut book, &mut clock, 200, &[]));
        assert!(said.is_empty(), "that nothing happens for long is no news: {said:?}");
        said.extend(work(&mut book, &mut clock, 28, &[tests.clone()]));
        assert!(said.is_empty(), "{said:?}");
        said.extend(work(&mut book, &mut clock, 200, &[tests]));
        assert_eq!(said, ["Longer than ever: B tests for 37s now, usually 22s, never more than 24s"]);
        // For a moment something else is as large, and then the same goes on: no news, until the next chapter.
        let other = ProcessSample { name: "tests-0123456789abcdef".into(), ..job(1, "", 3.0) };
        said.extend(work(&mut book, &mut clock, 7, &[job(3, "link", 6.0)]));
        said.extend(work(&mut book, &mut clock, 300, &[other.clone()]));
        assert!(said.len() <= 2, "{said:?}");
        said.clear();
        work(&mut book, &mut clock, 60, &[]);
        said.extend(work(&mut book, &mut clock, 900, &[other]));
        assert_eq!(said.len(), 1, "{said:?}");
    }

    #[test]
    fn how_long_work_must_last_to_be_a_chapter() {
        for (cores, least) in [(1.0f32, 42), (3.0, 11), (8.0, 6)] {
            for (secs, found) in [(least - 2, 1), (least + 2, 3)] {
                let (mut book, mut clock) = (Book::new(None), 0);
                for (n, jobs) in [(600, vec![]), (secs, vec![job(1, "train", cores)]), (600, vec![])] {
                    work(&mut book, &mut clock, n, &jobs);
                }
                assert_eq!(book.chapters().count(), found, "{cores} cores for {secs} s");
            }
        }
    }

    #[test]
    fn a_drift_is_one_chapter_and_what_was_cut_off_has_no_length() {
        let (mut book, mut clock) = (Book::new(None), 0);
        // Four cores and then six are not one centre, but the same activity.
        work(&mut book, &mut clock, 100, &[]);
        let mut widest = 0;
        for cores in [4.0, 6.5, 4.0, 6.5] {
            for _ in 0..700 {
                work(&mut book, &mut clock, 1, &[job(1, "train", cores)]);
                assert!(clock < 130_000 || book.chapters().count() == 2, "{:?}", book.chapters().collect::<Vec<_>>());
                widest = widest.max(book.chapters.open().len());
            }
        }
        assert!(widest > 1, "or there was nothing to join");
        let (last, _) = book.at(2_000).unwrap();
        assert_eq!((last.start, last.end, last.secs), (100, 2_900, 2_800.0));

        // Three whole ones, and two that began or ended while nobody looked.
        let (mut book, mut clock) = (Book::new(None), 0);
        for n in [90, 20, 21, 22] {
            work(&mut book, &mut clock, n, &[job(1, "train", 4.0)]);
            work(&mut book, &mut clock, 40, &[]);
        }
        work(&mut book, &mut clock, 80, &[job(1, "train", 4.0)]);
        clock += 600_000;
        let said = work(&mut book, &mut clock, 200, &[job(1, "train", 4.0)]);
        work(&mut book, &mut clock, 40, &[]);
        let usual = |book: &Book| book.table(None).into_iter().find(|r| book.name_of(r.activity) == "train").unwrap();
        assert_eq!((usual(&book).times, usual(&book).usual, said.len()), (6, None, 0), "{said:?}");
        work(&mut book, &mut clock, 23, &[job(1, "train", 4.0)]);
        work(&mut book, &mut clock, 40, &[]);
        // How long they were at least is known of the others, too.
        assert_eq!(usual(&book).usual, Some((22.0, 20.0, 200.0)));
    }

    #[test]
    fn what_a_program_does_in_two_ways_is_no_news_in_either() {
        let (mut book, mut clock) = (Book::new(None), 0);
        for _ in 0..5 {
            for (cores, secs) in [(14.0, 60), (2.0, 25)] {
                assert!(work(&mut book, &mut clock, secs, &[job(1, "rustc", cores)]).is_empty());
                assert!(work(&mut book, &mut clock, 90, &[]).is_empty());
            }
        }
        assert_eq!([0, 1, 2].map(|a| book.name_of(a)), ["rustc", "quiet", "rustc"]);
        // As slow as the short ones, but no longer than the long ones.
        assert_eq!(work(&mut book, &mut clock, 70, &[job(1, "rustc", 2.0)]), [""; 0]);
        let said = work(&mut book, &mut clock, 20, &[job(1, "rustc", 2.0)]);
        assert_eq!(said, ["Longer than ever: C rustc for 1m 22s now, usually 25s, never more than 1m 00s"]);
    }

    #[test]
    fn whoever_is_busy_keeps_its_number() {
        let (mut book, mut clock) = (Book::new(None), 0);
        let crowd: Vec<ProcessSample> = (0..400).map(|i| job(i, &format!("job {i}"), 0.5)).collect();
        work(&mut book, &mut clock, 5, &crowd);
        let ids = book.ids.clone();
        assert_eq!(ids.len(), PROGRAMS - 2);
        work(&mut book, &mut clock, 100, &crowd);
        assert_eq!(book.ids, ids);
        assert_eq!((book.chapters().count(), book.name_in(&book.open[0])), (1, "many others"));
    }

    #[test]
    fn it_stays_small_whatever_runs_and_still_learns() {
        let (mut book, mut clock) = (Book::new(None), 0);
        for i in 0..400u32 {
            work(&mut book, &mut clock, 14, &[job(i, &format!("job {i}"), 3.0 + (i % 7) as f32)]);
        }
        assert_eq!((book.names.len(), book.ids.len(), book.active.len()), (PROGRAMS, PROGRAMS - 2, PROGRAMS));
        assert_eq!(book.activities(), ACTIVITIES);
        // Every one has its chapter, and the name, even if the letter went to somebody else.
        let names: Vec<&str> = book.chapters().map(|c| book.name_in(c)).collect();
        assert!((0..399).all(|i| names[i] == format!("job {i}")), "{names:?}");
        assert_eq!(book.table(None).len(), ACTIVITIES);
        // And whoever comes now is told apart like the first.
        for _ in 0..5 {
            work(&mut book, &mut clock, 20, &[job(1, "train", 5.0)]);
            work(&mut book, &mut clock, 30, &[job(1, "postgres", 5.0)]);
        }
        work(&mut book, &mut clock, 20, &[]);
        let table = book.table(None);
        let usual = |name| table.iter().find(|r| book.name_of(r.activity) == name).and_then(|r| r.usual);
        assert_eq!([usual("train"), usual("postgres")], [Some((20.0, 20.0, 20.0)), Some((30.0, 30.0, 30.0))]);
        assert_eq!([0, 25, 26, 51, 52, 701, 702].map(Book::letter), ["A", "Z", "AA", "AZ", "BA", "ZZ", "AAA"]);
        assert_eq!(Book::stem("frame-9a07c76576e2a2b8"), "frame");
        assert_eq!(Book::stem("rust-analyzer"), "rust-analyzer");
    }
}
