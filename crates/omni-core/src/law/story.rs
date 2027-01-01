//! The smallest story that breaks a law: cut out of the past, or made up.
//!
//! Out of the past, [`Law::excerpt`] finds the shortest stretch that still shows a break. It is not looked for by
//! throwing things away until nothing more can go, as delta debugging does (Zeller and Hildebrandt, 2002): every
//! stretch that could be shorter is judged, so there is none.
//!
//! Made up, [`Law::imagine`] works the law backwards. To break `cpu > 80 -> cpu < 50 within 1m` there has to be a moment
//! above 80 and none below 50 in the minute after it: every demand on the whole becomes demands on its parts, down to
//! single readings, which can only be made to lie between two values. Where one of several demands will do they are
//! tried in turn. What comes out is judged like any past, and only what is broken in the eyes of that judge is a story.

use super::{
    Builder, Fold, Formula, Judgement, Law, Monitor, Names, Operator, Pace, Relation, Span, Tense, Term, Verdict,
    constant, memory, reach,
};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

/// The shortest stretch of a past that shows a law to be broken.
#[derive(Clone, Debug, PartialEq)]
pub struct Excerpt {
    /// Its samples.
    pub samples: Range<usize>,
    /// The one of them at which the law did not hold.
    pub about: usize,
    /// How far it was from holding, as far as the stretch shows.
    pub verdict: Verdict,
}

/// Between which values a reading can lie at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nature {
    /// The lowest one.
    pub low: f64,
    /// The highest.
    pub high: f64,
    /// Whether it is counted in whole numbers.
    pub whole: bool,
    /// What a round number of it is a multiple of: 1, or 1024 to some power for memory.
    pub unit: f64,
}

/// Readings that nobody took, and that break a law.
#[derive(Clone, Debug, PartialEq)]
pub struct Story {
    /// The time between two samples, in milliseconds. The first one is at 0.
    pub pace: u64,
    /// For every sample one value for each of [`Law::signals`]; not a number where any would do.
    pub samples: Vec<Vec<f64>>,
    /// The sample at which the law is broken.
    pub about: usize,
    /// By how much.
    pub verdict: Verdict,
}

/// What comes of making up a story.
#[derive(Clone, Debug, PartialEq)]
pub enum Imagined {
    /// This breaks the law.
    Broken(Story),
    /// No readings can break it that are taken this many milliseconds apart.
    Never(u64),
    /// Nothing was found, and that may be for want of trying.
    Unknown,
}

impl Story {
    /// The stretches in which a reading stays the same: the first sample of each, how many there are, and the value.
    #[must_use]
    pub fn pieces(&self, signal: usize) -> Vec<(usize, usize, f64)> {
        let mut pieces: Vec<(usize, usize, f64)> = Vec::new();
        for (i, sample) in self.samples.iter().enumerate() {
            match pieces.last_mut() {
                Some((_, count, value)) if value.to_bits() == sample[signal].to_bits() => *count += 1,
                _ => pieces.push((i, 1, sample[signal])),
            }
        }
        pieces
    }
}

/// The readings of a past, sample by sample.
#[derive(Clone, Copy)]
struct Past<'a> {
    times: &'a [u64],
    values: &'a [f64],
    width: usize,
}

impl Past<'_> {
    /// The breaks that `judge` sees in `samples` before any other, or at their end.
    fn breaks(&self, judge: &Monitor, samples: Range<usize>, all: bool) -> Vec<Judgement> {
        let (mut judge, mut judged, mut found) = (judge.clone(), Vec::new(), Vec::new());
        for i in samples {
            judge.push(self.times[i], &self.values[i * self.width..][..self.width], &mut judged);
            found.extend(judged.drain(..).filter(|j| !j.verdict.holds));
            if !all && !found.is_empty() {
                return found;
            }
        }
        // What waits for more and cannot be saved by it is broken as well.
        found.extend(judge.lost());
        found
    }
}

impl Law {
    /// A judge that takes nothing for shown that was not seen as a whole: an average over half a minute counts once
    /// half a minute was seen.
    #[must_use]
    pub fn strict_monitor(&self) -> Monitor {
        let mut builder = Builder::new(Names(&self.signals, &self.places), None);
        builder.strict = true;
        builder.formula(&self.formula, true);
        builder.monitor(&self.formula)
    }

    /// The shortest stretch of a past that shows this law to be broken, and of several the one where it is broken
    /// worst. `values` holds the readings of one sample after the other, in the order of [`signals`](Self::signals).
    ///
    /// A stretch shows a break if a [strict judge](Self::strict_monitor) who sees nothing else finds the law broken at
    /// a moment, whatever may have come later, and finds the same after seeing everything. There is no shorter one:
    /// all that begin before a break are tried. None reaches across a silence, after which every judge begins anew.
    ///
    /// ```
    /// use omni_core::Law;
    ///
    /// let law = Law::parse("cpu > 80 -> cpu < 50 within 3s").unwrap();
    /// let cpu = [10.0, 95.0, 20.0, 10.0, 90.0, 85.0, 70.0, 60.0, 55.0, 20.0];
    /// let times: Vec<u64> = (0..10).map(|s| s * 1_000).collect();
    /// let excerpt = law.excerpt(&times, &cpu).unwrap();
    /// // From the fifth on, three seconds and the sample after them, which shows that they are over.
    /// assert_eq!((excerpt.samples, excerpt.about), (4..9, 4));
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if there are fewer values than the times call for.
    #[must_use]
    pub fn excerpt(&self, times: &[u64], values: &[f64]) -> Option<Excerpt> {
        self.excerpt_about(times, values, 0..times.len())
    }

    /// The same, of the breaks at the samples `about` alone.
    ///
    /// # Panics
    ///
    /// Panics if there are fewer values than the times call for.
    #[must_use]
    pub fn excerpt_about(&self, times: &[u64], values: &[f64], about: Range<usize>) -> Option<Excerpt> {
        self.excerpt_from(times, values, about, 0..times.len(), None)
    }

    /// The same, but of the stretches that begin at `starts` alone, so that several can look at once, and only if it is
    /// better than another one.
    ///
    /// # Panics
    ///
    /// Panics if there are fewer values than the times call for.
    #[must_use]
    pub fn excerpt_from(
        &self,
        times: &[u64],
        values: &[f64],
        about: Range<usize>,
        starts: Range<usize>,
        than: Option<&Excerpt>,
    ) -> Option<Excerpt> {
        let past = Past { times, values, width: self.signals.len() };
        let judge = self.strict_monitor();
        let mut breaks = past.breaks(&judge, 0..times.len(), true);
        breaks.retain(|j| about.contains(&(j.index as usize)));
        breaks.sort_unstable_by_key(|j| j.index);
        let broken: Vec<usize> = breaks.iter().map(|j| j.index as usize).collect();
        // Where the samples after a silence begin, and those without one around a sample end.
        let mut pace = Pace::default();
        let silences: Vec<usize> = (0..times.len()).filter(|i| pace.step(times[*i])).collect();
        let whole = |at: usize| {
            let next = silences.partition_point(|first| *first <= at);
            let start = if next == 0 { 0 } else { silences[next - 1] };
            start..silences.get(next).copied().unwrap_or(times.len())
        };
        // The worst break that is shown in a stretch and was one in the whole.
        let shown = |samples: Range<usize>, all: bool| {
            let found = past.breaks(&judge, samples.clone(), all);
            let found = found.into_iter().map(|j| (samples.start + j.index as usize, j.verdict));
            let found = found.filter(|(at, _)| broken.binary_search(at).is_ok());
            found.min_by(|a, b| a.1.margin.total_cmp(&b.1.margin))
        };
        // The first value in a range from which on something is true.
        let first = |mut low: usize, mut high: usize, true_at: &dyn Fn(usize) -> bool| {
            while low < high {
                let middle = low.midpoint(high);
                if true_at(middle) { high = middle } else { low = middle + 1 }
            }
            low
        };
        let seed = || {
            let &b = broken.first()?;
            // Any stretch around the first break will do to begin with: as short as it gets from its end, then from its
            // beginning.
            let around = whole(b);
            let end = first(b + 1, around.end, &|end| shown(around.start..end, false).is_some());
            let start = first(0, b - around.start, &|back| shown(b - back..end, false).is_some());
            let start = b - start;
            let (about, verdict) = shown(start..end, true)?;
            Some(Excerpt { samples: start..end, about, verdict })
        };
        let mut best = match than {
            Some(than) => than.clone(),
            None => seed()?,
        };
        // To show a break takes so much time before and after it, whatever the readings are.
        let [before, after] = least(&self.formula, true);
        let ends = |b: usize| ends(times, b, after);
        for start in starts {
            let length = best.samples.len();
            let end = (start + length).min(whole(start).end);
            // If it could be no more than as short as the best one, it has to be worse, and the more is seen of a break
            // the worse it gets.
            let from = broken.partition_point(|b| times[*b] < times[start] + before || *b < start);
            let promising = |j: &Judgement| {
                let least = ends(j.index as usize) - start;
                least < length || least == length && j.verdict.margin < best.verdict.margin
            };
            if !breaks[from..].iter().take_while(|j| (j.index as usize) < end).any(promising) {
                continue;
            }
            let Some((about, verdict)) = shown(start..end, true) else { continue };
            // The longer a stretch, the more it shows.
            let end = if end > start + 1 && shown(start..end - 1, false).is_some() {
                first(start + 1, end - 1, &|end| shown(start..end, false).is_some())
            } else {
                end
            };
            let shorter = end - start < length;
            if shorter || verdict.margin < best.verdict.margin {
                let (about, verdict) = if shorter { shown(start..end, true)? } else { (about, verdict) };
                best = Excerpt { samples: start..end, about, verdict };
            }
        }
        Some(best)
    }

    /// The stretches of time it speaks of, seen from the moment that is judged: its words for each, and how many
    /// milliseconds it begins before that moment and ends after it. Those inside others are left out.
    ///
    /// ```
    /// use omni_core::Law;
    ///
    /// let law = Law::parse("cpu > 80 for 10s -> cpu < 50 within 1m").unwrap();
    /// assert_eq!(law.spans(), [("for 10s".into(), 10_000, 0), ("within 1m".into(), 0, 60_000)]);
    /// ```
    #[must_use]
    pub fn spans(&self) -> Vec<(String, u64, u64)> {
        fn terms(term: &Term, out: &mut Vec<(String, u64, u64)>) {
            match term {
                Term::Number(_) | Term::Signal(_) => {}
                Term::Window(fold, _, span) => {
                    let word = match fold {
                        Fold::Mean => "avg",
                        Fold::Min => "min",
                        Fold::Max => "max",
                    };
                    out.push((format!("{word} of {}", Span(*span)), *span, 0));
                }
                Term::Binary(a, _, b) => {
                    terms(a, out);
                    terms(b, out);
                }
            }
        }
        fn collect(formula: &Formula, out: &mut Vec<(String, u64, u64)>) {
            match formula {
                Formula::Compare(a, _, b) => {
                    terms(a, out);
                    terms(b, out);
                }
                Formula::Not(a) => collect(a, out),
                Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => {
                    collect(a, out);
                    collect(b, out);
                }
                Formula::Timed(_, tense, span) => {
                    let past = matches!(tense, Tense::For | Tense::InLast);
                    let (before, after) = if past { (*span, 0) } else { (0, *span) };
                    out.push((format!("{} {}", tense.words(), Span(*span)), before, after));
                }
            }
        }
        let mut all = Vec::new();
        collect(&self.formula, &mut all);
        let mut out = Vec::new();
        for span in all {
            if !out.contains(&span) {
                out.push(span);
            }
        }
        out
    }

    /// The numbers that a reading, or its average, least or largest value, is held against.
    #[must_use]
    pub fn limits(&self) -> Vec<(usize, f64)> {
        fn reading(term: &Term) -> Option<usize> {
            match term {
                Term::Signal(i) => Some(*i),
                Term::Window(_, inner, _) => reading(inner),
                _ => None,
            }
        }
        fn collect(formula: &Formula, out: &mut Vec<(usize, f64)>) {
            match formula {
                Formula::Compare(a, _, b) => {
                    let pair = reading(a).zip(constant(b)).or_else(|| reading(b).zip(constant(a)));
                    let new = pair.filter(|pair| !out.contains(pair));
                    out.extend(new);
                }
                Formula::Not(a) | Formula::Timed(a, ..) => collect(a, out),
                Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => {
                    collect(a, out);
                    collect(b, out);
                }
            }
        }
        let mut out = Vec::new();
        collect(&self.formula, &mut out);
        out
    }

    /// Which of the [`signals`](Self::signals) it takes to show a break in `samples`: without any one of them there is
    /// none left. Of several such choices this is the one that does without the first ones.
    #[must_use]
    pub fn needed(&self, times: &[u64], values: &[f64]) -> Vec<bool> {
        let (width, judge) = (self.signals.len(), self.strict_monitor());
        let mut values = values.to_vec();
        let mut needed = vec![true; width];
        for (i, needed) in needed.iter_mut().enumerate() {
            let kept = values.clone();
            values.iter_mut().skip(i).step_by(width).for_each(|v| *v = f64::NAN);
            *needed = Past { times, values: &values, width }.breaks(&judge, 0..times.len(), false).is_empty();
            if *needed {
                values = kept;
            }
        }
        needed
    }

    /// Makes up readings that break this law, taken `pace` milliseconds apart, or further if it is about hours.
    /// `nature` says what is possible for each of the [`signals`](Self::signals).
    ///
    /// ```
    /// use omni_core::law::{Imagined, Law, Nature};
    ///
    /// let percent = Nature { low: 0.0, high: 100.0, whole: false, unit: 1.0 };
    /// let law = Law::parse("cpu > 80 for 2s -> cpu < 50 within 3s").unwrap();
    /// let Imagined::Broken(story) = law.imagine(&[percent], 1_000) else { panic!() };
    /// // Two seconds above 80, three more not below 50, and a sample that shows they are over.
    /// assert_eq!((story.pieces(0), story.about), (vec![(0, 7, 90.0)], 2));
    /// // And nothing breaks this one.
    /// let law = Law::parse("cpu > 100 -> mem < 20").unwrap();
    /// assert_eq!(law.imagine(&[percent; 2], 1_000), Imagined::Never(1_000));
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if there is not a `nature` for every signal.
    #[must_use]
    pub fn imagine(&self, nature: &[Nature], pace: u64) -> Imagined {
        assert_eq!(nature.len(), self.signals.len());
        let span = lookback(&self.formula) + reach(&self.formula);
        let (asked, pace) = (pace.max(1), pace.max(1));
        // Hours are told in steps of a minute or so, but none so long that it would be a silence.
        let pace = if span > MOST_STEPS * pace {
            pace.max(span.div_ceil(MOST_STEPS).next_multiple_of(1_000).min(LONGEST_STEP))
        } else {
            pace
        };
        let (back, ahead) = (steps_back(&self.formula, pace), steps_ahead(&self.formula, pace));
        let mut search = Search::new(nature, back + ahead + 1, pace);
        let demand = search.demand(Goal::Holds(&self.formula, false, back), NONE);
        let mut story = None;
        let found = search.run(demand, |samples, order| {
            story = self.tidy(samples, order, nature, pace);
            story.is_some()
        });
        match (found, story) {
            (_, Some(story)) => Imagined::Broken(story),
            // Between longer steps than those that were asked about there might be something.
            (Some(false), None) if search.exact && pace == asked => Imagined::Never(pace),
            _ => Imagined::Unknown,
        }
    }

    /// Takes everything out of a made up story that is not needed to break the law.
    fn tidy(&self, samples: &[Vec<f64>], order: &[usize], nature: &[Nature], pace: u64) -> Option<Story> {
        let mut samples = samples.to_vec();
        let judge = self.strict_monitor();
        let times: Vec<u64> = (0..samples.len() as u64).map(|i| i * pace).collect();
        let broken = |samples: &[Vec<f64>]| {
            let past = Past { times: &times, values: &samples.concat(), width: nature.len() };
            !past.breaks(&judge, 0..samples.len(), false).is_empty()
        };
        if !broken(&samples) {
            return None;
        }
        // What does not matter is not told. What does is told with as few changes as will do.
        for &signal in order {
            let mut attempt = samples.clone();
            attempt.iter_mut().for_each(|s| s[signal] = f64::NAN);
            if broken(&attempt) {
                samples = attempt;
                continue;
            }
            let mut i = 1;
            while i < samples.len() {
                let (before, after) = (samples[i - 1][signal], samples[i][signal]);
                if before.to_bits() != after.to_bits() {
                    let runs = |s: &Vec<f64>, value: f64| s[signal].to_bits() == value.to_bits();
                    let ends = i + samples[i..].iter().take_while(|s| runs(s, after)).count();
                    let begins = i - samples[..i].iter().rev().take_while(|s| runs(s, before)).count();
                    for (range, value) in [(i..ends, before), (begins..i, after)] {
                        let mut attempt = samples.clone();
                        attempt[range].iter_mut().for_each(|s| s[signal] = value);
                        if broken(&attempt) {
                            // It may go together with the one before now.
                            (samples, i) = (attempt, 0);
                            break;
                        }
                    }
                }
                i += 1;
            }
        }
        let excerpt = self.excerpt(&times, &samples.concat())?;
        let mut story = Story {
            pace,
            samples: samples[excerpt.samples.clone()].to_vec(),
            about: excerpt.about - excerpt.samples.start,
            verdict: excerpt.verdict,
        };
        // What lies on a limit, or next to it, breaks the law as well as what goes well beyond, but is harder to see.
        for (signal, limit) in self.limits() {
            let near = |v: f64| crate::math::abs(v - limit) <= crate::math::abs(limit) * 0.1;
            let Nature { low, high, .. } = nature[signal];
            for range in [
                Between { low: limit, high, open: [true, high.is_infinite()] },
                Between { low, high: limit, open: [low.is_infinite(), true] },
            ] {
                if range.is_empty(nature[signal].whole) || !story.samples.iter().any(|s| near(s[signal])) {
                    continue;
                }
                let value = range.pick(&nature[signal]);
                let mut attempt = story.samples.clone();
                attempt.iter_mut().filter(|s| near(s[signal])).for_each(|s| s[signal] = value);
                let past = Past { times: &times, values: &attempt.concat(), width: nature.len() };
                let found = past.breaks(&judge, 0..attempt.len(), true);
                if let Some(found) = found.iter().find(|j| j.index as usize == story.about) {
                    (story.samples, story.verdict) = (attempt, found.verdict);
                }
            }
        }
        Some(story)
    }
}

/// Where a stretch ends at the earliest that shows `after` milliseconds after sample `b` to be over.
fn ends(times: &[u64], b: usize, after: u64) -> usize {
    if after == 0 { b + 1 } else { times.partition_point(|t| *t <= times[b] + after) + 1 }
}

/// How much time before and after a moment has to be seen, at the very least, to know that a formula does not hold
/// there, or that it does if it is not `wanted`.
fn least(formula: &Formula, wanted: bool) -> [u64; 2] {
    let pair = |a: [u64; 2], b: [u64; 2], pick: fn(u64, u64) -> u64| [pick(a[0], b[0]), pick(a[1], b[1])];
    match formula {
        Formula::Compare(a, _, b) => [memory(a).max(memory(b)), 0],
        Formula::Not(a) => least(a, !wanted),
        Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => {
            let left = matches!(formula, Formula::Implies(..)) != wanted;
            let one_is_enough = matches!(formula, Formula::And(..)) == wanted;
            pair(least(a, left), least(b, wanted), if one_is_enough { u64::min } else { u64::max })
        }
        Formula::Timed(a, tense, span) => {
            let [before, after] = least(a, wanted);
            let one_is_enough = matches!(tense, Tense::For | Tense::ForNext) == wanted;
            match (one_is_enough, matches!(tense, Tense::For | Tense::InLast)) {
                // The one may lie as far away as the span allows, where less of what surrounds it is needed.
                (true, true) => [before, after.saturating_sub(*span)],
                (true, false) => [before.saturating_sub(*span), after],
                // All of the span has to be seen, but the only sample in it may be the moment itself.
                (false, true) => [before.max(*span), after],
                (false, false) => [before, after.max(*span)],
            }
        }
    }
}

/// Most samples in a made up story, but for a few that make up for rounding, and unless [`LONGEST_STEP`] asks for more.
const MOST_STEPS: u64 = 240;
/// Longest step between two of them, in milliseconds.
const LONGEST_STEP: u64 = 300_000;
/// Most demands that are looked at for one story.
const PATIENCE: usize = 300_000;

/// How far back a formula looks, in milliseconds.
fn lookback(formula: &Formula) -> u64 {
    match formula {
        Formula::Compare(a, _, b) => memory(a).max(memory(b)),
        Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => lookback(a).max(lookback(b)),
        Formula::Timed(a, Tense::For | Tense::InLast, span) => lookback(a) + span,
        Formula::Timed(a, ..) | Formula::Not(a) => lookback(a),
    }
}

/// The same in samples: as many as it takes to see each span as a whole.
fn steps_back(formula: &Formula, pace: u64) -> usize {
    fn term(t: &Term, pace: u64) -> usize {
        match t {
            Term::Number(_) | Term::Signal(_) => 0,
            Term::Binary(a, _, b) => term(a, pace).max(term(b, pace)),
            Term::Window(_, inner, span) => term(inner, pace) + span.div_ceil(pace) as usize,
        }
    }
    match formula {
        Formula::Compare(a, _, b) => term(a, pace).max(term(b, pace)),
        Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => steps_back(a, pace).max(steps_back(b, pace)),
        Formula::Timed(a, Tense::For | Tense::InLast, span) => steps_back(a, pace) + span.div_ceil(pace) as usize,
        Formula::Timed(a, ..) | Formula::Not(a) => steps_back(a, pace),
    }
}

/// How many samples ahead it looks, and one more for each span that shows it to be over.
fn steps_ahead(formula: &Formula, pace: u64) -> usize {
    match formula {
        Formula::Compare(..) => 0,
        Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => {
            steps_ahead(a, pace).max(steps_ahead(b, pace))
        }
        Formula::Timed(a, Tense::Within | Tense::ForNext, span) => steps_ahead(a, pace) + (span / pace) as usize + 1,
        Formula::Timed(a, ..) | Formula::Not(a) => steps_ahead(a, pace),
    }
}

/// Values from one to another. An end that is `open` does not belong to it.
#[derive(Clone, Copy, Debug)]
struct Between {
    low: f64,
    high: f64,
    open: [bool; 2],
}

impl Between {
    const ANY: Self = Self { low: f64::NEG_INFINITY, high: f64::INFINITY, open: [true; 2] };

    fn has(&self, x: f64) -> bool {
        (x > self.low || x == self.low && !self.open[0]) && (x < self.high || x == self.high && !self.open[1])
    }

    fn and(self, other: Self) -> Self {
        let low = if other.low > self.low || other.low == self.low && other.open[0] { other } else { self };
        let high = if other.high < self.high || other.high == self.high && other.open[1] { other } else { self };
        Self { low: low.low, high: high.high, open: [low.open[0], high.open[1]] }
    }

    fn turned(self) -> Self {
        Self { low: -self.high, high: -self.low, open: [self.open[1], self.open[0]] }
    }

    fn plus(self, by: f64) -> Self {
        Self { low: self.low + by, high: self.high + by, ..self }
    }

    fn times(self, by: f64) -> Self {
        let all = if by < 0.0 { self.turned() } else { self };
        Self { low: all.low * by.abs(), high: all.high * by.abs(), ..all }
    }

    fn is_empty(&self, whole: bool) -> bool {
        self.low > self.high
            || self.low == self.high && (self.open[0] || self.open[1])
            // The first whole number that is not too small.
            || whole && self.low.is_finite() && !self.has(self.first_whole())
    }

    fn first_whole(&self) -> f64 {
        let up = crate::math::floor(self.low);
        if self.has(up) { up } else { up + 1.0 }
    }

    /// The value in it that is easiest to tell from what lies outside, as a round number.
    fn pick(&self, nature: &Nature) -> f64 {
        let middle = match (self.low.is_finite(), self.high.is_finite()) {
            (true, true) => self.low.midpoint(self.high),
            (true, false) if self.low > 0.0 => self.low * 1.25,
            (false, true) if self.high < 0.0 => self.high * 1.25,
            (true, false) => self.low + nature.unit,
            (false, true) => self.high - nature.unit,
            (false, false) => 0.0,
        };
        let mut step = nature.unit;
        while step * 10.0 <= crate::math::abs(middle) {
            step *= 10.0;
        }
        for _ in 0..8 {
            let round = crate::math::floor(middle / step + 0.5) * step;
            if self.has(round) && (!nature.whole || round == crate::math::floor(round)) {
                return round;
            }
            step /= 10.0;
        }
        if nature.whole { self.first_whole() } else { middle }
    }
}

/// Something that has to be so at a sample.
#[derive(Clone, Copy)]
enum Goal<'a> {
    /// A formula holds, or does not.
    Holds(&'a Formula, bool, usize),
    /// The same at every one of these samples.
    Always(&'a Formula, bool, usize, usize),
    /// A term lies between two values.
    Lies(&'a Term, Between, usize),
    /// The same at every one of these samples.
    Stays(&'a Term, Between, usize, usize),
    /// One term minus the other does.
    Apart(&'a Term, &'a Term, Between, usize),
}

/// The end of a chain of goals.
const NONE: usize = usize::MAX;

/// The ways to go on from some state.
struct Fork {
    ways: Vec<usize>,
    changes: usize,
}

/// A search with a way back.
struct Search<'a> {
    nature: &'a [Nature],
    pace: u64,
    steps: usize,
    /// What each reading may be at each sample, one reading after the other.
    cells: Vec<Between>,
    /// What cells were before they were narrowed.
    changes: Vec<(usize, Between)>,
    /// Goals, each with the one to go on with after it.
    goals: Vec<(Goal<'a>, usize)>,
    /// Whether every way there is was tried.
    exact: bool,
}

impl<'a> Search<'a> {
    fn new(nature: &'a [Nature], steps: usize, pace: u64) -> Self {
        let all = nature.iter().flat_map(|n| {
            let open = [n.low.is_infinite(), n.high.is_infinite()];
            core::iter::repeat_n(Between { low: n.low, high: n.high, open }, steps)
        });
        Self { nature, pace, steps, cells: all.collect(), changes: Vec::new(), goals: Vec::new(), exact: true }
    }

    fn demand(&mut self, goal: Goal<'a>, then: usize) -> usize {
        self.goals.push((goal, then));
        self.goals.len() - 1
    }

    /// Whether all that is demanded can be, and `good` has nothing to say against it. `None` if that takes too long to
    /// find out.
    fn run(&mut self, demand: usize, mut good: impl FnMut(&[Vec<f64>], &[usize]) -> bool) -> Option<bool> {
        let (mut now, mut forks) = (demand, Vec::<Fork>::new());
        let mut patience = PATIENCE;
        while patience > 0 {
            patience -= 1;
            let mut ways = if now == NONE {
                if good(&self.tell(), &self.by_need()) {
                    return Some(true);
                }
                // A demand was taken too lightly. To find that out is a lot of work.
                patience = patience.saturating_sub(PATIENCE / 30);
                self.exact = false;
                Vec::new()
            } else {
                let (goal, then) = self.goals[now];
                self.ways(goal, then)
            };
            // The one to be tried first is the last.
            ways.reverse();
            loop {
                if let Some(way) = ways.pop() {
                    if !ways.is_empty() {
                        forks.push(Fork { ways, changes: self.changes.len() });
                    }
                    now = way;
                    break;
                }
                let Some(fork) = forks.pop() else { return Some(false) };
                for (cell, before) in self.changes.drain(fork.changes..).rev() {
                    self.cells[cell] = before;
                }
                ways = fork.ways;
            }
        }
        None
    }

    /// What can be demanded instead of `goal`, any one of which will do; nothing if it cannot be.
    fn ways(&mut self, goal: Goal<'a>, then: usize) -> Vec<usize> {
        match goal {
            Goal::Holds(formula, wanted, at) => self.holds(formula, wanted, at, then),
            Goal::Always(formula, wanted, from, to) => {
                let rest =
                    if from < to { self.demand(Goal::Always(formula, wanted, from + 1, to), then) } else { then };
                vec![self.demand(Goal::Holds(formula, wanted, from), rest)]
            }
            Goal::Stays(term, range, from, to) => {
                let rest = if from < to { self.demand(Goal::Stays(term, range, from + 1, to), then) } else { then };
                vec![self.demand(Goal::Lies(term, range, from), rest)]
            }
            Goal::Lies(term, range, at) => self.lies(term, range, at, then),
            Goal::Apart(a, b, range, at) => {
                self.exact = false;
                let mut ways = Vec::new();
                for v in self.some_values(b, at) {
                    let rest = self.demand(Goal::Lies(a, range.plus(v), at), then);
                    let exactly = Between { low: v, high: v, open: [false; 2] };
                    ways.push(self.demand(Goal::Lies(b, exactly, at), rest));
                }
                ways
            }
        }
    }

    fn holds(&mut self, formula: &'a Formula, wanted: bool, at: usize, then: usize) -> Vec<usize> {
        match formula {
            Formula::Not(a) => vec![self.demand(Goal::Holds(a, !wanted, at), then)],
            Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => {
                // `a -> b` is `not a or b`.
                let left = matches!(formula, Formula::Implies(..)) != wanted;
                let both = matches!(formula, Formula::And(..)) == wanted;
                if both {
                    let rest = self.demand(Goal::Holds(b, wanted, at), then);
                    vec![self.demand(Goal::Holds(a, left, at), rest)]
                } else {
                    // The one that takes less time is tried first.
                    let time = |formula, wanted: bool| least(formula, !wanted).iter().sum::<u64>();
                    let a_first = time(a, left) <= time(b, wanted);
                    let ways =
                        [self.demand(Goal::Holds(a, left, at), then), self.demand(Goal::Holds(b, wanted, at), then)];
                    if a_first { ways.into() } else { ways.into_iter().rev().collect() }
                }
            }
            Formula::Timed(a, tense, span) => {
                let span = (span / self.pace) as usize;
                let past = matches!(tense, Tense::For | Tense::InLast);
                let (from, to) = if past { (at.saturating_sub(span), at) } else { (at, at + span) };
                let throughout = matches!(tense, Tense::For | Tense::ForNext) == wanted;
                if throughout {
                    vec![self.demand(Goal::Always(a, wanted, from, to), then)]
                } else {
                    // Now, or as far away as it gets, or some time between.
                    let far = if past { from } else { to };
                    let rest = (from..=to).filter(|t| *t != at && *t != far);
                    let times: Vec<usize> = [at].into_iter().chain((far != at).then_some(far)).chain(rest).collect();
                    times.into_iter().map(|t| self.demand(Goal::Holds(a, wanted, t), then)).collect()
                }
            }
            Formula::Compare(a, relation, b) => {
                let relation = if wanted { *relation } else { relation.negated() };
                let strict = matches!(relation, Relation::Less | Relation::More);
                let above = |v: f64| Between { low: v, open: [strict, true], ..Between::ANY };
                let below = |v: f64| Between { high: v, open: [true, strict], ..Between::ANY };
                let more = matches!(relation, Relation::More | Relation::AtLeast);
                let goal = match (constant(a), constant(b)) {
                    (_, Some(b)) => Goal::Lies(a, if more { above(b) } else { below(b) }, at),
                    (Some(a), None) => Goal::Lies(b, if more { below(a) } else { above(a) }, at),
                    (None, None) => Goal::Apart(a, b, if more { above(0.0) } else { below(0.0) }, at),
                };
                vec![self.demand(goal, then)]
            }
        }
    }

    fn lies(&mut self, term: &'a Term, range: Between, at: usize, then: usize) -> Vec<usize> {
        if range.low.is_nan() || range.high.is_nan() {
            return Vec::new();
        }
        match term {
            Term::Number(n) => {
                if range.has(n.value()) {
                    vec![then]
                } else {
                    Vec::new()
                }
            }
            Term::Signal(i) => {
                let cell = i * self.steps + at;
                let left = self.cells[cell].and(range);
                if left.is_empty(self.nature[*i].whole) {
                    return Vec::new();
                }
                self.changes.push((cell, core::mem::replace(&mut self.cells[cell], left)));
                vec![then]
            }
            Term::Window(fold, inner, span) => {
                let from = at.saturating_sub((span / self.pace) as usize);
                let [low, high] = [
                    Between { low: range.low, open: [range.open[0], true], ..Between::ANY },
                    Between { high: range.high, open: [true, range.open[1]], ..Between::ANY },
                ];
                // One of them reaches this far and none goes further. A mean does what all do, if need be all but one.
                let (one, all) = match fold {
                    Fold::Max => (low, high),
                    Fold::Min => (high, low),
                    Fold::Mean => {
                        self.exact &= from == at;
                        let mut ways = vec![self.demand(Goal::Stays(inner, range, from, at), then)];
                        if from < at {
                            ways.push(self.demand(Goal::Stays(inner, range, from, at - 1), then));
                            ways.push(self.demand(Goal::Stays(inner, range, from + 1, at), then));
                        }
                        return ways;
                    }
                };
                let then = if all.low.is_finite() || all.high.is_finite() {
                    self.demand(Goal::Stays(inner, all, from, at), then)
                } else {
                    then
                };
                if one.low.is_infinite() && one.high.is_infinite() {
                    return vec![then];
                }
                (from..=at).rev().map(|t| self.demand(Goal::Lies(inner, one, t), then)).collect()
            }
            Term::Binary(a, op, b) => {
                let goal = match (op, constant(a), constant(b)) {
                    (_, Some(_), Some(_)) => {
                        return if constant(term).is_some_and(|v| range.has(v)) { vec![then] } else { Vec::new() };
                    }
                    (Operator::Plus, None, Some(c)) => Goal::Lies(a, range.plus(-c), at),
                    (Operator::Plus, Some(c), None) => Goal::Lies(b, range.plus(-c), at),
                    (Operator::Minus, None, Some(c)) => Goal::Lies(a, range.plus(c), at),
                    (Operator::Minus, Some(c), None) => Goal::Lies(b, range.turned().plus(c), at),
                    (Operator::Times, None, Some(c)) if c != 0.0 => Goal::Lies(a, range.times(1.0 / c), at),
                    (Operator::Times, Some(c), None) if c != 0.0 => Goal::Lies(b, range.times(1.0 / c), at),
                    (Operator::Over, None, Some(c)) if c != 0.0 => Goal::Lies(a, range.times(c), at),
                    (Operator::Minus, None, None) => Goal::Apart(a, b, range, at),
                    _ => return self.by_parts(a, *op, b, range, at, then),
                };
                vec![self.demand(goal, then)]
            }
        }
    }

    /// Two readings that are worked into one another: one of them gets a value, and the other has to fit.
    fn by_parts(
        &mut self,
        a: &'a Term,
        op: Operator,
        b: &'a Term,
        range: Between,
        at: usize,
        then: usize,
    ) -> Vec<usize> {
        self.exact = false;
        let mut ways = Vec::new();
        for v in self.some_values(b, at) {
            let wanted = match op {
                Operator::Plus => range.plus(-v),
                Operator::Minus => range.plus(v),
                Operator::Times if v != 0.0 => range.times(1.0 / v),
                Operator::Over if v != 0.0 => range.times(v),
                _ => continue,
            };
            let rest = self.demand(Goal::Lies(a, wanted, at), then);
            let exactly = Between { low: v, high: v, open: [false; 2] };
            ways.push(self.demand(Goal::Lies(b, exactly, at), rest));
        }
        ways
    }

    /// Values that a term may have: with all its readings in the middle of what they may be, with all of them low, and
    /// with all of them high.
    fn some_values(&self, term: &Term, at: usize) -> Vec<f64> {
        fn value(term: &Term, of: &dyn Fn(usize) -> f64) -> f64 {
            match term {
                Term::Number(n) => n.value(),
                Term::Signal(i) => of(*i),
                Term::Window(_, inner, _) => value(inner, of),
                Term::Binary(a, op, b) => op.apply(value(a, of), value(b, of)),
            }
        }
        let middle = |i: usize| self.cells[i * self.steps + at].pick(&self.nature[i]);
        let end = |i: usize, high: bool| {
            let (cell, middle) = (self.cells[i * self.steps + at], middle(i));
            let (end, half) = if high {
                (cell.high, Between { low: middle, open: [false, cell.open[1]], ..cell })
            } else {
                (cell.low, Between { high: middle, open: [cell.open[0], false], ..cell })
            };
            if cell.has(end) { end } else { half.pick(&self.nature[i]) }
        };
        let values = [value(term, &middle), value(term, &|i| end(i, false)), value(term, &|i| end(i, true))];
        values.into_iter().filter(|v| v.is_finite()).collect()
    }

    /// The readings, those of which nothing was demanded first.
    fn by_need(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.nature.len()).collect();
        order.sort_by_key(|i| self.changes.iter().filter(|(cell, _)| cell / self.steps == *i).count());
        order
    }

    /// Values for all readings, with as few changes as their ranges allow.
    fn tell(&self) -> Vec<Vec<f64>> {
        let mut samples = vec![vec![0.0; self.nature.len()]; self.steps];
        for (i, nature) in self.nature.iter().enumerate() {
            let cells = &self.cells[i * self.steps..][..self.steps];
            let mut from = 0;
            while from < self.steps {
                let (mut range, mut to) = (cells[from], from + 1);
                while to < self.steps && !range.and(cells[to]).is_empty(nature.whole) {
                    range = range.and(cells[to]);
                    to += 1;
                }
                let value = range.pick(nature);
                samples[from..to].iter_mut().for_each(|s| s[i] = value);
                from = to;
            }
        }
        samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const PERCENT: Nature = Nature { low: 0.0, high: 100.0, whole: false, unit: 1.0 };

    /// Laws about two readings, with all there is in the language.
    fn a_law() -> impl Strategy<Value = String> {
        let number = prop::sample::select(vec!["20", "50", "50", "80"]);
        let relation = prop::sample::select(vec!["<", "<=", ">", ">="]);
        let span = prop::sample::select(vec!["1s", "2s", "2500ms", "5s"]);
        let term = prop_oneof![
            6 => prop::sample::select(vec!["a", "b"]).prop_map(String::from),
            1 => (prop::sample::select(vec!["avg", "min", "max"]), span.clone()).prop_map(|(f, s)| format!("{f}(a, {s})")),
            1 => Just("a + b".into()),
            1 => Just("a - b * 0.5".into()),
        ];
        let leaf = (term, relation, number).prop_map(|(t, r, n)| format!("{t} {r} {n}"));
        leaf.prop_recursive(3, 8, 2, move |inner| {
            let tense = prop::sample::select(vec!["for", "in last", "within", "for next"]);
            prop_oneof![
                (inner.clone(), prop::sample::select(vec!["and", "or", "->"]), inner.clone())
                    .prop_map(|(a, op, b)| format!("(({a}) {op} ({b}))")),
                (inner.clone(), tense, span.clone()).prop_map(|(a, t, s)| format!("(({a}) {t} {s})")),
                inner.prop_map(|a| format!("(not ({a}))")),
            ]
        })
    }

    fn a_past() -> impl Strategy<Value = (Vec<u64>, Vec<f64>)> {
        let step = prop_oneof![12 => 900u64..1_100, 1 => 10_000u64..11_000];
        let value = prop::sample::select(vec![10.0, 20.0, 40.0, 50.0, 60.0, 80.0, 90.0, f64::NAN]);
        prop::collection::vec((step, value.clone(), value, 1usize..4), 1..12).prop_map(|parts| {
            let (mut time, mut times, mut values) = (0, Vec::new(), Vec::new());
            for (step, a, b, count) in parts {
                for _ in 0..count {
                    time += step;
                    times.push(time);
                    values.extend([a, b]);
                }
            }
            (times, values)
        })
    }

    /// A law about some of the readings `a` and `b`, and those of them it needs.
    fn law_and(text: &str, both: &[f64]) -> (Law, Vec<f64>) {
        let law = Law::parse(text).unwrap();
        let place = |signal: &String| usize::from(signal == "b");
        let values = both.chunks(2).flat_map(|pair| law.signals.iter().map(|s| pair[place(s)])).collect();
        (law, values)
    }

    fn made_up(text: &str) -> Imagined {
        let law = Law::parse(text).unwrap();
        law.imagine(&vec![PERCENT; law.signals.len()], 1_000)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]

        /// Every stretch there is was tried by hand: none is shorter, and of the same length none is worse.
        #[test]
        fn no_stretch_is_shorter(text in a_law(), (times, values) in a_past()) {
            let (law, values) = law_and(&text, &values);
            let past = Past { times: &times, values: &values, width: law.signals.len() };
            let judge = law.strict_monitor();
            let whole: Vec<u64> = past.breaks(&judge, 0..times.len(), true).iter().map(|j| j.index).collect();
            let [before, after] = least(&law.formula, true);
            let mut best: Option<(usize, f64)> = None;
            let mut pace = Pace::default();
            let silent: Vec<bool> = times.iter().map(|time| pace.step(*time)).collect();
            for from in 0..times.len() {
                for to in from + 1..=times.len() {
                    if silent[from + 1..to].contains(&true) {
                        break;
                    }
                    for j in past.breaks(&judge, from..to, true) {
                        // What is skipped because it cannot show a break never shows one.
                        let at = from + j.index as usize;
                        prop_assert!(times[at] >= times[from] + before && to >= ends(&times, at, after), "{text}");
                        let new = (to - from, j.verdict.margin);
                        if whole.contains(&(from as u64 + j.index)) && best.is_none_or(|b| new.0 < b.0 || new.0 == b.0 && new.1 < b.1) {
                            best = Some(new);
                        }
                    }
                }
            }
            let found = law.excerpt(&times, &values);
            prop_assert_eq!(found.as_ref().map(|e| e.samples.len()), best.map(|b| b.0));
            if let (Some(found), Some(best)) = (found, best) {
                prop_assert!(found.verdict.margin <= best.1 && found.samples.contains(&found.about));
                // An ordinary judge who sees nothing else says the same.
                let seen = past.breaks(&law.monitor(), found.samples.clone(), true);
                prop_assert!(seen.iter().any(|j| found.samples.start + j.index as usize == found.about));
            }
        }

        /// What a stretch shows without a silence in it was so in the whole.
        #[test]
        fn a_part_shows_nothing_that_the_whole_denies(text in a_law(), (times, values) in a_past(), cut in any::<(prop::sample::Index, prop::sample::Index)>()) {
            let (law, values) = law_and(&text, &values);
            let past = Past { times: &times, values: &values, width: law.signals.len() };
            let (a, b) = (cut.0.index(times.len()), cut.1.index(times.len()));
            let part = Range { start: a.min(b), end: a.max(b) + 1 };
            if times.windows(2).any(|t| t[1] - t[0] >= 5_000) {
                return Ok(());
            }
            let judge = law.strict_monitor();
            let whole: Vec<u64> = past.breaks(&judge, 0..times.len(), true).iter().map(|j| j.index).collect();
            for j in past.breaks(&judge, part.clone(), true) {
                prop_assert!(whole.contains(&(part.start as u64 + j.index)), "{text} at {} in {part:?}", j.index);
            }
        }

        /// If it is said that nothing can break a law, then nothing that anybody comes up with does.
        #[test]
        fn what_cannot_be_broken_is_not(text in a_law(), values in prop::collection::vec(prop::sample::select(vec![0.0, 20.0, 20.5, 50.0, 50.5, 79.0, 80.0, 81.0, 100.0]), 60)) {
            let (law, values) = law_and(&text, &values);
            match made_up(&text) {
                Imagined::Never(pace) => {
                    let times: Vec<u64> = (0..30).map(|i| i * pace).collect();
                    let past = Past { times: &times, values: &values, width: law.signals.len() };
                    prop_assert!(past.breaks(&law.strict_monitor(), 0..30, true).is_empty(), "{text}");
                }
                Imagined::Broken(story) => {
                    let mut out = Vec::new();
                    let mut judge = law.monitor();
                    for (i, sample) in story.samples.iter().enumerate() {
                        prop_assert!(sample.iter().all(|v| v.is_nan() || (0.0..=100.0).contains(v)));
                        judge.push(i as u64 * story.pace, sample, &mut out);
                    }
                    out.extend(judge.pending().into_iter().map(|(best, _)| best));
                    prop_assert!(!out[story.about].verdict.holds, "{text}");
                }
                Imagined::Unknown => {}
            }
        }
    }

    #[test]
    fn the_shortest_stretch_is_that_of_the_break_that_was_asked_about() {
        let law = Law::parse("a > 80 -> a < 50 within 2s").unwrap();
        let times: Vec<u64> = (0..20).map(|i| i * 1_000).collect();
        let values: Vec<f64> = (0..20)
            .map(|i| {
                if i < 8 {
                    99.0
                } else if i > 10 {
                    90.0
                } else {
                    5.0
                }
            })
            .collect();
        assert_eq!(law.excerpt(&times, &values).unwrap().samples, 0..4);
        let later = law.excerpt_about(&times, &values, 10..20).unwrap();
        assert_eq!((later.samples, later.about), (11..15, 11));
        assert_eq!(law.excerpt_about(&times, &values, 8..11), None);
        // Of samples a little more than a second apart, a span of a second holds one.
        let law = Law::parse("(a < 50 within 1s) within 1s").unwrap();
        assert_eq!(least(&law.formula, true), [0, 1_000]);
        assert_eq!(law.excerpt(&[0, 500, 1_000, 1_500, 2_000, 2_500, 3_501, 4_502], &[90.0; 8]).unwrap().samples, 5..7);
    }

    #[test]
    fn it_admits_what_it_does_not_know() {
        // This can be broken, by calm that ends with a leap, but that is not found.
        assert_eq!(made_up("avg(a, 2500ms) > 20 or a <= 50"), Imagined::Unknown);
        // Numbers may stand on either side.
        for text in ["100 - a > 30", "30 < 100 - a", "2 * a < 60", "a / 2 < 30", "0 - a > 0 - 60", "10 + a < 70"] {
            let Imagined::Broken(story) = made_up(text) else { panic!("{text}") };
            assert!(story.samples[0][0] >= 60.0, "{text}: {story:?}");
        }
        assert_eq!(made_up("100 - a >= 0 and a * 2 <= 200"), Imagined::Never(1_000));
        // Looked at every 15 seconds nothing breaks this one. Every second something does.
        assert!(!matches!(made_up("a > 80 -> a > 80 for 10s and b < 101 for 1h"), Imagined::Never(_)));
    }

    #[test]
    fn a_story_takes_the_shorter_way_and_no_step_is_a_silence() {
        let samples = |text: &str| {
            let Imagined::Broken(story) = made_up(text) else { panic!("{text}") };
            story.samples.len()
        };
        for text in ["b < 50 and avg(a, 1m) < 50", "avg(a, 1m) < 50 and b < 50", "(a < 50 within 10m) and b < 90"] {
            assert_eq!(samples(text), 1, "{text}");
        }
        assert_eq!(samples("(a < 50 within 1h) or b < 90"), 242);
        // A day in steps of five minutes.
        assert_eq!(samples("a < 50 within 24h"), 290);
    }

    /// How many laws made at random find their story. With `--nocapture` it says so.
    #[test]
    fn most_laws_that_can_be_broken_get_a_story() {
        use proptest::strategy::ValueTree;
        use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
        extern crate std;
        let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &[7; 32]);
        let mut runner = TestRunner::new_with_rng(Config::default(), rng);
        let (mut told, mut never, mut unknown) = (0, 0, Vec::new());
        for _ in 0..2_000 {
            let text = a_law().new_tree(&mut runner).unwrap().current();
            match made_up(&text) {
                Imagined::Broken(_) => told += 1,
                Imagined::Never(_) => never += 1,
                Imagined::Unknown => unknown.push(text),
            }
        }
        // Where nothing was found, could there have been something?
        let mut rng = crate::Pcg32::new(1, 1);
        let missed = unknown.iter().filter(|text| {
            let (law, times) = (Law::parse(text).unwrap(), (0..30).map(|i| i * 1_000).collect::<Vec<u64>>());
            let judge = law.strict_monitor();
            (0..400).any(|_| {
                let mut last = [0.0; 2];
                let mut values = Vec::new();
                for _ in 0..30 {
                    last = last.map(|v| if rng.next_f64() < 0.4 { (rng.next_f64() * 101.0) as u64 as f64 } else { v });
                    values.extend(last);
                }
                !Past { times: &times, values: &values, width: law.signals.len() }
                    .breaks(&judge, 0..30, false)
                    .is_empty()
            })
        });
        let missed: Vec<&String> = missed.collect();
        std::println!("missed {}: {missed:?}", missed.len());
        std::println!("{told} told, {never} cannot be broken, {} unknown", unknown.len());
        unknown.iter().take(12).for_each(|text| std::println!("  {text}"));
        assert!(told > 1_800 && never > 20 && missed.len() <= 5);
    }
}
