//! Laws with a blank: `cpu > 80 -> cpu < 50 within ?`, to be filled in by the past.
//!
//! A blank may stand for one side of a comparison or for a time span. There the law can only get easier to keep as
//! the value grows, or only harder, whatever surrounds it: a comparison is monotone in its sides, a time word in its
//! span, and every connective in its parts, turned around once by each `not` and left of each `->`. So the values
//! that a past would have kept are all those on one side of one value, and [`Blank::tightest`] finds that one by
//! halving, with a monitor as the judge. This is the parametric temporal logic of Asarin, Donzé, Maler and Nickovic
//! (2011), with a single parameter.

use super::{Formula, Law, LawError, Parser, Quantity, Span, Tense, Term, Unit, fail};
use alloc::format;
use alloc::string::{String, ToString};
use core::ops::ControlFlow;

/// What stands in a formula where the text has a `?`. Nothing else is not a number.
pub(super) const NOTHING: Quantity = Quantity { number: f64::NAN, unit: Unit::One };

/// A law of which one value is not known yet.
///
/// ```
/// use omni_core::law::{Blank, Fit, Scale};
///
/// let blank = Blank::parse("cpu < ?").unwrap();
/// let past = [12.0, 81.26, 40.0];
/// // Three digits, and no lower than the past allows.
/// let fit = blank.tightest(Scale::Plain, |law| {
///     let (mut monitor, mut out) = (law.monitor(), Vec::new());
///     past.iter().enumerate().for_each(|(t, cpu)| monitor.push(t as u64 * 1_000, &[*cpu], &mut out));
///     out.iter().all(|j| j.verdict.holds)
/// });
/// let Fit::Found(law) = fit else { panic!() };
/// assert_eq!(law.text(), "cpu < 81.3");
/// ```
#[derive(Clone, Debug)]
pub struct Blank {
    before: String,
    after: String,
    signals: alloc::vec::Vec<String>,
    /// What a value is held against. `None`: it is a time span.
    beside: Option<Term>,
    /// The higher the value, the easier the law.
    rising: bool,
}

/// What kind of value fills a blank, and so between which values there is a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// Numbers of three digits, from 0.001 to 999 billion, zero, and the same below it.
    Plain,
    /// Amounts of memory of three digits, from 1 KiB, zero, and the same below it.
    Bytes,
    /// The same per second.
    Rate,
    /// Tenths of a second, seconds from ten on, and minutes from ten minutes on, up to a day.
    Time,
}

/// Where the values of a mirrored scale of `n` steps above zero lie, and what the one at `i` is.
const DECADES: u32 = 15;
const BYTE_STEPS: u32 = 900 + 900 + 924;
const BYTE_UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];

impl Scale {
    /// How many values it has.
    #[must_use]
    pub const fn len(self) -> u32 {
        match self {
            Self::Plain => 2 * 900 * DECADES + 1,
            Self::Bytes | Self::Rate => 2 * BYTE_STEPS * BYTE_UNITS.len() as u32 + 1,
            Self::Time => 100 + 590 + 1_430,
        }
    }

    /// It is never empty.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        false
    }

    /// The value at `i`: a plain number, bytes or milliseconds.
    #[must_use]
    pub fn value(self, i: u32) -> f64 {
        let text = self.write(i);
        let law =
            Law::parse(&if matches!(self, Self::Time) { format!("a < 1 for {text}") } else { format!("a < {text}") });
        match law.map(|law| law.formula) {
            Ok(Formula::Compare(_, _, Term::Number(n))) => n.value(),
            Ok(Formula::Timed(_, _, ms)) => ms as f64,
            _ => f64::NAN,
        }
    }

    /// The nearest value of only two digits that is no smaller than `value`, or no larger if not `up`; time spans go
    /// by whole seconds from the first on. The first or the last one if there is none. As a number, and as it is written.
    #[must_use]
    pub fn round(self, value: f64, up: bool) -> (f64, String) {
        let (mut low, mut high) = (0, self.len() - 1);
        // The first that is `value` or more.
        while low < high {
            let middle = low.midpoint(high);
            if self.value(middle) < value { low = middle + 1 } else { high = middle }
        }
        if !up && self.value(low) > value {
            low = low.saturating_sub(1);
        }
        let zero = self.len() / 2;
        let steps = if matches!(self, Self::Plain) { 900 } else { BYTE_STEPS };
        let round = |i: &u32| {
            if matches!(self, Self::Time) {
                // Whole seconds, once there are some.
                *i < 9 || *i >= 100 || (i + 1) % 10 == 0
            } else {
                *i == zero || (i.abs_diff(zero) - 1) % steps % 10 == 0
            }
        };
        let found = if up { (low..self.len()).find(round) } else { (0..=low).rev().find(round) };
        let found = found.unwrap_or(low);
        (self.value(found), self.write(found))
    }

    /// The value at `i`, in ascending order, as it is written in a law.
    #[must_use]
    pub fn write(self, i: u32) -> String {
        if matches!(self, Self::Time) {
            let ms = match u64::from(i) {
                i @ 0..100 => (i + 1) * 100,
                i @ 100..690 => (i - 100 + 11) * 1_000,
                i => (i - 690 + 11) * 60_000,
            };
            return Span(ms).to_string();
        }
        let zero = self.len() / 2;
        let sign = if i < zero { "-" } else { "" };
        let Some(step) = i.abs_diff(zero).checked_sub(1) else { return "0".to_string() };
        if matches!(self, Self::Plain) {
            return format!("{sign}{}", decimal(100 + step % 900, (step / 900) as i32 - 5));
        }
        let number = match step % BYTE_STEPS {
            s @ 0..900 => decimal(100 + s, -2),
            s @ 900..1_800 => decimal(100 + s - 900, -1),
            s => decimal(100 + s - 1_800, 0),
        };
        let per = if matches!(self, Self::Rate) { "/s" } else { "" };
        format!("{sign}{number}{}{per}", BYTE_UNITS[(step / BYTE_STEPS) as usize])
    }
}

/// `digits` times ten to the `exponent`, without a rounding error and without idle zeros.
fn decimal(digits: u32, exponent: i32) -> String {
    let mut text = digits.to_string();
    if exponent >= 0 {
        text.extend(core::iter::repeat_n('0', exponent as usize));
        return text;
    }
    let places = exponent.unsigned_abs() as usize;
    if text.len() <= places {
        text.insert_str(0, &"0".repeat(places + 1 - text.len()));
    }
    text.insert(text.len() - places, '.');
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// What the past says about a blank.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // Made once and taken apart at once.
pub enum Fit {
    /// The law with the tightest value that is kept.
    Found(Law),
    /// Every value is: nothing puts the law to the test, or whatever does is no matter of this value.
    Always,
    /// No value is.
    Never,
}

impl Blank {
    /// Reads a law with one `?` in it.
    pub fn parse(text: &str) -> Result<Self, LawError> {
        let mut parser = Parser::new(text)?;
        let formula = parser.law()?;
        let Some(at) = parser.blank else { return fail(0, "there is no ? in it") };
        // A blank that is not a side of its own would be found in no comparison.
        let ControlFlow::Break((rising, beside)) = find(&formula, true) else {
            return fail(at, "a ? stands for a whole side of a comparison, or for the span of a time word");
        };
        let blank = Self {
            before: text[..at].to_string(),
            after: text[at + 1..].to_string(),
            signals: parser.signals,
            beside,
            rising,
        };
        // Whatever else could be wrong with the law is wrong with any value.
        blank.fill(&if blank.beside.is_none() { Scale::Time } else { Scale::Plain }.write(0)).map(|_| blank)
    }

    /// The law with `value` in place of the `?`.
    pub fn fill(&self, value: &str) -> Result<Law, LawError> {
        Law::parse(&self.with(value))
    }

    /// The text with `value` in it, which becomes no part of the word before it or after it.
    fn with(&self, value: &str) -> String {
        let joins = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || "._\"".contains(c));
        let before = if joins(self.before.chars().next_back()) { " " } else { "" };
        let after = if joins(self.after.chars().next()) { " " } else { "" };
        format!("{}{before}{value}{after}{}", self.before, self.after)
    }

    /// What the value is held against, whose signals are places in [`signals`](Self::signals). `None` if it is a
    /// time span.
    #[must_use]
    pub const fn beside(&self) -> Option<&Term> {
        self.beside.as_ref()
    }

    /// The names of the readings it needs.
    #[must_use]
    pub fn signals(&self) -> &[String] {
        &self.signals
    }

    /// The tightest value of `scale` with which `keeps` says that the law was kept. It is asked some fifteen times.
    pub fn tightest(&self, scale: Scale, mut keeps: impl FnMut(&Law) -> bool) -> Fit {
        // Places on the scale, counted from the easiest value on.
        let last = scale.len() - 1;
        let law = |place: u32| self.fill(&scale.write(if self.rising { last - place } else { place }));
        let mut kept = |place: u32| law(place).is_ok_and(|law| keeps(&law));
        if !kept(0) {
            return Fit::Never;
        }
        if kept(last) {
            return Fit::Always;
        }
        let (mut good, mut bad) = (0, last);
        while bad - good > 1 {
            let middle = good.midpoint(bad);
            *(if kept(middle) { &mut good } else { &mut bad }) = middle;
        }
        law(good).map_or(Fit::Never, Fit::Found)
    }
}

/// Looks for the blank. `wanted`: the easier this part is to keep, the easier the law is. Breaks with whether a higher
/// value makes the law easier, and with what it is held against.
fn find(formula: &Formula, wanted: bool) -> ControlFlow<(bool, Option<Term>)> {
    use super::Relation::{AtLeast, AtMost, Less, More};
    let blank = |t: &Term| matches!(t, Term::Number(n) if n.number.is_nan());
    match formula {
        Formula::Compare(a, relation, b) => {
            let upper = match relation {
                Less | AtMost => blank(b),
                More | AtLeast => blank(a),
            };
            match (blank(a), blank(b)) {
                (true, _) => ControlFlow::Break((upper == wanted, Some(b.clone()))),
                (_, true) => ControlFlow::Break((upper == wanted, Some(a.clone()))),
                _ => ControlFlow::Continue(()),
            }
        }
        Formula::Not(a) => find(a, !wanted),
        Formula::And(a, b) | Formula::Or(a, b) => {
            find(a, wanted)?;
            find(b, wanted)
        }
        Formula::Implies(a, b) => {
            find(a, !wanted)?;
            find(b, wanted)
        }
        // A chance is easier the longer it lasts, a duty is harder.
        Formula::Timed(_, tense, 0) => {
            ControlFlow::Break((matches!(tense, Tense::Within | Tense::InLast) == wanted, None))
        }
        Formula::Timed(a, ..) => find(a, wanted),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;
    use proptest::prelude::*;

    /// Whether no sample of the past breaks it. The verdicts that are still open count as they would if time stopped.
    fn kept(law: &Law, past: &[(u64, [f64; 2])]) -> bool {
        let (mut monitor, mut out) = (law.monitor(), Vec::new());
        for (time, values) in past {
            let values: Vec<f64> = law.signals().iter().map(|s| values[usize::from(s == "b")]).collect();
            monitor.push(*time, &values, &mut out);
        }
        out.iter().all(|j| j.verdict.holds) && monitor.pending().iter().all(|(best, _)| best.verdict.holds)
    }

    #[test]
    fn a_scale_ascends_and_reads_back() {
        for scale in [Scale::Plain, Scale::Bytes, Scale::Rate, Scale::Time] {
            let mut last = f64::NEG_INFINITY;
            for i in 0..scale.len() {
                let text = scale.write(i);
                let value = if scale == Scale::Time {
                    let law = Law::parse(&format!("a < 1 for {text}")).unwrap();
                    law.shortest_span().unwrap() as f64
                } else {
                    let law = Law::parse(&format!("a < {text}")).unwrap();
                    let Formula::Compare(_, _, Term::Number(n)) = law.formula() else { panic!("{text}") };
                    n.value()
                };
                assert!(value > last, "{text} is {value} after {last}");
                last = value;
            }
        }
        assert_eq!([Scale::Plain.write(0), Scale::Plain.write(27_000 - 899)], ["-999000000000", "100000000000"]);
        assert_eq!(Scale::Time.write(Scale::Time.len() - 1), "24h");
        assert_eq!([decimal(100, -2), decimal(105, -5), decimal(250, -1)], ["1", "0.00105", "25"]);
    }

    #[test]
    fn a_limit_is_rounded_away_from_what_it_holds() {
        for (scale, value, up, down) in [
            (Scale::Plain, 84.26, "85", "84"),
            (Scale::Plain, 1_234.0, "1300", "1200"),
            (Scale::Plain, 85.0, "85", "85"),
            (Scale::Plain, -0.0123, "-0.012", "-0.013"),
            (Scale::Plain, 0.0, "0", "0"),
            (Scale::Bytes, 1.54 * 1024.0 * 1024.0, "1.6MiB", "1.5MiB"),
            (Scale::Rate, 1_015.0 * 1024.0, "1020KiB/s", "1010KiB/s"),
            (Scale::Time, 9_950.0, "10s", "9s"),
            (Scale::Time, 420.0, "500ms", "400ms"),
            (Scale::Time, 21_001.0, "22s", "21s"),
            (Scale::Time, 700_000.0, "12m", "11m"),
        ] {
            assert_eq!((scale.round(value, true).1.as_str(), scale.round(value, false).1.as_str()), (up, down));
        }
    }

    #[test]
    fn a_blank_has_to_stand_where_it_can_be_filled() {
        for (text, why) in [
            ("a < 5", "there is no ?"),
            ("a + ? < 5", "a whole side"),
            ("? + 1 < a", "a whole side"),
            ("avg(a, ?) < 5", "a whole side"),
            ("a < ? within ?", "only one ?"),
            ("a < -?", "a whole side"),
            ("a - b < -(?)", "a whole side"),
            ("? within 5s", "this is a value"),
            ("a < ? b", "the text goes on"),
        ] {
            let error = Blank::parse(text).unwrap_err();
            assert!(error.message.contains(why), "{text}: {error}");
        }
        assert!(Law::parse("a < ?").unwrap_err().message.contains("filled in"));
    }

    #[test]
    fn a_blank_that_nothing_tests_or_nothing_saves() {
        let past = [(0, [1.0, 5.0]), (1_000, [1.0, 5.0])];
        let fit = |text| Blank::parse(text).unwrap().tightest(Scale::Plain, |law| kept(law, &past));
        assert!(matches!(fit("a > 5 -> b < ?"), Fit::Always));
        assert!(matches!(fit("b < 6 or a < ?"), Fit::Always));
        // The value is a word of its own.
        let Fit::Found(law) = fit("b > 4 and?>a") else { panic!() };
        assert_eq!(law.text(), "b > 4 and 1.01>a");
        assert!(matches!(fit("a > 5 and b < ?"), Fit::Never));
        // In front of an arrow the tightest value is the one that says the most.
        let Fit::Found(law) = fit("a < ? -> b > 6") else { panic!() };
        assert_eq!(law.text(), "a < 1 -> b > 6");
        let Fit::Found(law) = fit("? < b") else { panic!() };
        assert_eq!(law.text(), "4.99 < b");
    }

    fn shape() -> impl Strategy<Value = &'static str> {
        prop::sample::select(alloc::vec![
            "a < ?",
            "? <= a",
            "not (a < ?)",
            "a > ? -> b > 5",
            "a > 5 -> b > ?",
            "(a < ? or b > 6) within 3s",
            "a < 4 -> a > ? within 2s",
            "a > 5 -> a < 5 within ?",
            "a < 9 for ? -> b < 8",
            "a > 7 -> b > 6 in last ?",
            "(a < 6 -> b > 2 for next ?) and a < 11",
            "not (a > 3 within ?) -> b < 7",
        ])
    }

    proptest! {
        #[test]
        fn no_tighter_value_is_kept(
            text in shape(),
            past in prop::collection::vec((100u64..2_500, 0u8..11, 0u8..11), 1..25),
        ) {
            let mut time = 0;
            let past: Vec<(u64, [f64; 2])> = past
                .into_iter()
                .map(|(step, a, b)| { time += step; (time, [f64::from(a), f64::from(b)]) })
                .collect();
            let blank = Blank::parse(text).unwrap();
            let scale = if blank.beside().is_none() { Scale::Time } else { Scale::Plain };
            // Every value around those that matter, by hand: on one side all are kept, on the other none.
            let all: Vec<u32> = match scale {
                Scale::Time => (0..160).chain([scale.len() - 1]).collect(),
                _ => (0..scale.len()).filter(|i| {
                    let v: f64 = scale.write(*i).parse().unwrap();
                    v.abs() <= 12.0 && (v * 2.0 - (v * 2.0 + 0.5) as i64 as f64).abs() < 0.03 || i % 5_000 == 0
                }).collect(),
            };
            let kept: Vec<bool> = all.iter().map(|i| kept(&blank.fill(&scale.write(*i)).unwrap(), &past)).collect();
            let turns = kept.windows(2).filter(|w| w[0] != w[1]).count();
            prop_assert!(turns <= 1, "{:?}", kept);
            match blank.tightest(scale, |law| super::tests::kept(law, &past)) {
                Fit::Never => prop_assert!(kept.iter().all(|k| !k)),
                Fit::Always => prop_assert!(kept.iter().all(|k| *k)),
                Fit::Found(law) => {
                    prop_assert!(super::tests::kept(&law, &past));
                    let filled = |i: &u32| blank.with(&scale.write(*i)) == law.text();
                    let found = (0..scale.len()).find(filled).unwrap();
                    let tighter = if blank.rising { found - 1 } else { found + 1 };
                    prop_assert!(!super::tests::kept(&blank.fill(&scale.write(tighter)).unwrap(), &past));
                }
            }
        }
    }
}
