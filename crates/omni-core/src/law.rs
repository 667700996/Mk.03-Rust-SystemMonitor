//! Laws: statements about a machine over time, and a judge that never looks twice.
//!
//! A [`Law`] is one line of text, read as metric temporal logic:
//!
//! ```text
//! cpu < 90
//! cpu > 80 for 10s -> cpu < 50 within 1m
//! avg(mem, 30s) < 85 and not (rustc > 300 for 5m)
//! ```
//!
//! Four time words turn a statement into one about a stretch of time: `for 10s` (all of
//! the last ten seconds), `in last 10s` (some moment of them), `within 10s` (some moment
//! of the next ten) and `for next 10s` (all of them).
//!
//! A [`Monitor`] judges the law at every sample. Its answer is a [`Verdict`]: whether the law
//! held, *by how much* (the robustness of Fainekos & Pappas, 2009, here as a share of the
//! limit, so that percent and bytes can be weighed against each other), and which reading
//! decided it. Three properties make it fit for a stream:
//!
//! * **Amortised O(1) per part of the law and sample.** Every time word is a sliding
//!   minimum or maximum, kept in a monotonic queue like those of [`window`](crate::window).
//!   Memory is bounded by the samples inside the law's own time spans.
//! * **Time, not samples.** Spans are measured on the samples' clocks, so uneven sampling
//!   does not bend a law.
//! * **Nothing is guessed.** A verdict about the future waits until the future is in.
//!   [`Monitor::pending`] says what the waiting ones could still become, at best and at worst.
//!
//! One principle settles every doubt: *what was not measured breaks no law, and proves none*. It
//! covers a missing sensor, the time before the first sample, and a machine that was asleep: after a
//! silence much longer than the usual pace, or a clock that was set back, the monitor closes its open
//! verdicts, those that are not certain as untested, and begins anew.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt;

mod blank;
mod story;
pub use blank::{Blank, Fit, Scale};
pub use story::{Excerpt, Imagined, Nature, Story};

/// Most parts (comparisons, connectives, time words, terms) a law may have.
const MOST_PARTS: usize = 256;
/// Deepest nesting of parentheses and prefixes.
const DEEPEST: usize = 48;
/// Longest time span: a day.
const LONGEST_MS: f64 = 86_400_000.0;

// ───────────────────────────────────── the language ─────────────────────────

/// How a term sums up a stretch of the past.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    /// `avg(…, 30s)`: the mean.
    Mean,
    /// `min(…, 30s)`
    Min,
    /// `max(…, 30s)`
    Max,
}

impl Operator {
    fn apply(self, a: f64, b: f64) -> f64 {
        match self {
            Self::Plus => a + b,
            Self::Minus => a - b,
            Self::Times => a * b,
            Self::Over => a / b,
        }
    }
}

/// The operators between two terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Times,
    /// `/`
    Over,
}

/// What a constant counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Nothing in particular: `80`
    One,
    /// `80%`
    Percent,
    /// `8GiB`; the name stands in the table of units.
    Bytes(&'static str),
    /// `10MB/s`
    BytesPerSecond(&'static str),
}

/// The units of memory, and what they are worth.
const BYTES: [(&str, f64); 10] = [
    ("B", 1.0),
    ("KB", 1e3),
    ("kB", 1e3),
    ("MB", 1e6),
    ("GB", 1e9),
    ("TB", 1e12),
    ("KiB", 1024.0),
    ("MiB", 1_048_576.0),
    ("GiB", 1_073_741_824.0),
    ("TiB", 1_099_511_627_776.0),
];

/// A constant, as it was written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quantity {
    /// The number before the unit.
    pub number: f64,
    /// The unit.
    pub unit: Unit,
}

impl Quantity {
    /// What it is worth: bytes for units of memory, the number itself for others.
    #[must_use]
    pub fn value(&self) -> f64 {
        match self.unit {
            Unit::One | Unit::Percent => self.number,
            Unit::Bytes(name) | Unit::BytesPerSecond(name) => {
                self.number * BYTES.iter().find(|(n, _)| *n == name).map_or(1.0, |(_, worth)| *worth)
            }
        }
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.number)?;
        match self.unit {
            Unit::One => Ok(()),
            Unit::Percent => f.write_str("%"),
            Unit::Bytes(name) => f.write_str(name),
            Unit::BytesPerSecond(name) => write!(f, "{name}/s"),
        }
    }
}

/// Something with a value at every sample.
#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    /// A constant.
    Number(Quantity),
    /// A reading, by its place in [`Law::signals`].
    Signal(usize),
    /// Two terms combined.
    Binary(Box<Term>, Operator, Box<Term>),
    /// A term summed up over so many milliseconds up to now.
    Window(Fold, Box<Term>, u64),
}

/// How the two sides of a comparison must relate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// `<`
    Less,
    /// `<=`
    AtMost,
    /// `>`
    More,
    /// `>=`
    AtLeast,
}

impl Relation {
    const fn negated(self) -> Self {
        match self {
            Self::Less => Self::AtLeast,
            Self::AtMost => Self::More,
            Self::More => Self::AtMost,
            Self::AtLeast => Self::Less,
        }
    }

    const fn symbol(self) -> &'static str {
        match self {
            Self::Less => "<",
            Self::AtMost => "<=",
            Self::More => ">",
            Self::AtLeast => ">=",
        }
    }
}

/// The four time words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tense {
    /// `for 10s`: throughout the last ten seconds.
    For,
    /// `in last 10s`: at some moment of them.
    InLast,
    /// `within 10s`: at some moment from now to ten seconds on.
    Within,
    /// `for next 10s`: throughout them.
    ForNext,
}

impl Tense {
    const fn words(self) -> &'static str {
        match self {
            Self::For => "for",
            Self::InLast => "in last",
            Self::Within => "within",
            Self::ForNext => "for next",
        }
    }
}

/// Something that holds or does not hold at every sample.
#[derive(Clone, Debug, PartialEq)]
pub enum Formula {
    /// A comparison.
    Compare(Term, Relation, Term),
    /// `not …`
    Not(Box<Formula>),
    /// `… and …`
    And(Box<Formula>, Box<Formula>),
    /// `… or …`
    Or(Box<Formula>, Box<Formula>),
    /// `… -> …`
    Implies(Box<Formula>, Box<Formula>),
    /// A formula and a time word, with its span in milliseconds.
    Timed(Box<Formula>, Tense, u64),
}

/// Why a text is not a law, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LawError {
    /// Byte offset into the text.
    pub at: usize,
    /// What was wrong there.
    pub message: String,
}

impl fmt::Display for LawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at character {})", self.message, self.at + 1)
    }
}

impl core::error::Error for LawError {}

/// One of the comparisons a verdict can rest on. Negations are worked into them, so all of
/// them are things the law *wants* to be true: in `cpu > 80 -> mem < 50` the first is `cpu <= 80`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    /// The left side, as text.
    pub left: String,
    /// The relation, as text.
    pub relation: &'static str,
    /// The right side, as text.
    pub right: String,
}

/// A statement about time series, parsed and ready to be watched.
///
/// ```
/// use omni_core::law::Law;
///
/// let law = Law::parse("cpu > 80 -> cpu < 50 within 10s").unwrap();
/// assert_eq!(law.signals(), ["cpu"]);
///
/// let mut monitor = law.monitor();
/// let mut verdicts = Vec::new();
/// // A sample a second: busy at the fourth, and calm again four seconds later.
/// for (t, cpu) in [10.0, 20.0, 30.0, 95.0, 90.0, 85.0, 70.0, 40.0].into_iter().enumerate() {
///     monitor.push(t as u64 * 1_000, &[cpu], &mut verdicts);
/// }
/// assert!(verdicts.iter().all(|v| v.verdict.holds));
/// assert_eq!(verdicts.iter().filter(|v| v.tested).count(), 0); // The tested ones still wait.
/// ```
#[derive(Clone, Debug)]
pub struct Law {
    text: String,
    signals: Vec<String>,
    places: Vec<Option<String>>,
    formula: Formula,
    clauses: Vec<Clause>,
    fresh: Monitor,
}

impl Law {
    /// Reads a law.
    pub fn parse(text: &str) -> Result<Self, LawError> {
        let law = Self::understand(text)?;
        // What it was understood as takes more parentheses than what was written; it has to fit, too.
        match Self::understand(&law.to_string()) {
            Ok(_) => Ok(law),
            Err(_) => fail(0, "this law is nested too deeply"),
        }
    }

    fn understand(text: &str) -> Result<Self, LawError> {
        let mut parser = Parser::new(text)?;
        let formula = parser.law()?;
        if let Some(at) = parser.blank {
            return fail(at, "a ? has to be filled in before this is a law");
        }
        let mut builder = Builder::new(Names(&parser.signals, &parser.places), None);
        builder.formula(&formula, true);
        let (clauses, fresh) = (core::mem::take(&mut builder.clauses), builder.monitor(&formula));
        let Parser { signals, places, .. } = parser;
        Ok(Self { text: text.trim().to_string(), signals, places, formula, clauses, fresh })
    }

    fn names(&self) -> Names<'_> {
        Names(&self.signals, &self.places)
    }

    /// The law as it was written.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The names of the readings it needs, in the order [`Monitor::push`] wants them.
    #[must_use]
    pub fn signals(&self) -> &[String] {
        &self.signals
    }

    /// The machine that each of the [`signals`](Self::signals) is read on, where the law says so.
    ///
    /// ```
    /// use omni_core::Law;
    ///
    /// let law = Law::parse("cpu@web > 80 -> \"Web Content\"@db < 50 and cpu < 90").unwrap();
    /// assert_eq!(law.signals(), ["cpu", "Web Content", "cpu"]);
    /// assert_eq!(law.places(), [Some("web".into()), Some("db".into()), None]);
    /// ```
    #[must_use]
    pub fn places(&self) -> &[Option<String>] {
        &self.places
    }

    /// What was understood.
    #[must_use]
    pub const fn formula(&self) -> &Formula {
        &self.formula
    }

    /// The comparison a [`Witness`] points at.
    #[must_use]
    pub fn clause(&self, witness: &Witness) -> &Clause {
        &self.clauses[witness.clause]
    }

    /// Whether `other` says the same about the same readings, but for the numbers and the time spans in it.
    ///
    /// ```
    /// use omni_core::Law;
    ///
    /// let law = |text| Law::parse(text).unwrap();
    /// assert!(law("cpu > 48 -> cpu < 48 within 20s").resembles(&law("cpu > 47 -> cpu < 47 within 1m")));
    /// assert!(!law("cpu < 80").resembles(&law("cpu > 80")) && !law("cpu < 80").resembles(&law("mem < 80")));
    /// ```
    #[must_use]
    pub fn resembles(&self, other: &Self) -> bool {
        (&self.signals, &self.places) == (&other.signals, &other.places) && bare(&self.formula) == bare(&other.formula)
    }

    /// How far into the future a verdict may have to look, in milliseconds.
    #[must_use]
    pub const fn reach(&self) -> u64 {
        self.fresh.reach
    }

    /// The shortest stretch of time it speaks of, in milliseconds. If that is shorter than the
    /// time between two samples, it never holds more than one of them.
    #[must_use]
    pub fn shortest_span(&self) -> Option<u64> {
        shortest(&self.formula)
    }

    /// A judge who has seen nothing yet.
    #[must_use]
    pub fn monitor(&self) -> Monitor {
        self.fresh.clone()
    }

    /// Two judges for readings that are only known to lie between two values: the first says at how many
    /// samples the law holds *whatever* they were, and the second where it *could* have held. Where the second says
    /// that it did not, it was broken for certain; where they disagree, nobody can tell.
    ///
    /// Both want two values for every one of [`signals`](Self::signals), the lowest it can have been and then the
    /// highest. A law that multiplies two readings, or divides by one, has no such judges.
    ///
    /// ```
    /// use omni_core::Law;
    ///
    /// let [mut surely, mut maybe] = Law::parse("cpu < 50 or mem > 80").unwrap().between().unwrap();
    /// let (mut a, mut b) = (Vec::new(), Vec::new());
    /// // CPU was somewhere from 40 to 60, and memory from 70 to 75.
    /// surely.push(0, &[40.0, 60.0, 70.0, 75.0], &mut a);
    /// maybe.push(0, &[40.0, 60.0, 70.0, 75.0], &mut b);
    /// assert!(!a[0].verdict.holds && b[0].verdict.holds);
    /// ```
    #[must_use]
    pub fn between(&self) -> Option<[Monitor; 2]> {
        let judge = |favour| {
            let mut builder = Builder::new(self.names(), Some(favour));
            builder.formula(&self.formula, true);
            (!builder.stuck).then(|| builder.monitor(&self.formula))
        };
        Some([judge(false)?, judge(true)?])
    }
}

/// The law again, as it was understood: with parentheses around everything that belongs together.
/// It reads back as the same law.
impl fmt::Display for Law {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_bare(f, &self.formula, self.names())
    }
}

/// The formula with every number and every span set to nothing.
fn bare(formula: &Formula) -> Formula {
    fn term(t: &Term) -> Term {
        match t {
            Term::Number(_) => Term::Number(Quantity { number: 0.0, unit: Unit::One }),
            Term::Signal(i) => Term::Signal(*i),
            Term::Window(fold, inner, _) => Term::Window(*fold, Box::new(term(inner)), 0),
            Term::Binary(a, op, b) => Term::Binary(Box::new(term(a)), *op, Box::new(term(b))),
        }
    }
    let part = |f: &Formula| Box::new(bare(f));
    match formula {
        Formula::Compare(a, relation, b) => Formula::Compare(term(a), *relation, term(b)),
        Formula::Not(a) => Formula::Not(part(a)),
        Formula::And(a, b) => Formula::And(part(a), part(b)),
        Formula::Or(a, b) => Formula::Or(part(a), part(b)),
        Formula::Implies(a, b) => Formula::Implies(part(a), part(b)),
        Formula::Timed(a, tense, _) => Formula::Timed(part(a), *tense, 0),
    }
}

const KEYWORDS: [&str; 11] = ["and", "or", "not", "for", "next", "within", "in", "last", "avg", "min", "max"];

/// Milliseconds in the largest unit that fits them evenly.
struct Span(u64);

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let units = [(3_600_000, "h"), (60_000, "m"), (1_000, "s"), (1, "ms")];
        let (worth, unit) = units.into_iter().find(|(worth, _)| self.0 % worth == 0).unwrap_or((1, "ms"));
        write!(f, "{}{unit}", self.0 / worth)
    }
}

/// What the readings of a law are called, and whose they are if that was said.
#[derive(Clone, Copy)]
struct Names<'a>(&'a [String], &'a [Option<String>]);

struct TermText<'a>(&'a Term, Names<'a>);

impl fmt::Display for TermText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(term, signals) = *self;
        match term {
            Term::Number(n) => write!(f, "{n}"),
            Term::Signal(i) => {
                let name = signals.0[*i].as_str();
                // It needs no quotes if it reads as itself.
                let plain = !KEYWORDS.contains(&name)
                    && matches!(lex(name).as_deref(), Ok([(0, Token::Name(read)), (_, Token::End)]) if read == name);
                if plain { f.write_str(name) } else { write!(f, "\"{name}\"") }?;
                signals.1[*i].as_ref().map_or(Ok(()), |place| write!(f, "@{place}"))
            }
            Term::Binary(a, op, b) => {
                let op = match op {
                    Operator::Plus => '+',
                    Operator::Minus => '-',
                    Operator::Times => '*',
                    Operator::Over => '/',
                };
                write!(f, "({} {op} {})", TermText(a, signals), TermText(b, signals))
            }
            Term::Window(fold, inner, ms) => {
                let name = match fold {
                    Fold::Mean => "avg",
                    Fold::Min => "min",
                    Fold::Max => "max",
                };
                write!(f, "{name}({}, {})", TermText(inner, signals), Span(*ms))
            }
        }
    }
}

/// Writes a formula in parentheses, unless it is a comparison.
fn write_formula(f: &mut fmt::Formatter<'_>, formula: &Formula, signals: Names<'_>) -> fmt::Result {
    if matches!(formula, Formula::Compare(..)) {
        return write_bare(f, formula, signals);
    }
    f.write_str("(")?;
    write_bare(f, formula, signals)?;
    f.write_str(")")
}

/// Writes a formula without its own parentheses. A chain of one word needs none inside, either.
fn write_bare(f: &mut fmt::Formatter<'_>, formula: &Formula, signals: Names<'_>) -> fmt::Result {
    let write = |f: &mut fmt::Formatter<'_>, part: &Formula, chained: bool| {
        if chained { write_bare(f, part, signals) } else { write_formula(f, part, signals) }
    };
    match formula {
        Formula::And(a, b) => {
            write(f, a, matches!(**a, Formula::And(..)))?;
            f.write_str(" and ")?;
            write(f, b, false)
        }
        Formula::Or(a, b) => {
            write(f, a, matches!(**a, Formula::Or(..)))?;
            f.write_str(" or ")?;
            write(f, b, false)
        }
        Formula::Implies(a, b) => {
            write(f, a, false)?;
            f.write_str(" -> ")?;
            write(f, b, matches!(**b, Formula::Implies(..)))
        }
        Formula::Compare(a, relation, b) => {
            write!(f, "{} {} {}", TermText(a, signals), relation.symbol(), TermText(b, signals))
        }
        Formula::Not(a) => {
            f.write_str("not ")?;
            write(f, a, matches!(**a, Formula::Not(..)))
        }
        Formula::Timed(a, tense, ms) => {
            write(f, a, matches!(**a, Formula::Timed(..)))?;
            write!(f, " {} {}", tense.words(), Span(*ms))
        }
    }
}

// ───────────────────────────────────── reading it ───────────────────────────

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Name(String),
    Quoted(String),
    /// Whose reading the name before it is.
    Place(String),
    Number(Quantity),
    Span(u64),
    Relation(Relation),
    Symbol(char),
    Arrow,
    Blank,
    End,
}

const fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || !c.is_ascii()
}

const fn is_name_part(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.' || !c.is_ascii()
}

fn fail<T>(at: usize, message: impl Into<String>) -> Result<T, LawError> {
    Err(LawError { at, message: message.into() })
}

/// The length of the longest prefix whose characters all pass.
fn prefix(text: &str, pass: impl Fn(char) -> bool) -> usize {
    text.find(|c| !pass(c)).unwrap_or(text.len())
}

/// Where a name that began at `from` ends.
const fn ends_at(from: usize, token: &Token) -> Option<usize> {
    match token {
        Token::Name(name) => Some(from + name.len()),
        Token::Quoted(name) => Some(from + name.len() + 2),
        _ => None,
    }
}

fn lex(text: &str) -> Result<Vec<(usize, Token)>, LawError> {
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let (token, len) = match c {
            c if c.is_whitespace() => {
                at += c.len_utf8();
                continue;
            }
            '-' if rest.starts_with("->") => (Token::Arrow, 2),
            '<' if rest.starts_with("<=") => (Token::Relation(Relation::AtMost), 2),
            '>' if rest.starts_with(">=") => (Token::Relation(Relation::AtLeast), 2),
            '<' => (Token::Relation(Relation::Less), 1),
            '>' => (Token::Relation(Relation::More), 1),
            '(' | ')' | ',' | '+' | '-' | '*' | '/' => (Token::Symbol(c), 1),
            '"' => {
                let Some(len) = rest[1..].find('"') else { return fail(at, "this quote is never closed") };
                if len == 0 {
                    return fail(at, "a name cannot be empty");
                }
                (Token::Quoted(rest[1..=len].to_string()), len + 2)
            }
            c if c.is_ascii_digit() => number(rest, at)?,
            c if is_name_start(c) => {
                // A hyphen belongs to a name if a letter follows at once: rust-analyzer.
                let mut len = prefix(rest, is_name_part);
                while rest[len..].starts_with('-') && rest[len + 1..].starts_with(is_name_start) {
                    len += 1 + prefix(&rest[len + 1..], is_name_part);
                }
                (Token::Name(rest[..len].to_string()), len)
            }
            // Whose reading it is: cpu@web-1, "Web Content"@10.0.0.7. Every hyphen but that of an arrow belongs to it.
            '@' if tokens.last().is_some_and(|(from, last)| ends_at(*from, last) == Some(at)) => {
                let place = &rest[1..];
                let len = prefix(place, |c| is_name_part(c) || c == '-');
                let len = if place[..len].ends_with('-') && place[len..].starts_with('>') { len - 1 } else { len };
                if len == 0 {
                    return fail(at, "the name of a machine should follow the @");
                }
                (Token::Place(place[..len].to_string()), len + 1)
            }
            '?' => (Token::Blank, 1),
            '=' => return fail(at, "compare with <, <=, > or >="),
            other => return fail(at, alloc::format!("{other:?} means nothing here")),
        };
        tokens.push((at, token));
        at += len;
    }
    tokens.push((text.len(), Token::End));
    Ok(tokens)
}

/// `12`, `80%`, `1.5GiB`, `10MB/s`, `10s`, `1m30s`.
fn number(text: &str, at: usize) -> Result<(Token, usize), LawError> {
    let (mut len, mut span) = (0, 0.0);
    loop {
        let digits = prefix(&text[len..], |c| c.is_ascii_digit() || c == '.');
        let Ok(value) = text[len..len + digits].parse::<f64>() else {
            return fail(at + len, "this number has two points");
        };
        len += digits;
        let unit = &text[len..len + prefix(&text[len..], |c| c.is_ascii_alphabetic() || c == '%')];
        len += unit.len();
        if span == 0.0 {
            let plain = match unit {
                "" => Some(Unit::One),
                "%" => Some(Unit::Percent),
                _ => None,
            };
            if let Some(unit) = plain {
                return Ok((Token::Number(Quantity { number: value, unit }), len));
            }
            if let Some((name, _)) = BYTES.iter().find(|(name, _)| *name == unit) {
                let rate = text[len..].starts_with("/s") && !text[len + 2..].starts_with(is_name_part);
                let unit = if rate { Unit::BytesPerSecond(name) } else { Unit::Bytes(name) };
                return Ok((Token::Number(Quantity { number: value, unit }), len + if rate { 2 } else { 0 }));
            }
        }
        span += value
            * match unit {
                "ms" => 1.0,
                "s" => 1_000.0,
                "m" => 60_000.0,
                "h" => 3_600_000.0,
                _ => return fail(at + len - unit.len(), "units are ms s m h, %, B KB MB GB TB, KiB MiB GiB TiB"),
            };
        if !text[len..].starts_with(|c: char| c.is_ascii_digit()) {
            break;
        }
    }
    if !(1.0..=LONGEST_MS).contains(&span) {
        return fail(at, "a time span is between 1ms and 24h");
    }
    Ok((Token::Span(span as u64), len))
}

/// What stands between two operators, before it is known which kind it has to be.
enum Phrase {
    Term(Term),
    Formula(Formula),
}

struct Parser {
    tokens: Vec<(usize, Token)>,
    next: usize,
    signals: Vec<String>,
    places: Vec<Option<String>>,
    parts: usize,
    depth: usize,
    /// Where a `?` stands.
    blank: Option<usize>,
}

impl Parser {
    fn new(text: &str) -> Result<Self, LawError> {
        let (signals, places) = (Vec::new(), Vec::new());
        Ok(Self { tokens: lex(text)?, next: 0, signals, places, parts: 0, depth: 0, blank: None })
    }

    /// Notes a `?`; there is one at most.
    fn blank(&mut self, at: usize) -> Result<(), LawError> {
        if self.blank.replace(at).is_some() { fail(at, "only one ? can be filled in at a time") } else { Ok(()) }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.next].1
    }

    fn at(&self) -> usize {
        self.tokens[self.next].0
    }

    fn take(&mut self) -> Token {
        let token = self.peek().clone();
        // The end is never passed.
        self.next = (self.next + 1).min(self.tokens.len() - 1);
        token
    }

    fn eat(&mut self, token: &Token) -> bool {
        let found = self.peek() == token;
        if found {
            self.take();
        }
        found
    }

    fn word(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), Token::Name(n) if n == word);
        if found {
            self.take();
        }
        found
    }

    fn part(&mut self) -> Result<(), LawError> {
        self.parts += 1;
        if self.parts > MOST_PARTS { fail(self.at(), "this law is too long") } else { Ok(()) }
    }

    fn deeper<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T, LawError>) -> Result<T, LawError> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return fail(self.at(), "this law is nested too deeply");
        }
        let out = parse(self);
        self.depth -= 1;
        out
    }

    fn law(&mut self) -> Result<Formula, LawError> {
        if *self.peek() == Token::End {
            return fail(0, "a law compares something, as in cpu < 90");
        }
        let start = self.at();
        let phrase = self.implies()?;
        if *self.peek() != Token::End {
            return fail(self.at(), "the law could end here, but the text goes on");
        }
        Self::formula(phrase, start)
    }

    fn formula(phrase: Phrase, at: usize) -> Result<Formula, LawError> {
        match phrase {
            Phrase::Formula(f) => Ok(f),
            Phrase::Term(_) => fail(at, "this is a value; compare it with another"),
        }
    }

    fn term(phrase: Phrase, at: usize) -> Result<Term, LawError> {
        match phrase {
            Phrase::Term(t) => Ok(t),
            Phrase::Formula(_) => fail(at, "this holds or does not; a value is needed here"),
        }
    }

    fn implies(&mut self) -> Result<Phrase, LawError> {
        let start = self.at();
        let left = self.either("or", |p| p.either("and", Self::negation))?;
        if !self.eat(&Token::Arrow) {
            return Ok(left);
        }
        self.part()?;
        let left = Box::new(Self::formula(left, start)?);
        let start = self.at();
        let right = self.deeper(Self::implies)?;
        Ok(Phrase::Formula(Formula::Implies(left, Box::new(Self::formula(right, start)?))))
    }

    /// A chain of `and` or `or`.
    fn either(
        &mut self,
        word: &str,
        operand: impl Fn(&mut Self) -> Result<Phrase, LawError>,
    ) -> Result<Phrase, LawError> {
        let start = self.at();
        let mut left = operand(self)?;
        while self.word(word) {
            self.part()?;
            let a = Box::new(Self::formula(left, start)?);
            let at = self.at();
            let b = Box::new(Self::formula(operand(self)?, at)?);
            left = Phrase::Formula(if word == "and" { Formula::And(a, b) } else { Formula::Or(a, b) });
        }
        Ok(left)
    }

    fn negation(&mut self) -> Result<Phrase, LawError> {
        if !self.word("not") {
            return self.timed();
        }
        self.part()?;
        let start = self.at();
        let inner = self.deeper(Self::negation)?;
        Ok(Phrase::Formula(Formula::Not(Box::new(Self::formula(inner, start)?))))
    }

    /// A comparison followed by any number of time words.
    fn timed(&mut self) -> Result<Phrase, LawError> {
        let start = self.at();
        let mut phrase = self.comparison()?;
        loop {
            let tense = if self.word("for") {
                if self.word("next") { Tense::ForNext } else { Tense::For }
            } else if self.word("within") {
                Tense::Within
            } else if self.word("in") {
                if !self.word("last") {
                    return fail(self.at(), "the time words are: for, in last, within, for next");
                }
                Tense::InLast
            } else {
                return Ok(phrase);
            };
            self.part()?;
            let span = self.span()?;
            phrase = Phrase::Formula(Formula::Timed(Box::new(Self::formula(phrase, start)?), tense, span));
        }
    }

    fn span(&mut self) -> Result<u64, LawError> {
        let at = self.at();
        match self.take() {
            Token::Span(ms) => Ok(ms),
            // No written span is this short.
            Token::Blank => self.blank(at).map(|()| 0),
            _ => fail(at, "a time span is needed here, as in 10s or 1m30s"),
        }
    }

    fn comparison(&mut self) -> Result<Phrase, LawError> {
        let start = self.at();
        let left = self.sum()?;
        let Token::Relation(relation) = *self.peek() else { return Ok(left) };
        self.take();
        self.part()?;
        let left = Self::term(left, start)?;
        let at = self.at();
        let right = Self::term(self.sum()?, at)?;
        if matches!(self.peek(), Token::Relation(_)) {
            return fail(self.at(), "compare two values at a time, and join the comparisons with and");
        }
        Ok(Phrase::Formula(Formula::Compare(left, relation, right)))
    }

    fn sum(&mut self) -> Result<Phrase, LawError> {
        self.chain([('+', Operator::Plus), ('-', Operator::Minus)], |p| {
            p.chain([('*', Operator::Times), ('/', Operator::Over)], Self::atom)
        })
    }

    fn chain(
        &mut self,
        operators: [(char, Operator); 2],
        operand: impl Fn(&mut Self) -> Result<Phrase, LawError>,
    ) -> Result<Phrase, LawError> {
        let start = self.at();
        let mut left = operand(self)?;
        while let Some((_, op)) = operators.into_iter().find(|&(c, _)| *self.peek() == Token::Symbol(c)) {
            self.take();
            self.part()?;
            let a = Box::new(Self::term(left, start)?);
            let at = self.at();
            let b = Box::new(Self::term(operand(self)?, at)?);
            left = Phrase::Term(Term::Binary(a, op, b));
        }
        Ok(left)
    }

    fn atom(&mut self) -> Result<Phrase, LawError> {
        self.part()?;
        let at = self.at();
        let name = match self.take() {
            Token::Symbol('(') => {
                let inner = self.deeper(Self::implies)?;
                if !self.eat(&Token::Symbol(')')) {
                    return fail(self.at(), "a closing parenthesis is missing");
                }
                return Ok(inner);
            }
            Token::Symbol('-') => {
                let inner = self.deeper(Self::atom)?;
                return Ok(Phrase::Term(match Self::term(inner, at + 1)? {
                    // What is less than a blank is no blank.
                    Term::Number(n) if !n.number.is_nan() => Term::Number(Quantity { number: -n.number, ..n }),
                    t => {
                        let zero = Quantity { number: 0.0, unit: Unit::One };
                        Term::Binary(Box::new(Term::Number(zero)), Operator::Minus, Box::new(t))
                    }
                }));
            }
            Token::Number(n) => return Ok(Phrase::Term(Term::Number(n))),
            Token::Blank => {
                self.blank(at)?;
                return Ok(Phrase::Term(Term::Number(blank::NOTHING)));
            }
            Token::Span(_) => return fail(at, "a time span needs a time word before it: for, in last, within"),
            Token::Quoted(name) => name,
            Token::Name(name) => {
                let fold = match name.as_str() {
                    "avg" => Some(Fold::Mean),
                    "min" => Some(Fold::Min),
                    "max" => Some(Fold::Max),
                    word if KEYWORDS.contains(&word) => {
                        return fail(at, alloc::format!("{word} needs something before it to talk about"));
                    }
                    _ => None,
                };
                if let Some(fold) = fold {
                    return self.window(fold, at);
                }
                name
            }
            Token::End => return fail(at, "the law stops short here"),
            _ => return fail(at, "a value is needed here, as in cpu or 90"),
        };
        let place = if let Token::Place(place) = self.peek() { Some(place.clone()) } else { None };
        if place.is_some() {
            self.take();
        }
        let known = self.signals.iter().zip(&self.places).position(|(s, p)| (s, p) == (&name, &place));
        Ok(Phrase::Term(Term::Signal(known.unwrap_or_else(|| {
            self.signals.push(name);
            self.places.push(place);
            self.signals.len() - 1
        }))))
    }

    fn window(&mut self, fold: Fold, at: usize) -> Result<Phrase, LawError> {
        const FORM: &str = "write it as avg(cpu, 30s)";
        if !self.eat(&Token::Symbol('(')) {
            return fail(at, FORM);
        }
        let start = self.at();
        let inner = self.deeper(Self::sum)?;
        let inner = Self::term(inner, start)?;
        if !self.eat(&Token::Symbol(',')) {
            return fail(self.at(), FORM);
        }
        let span = self.span()?;
        if !self.eat(&Token::Symbol(')')) {
            return fail(self.at(), FORM);
        }
        Ok(Phrase::Term(Term::Window(fold, Box::new(inner), span)))
    }
}

fn reach(formula: &Formula) -> u64 {
    match formula {
        Formula::Compare(..) => 0,
        Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => reach(a).max(reach(b)),
        Formula::Timed(a, Tense::Within | Tense::ForNext, ms) => reach(a) + ms,
        Formula::Timed(a, ..) | Formula::Not(a) => reach(a),
    }
}

fn shortest(formula: &Formula) -> Option<u64> {
    fn in_term(term: &Term) -> Option<u64> {
        match term {
            Term::Number(_) | Term::Signal(_) => None,
            Term::Binary(a, _, b) => lesser(in_term(a), in_term(b)),
            Term::Window(_, a, ms) => lesser(in_term(a), Some(*ms)),
        }
    }
    fn lesser(a: Option<u64>, b: Option<u64>) -> Option<u64> {
        a.into_iter().chain(b).min()
    }
    match formula {
        Formula::Compare(a, _, b) => lesser(in_term(a), in_term(b)),
        Formula::And(a, b) | Formula::Or(a, b) | Formula::Implies(a, b) => lesser(shortest(a), shortest(b)),
        Formula::Timed(a, _, ms) => lesser(shortest(a), Some(*ms)),
        Formula::Not(a) => shortest(a),
    }
}

// ───────────────────────────────────── judging ──────────────────────────────

/// The reading a verdict rests on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Witness {
    /// Which comparison, for [`Law::clause`].
    pub clause: usize,
    /// The sample it was made at, counted from the monitor's first.
    pub index: u64,
    /// The value of its left side there.
    pub left: f64,
    /// The value of its right side there.
    pub right: f64,
}

/// Whether a law held at one sample, and by how much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    /// It held.
    pub holds: bool,
    /// How far the readings were from the opposite verdict, as a share of the larger
    /// side of the comparison: at least zero if the law held, at most zero if not, and
    /// infinite where nothing was measured or there was nothing to judge.
    pub margin: f64,
    /// The reading that decided it.
    pub witness: Option<Witness>,
}

impl Verdict {
    /// Nothing measured speaks against the law.
    const FREE: Self = Self { holds: true, margin: f64::INFINITY, witness: None };
    /// Nothing measured speaks for it.
    const LOST: Self = Self { holds: false, margin: f64::NEG_INFINITY, witness: None };

    /// The better of it and a chance that nobody measured.
    fn or_unknown(self) -> Self {
        if self.order(&Self::FREE, true) == Ordering::Less { Self::FREE } else { self }
    }

    /// Whether anything stands behind it.
    fn tested(&self) -> bool {
        !self.holds || self.margin < f64::INFINITY
    }

    /// Which of two weighs more where the best (`any`) or the worst of them counts. Of several
    /// chances a real success is better than one nobody measured; of several duties the one
    /// nobody measured says the least.
    fn order(&self, other: &Self, any: bool) -> Ordering {
        let rank = |v: &Self| {
            if !v.holds {
                0
            } else if v.tested() == any {
                2
            } else {
                1
            }
        };
        rank(self).cmp(&rank(other)).then(self.margin.total_cmp(&other.margin))
    }
}

/// A verdict and the sample it is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Judgement {
    /// The sample, counted from the monitor's first.
    pub index: u64,
    /// Its time, in milliseconds.
    pub time: u64,
    /// The verdict.
    pub verdict: Verdict,
    /// Whether there was anything to judge: something was measured, and for a law of the form
    /// `A -> B`, A held. A law that is never tested is kept, but proves nothing.
    pub tested: bool,
    /// Whether it held and was tested whatever may still come.
    pub sure: bool,
}

impl Judgement {
    /// The verdict on a sample whose future is not over, if no future can change whether the law
    /// held there, or whether it was tested. By how much may still change. That something was tested counts as
    /// certain if one part of the law shows it alone.
    #[must_use]
    pub fn certain(best: &Self, worst: &Self) -> Option<Self> {
        if !best.verdict.holds {
            return Some(*best);
        }
        worst.sure.then_some(*worst)
    }
}

/// Judges one law, sample by sample. Made by [`Law::monitor`].
#[derive(Clone, Debug)]
pub struct Monitor {
    nodes: Vec<Node>,
    /// Time of the first sample.
    first: Option<u64>,
    pace: Pace,
    /// Samples taken in, and judged.
    taken: u64,
    judged: u64,
    reach: u64,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    time: u64,
    verdict: Verdict,
    /// It holds and is tested in every future.
    sure: bool,
}

impl Item {
    /// A verdict that no future can change.
    fn known(time: u64, verdict: Verdict) -> Self {
        Self { time, verdict, sure: verdict.holds && verdict.tested() }
    }
}

/// How long it usually is from one sample to the next.
#[derive(Clone, Copy, Debug, Default)]
struct Pace {
    /// Time of the latest sample.
    clock: Option<u64>,
    /// The last steps, in a circle.
    steps: [u64; 7],
    seen: usize,
}

impl Pace {
    /// The median of the last steps, which one long night does not move.
    fn usual(&self) -> Option<u64> {
        let mut steps = self.steps;
        let steps = &mut steps[..self.seen.min(7)];
        steps.sort_unstable();
        steps.get(steps.len() / 2).copied()
    }

    /// Takes in the time of a sample, and says whether what came before is cut off from it.
    fn step(&mut self, time: u64) -> bool {
        let Some(last) = self.clock.replace(time) else { return false };
        // Before anything is usual, five minutes are too long.
        let most = self.usual().map_or(300_000, |usual| 5 * usual.max(200));
        match time.checked_sub(last) {
            Some(step) if step <= most => {
                self.steps[self.seen % 7] = step;
                self.seen += 1;
                false
            }
            // What was usual before need not be usual now.
            _ => {
                self.seen = 0;
                true
            }
        }
    }
}

/// One part of a law. Its children come before it in [`Monitor::nodes`].
#[derive(Clone, Debug)]
struct Node {
    part: Part,
    /// What it concluded in this step, oldest sample first.
    out: Vec<Item>,
}

#[derive(Clone, Debug)]
enum Part {
    Compare {
        clause: usize,
        left: Meter,
        relation: Relation,
        right: Meter,
        /// It says nothing before so many milliseconds were seen.
        warm: u64,
    },
    /// The better (`any`) or the worse of two verdicts on the same sample.
    Pair {
        of: [usize; 2],
        any: bool,
        implication: bool,
        waiting: [VecDeque<Item>; 2],
        /// Whether the first of the two may hold, for each conclusion of a step that closes a monitor.
        maybe: Vec<bool>,
    },
    /// The best or the worst verdict of the span that ends at a sample.
    Past {
        of: usize,
        any: bool,
        span: u64,
        queue: VecDeque<Item>,
        /// Time of the latest sure one.
        sure: Option<u64>,
    },
    /// The same for the span that begins at it. `open` holds the times of the samples whose span is
    /// not over; the first of them is number `next`.
    Future {
        of: usize,
        any: bool,
        span: u64,
        open: VecDeque<u64>,
        next: u64,
        queue: VecDeque<(u64, Verdict)>,
        /// Number of the latest sure one.
        sure: Option<u64>,
    },
}

impl Part {
    /// Clears every memory of earlier samples.
    fn forget(&mut self) {
        match self {
            Self::Compare { left, right, .. } => {
                left.forget();
                right.forget();
            }
            Self::Pair { waiting, .. } => waiting.iter_mut().for_each(VecDeque::clear),
            Self::Past { queue, sure, .. } => {
                queue.clear();
                *sure = None;
            }
            Self::Future { open, queue, sure, .. } => {
                *sure = None;
                open.clear();
                queue.clear();
            }
        }
    }
}

/// Appends to a monotonic queue: whatever the newcomer beats can never win again.
fn enqueue<T>(queue: &mut VecDeque<T>, item: T, any: bool, verdict: impl Fn(&T) -> Verdict) {
    let beaten = if any { Ordering::Greater } else { Ordering::Less };
    while queue.back().is_some_and(|last| verdict(last).order(&verdict(&item), any) != beaten) {
        queue.pop_back();
    }
    queue.push_back(item);
}

/// How the unknown future is filled in, to close a monitor.
#[derive(Clone, Copy, PartialEq)]
enum Ending {
    Best,
    Worst,
}

impl Node {
    /// Takes in what the children concluded; `ending` says that no more will come.
    fn step(&mut self, before: &[Self], now: Option<(u64, u64, &[f64])>, first: u64, ending: Option<Ending>) {
        let out = &mut self.out;
        out.clear();
        match &mut self.part {
            Part::Compare { clause, left, relation, right, warm } => {
                let Some((index, time, readings)) = now else { return };
                let (l, r) = (left.read(time, readings), right.read(time, readings));
                let l = if time < first + *warm { f64::NAN } else { l };
                out.push(Item::known(time, compare(*clause, index, l, *relation, r)));
            }
            Part::Pair { of, any, implication, waiting: [a, b], maybe } => {
                // The best of endings is tried first, and its answers are at hand when the worst is.
                let known = if ending == Some(Ending::Worst) { core::mem::take(maybe) } else { Vec::new() };
                maybe.clear();
                a.extend(&before[of[0]].out);
                b.extend(&before[of[1]].out);
                while let (Some(x), Some(y)) = (a.front(), b.front()) {
                    let free = known.get(out.len()).copied().unwrap_or(x.verdict.holds);
                    maybe.push(x.verdict.holds);
                    let sure = if *implication { y.sure && !free } else { x.sure || y.sure };
                    let (x, y) = (x.verdict, y.verdict);
                    let better = x.order(&y, *any) == Ordering::Greater;
                    // What "A -> B" says of a moment without A is nothing, and with A it is B.
                    let verdict = match (*implication, x.holds) {
                        (true, true) => Verdict::FREE,
                        (false, _) if better == *any => x,
                        (_, false) | (false, true) => y,
                    };
                    let sure = sure && verdict.holds;
                    out.extend(a.pop_front().map(|item| Item { verdict, sure, ..item }));
                    b.pop_front();
                }
            }
            Part::Past { of, any, span, queue, sure } => {
                for &item in &before[*of].out {
                    while queue.front().is_some_and(|oldest| oldest.time + *span < item.time) {
                        queue.pop_front();
                    }
                    enqueue(queue, item, *any, |i| i.verdict);
                    *sure = if item.sure { Some(item.time) } else { *sure };
                    let unseen = item.time < first + *span;
                    let verdict = if *any && unseen { queue[0].verdict.or_unknown() } else { queue[0].verdict };
                    let sure = verdict.holds && sure.is_some_and(|last| last + *span >= item.time);
                    out.push(Item { verdict, sure, ..item });
                }
            }
            Part::Future { of, any, span, open, next, queue, sure } => {
                let mut index = *next + open.len() as u64;
                let mut close = |time: u64, queue: &mut VecDeque<(u64, Verdict)>, sure: Option<u64>, known: bool| {
                    while queue.front().is_some_and(|&(index, _)| index < *next) {
                        queue.pop_front();
                    }
                    let sure = sure.is_some_and(|last| last >= *next);
                    *next += 1;
                    let verdict = match ending {
                        Some(Ending::Best) if *any && !known => queue[0].1.or_unknown(),
                        Some(Ending::Worst) if !*any && !known => Verdict::LOST,
                        _ => queue[0].1,
                    };
                    out.push(Item { time, verdict, sure: sure && verdict.holds });
                };
                for item in &before[*of].out {
                    while open.front().is_some_and(|time| time + *span < item.time) {
                        open.pop_front().into_iter().for_each(|time| close(time, queue, *sure, true));
                    }
                    open.push_back(item.time);
                    enqueue(queue, (index, item.verdict), *any, |q| q.1);
                    *sure = if item.sure { Some(index) } else { *sure };
                    index += 1;
                }
                if ending.is_some() {
                    for time in open.drain(..) {
                        close(time, queue, *sure, false);
                    }
                }
            }
        }
    }
}

fn compare(clause: usize, index: u64, left: f64, relation: Relation, right: f64) -> Verdict {
    // The surplus of what should be larger.
    let (surplus, strict) = match relation {
        Relation::More => (left - right, true),
        Relation::AtLeast => (left - right, false),
        Relation::Less => (right - left, true),
        Relation::AtMost => (right - left, false),
    };
    if !surplus.is_finite() {
        return Verdict::FREE;
    }
    let holds = surplus > 0.0 || (surplus == 0.0 && !strict);
    let scale = left.max(-left).max(right).max(-right);
    let margin = if surplus == 0.0 { 0.0 } else { surplus / scale };
    Verdict { holds, margin, witness: Some(Witness { clause, index, left, right }) }
}

impl Monitor {
    /// Takes in the readings of one sample, in the order of [`Law::signals`], and appends every
    /// verdict that has become certain: none, one or several, oldest first. A reading that
    /// could not be taken is `NAN`.
    ///
    /// # Panics
    ///
    /// Panics if there are fewer readings than signals.
    pub fn push(&mut self, time: u64, readings: &[f64], out: &mut Vec<Judgement>) {
        if self.pace.step(time) {
            self.close(out);
        }
        self.first.get_or_insert(time);
        let index = self.taken;
        self.taken += 1;
        self.advance(Some((index, time, readings)), None, out);
    }

    /// Gives a verdict on every sample that still waits, for its future was not measured, and
    /// begins anew.
    fn close(&mut self, out: &mut Vec<Judgement>) {
        for (best, worst) in self.pending() {
            let certain = Judgement::certain(&best, &worst);
            out.push(certain.unwrap_or(Judgement { verdict: Verdict::FREE, tested: false, sure: false, ..best }));
        }
        self.judged = self.taken;
        self.first = None;
        for node in &mut self.nodes {
            node.out.clear();
            node.part.forget();
        }
    }

    /// What the verdicts that still wait for the future will at best and at worst be, oldest
    /// first. [`Judgement::certain`] says which of them are settled already. This looks at every
    /// one of them, so it costs time in proportion to their number.
    #[must_use]
    pub fn pending(&self) -> Vec<(Judgement, Judgement)> {
        if self.judged == self.taken {
            return Vec::new();
        }
        let mut monitor = self.clone();
        let (mut best, mut worst) = (Vec::new(), Vec::new());
        monitor.advance(None, Some(Ending::Best), &mut best);
        let answers = monitor.nodes;
        let mut monitor = self.clone();
        for (node, answer) in monitor.nodes.iter_mut().zip(answers) {
            if let (Part::Pair { maybe, .. }, Part::Pair { maybe: found, .. }) = (&mut node.part, answer.part) {
                *maybe = found;
            }
        }
        monitor.advance(None, Some(Ending::Worst), &mut worst);
        best.into_iter().zip(worst).collect()
    }

    /// The open verdicts that no future can save, at the end of a past that nobody will ask about again.
    fn lost(mut self) -> impl Iterator<Item = Judgement> {
        let mut best = Vec::new();
        if self.judged < self.taken {
            self.advance(None, Some(Ending::Best), &mut best);
        }
        best.into_iter().filter(|j| !j.verdict.holds)
    }

    /// Samples taken in so far.
    #[must_use]
    pub const fn taken(&self) -> u64 {
        self.taken
    }

    /// Milliseconds that usually pass between two samples, once there were two.
    #[must_use]
    pub fn pace(&self) -> Option<u64> {
        self.pace.usual()
    }

    /// Parts of the law, each of which costs a little at every sample.
    #[must_use]
    pub fn parts(&self) -> usize {
        self.nodes.len()
    }

    /// When the verdict on a sample taken at `time` is certain at the latest.
    #[must_use]
    pub const fn due(&self, time: u64) -> u64 {
        time + self.reach
    }

    fn advance(&mut self, now: Option<(u64, u64, &[f64])>, ending: Option<Ending>, out: &mut Vec<Judgement>) {
        let first = self.first.unwrap_or(0);
        for i in 0..self.nodes.len() {
            let (before, rest) = self.nodes.split_at_mut(i);
            rest[0].step(before, now, first, ending);
        }
        for item in self.nodes.last().into_iter().flat_map(|root| &root.out) {
            let Item { time, verdict, sure } = *item;
            out.push(Judgement { index: self.judged, time, verdict, tested: verdict.tested(), sure });
            self.judged += 1;
        }
    }
}

/// A term with the memory it needs.
#[derive(Clone, Debug)]
enum Meter {
    Number(f64),
    Signal(usize),
    Binary(Box<Meter>, Operator, Box<Meter>),
    /// A monotonic queue of the values that can still become the extreme.
    Extreme {
        of: Box<Meter>,
        largest: bool,
        span: u64,
        queue: VecDeque<(u64, f64)>,
    },
    /// Every value in the span, and their running [`Sum`].
    Mean {
        of: Box<Meter>,
        span: u64,
        queue: VecDeque<(u64, f64)>,
        sum: Sum,
    },
}

/// A sum of twice the usual precision. What goes in and later comes out again leaves next to nothing behind that
/// could tip a mean which lies exactly on its limit.
#[derive(Clone, Copy, Debug, Default)]
struct Sum {
    high: f64,
    low: f64,
}

impl Sum {
    fn add(&mut self, x: f64) {
        let sum = self.high + x;
        let part = sum - self.high;
        let lost = (self.high - (sum - part)) + (x - part) + self.low;
        self.high = sum + lost;
        self.low = lost - (self.high - sum);
    }
}

impl Meter {
    fn forget(&mut self) {
        match self {
            Self::Number(_) | Self::Signal(_) => {}
            Self::Binary(a, _, b) => {
                a.forget();
                b.forget();
            }
            Self::Extreme { of, queue, .. } => {
                of.forget();
                queue.clear();
            }
            Self::Mean { of, queue, sum, .. } => {
                of.forget();
                queue.clear();
                *sum = Sum::default();
            }
        }
    }

    fn read(&mut self, now: u64, readings: &[f64]) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Signal(i) => readings[*i],
            Self::Binary(a, op, b) => {
                let (a, b) = (a.read(now, readings), b.read(now, readings));
                op.apply(a, b)
            }
            Self::Extreme { of, largest, span, queue } => {
                let value = of.read(now, readings);
                while queue.front().is_some_and(|q| q.0 + *span < now) {
                    queue.pop_front();
                }
                if value.is_finite() {
                    while queue.back().is_some_and(|q| if *largest { q.1 <= value } else { q.1 >= value }) {
                        queue.pop_back();
                    }
                    queue.push_back((now, value));
                }
                queue.front().map_or(f64::NAN, |q| q.1)
            }
            Self::Mean { of, span, queue, sum } => {
                let value = of.read(now, readings);
                while queue.front().is_some_and(|q| q.0 + *span < now) {
                    sum.add(-queue.pop_front().map_or(0.0, |q| q.1));
                }
                if value.is_finite() {
                    queue.push_back((now, value));
                    sum.add(value);
                }
                if !sum.high.is_finite() {
                    // It overflowed once; nothing can be taken out of that.
                    *sum = Sum::default();
                    queue.iter().for_each(|q| sum.add(q.1));
                }
                sum.high / queue.len() as f64
            }
        }
    }
}

/// Turns a formula into nodes, with every `not` moved into the comparisons.
struct Builder<'a> {
    nodes: Vec<Node>,
    clauses: Vec<Clause>,
    signals: Names<'a>,
    /// For readings with two ends: whether each is taken at the one that favours the law.
    favour: Option<bool>,
    /// There is no telling which end that is.
    stuck: bool,
    /// Whether a value over a stretch of time counts only once all of it was seen.
    strict: bool,
}

/// An end of a range.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Low,
    High,
}

impl End {
    const fn other(self) -> Self {
        match self {
            Self::Low => Self::High,
            Self::High => Self::Low,
        }
    }
}

impl<'a> Builder<'a> {
    fn new(signals: Names<'a>, favour: Option<bool>) -> Self {
        Self { nodes: Vec::new(), clauses: Vec::new(), signals, favour, stuck: false, strict: false }
    }

    fn monitor(self, formula: &Formula) -> Monitor {
        let reach = reach(formula);
        Monitor { nodes: self.nodes, first: None, pace: Pace::default(), taken: 0, judged: 0, reach }
    }

    /// The meter of `term`, or of one `end` of the range it lies in.
    fn meter(&mut self, term: &Term, end: Option<End>) -> Meter {
        match term {
            Term::Number(n) => Meter::Number(n.value()),
            Term::Signal(i) => Meter::Signal(end.map_or(*i, |end| 2 * i + usize::from(end == End::High))),
            Term::Binary(a, op, b) => {
                let ends = match (op, end) {
                    (_, None) => [None; 2],
                    (Operator::Plus, _) => [end; 2],
                    (Operator::Minus, Some(e)) => [end, Some(e.other())],
                    (Operator::Times | Operator::Over, Some(e)) => {
                        // A number says by its sign which end becomes which; the other side may be anything.
                        let by = |sign: f64| Some(if sign < 0.0 { e.other() } else { e });
                        match (op, constant(a), constant(b)) {
                            (_, _, Some(b)) => [by(b); 2],
                            (Operator::Times, Some(a), None) => [by(a); 2],
                            _ => {
                                self.stuck = true;
                                [end; 2]
                            }
                        }
                    }
                };
                Meter::Binary(Box::new(self.meter(a, ends[0])), *op, Box::new(self.meter(b, ends[1])))
            }
            Term::Window(fold, inner, span) => {
                let (of, span, queue) = (Box::new(self.meter(inner, end)), *span, VecDeque::new());
                match fold {
                    Fold::Mean => Meter::Mean { of, span, queue, sum: Sum::default() },
                    Fold::Min | Fold::Max => Meter::Extreme { of, largest: *fold == Fold::Max, span, queue },
                }
            }
        }
    }

    fn formula(&mut self, formula: &Formula, wanted: bool) -> usize {
        let part = match formula {
            Formula::Not(a) => return self.formula(a, !wanted),
            Formula::Compare(a, relation, b) => {
                let relation = if wanted { *relation } else { relation.negated() };
                let [left, right] = [a, b].map(|t| TermText(t, self.signals).to_string());
                self.clauses.push(Clause { left, relation: relation.symbol(), right });
                // The law wants its left side to be large, or small.
                let large = matches!(relation, Relation::More | Relation::AtLeast);
                let end = self.favour.map(|favour| if favour == large { End::High } else { End::Low });
                let (left, right) = (self.meter(a, end), self.meter(b, end.map(End::other)));
                let warm = if self.strict { memory(a).max(memory(b)) } else { 0 };
                Part::Compare { clause: self.clauses.len() - 1, left, relation, right, warm }
            }
            Formula::And(a, b) | Formula::Or(a, b) => {
                let any = matches!(formula, Formula::Or(..)) == wanted;
                Part::Pair {
                    of: [self.formula(a, wanted), self.formula(b, wanted)],
                    any,
                    implication: false,
                    waiting: Default::default(),
                    maybe: Vec::new(),
                }
            }
            Formula::Implies(a, b) => Part::Pair {
                of: [self.formula(a, !wanted), self.formula(b, wanted)],
                any: wanted,
                implication: wanted,
                waiting: Default::default(),
                maybe: Vec::new(),
            },
            Formula::Timed(a, tense, span) => {
                let of = self.formula(a, wanted);
                let any = matches!(tense, Tense::InLast | Tense::Within) == wanted;
                let span = *span;
                if matches!(tense, Tense::For | Tense::InLast) {
                    Part::Past { of, any, span, queue: VecDeque::new(), sure: None }
                } else {
                    Part::Future { of, any, span, open: VecDeque::new(), next: 0, queue: VecDeque::new(), sure: None }
                }
            }
        };
        self.nodes.push(Node { part, out: Vec::new() });
        self.nodes.len() - 1
    }
}

/// How far back a term looks, in milliseconds.
fn memory(term: &Term) -> u64 {
    match term {
        Term::Number(_) | Term::Signal(_) => 0,
        Term::Binary(a, _, b) => memory(a).max(memory(b)),
        Term::Window(_, inner, span) => memory(inner) + span,
    }
}

/// The value of a term that no reading has a say in.
fn constant(term: &Term) -> Option<f64> {
    match term {
        Term::Number(n) => Some(n.value()),
        Term::Signal(_) => None,
        Term::Binary(a, op, b) => Some(op.apply(constant(a)?, constant(b)?)),
        Term::Window(_, inner, _) => constant(inner),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use proptest::prelude::*;

    const SECOND: u64 = 1_000;

    /// Every verdict on a series of one reading a second; the last ones as they stand at the end.
    fn judge(text: &str, series: &[f64]) -> Vec<Judgement> {
        let mut monitor = Law::parse(text).unwrap().monitor();
        let mut out = Vec::new();
        for (t, &x) in (0..).zip(series) {
            monitor.push(t * SECOND, &[x], &mut out);
        }
        out.extend(monitor.pending().into_iter().map(|(_, worst)| worst));
        assert_eq!(out.len(), series.len());
        out
    }

    fn held(text: &str, series: &[f64]) -> String {
        judge(text, series).iter().map(|j| if j.verdict.holds { '+' } else { '-' }).collect()
    }

    #[test]
    fn the_four_time_words() {
        let load = [10.0, 90.0, 90.0, 90.0, 10.0, 10.0, 10.0];
        assert_eq!(held("cpu > 80", &load), "-+++---");
        // Three samples two seconds apart. Before that, nothing speaks against it.
        assert_eq!(held("cpu > 80 for 2s", &load), "---+---");
        assert_eq!(held("cpu > 80 in last 2s", &load), "++++++-");
        assert_eq!(held("cpu > 80 within 2s", &load), "++++---");
        // The last two seconds are not over, and what is not over may still go wrong.
        assert_eq!(held("cpu < 80 for next 2s", &[load.as_slice(), &[10.0]].concat()), "----+---");
    }

    #[test]
    fn a_verdict_waits_for_its_future_and_no_longer() {
        let law = Law::parse("cpu > 80 -> cpu < 50 within 3s").unwrap();
        assert_eq!(law.reach(), 3 * SECOND);
        let mut monitor = law.monitor();
        let mut out = Vec::new();
        for (t, cpu) in [(0, 95.0), (1, 90.0), (2, 85.0), (3, 82.0)] {
            monitor.push(t * SECOND, &[cpu], &mut out);
        }
        assert!(out.is_empty(), "three seconds are not over yet");
        let pending = monitor.pending();
        assert_eq!(pending.len(), 4);
        assert!(pending.iter().all(|(best, worst)| best.verdict.holds && !worst.verdict.holds));
        assert!(pending.iter().all(|(best, worst)| Judgement::certain(best, worst).is_none()));
        // One second too late for the first sample, in time for the others.
        monitor.push(4 * SECOND, &[30.0], &mut out);
        assert_eq!(out.len(), 1);
        assert!(!out[0].verdict.holds);
        let witness = out[0].verdict.witness.unwrap();
        // The closest it came: 82 at the fourth sample.
        assert_eq!((witness.index, witness.left, witness.right), (3, 82.0, 50.0));
        assert_eq!(law.clause(&witness), &Clause { left: "cpu".into(), relation: "<", right: "50".into() });
        assert!((out[0].verdict.margin - (50.0 - 82.0) / 82.0).abs() < 1e-12);
        // The others are settled before their time is up.
        assert!(monitor.pending()[..3].iter().all(|(best, worst)| Judgement::certain(best, worst).unwrap().tested));
    }

    #[test]
    fn a_law_that_is_never_tested_says_so() {
        let judged = judge("cpu > 80 -> cpu < 50 within 2s", &[10.0, 20.0, 90.0, 30.0]);
        assert!(judged.iter().all(|j| j.verdict.holds));
        assert_eq!(judged.iter().map(|j| j.tested).collect::<Vec<_>>(), [false, false, true, false]);
    }

    #[test]
    fn it_is_certain_that_something_was_tested_only_if_no_future_can_undo_it() {
        // The law is kept already, by its middle part. But if the first fails in the next second, that part has
        // nothing to say, and the last may fail as well: then nothing was tested.
        let law = Law::parse("(cpu <= 0 for next 1s -> mem >= 1) or cpu < 1 for next 1s").unwrap();
        let mut monitor = law.monitor();
        let mut out = Vec::new();
        monitor.push(0, &[0.0, 1.0], &mut out);
        let (best, worst) = monitor.pending()[0];
        assert!(best.verdict.holds && best.tested && worst.verdict.holds && worst.tested && !worst.sure);
        assert_eq!(Judgement::certain(&best, &worst), None);
        monitor.push(500, &[1.0, 0.0], &mut out);
        monitor.push(1_600, &[1.0, 0.0], &mut out);
        assert!(out[0].verdict.holds && !out[0].tested && !out[0].sure);
    }

    #[test]
    fn what_was_not_measured_breaks_no_law() {
        let nan = f64::NAN;
        assert_eq!(held("temp < 80", &[nan, 90.0, nan, 70.0]), "+-++");
        // It proves none, either: nobody can say that a silent sensor kept it.
        let tested =
            |text: &str, series: &[f64]| -> Vec<bool> { judge(text, series).iter().map(|j| j.tested).collect() };
        assert_eq!(tested("temp < 80", &[nan, 90.0, nan, 70.0]), [false, true, false, true]);
        // One reading that is there outweighs those that are not.
        assert_eq!(tested("temp < 80 for 2s", &[nan, 70.0, nan, nan, nan]), [false, true, true, true, false]);
        assert_eq!(tested("temp < 80 in last 2s", &[70.0, nan, nan, nan, 90.0]), [true, true, true, false, false]);
        assert_eq!(held("temp > 80 -> temp < 50", &[nan, 90.0, nan, 70.0]), "+-++");
        assert_eq!(held("not temp > 80", &[nan, 90.0]), "+-");
        assert_eq!(held("avg(temp, 9s) < 80", &[nan, 90.0, nan, 60.0]), "+--+");
        assert_eq!(held("temp / 0 > 1", &[1.0, 0.0]), "++");
        // Nor does the time before the first sample: no backup has been missed yet.
        assert_eq!(held("backup > 0 in last 3s", &[0.0; 6]), "+++---");
    }

    #[test]
    fn at_the_limit_the_relation_decides() {
        for (text, holds) in [("x < 5", '-'), ("x <= 5", '+'), ("x > 5", '-'), ("x >= 5", '+')] {
            assert_eq!(held(text, &[5.0]), String::from(holds), "{text}");
            let negated = alloc::format!("not {text}");
            assert_eq!(held(&negated, &[5.0]), String::from(if holds == '+' { '-' } else { '+' }), "{negated}");
        }
    }

    #[test]
    fn a_night_asleep_is_no_evidence() {
        let judge = |text: &str, samples: &[(u64, f64)]| -> String {
            let mut monitor = Law::parse(text).unwrap().monitor();
            let mut out = Vec::new();
            samples.iter().for_each(|&(t, x)| monitor.push(t * SECOND, &[x], &mut out));
            out.extend(monitor.pending().into_iter().map(|(_, worst)| worst));
            assert!((0..).zip(&out).all(|(i, j)| j.index == i) && out.len() == samples.len());
            out.iter()
                .map(|j| {
                    if !j.tested {
                        '.'
                    } else if j.verdict.holds {
                        '+'
                    } else {
                        '-'
                    }
                })
                .collect()
        };
        let hour = 3_600;
        // Nobody saw whether it calmed down within ten seconds.
        let asleep = [(0, 20.0), (1, 95.0), (2, 95.0), (hour, 20.0), (hour + 1, 20.0)];
        assert_eq!(judge("cpu > 80 -> cpu < 50 within 10s", &asleep), ".....");
        // What was certain before stays certain.
        let calmed = [(0, 20.0), (1, 95.0), (2, 40.0), (3, 95.0), (hour, 20.0)];
        assert_eq!(judge("cpu > 80 -> cpu < 50 within 10s", &calmed), ".+...");
        let late = [(0, 95.0), (1, 95.0), (2, 95.0), (3, 95.0), (hour, 20.0)];
        assert_eq!(judge("cpu > 80 -> cpu < 50 within 2s", &late), "-....");
        // The hour before counts from when it was seen.
        let backup = [(0, 1.0), (1, 0.0), (9 * hour, 0.0), (9 * hour + 1, 0.0)];
        assert_eq!(judge("backup > 0 in last 1h", &backup), "++..");
        // One busy sample after a night is not ten busy seconds, whatever came before it.
        assert_eq!(judge("avg(cpu, 10s) < 50", &[(0, 95.0), (1, 95.0), (hour, 20.0)]), "--+");
        // A clock that is set back tells nothing about the time between, and stops nothing.
        let back = [(hour, 95.0), (hour + 1, 95.0), (5, 95.0), (6, 95.0), (7, 95.0), (8, 95.0)];
        assert_eq!(judge("cpu > 80 -> cpu < 50 within 2s", &back), "..----");
        // A slower pace is one long step at first, and the usual one after it.
        let mut slower: Vec<(u64, f64)> = (0..10).map(|t| (t, 0.0)).collect();
        slower.extend((1..10).map(|t| (10 + 20 * t, 0.0)));
        assert_eq!(judge("backup > 0 in last 5s", &slower), ".....-----.--------");
    }

    #[test]
    fn units_and_names() {
        let value = |text: &str| match Law::parse(&alloc::format!("x < {text}")).unwrap().formula {
            Formula::Compare(_, _, Term::Number(n)) => n.value(),
            other => panic!("{other:?}"),
        };
        assert_eq!(["80%", "1.5KiB", "2GB", "10MB/s", "-3", "64B"].map(value), [80.0, 1536.0, 2e9, 1e7, -3.0, 64.0]);
        let law = Law::parse("rust-analyzer.mem - cpu > \"Google Chrome\" * 2 for 1m30s").unwrap();
        assert_eq!(law.signals(), ["rust-analyzer.mem", "cpu", "Google Chrome"]);
        assert!(law.to_string().ends_with(" for 90s"), "{law}");
        let law = Law::parse("avg(x, 60s) < 1.5KiB and y < 8% within 1h30m and z > 20MB/s in last 7200s").unwrap();
        let written = "avg(x, 1m) < 1.5KiB and (y < 8% within 90m) and (z > 20MB/s in last 2h)";
        assert_eq!((law.to_string().as_str(), law.shortest_span()), (written, Some(60_000)));
    }

    #[test]
    fn mistakes_are_pointed_at() {
        for (text, at, hint) in [
            ("", 0, "cpu < 90"),
            ("cpu", 0, "compare it"),
            ("cpu < ", 6, "stops short"),
            ("cpu = 90", 4, "compare with"),
            ("cpu < 90 for", 12, "time span"),
            ("cpu < 90 for 5", 13, "time span"),
            ("cpu < 90 for 5x", 14, "units"),
            ("cpu < 90 in 5s", 12, "time words"),
            ("cpu < 90 90", 9, "goes on"),
            ("20 < cpu < 90", 9, "two values at a time"),
            ("(cpu < 90", 9, "parenthesis"),
            ("cpu and mem > 5", 0, "compare it"),
            ("cpu < 5 + (mem > 5)", 10, "a value is needed"),
            ("avg(cpu) < 5", 7, "avg(cpu, 30s)"),
            ("cpu < 90 for 48h", 13, "24h"),
            ("\"cpu < 5", 0, "never closed"),
            ("cpu ü 5", 4, "goes on"),
            ("within < 5", 0, "before it"),
        ] {
            let error = Law::parse(text).expect_err(text);
            assert!(error.at == at && error.message.contains(hint), "{text:?}: {error:?}");
        }
        assert!(Law::parse(&"(".repeat(10_000)).is_err());
        assert!(Law::parse(&"not ".repeat(10_000)).is_err());
        // A long chain is not a deep one.
        let long = Law::parse(&alloc::format!("x > 1{}", " and x > 1".repeat(60))).unwrap();
        assert!(!long.to_string().contains('('));
        assert!(Law::parse(&alloc::format!("x > 1{}", " and x > 1".repeat(10_000))).is_err());
    }

    #[test]
    fn a_range_is_judged_at_the_end_that_matters() {
        let judge = |text: &str, ends: [f64; 2]| {
            let judges = Law::parse(text).unwrap().between()?;
            Some(judges.map(|mut judge| {
                let mut out = Vec::new();
                judge.push(0, &ends, &mut out);
                out[0].verdict.holds
            }))
        };
        for (text, ends, answer) in [
            ("x < 5", [1.0, 4.0], Some([true, true])),
            ("x < 5", [1.0, 6.0], Some([false, true])),
            ("x < 5", [5.0, 6.0], Some([false, false])),
            ("not x < 5", [1.0, 6.0], Some([false, true])),
            ("10 - x > 5", [1.0, 6.0], Some([false, true])),
            ("x * (0 - 2) > 0 - 9", [1.0, 4.0], Some([true, true])),
            ("x / 2 >= 0.5", [1.0, 4.0], Some([true, true])),
            ("x * x > 5", [1.0, 4.0], None),
            ("5 / x > 5", [1.0, 4.0], None),
        ] {
            assert_eq!(judge(text, ends), answer, "{text}");
        }
    }

    // ── against the definition ──

    fn terms() -> impl Strategy<Value = Term> {
        let leaf = prop_oneof![
            (-4i32..5).prop_map(|n| Term::Number(Quantity { number: f64::from(n), unit: Unit::One })),
            Just(Term::Number(Quantity { number: 0.001, unit: Unit::Bytes("KB") })),
            (0usize..2).prop_map(Term::Signal),
            (0usize..2).prop_map(Term::Signal),
        ];
        leaf.prop_recursive(2, 5, 2, |inner| {
            let ops =
                prop_oneof![Just(Operator::Plus), Just(Operator::Minus), Just(Operator::Times), Just(Operator::Over)];
            let folds = prop_oneof![Just(Fold::Mean), Just(Fold::Min), Just(Fold::Max)];
            prop_oneof![
                (inner.clone(), ops, inner.clone()).prop_map(|(a, op, b)| Term::Binary(Box::new(a), op, Box::new(b))),
                (folds, inner, 1u64..9).prop_map(|(fold, a, ms)| Term::Window(fold, Box::new(a), ms)),
            ]
        })
    }

    fn formulas() -> impl Strategy<Value = Formula> {
        let relations =
            prop_oneof![Just(Relation::Less), Just(Relation::AtMost), Just(Relation::More), Just(Relation::AtLeast)];
        let leaf = (terms(), relations, terms()).prop_map(|(a, r, b)| Formula::Compare(a, r, b));
        leaf.prop_recursive(4, 12, 2, |inner| {
            let tenses = prop_oneof![Just(Tense::For), Just(Tense::InLast), Just(Tense::Within), Just(Tense::ForNext)];
            let two = (inner.clone(), inner.clone());
            prop_oneof![
                inner.clone().prop_map(|a| Formula::Not(Box::new(a))),
                two.clone().prop_map(|(a, b)| Formula::And(Box::new(a), Box::new(b))),
                two.clone().prop_map(|(a, b)| Formula::Or(Box::new(a), Box::new(b))),
                two.prop_map(|(a, b)| Formula::Implies(Box::new(a), Box::new(b))),
                (inner.clone(), tenses.clone(), 1u64..9).prop_map(|(a, t, ms)| Formula::Timed(Box::new(a), t, ms)),
                (inner, tenses, 1u64..9).prop_map(|(a, t, ms)| Formula::Timed(Box::new(a), t, ms)),
            ]
        })
    }

    /// A law from a formula instead of a text.
    fn law_of(formula: &Formula) -> Law {
        let named = Law::parse("a > 0 and b > 0").unwrap();
        Law::parse(&Law { formula: formula.clone(), ..named }.to_string()).unwrap()
    }

    #[test]
    fn a_mean_forgets_what_has_left_its_window() {
        // A spike of 10^16 leaves the window again; the sevenths after it add up to one.
        let mut series = vec![1e16, 0.1, 1e16];
        series.extend([1.0 / 7.0; 20]);
        let last = judge("avg(x, 6s) >= 0.142857142857", &series).pop().unwrap();
        assert!(last.verdict.holds, "{last:?}");
        assert!((last.verdict.witness.unwrap().left - 1.0 / 7.0).abs() < 1e-15);
        // Not even a sum that overflows is held against the samples after it.
        let last = judge("avg(x, 2s) < 2", &[f64::MAX, f64::MAX, 1.0, 1.0, 1.0]).pop().unwrap();
        assert_eq!((last.verdict.holds, last.verdict.witness.unwrap().left), (true, 1.0));
    }

    /// The meaning of a term, written down as plainly as possible.
    fn value(term: &Term, i: usize, times: &[u64], xs: &[[f64; 2]]) -> f64 {
        match term {
            Term::Number(n) => n.value(),
            Term::Signal(s) => xs[i][*s],
            Term::Binary(a, op, b) => {
                let (a, b) = (value(a, i, times, xs), value(b, i, times, xs));
                match op {
                    Operator::Plus => a + b,
                    Operator::Minus => a - b,
                    Operator::Times => a * b,
                    Operator::Over => a / b,
                }
            }
            Term::Window(fold, a, span) => {
                let all: Vec<f64> = (0..=i)
                    .filter(|&j| times[j] + span >= times[i])
                    .map(|j| value(a, j, times, xs))
                    .filter(|v| v.is_finite())
                    .collect();
                match fold {
                    Fold::Mean => {
                        // Neumaier's sum: what every addition rounds off is collected on the side.
                        let (sum, lost) = all.iter().fold((0.0_f64, 0.0), |(sum, lost), &x| {
                            let next = sum + x;
                            let (big, small) = if sum.abs() >= x.abs() { (sum, x) } else { (x, sum) };
                            (next, lost + ((big - next) + small))
                        });
                        (sum + lost) / all.len() as f64
                    }
                    Fold::Min => all.into_iter().reduce(f64::min).unwrap_or(f64::NAN),
                    Fold::Max => all.into_iter().reduce(f64::max).unwrap_or(f64::NAN),
                }
            }
        }
    }

    /// The meaning of a formula at sample `i`, or of its opposite if it is not `wanted`: whether that holds and
    /// by how much, `FREE` if nothing measured decides it. `best` says how to fill in a future that has not come.
    fn meaning(f: &Formula, i: usize, wanted: bool, best: bool, times: &[u64], xs: &[[f64; 2]]) -> (bool, f64) {
        const FREE: (bool, f64) = (true, f64::INFINITY);
        const LOST: (bool, f64) = (false, f64::NEG_INFINITY);
        let at = |f: &Formula, i: usize, wanted: bool| meaning(f, i, wanted, best, times, xs);
        // A real success is the best chance, then an unknown one; the unknown is the least of duties.
        let choose = |any: bool, all: &[(bool, f64)]| -> (bool, f64) {
            let holding = |v: &&(bool, f64)| v.0 && **v != FREE;
            let real: Vec<f64> = all.iter().filter(holding).map(|v| v.1).collect();
            let failed: Vec<f64> = all.iter().filter(|v| !v.0).map(|v| v.1).collect();
            let (most, least) = (f64::NEG_INFINITY, f64::INFINITY);
            match (any, real.is_empty(), failed.is_empty()) {
                (true, false, _) => (true, real.into_iter().fold(most, f64::max)),
                (true, true, false) if !all.contains(&FREE) => (false, failed.into_iter().fold(most, f64::max)),
                (false, _, false) => (false, failed.into_iter().fold(least, f64::min)),
                (false, false, true) => (true, real.into_iter().fold(least, f64::min)),
                _ => FREE,
            }
        };
        match f {
            Formula::Compare(a, relation, b) => {
                let (a, b) = (value(a, i, times, xs), value(b, i, times, xs));
                if !(a - b).is_finite() {
                    return FREE;
                }
                let (holds, gap) = match relation {
                    Relation::Less => (a < b, b - a),
                    Relation::AtMost => (a <= b, b - a),
                    Relation::More => (a > b, a - b),
                    Relation::AtLeast => (a >= b, a - b),
                };
                let margin = if gap == 0.0 { 0.0 } else { gap / a.abs().max(b.abs()) };
                if wanted { (holds, margin) } else { (!holds, -margin) }
            }
            Formula::Not(a) => at(a, i, !wanted),
            Formula::And(a, b) => choose(!wanted, &[at(a, i, wanted), at(b, i, wanted)]),
            Formula::Or(a, b) => choose(wanted, &[at(a, i, wanted), at(b, i, wanted)]),
            Formula::Implies(a, _) if wanted && at(a, i, false).0 => FREE,
            Formula::Implies(_, b) if wanted => at(b, i, true),
            Formula::Implies(a, b) => choose(false, &[at(a, i, true), at(b, i, false)]),
            Formula::Timed(a, tense, span) => {
                let past = matches!(tense, Tense::For | Tense::InLast);
                let any = matches!(tense, Tense::InLast | Tense::Within) == wanted;
                let inside = |&j: &usize| {
                    if past { j <= i && times[j] + span >= times[i] } else { j >= i && times[j] <= times[i] + span }
                };
                let mut all: Vec<_> = (0..times.len()).filter(inside).map(|j| at(a, j, wanted)).collect();
                if past && times[i] < times[0] + span && any {
                    all.push(FREE);
                }
                if !past && times[times.len() - 1] <= times[i] + span && any == best {
                    all.push(if best { FREE } else { LOST });
                }
                choose(any, &all)
            }
        }
    }

    /// Whether a formula, or its opposite, holds at sample `i` and is tested, whatever comes after the last sample:
    /// it holds even at worst, and one of its parts shows by itself that there was something to judge.
    fn surely(f: &Formula, i: usize, wanted: bool, times: &[u64], xs: &[[f64; 2]]) -> bool {
        let at = |f: &Formula, i: usize, wanted: bool| surely(f, i, wanted, times, xs);
        let holds = |f: &Formula, wanted: bool, best: bool| meaning(f, i, wanted, best, times, xs).0;
        holds(f, wanted, false)
            && match f {
                Formula::Compare(..) => meaning(f, i, wanted, false, times, xs) != (true, f64::INFINITY),
                Formula::Not(a) => at(a, i, !wanted),
                Formula::And(a, b) | Formula::Or(a, b) => at(a, i, wanted) || at(b, i, wanted),
                Formula::Implies(a, b) if wanted => at(b, i, true) && !holds(a, false, true),
                Formula::Implies(a, b) => at(a, i, true) || at(b, i, false),
                Formula::Timed(a, tense, span) => (0..times.len()).any(|j| {
                    let past = matches!(tense, Tense::For | Tense::InLast);
                    let inside = if past {
                        j <= i && times[j] + span >= times[i]
                    } else {
                        j >= i && times[j] <= times[i] + span
                    };
                    inside && at(a, j, wanted)
                }),
            }
    }

    /// Where the samples fall apart: the first of every stretch without a silence.
    fn stretches(times: &[u64]) -> Vec<usize> {
        let (mut starts, mut steps) = (vec![0], Vec::new());
        for i in 1..times.len() {
            let mut recent: Vec<u64> = steps.iter().rev().take(7).copied().collect();
            recent.sort_unstable();
            let most = recent.get(recent.len() / 2).map_or(300_000, |&usual: &u64| (usual * 5).max(1_000));
            if times[i] < times[i - 1] || times[i] - times[i - 1] > most {
                starts.push(i);
                steps.clear();
            } else {
                steps.push(times[i] - times[i - 1]);
            }
        }
        starts.push(times.len());
        starts
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(600))]

        #[test]
        fn verdicts_equal_their_definition(
            formula in formulas(),
            steps in proptest::collection::vec(
                (prop_oneof![14 => 0i64..5, 1 => Just(400_000), 1 => Just(2_000), 1 => Just(-40)], -4i32..5, -4i32..5), 1..30),
        ) {
            let law = law_of(&formula);
            let slot = |name: &str| law.signals().iter().position(|s| s == name);
            let mut now = 10_000;
            let (mut times, mut xs) = (Vec::new(), Vec::new());
            let (mut monitor, mut out) = (law.monitor(), Vec::new());
            let mut early = Vec::new();
            for (step, a, b) in steps {
                now += step;
                times.push(now as u64);
                // Minus four stands for a sensor that is silent.
                xs.push([a, b].map(|x| if x == -4 { f64::NAN } else { f64::from(x) }));
                let mut readings = [0.0; 2];
                for (i, name) in ["a", "b"].into_iter().enumerate() {
                    if let Some(slot) = slot(name) {
                        readings[slot] = xs[xs.len() - 1][i];
                    }
                }
                monitor.push(now as u64, &readings, &mut out);
                let pending = monitor.pending();
                prop_assert_eq!(out.len() + pending.len(), times.len());
                early.extend(pending.iter().filter_map(|(best, worst)| Judgement::certain(best, worst)));
            }
            let pending = monitor.pending();
            let decided = out.len();
            let starts = stretches(&times);
            for bounds in starts.windows(2) {
                let (from, to) = (bounds[0], bounds[1]);
                for i in from..to {
                    let [best, worst] = [true, false]
                        .map(|best| meaning(&formula, i - from, true, best, &times[from..to], &xs[from..to]));
                    let tested = |v: (bool, f64)| v != (true, f64::INFINITY);
                    // At the end of a stretch only what is certain counts.
                    let closed = if !best.0 {
                        best
                    } else if surely(&formula, i - from, true, &times[from..to], &xs[from..to]) {
                        worst
                    } else {
                        (true, f64::INFINITY)
                    };
                    let judged = if i >= decided {
                        vec![(pending[i - decided].0, best), (pending[i - decided].1, worst)]
                    } else if to < times.len() {
                        vec![(out[i], closed)]
                    } else {
                        vec![(out[i], best), (out[i], worst)]
                    };
                    for (j, (holds, margin)) in judged {
                        prop_assert_eq!((j.index, j.time), (i as u64, times[i]));
                        prop_assert_eq!(j.verdict.holds, holds, "sample {} of {}", i, law);
                        prop_assert_eq!(j.tested, tested((holds, margin)), "sample {} of {}", i, law);
                        let same = j.verdict.margin == margin || (j.verdict.margin - margin).abs() < 1e-9;
                        prop_assert!(same, "sample {} of {}: {} is {}", i, law, j.verdict.margin, margin);
                        // The witness can be checked by hand.
                        if let Some(w) = j.verdict.witness {
                            let c = law.clause(&w);
                            let (l, r) = (w.left, w.right);
                            let fine =
                                match c.relation { "<" => l < r, "<=" => l <= r, ">" => l > r, _ => l >= r };
                            prop_assert_eq!(fine, holds, "{} {} {} in {}", l, c.relation, r, law);
                        }
                    }
                }
            }
            // What was once called certain never changed again.
            for j in early {
                let i = j.index as usize;
                let last = if i < decided { vec![out[i]] } else { vec![pending[i - decided].0, pending[i - decided].1] };
                for l in last {
                    prop_assert_eq!((l.verdict.holds, l.tested), (j.verdict.holds, j.tested), "sample {} of {}", i, law);
                }
            }
        }

        /// Whatever the readings were between their ends: what holds surely holds, and what holds does so maybe.
        #[test]
        fn the_two_judges_have_every_reading_between_them(
            formula in formulas(),
            steps in proptest::collection::vec(
                (prop_oneof![14 => 0u64..5, 1 => Just(400_000)], [(-4i32..5, 0i32..3, 0.0..1.0), (-4i32..5, 0i32..3, 0.0..1.0)]),
                1..30,
            ),
        ) {
            let law = law_of(&formula);
            let Some([mut surely, mut maybe]) = law.between() else { return Ok(()) };
            let (mut truth, mut time) = (law.monitor(), 0);
            let mut out = [Vec::new(), Vec::new(), Vec::new()];
            for (step, values) in steps {
                time += step;
                let (mut ends, mut exact) = ([0.0; 4], [0.0; 2]);
                for (slot, name) in law.signals().iter().enumerate() {
                    let (low, width, at) = values[usize::from(name == "b")];
                    let low = if low == -4 { f64::NAN } else { f64::from(low) };
                    (ends[2 * slot], ends[2 * slot + 1]) = (low, low + f64::from(width));
                    exact[slot] = low + f64::from(width) * at;
                }
                surely.push(time, &ends, &mut out[0]);
                truth.push(time, &exact, &mut out[1]);
                maybe.push(time, &ends, &mut out[2]);
            }
            let ended = [&surely, &truth, &maybe].map(Monitor::pending);
            for (i, pending) in ended.iter().enumerate() {
                out[i].extend(pending.iter().map(|(best, _)| *best));
            }
            prop_assert_eq!((out[0].len(), out[2].len()), (out[1].len(), out[1].len()));
            for ((surely, truth), maybe) in out[0].iter().zip(&out[1]).zip(&out[2]) {
                prop_assert!(!surely.verdict.holds || truth.verdict.holds, "{} at {}", law, truth.index);
                prop_assert!(!truth.verdict.holds || maybe.verdict.holds, "{} at {}", law, truth.index);
            }
        }

        #[test]
        fn a_law_written_out_reads_back_the_same(formula in formulas()) {
            let law = law_of(&formula);
            let again = Law::parse(&law.to_string()).unwrap();
            prop_assert_eq!(&again.formula, &law.formula);
            prop_assert_eq!(again.signals(), law.signals());
        }

        #[test]
        fn whose_a_reading_is_survives_being_written_out(name in "[ -!#-~]{1,9}", place in "[a-z0-9][a-z0-9.-]{0,8}") {
            let text = alloc::format!("not \"{name}\"@{place} < 5 or \"{name}\" < 6");
            let law = Law::parse(&text).unwrap();
            prop_assert_eq!(law.places(), [Some(place), None]);
            let again = Law::parse(&law.to_string()).unwrap();
            prop_assert_eq!((again.signals(), again.places()), (law.signals(), law.places()), "{}", law);
        }

        #[test]
        fn any_text_is_a_law_or_an_error(
            words in proptest::collection::vec(
                prop_oneof![
                    "\\PC{0,3}",
                    "(cpu|mem|not|and|or|for|next|in|last|within|avg|max|->|<|>=|\\(|\\)|,|5|90%|10s|2GiB|-|/|\"a b\"|@|@web-1) ?",
                ],
                0..20,
            )
        ) {
            let text = words.concat();
            if let Err(e) = Law::parse(&text) {
                prop_assert!(text.is_char_boundary(e.at), "{:?} at {}", text, e.at);
            }
        }
    }
}
