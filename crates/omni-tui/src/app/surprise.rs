//! How surprising a moment was: the bits of news it brought to a model that has learnt the machine.
//!
//! The model is the one that writes recordings ([`omni_collect::learned`]). What it saw coming costs a recording
//! next to nothing; a moment that costs a lot is one that nothing before it led to expect, in whatever the machine
//! reports: programs nobody has seen, a crowd of them ending at once, a disk that was not there. No threshold was
//! set for any of those.
//!
//! Some programs are never quiet and always cost something, others do the same once an hour. So what counts is
//! what each program, and each part of the machine, costs beyond what it costs whenever it does something.

use super::events::Severity;
use super::history::Series;
use super::pace::Pace;
use omni_collect::Snapshot;
use omni_collect::learned::{Bringer, Learner, News};
use omni_core::{P2Quantile, Ring};
use std::sync::Arc;

/// Samples until there is enough surprise to compare with: the model learns for half of them.
pub const USUAL: u64 = 120;
/// Fewer bits than this are never worth a line in the journal.
const LEAST: f64 = 64.0;
/// Samples for which the journal does not repeat that something is new.
const QUIET: u64 = 30;

/// How a moment ranked among all before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// Like most.
    Usual,
    /// More surprising than 95 % of them.
    High,
    /// More surprising than 99 % of them.
    Highest,
}

impl Rank {
    fn from(level: f64) -> Self {
        match level {
            2.0.. => Self::Highest,
            1.0.. => Self::High,
            _ => Self::Usual,
        }
    }
}

/// The surprise of every moment.
#[derive(Debug)]
pub struct Surprise {
    learner: Learner,
    /// In bits, and as a rank: settled when it happens, so that the past does not change with the present.
    bits: Series,
    ranks: Series,
    /// Who was behind it, for the newest samples.
    from: Ring<Option<Arc<str>>>,
    high: P2Quantile,
    highest: P2Quantile,
    pace: Pace,
    /// The last entry for the journal: which sample, and how many bits.
    told: (u64, f64),
}

impl Surprise {
    /// Remembers who was behind the surprise of `capacity` samples.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            learner: Learner::default(),
            bits: Series::new(capacity),
            ranks: Series::new(capacity),
            from: Ring::with_capacity(capacity),
            high: P2Quantile::new(0.95),
            highest: P2Quantile::new(0.99),
            pace: Pace::default(),
            told: (0, 0.0),
        }
    }

    /// Learns from the next sample. If it is far more surprising than 99 % of all before it, says so for the
    /// journal: a title and a detail.
    pub fn observe(&mut self, s: &Snapshot) -> Option<(Severity, String, String)> {
        let seq = self.from.total_pushed();
        let News { more, from, schooled, .. } = self.learner.weigh(s);
        // To someone who knows nothing, or was away, everything is new: that says nothing about the machine.
        let step = self.pace.step(s.timestamp_ms);
        let counts = schooled && step.is_some();
        let more = if counts { f64::from(more) } else { 0.0 };
        let above = |q: &P2Quantile, times: f64| {
            counts && seq >= USUAL && q.estimate().is_some_and(|q| more > (q * times).max(1.0))
        };
        let rank = u8::from(above(&self.high, 1.0)) + u8::from(above(&self.highest, 1.0));
        // Nobody wants to hear the same twice, unless it gets worse.
        let again = seq < self.told.0 + QUIET && more <= 1.5 * self.told.1;
        let tell = above(&self.highest, 1.25) && more >= LEAST && !again;
        self.bits.push(if seq >= USUAL { more } else { 0.0 });
        self.ranks.push(f64::from(rank));
        self.from.push(from.first().filter(|_| counts).map(|b| Arc::clone(&b.name)));
        if counts {
            self.high.push(more);
            self.highest.push(more);
        }
        tell.then(|| {
            self.told = (seq, more);
            let title = if from.first().is_some_and(|b| b.new) { "Something new" } else { "Something unusual" };
            let names: Vec<&str> = from.iter().map(|b: &Bringer| &*b.name).collect();
            let detail = format!("{} · {more:.0} bits nobody expected", names.join(", "));
            (Severity::Info, title.to_owned(), detail)
        })
    }

    /// The most surprising of the `2^zoom` samples of dot `index` that lie before `end`: its bits and its rank.
    #[must_use]
    pub fn dot(&self, zoom: u32, index: u64, end: u64) -> Option<(f32, Rank)> {
        let level = self.ranks.dot(zoom, index, end)?.max;
        Some((self.bits.dot(zoom, index, end)?.max, Rank::from(f64::from(level))))
    }

    /// The surprise of sample `seq` in bits, its rank, and who was behind it; `None` if that is not known.
    #[must_use]
    pub fn at(&self, seq: u64) -> Option<(f64, Rank, Option<&str>)> {
        let bits = self.bits.at(seq).filter(|_| seq >= USUAL)?;
        Some((bits, Rank::from(self.ranks.at(seq)?), self.from.get_seq(seq)?.as_deref()))
    }

    /// Whether there has been enough to compare with.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.from.total_pushed() > USUAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::model::{ProcState, ProcessSample};
    use omni_collect::{Source, SyntheticSource};

    #[test]
    fn what_never_happened_before_is_news_and_who_did_it_is_named() {
        let (mut surprise, mut source) = (Surprise::new(600), SyntheticSource::new(42));
        let mut told = Vec::new();
        for i in 0..600u64 {
            let mut s = source.sample().unwrap();
            if i == 500 {
                // Twenty programs of a kind that was never seen, idle: no chart shows them.
                s.processes.extend((0..20).map(|n| ProcessSample {
                    pid: 4_000_000 + n,
                    parent: Some(1),
                    name: "locust".into(),
                    cpu: 0.0,
                    memory: u64::from(n + 1) * 77 * 4096,
                    start_time: s.timestamp_ms / 1000,
                    state: ProcState::Sleeping,
                }));
            }
            if i == 505 {
                // The next few, while the first are still talked about.
                let one = s.processes[0].clone();
                s.processes.extend((0..9).map(|n| ProcessSample {
                    pid: 4_100_000 + n,
                    name: "cricket".into(),
                    ..one.clone()
                }));
            }
            told.extend(surprise.observe(&s).map(|entry| (i, entry)));
        }
        let (_, (severity, title, detail)) = told.iter().find(|(i, _)| *i == 500).expect("the journal has it");
        assert_eq!((*severity, &**title), (Severity::Info, "Something new"));
        assert!(told.iter().all(|(i, (_, title, _))| *i == 500 || title == "Something unusual"), "{told:?}");
        assert!(detail.starts_with("locust"), "{detail}");
        assert!(told.len() <= 3 && !told.iter().any(|(i, _)| (501..530).contains(i)), "{told:?}");
        assert_eq!(surprise.at(505).unwrap().2, Some("cricket"));
        let (bits, rank, who) = surprise.at(500).unwrap();
        assert!(bits > 200.0 && who == Some("locust") && rank == Rank::Highest, "{bits} {rank:?} {who:?}");
    }

    #[test]
    fn what_happens_now_and_then_is_no_news_nor_is_what_was_missed() {
        let (mut surprise, mut source) = (Surprise::new(600), SyntheticSource::new(42));
        let mut told = Vec::new();
        for i in 0..1_500u64 {
            let mut s = source.sample().unwrap();
            // Ten minutes in which nobody looked.
            s.timestamp_ms += if i >= 900 { 600_000 } else { 0 };
            // From here on the children of one program belong to another.
            if i >= 1_200 {
                s.processes.iter_mut().filter(|p| p.parent == Some(1204)).for_each(|p| p.parent = Some(1));
            }
            told.extend(surprise.observe(&s).map(|(_, title, detail)| (i, title, detail)));
        }
        assert!(told.len() <= 2, "the builds that come every two minutes are no news: {told:?}");
        assert!(told.iter().all(|(i, title, _)| title == "Something unusual" && ![900, 1_200].contains(i)), "{told:?}");
        assert_eq!(surprise.at(900).unwrap().1, Rank::Usual);
        assert!(surprise.at(1_200).unwrap().0 < 200.0, "{:?}", surprise.at(1_200));
    }

    #[test]
    fn a_twentieth_stands_out_and_a_beginner_is_not_surprised() {
        let (mut surprise, mut source) = (Surprise::new(2_000), SyntheticSource::new(7));
        for i in 0..2_000 {
            surprise.observe(&source.sample().unwrap());
            assert_eq!(surprise.at(i).is_some(), i >= USUAL);
        }
        let ranks: Vec<Rank> = (USUAL..2_000).map(|i| surprise.at(i).unwrap().1).collect();
        assert!((0..USUAL).all(|i| surprise.dot(0, i, i + 1) == Some((0.0, Rank::Usual))));
        let share = |at_least| ranks.iter().filter(|&&r| r >= at_least).count() as f64 / ranks.len() as f64;
        assert!((0.03..0.08).contains(&share(Rank::High)), "{}", share(Rank::High));
        assert!((0.003..0.025).contains(&share(Rank::Highest)), "{}", share(Rank::Highest));
    }
}
