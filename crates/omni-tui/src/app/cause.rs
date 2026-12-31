//! Who raised the load? Names the program behind a CPU surge.
//!
//! The busiest process is often not the answer: an editor that always takes a core
//! and a half still tops the table when thirty compilers start. What matters is who
//! *rose*. [`Suspects`] keeps every program's usual CPU, smoothed over the same span
//! as the surge detector's baseline, and compares: the programs' rises add up to the
//! machine's, so the largest one comes with its share of the whole. What is left over
//! belongs to processes the system does not let us read, and is said, not hidden.
//!
//! A verdict is provisional at first. Process lists are refreshed less often than the
//! CPU total, so the culprit may show up a sample or a few later. For `TRIAL` samples
//! the case stays open, and the moment that explains the most decides.

use omni_collect::Snapshot;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;

/// Samples until a verdict is final, the surge's own included.
const TRIAL: u32 = 5;
/// Below this a program that is gone is forgotten (percent of one core).
const FORGOTTEN: f32 = 0.01;

/// The program whose CPU rose the most.
#[derive(Clone, Debug, PartialEq)]
pub struct Cause {
    /// Program name; processes of the same name are added up.
    pub name: Arc<str>,
    /// How many of its processes are using CPU.
    pub processes: usize,
    /// Its part of the machine's rise: 1 if nothing else rose.
    pub share: f32,
    /// How many surges it has caused so far, this one included.
    pub times: u32,
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let percent = self.share.min(1.0) * 100.0;
        // Less than half of a rise does not explain it, and a tenth is no reason to accuse.
        if self.share < 0.1 {
            return write!(f, "no visible cause (most: {}, {percent:.0}%)", self.name);
        }
        if self.share < 0.5 {
            f.write_str("partly ")?;
        }
        f.write_str(&self.name)?;
        if self.processes > 1 {
            write!(f, " ×{}", self.processes)?;
        }
        if self.times > 1 {
            let suffix = match (self.times % 10, self.times % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            write!(f, ", {}{suffix} time", self.times)?;
        }
        write!(f, " · {percent:.0}% of the rise")
    }
}

/// Every program's usual CPU, and the surges it has caused.
#[derive(Debug)]
pub struct Suspects {
    alpha: f32,
    usual: HashMap<Arc<str>, f32>,
    cases: HashMap<Arc<str>, u32>,
    /// CPU and number of active processes per program, of the newest sample.
    now: BTreeMap<Arc<str>, (f32, usize)>,
    /// Samples taken in.
    seen: u64,
    trial: Option<Trial>,
}

/// An open case.
#[derive(Debug)]
struct Trial {
    /// CPU before the surge, in percent of one core.
    baseline: f32,
    best: Option<Cause>,
    left: u32,
}

impl Suspects {
    /// Smooths over roughly `span` samples.
    #[must_use]
    pub fn new(span: u16) -> Self {
        let alpha = 2.0 / (f32::from(span) + 1.0);
        Self { alpha, usual: HashMap::new(), cases: HashMap::new(), now: BTreeMap::new(), seen: 0, trial: None }
    }

    /// Takes in a sample. [`accuse`](Self::accuse) still compares it with those before.
    pub fn observe(&mut self, s: &Snapshot) {
        // First let the previous sample into the usual, which starts out as the first, …
        let alpha = if self.seen == 1 { 1.0 } else { self.alpha };
        for (name, usual) in &mut self.usual {
            let now = self.now.get(name).map_or(0.0, |n| n.0);
            *usual += alpha * (now - *usual);
        }
        for (name, (cpu, _)) in std::mem::take(&mut self.now) {
            self.usual.entry(name).or_insert(alpha * cpu);
        }
        self.usual.retain(|_, usual| *usual >= FORGOTTEN);
        // … then look at the new one.
        for p in s.processes.iter().filter(|p| p.cpu > 0.0) {
            let sum = self.now.entry(Arc::clone(&p.name)).or_default();
            *sum = (sum.0 + p.cpu, sum.1 + 1);
        }
        self.seen += 1;
    }

    /// Opens the case of a surge in the newest sample, from `baseline` percent of one core.
    pub fn accuse(&mut self, baseline: f32) {
        self.close();
        self.trial = Some(Trial { baseline, best: None, left: TRIAL });
    }

    /// Whether there is no open case.
    #[must_use]
    pub fn settled(&self) -> bool {
        self.trial.as_ref().is_none_or(|t| t.left == 0)
    }

    /// While a case is open: the best explanation so far, given the machine's CPU
    /// `total` in the newest sample. Call it once per sample.
    pub fn verdict(&mut self, total: f32) -> Option<Option<&Cause>> {
        let mut trial = self.trial.take_if(|t| t.left > 0)?;
        trial.left -= 1;
        let rises = self.now.iter().map(|(name, &(cpu, n))| (name, n, cpu - self.usual.get(name).unwrap_or(&0.0)));
        let rise = total - trial.baseline;
        if let Some((name, processes, most)) = rises.max_by(|a, b| a.2.total_cmp(&b.2)).filter(|r| r.2 > 0.0) {
            // Once the surge is over there is no rise left to explain.
            let share = if rise > 0.0 { most / rise.max(most) } else { 0.0 };
            if trial.best.as_ref().map_or(rise > 0.0, |best| share > best.share) {
                let times = self.cases.get(name).unwrap_or(&0) + 1;
                trial.best = Some(Cause { name: Arc::clone(name), processes, share, times });
            }
        }
        Some(self.trial.insert(trial).best.as_ref())
    }

    /// Files the case, if its verdict accused someone.
    fn close(&mut self) {
        if let Some(cause) = self.trial.take().and_then(|t| t.best).filter(|c| c.share >= 0.1) {
            *self.cases.entry(cause.name).or_default() += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::model::{ProcState, ProcessSample};

    fn snap(programs: &[(&str, f32)]) -> Snapshot {
        let process = |&(name, cpu): &(&str, f32)| ProcessSample {
            pid: 1,
            parent: None,
            name: name.into(),
            cpu,
            memory: 0,
            start_time: 0,
            state: ProcState::Running,
        };
        Snapshot { processes: programs.iter().map(process).collect(), ..Snapshot::default() }
    }

    #[test]
    fn the_program_that_rose_is_named_not_the_busiest() {
        let mut s = Suspects::new(45);
        for _ in 0..60 {
            s.observe(&snap(&[("editor", 150.0), ("cc", 0.0)]));
        }
        s.observe(&snap(&[("editor", 160.0), ("cc", 90.0), ("cc", 80.0), ("cc", 70.0)]));
        s.accuse(150.0);
        let cause = s.verdict(450.0).unwrap().unwrap();
        assert_eq!((&*cause.name, cause.processes, cause.times), ("cc", 3, 1));
        assert!((cause.share - 0.8).abs() < 1e-3, "{cause:?}");
        assert_eq!(cause.to_string(), "cc ×3 · 80% of the rise");
    }

    #[test]
    fn repeat_offenders_are_counted_and_a_weak_case_is_called_one() {
        let mut s = Suspects::new(45);
        for i in 1..=23u32 {
            s.observe(&snap(&[]));
            s.observe(&snap(&[("backup", 40.0)]));
            s.accuse(0.0);
            let cause = s.verdict(100.0).unwrap().unwrap();
            assert_eq!(cause.times, i);
            let ordinal = match i {
                1 => "",
                2 => ", 2nd time",
                11 => ", 11th time",
                21 => ", 21st time",
                23 => ", 23rd time",
                _ => continue,
            };
            let text = cause.to_string();
            assert!(text.starts_with(&format!("partly backup{ordinal} · ")), "{text}");
        }
        // Nothing visible rose.
        s.observe(&snap(&[]));
        s.accuse(0.0);
        assert_eq!(s.verdict(100.0), Some(None));
        // A trace of a rise is not an accusation, and is not held against anyone.
        s.observe(&snap(&[("clock", 3.0)]));
        assert_eq!(s.verdict(100.0).unwrap().unwrap().to_string(), "no visible cause (most: clock, 3%)");
        s.accuse(0.0);
        assert!(!s.cases.contains_key("clock"));
    }

    #[test]
    fn a_culprit_that_shows_up_late_is_still_found() {
        let mut s = Suspects::new(45);
        (0..60).for_each(|_| s.observe(&snap(&[("editor", 20.0)])));
        // The total has jumped, the process list has not been refreshed yet.
        s.observe(&snap(&[("editor", 21.0)]));
        s.accuse(20.0);
        assert_eq!(&*s.verdict(220.0).unwrap().unwrap().name, "editor");
        s.observe(&snap(&[("editor", 21.0), ("cc", 190.0)]));
        assert_eq!(s.verdict(220.0).unwrap().unwrap().to_string(), "cc · 95% of the rise");
        // Later samples cannot make it worse, and the case does not stay open.
        for _ in 2..TRIAL {
            s.observe(&snap(&[("editor", 60.0)]));
            assert_eq!(&*s.verdict(110.0).unwrap().unwrap().name, "cc");
        }
        assert_eq!(s.verdict(110.0), None);
    }

    #[test]
    fn a_program_that_left_is_forgotten() {
        let mut s = Suspects::new(9);
        s.observe(&snap(&[("cc", 400.0)]));
        (0..80).for_each(|_| s.observe(&snap(&[("editor", 10.0)])));
        assert_eq!(s.usual.len(), 1);
        s.observe(&snap(&[("cc", 400.0)]));
        s.accuse(0.0);
        assert_eq!(&*s.verdict(400.0).unwrap().unwrap().name, "cc");
    }
}
