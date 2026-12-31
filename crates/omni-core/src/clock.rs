//! How far apart two clocks are, for certain.
//!
//! Somebody is asked for the time. The answer was written down after the question left and before it came back, so one
//! exchange already says between which two values the difference of the clocks lies, however long the way was and
//! however unevenly it took. Every further exchange says the same again with other values, and the truth lies in all
//! of them: what they have in common only gets narrower, but for what two clocks can drift apart in the meantime.
//! That is Marzullo's way of looking at clocks (1984), for one other clock at a time.
//!
//! That holds as long as nobody sets the other clock. So the two are kept apart. How far it is ahead is told from the
//! last exchange alone, which is true whatever was done to it before. What all exchanges have in common is only there to
//! be contradicted: if nothing is left of it, somebody has set that clock ([`Clock::observe`]).

/// Most that two clocks drift apart, in parts of a million: both may be slewed by up to 500 to correct them, and
/// their crystals are off by some tens.
const DRIFT: u64 = 1_100;

/// A time that is known to lie between two others, both included, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    /// The earliest it can have been.
    pub from: i64,
    /// The latest.
    pub to: i64,
}

impl Range {
    /// Whether this was for certain before `other`.
    #[must_use]
    pub const fn before(&self, other: &Self) -> bool {
        self.to < other.from
    }

    /// How much later than this `other` was, at least and at most.
    #[must_use]
    pub const fn until(&self, other: &Self) -> Self {
        Self { from: other.from - self.to, to: other.to - self.from }
    }

    /// The distance between the two ends.
    #[must_use]
    pub const fn width(&self) -> i64 {
        self.to - self.from
    }
}

/// What is known about another clock.
///
/// ```
/// use omni_core::clock::Clock;
///
/// let mut clock = Clock::default();
/// // Asked at 1000, answered at 1030; the other clock said 91 012 in between.
/// clock.observe(1_000, 91_012, 1_030);
/// let ahead = clock.ahead().unwrap();
/// assert!(ahead.from <= 90_000 && 90_000 <= ahead.to && ahead.width() == 32);
/// // A minute later somebody has set it back by a second, and that does not go unnoticed.
/// assert!(clock.observe(61_000, 150_010, 61_030));
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    /// What all exchanges have in common.
    known: Option<Known>,
    /// What the last one says by itself.
    last: Option<Known>,
    /// How often it was set.
    steps: u32,
}

#[derive(Clone, Copy, Debug)]
struct Known {
    /// How far it is ahead of ours, in thousandths of a millisecond.
    from: i64,
    to: i64,
    /// When that was so, by our clock.
    at: u64,
}

impl Known {
    /// The same after both clocks have gone on until `now`.
    fn at(&self, now: u64) -> Self {
        let drift = (now.saturating_sub(self.at).saturating_mul(DRIFT) / 1_000).min(1 << 60) as i64;
        Self { from: self.from.saturating_sub(drift), to: self.to.saturating_add(drift), at: now.max(self.at) }
    }
}

impl Clock {
    /// Takes in one exchange: when the question left and when the answer was here, by our clock, and what the other one
    /// said in between. All in whole milliseconds, rounded down. Our clock must never go back.
    ///
    /// Returns `true` if this contradicts what was known before. Then somebody has set the other clock, and it is as
    /// if it were a new one.
    pub fn observe(&mut self, asked: u64, said: u64, answered: u64) -> bool {
        let far = |a: u64, b: u64| (i128::from(a) - i128::from(b)).clamp(-(1 << 50), 1 << 50) as i64 * 1_000;
        // A clock that says 5 may mean anything up to 6.
        // It was asked some time in between; for how far the clocks may have drifted apart until the next answer the
        // earliest moment counts.
        let new = Known { from: far(said, answered) - 1_000, to: far(said, asked) + 1_000, at: asked };
        let old = self.known.map(|known| known.at(answered));
        let both = old.map(|old| Known { from: old.from.max(new.from), to: old.to.min(new.to), at: asked });
        let contradiction = both.is_some_and(|both| both.from > both.to);
        self.steps += u32::from(contradiction);
        self.last = Some(new);
        self.known = Some(both.filter(|_| !contradiction).unwrap_or(new));
        contradiction
    }

    /// How many milliseconds it was ahead of ours at the moment at which it last said the time, whatever was done to it
    /// before or since.
    /// `None` before the first exchange.
    #[must_use]
    pub fn ahead(&self) -> Option<Range> {
        let known = self.last?;
        Some(Range { from: known.from.div_euclid(1_000), to: -(-known.to).div_euclid(1_000) })
    }

    /// How often it was set while it was watched.
    #[must_use]
    pub const fn steps(&self) -> u32 {
        self.steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Whatever way questions and answers take, and however the clocks drift within reason, the truth is never left out.
        #[test]
        fn the_true_difference_is_never_ruled_out(
            ahead in -100_000_000i64..100_000_000,
            drift in -1_000i64..1_000,
            exchanges in prop::collection::vec((0u64..60_000_000, 0u64..900_000, 0u64..900_000), 1..60),
        ) {
            // In microseconds; the clocks show whole milliseconds.
            let mut now = 1_000_000_000_000u64;
            let begin = now;
            let mut clock = Clock::default();
            let theirs = |now: u64| (now as i64 + ahead * 1_000 + (now - begin) as i64 * drift / 1_000_000) as u64;
            for (pause, there, back) in exchanges {
                let asked = now + pause;
                let said = theirs(asked + there);
                // How far it is ahead when it says so. Until the answer is here it can be a little more or less.
                let truth = said as i64 - (asked + there) as i64;
                now = asked + there + back;
                prop_assert!(!clock.observe(asked / 1_000, said / 1_000, now / 1_000));
                let range = clock.ahead().unwrap();
                prop_assert!(range.from * 1_000 <= truth && truth <= range.to * 1_000, "{range:?} for {truth}");
                prop_assert!(range.width() as u64 <= (there + back) / 1_000 + 4, "{range:?} after {there} and {back}");
            }
        }
    }

    proptest! {
        /// Somebody sets the other clock again and again, by little or by much. Whether that is noticed or not: what is
        /// said about it is true.
        #[test]
        fn nothing_false_is_said_about_a_clock_that_somebody_sets(
            exchanges in prop::collection::vec((0u64..60_000, 0u64..900, 0u64..900, -700i64..700), 1..60),
        ) {
            let (mut now, mut truth, mut clock) = (1_000_000_000u64, 5_000i64, Clock::default());
            for (pause, there, back, set) in exchanges {
                truth += set;
                let asked = now + pause;
                now = asked + there + back;
                clock.observe(asked, (asked + there).saturating_add_signed(truth), now);
                let range = clock.ahead().unwrap();
                prop_assert!(range.from <= truth && truth <= range.to, "{range:?} for {truth}");
            }
        }
    }

    #[test]
    fn what_all_answers_have_in_common_gives_a_small_step_away() {
        let mut clock = Clock::default();
        assert_eq!(clock.ahead(), None);
        clock.observe(1_000, 6_050, 1_100);
        assert_eq!(clock.ahead(), Some(Range { from: 4_949, to: 5_051 }));
        // One whose way there took no time, and one whose way back did.
        clock.observe(1_100, 6_100, 1_200);
        clock.observe(1_200, 6_300, 1_300);
        assert_eq!(clock.steps(), 0);
        // Each of them leaves a tenth of a second open, all of them together almost nothing: ten milliseconds are noticed.
        let mut moved = clock;
        assert!(moved.observe(1_300, 6_410, 1_400));
        // What it does not hear about gets uncertain again, slowly: a millisecond a second and a bit.
        assert!(!clock.observe(101_300, 106_410, 101_400));
    }

    #[test]
    fn a_time_that_was_rounded_down_may_have_been_almost_a_millisecond_later() {
        let mut clock = Clock::default();
        // It is 5000.001 ms ahead, and nobody could be told more exactly: at 1000.999 it said 6001.000.
        clock.observe(1_000, 6_001, 1_000);
        assert_eq!(clock.ahead().unwrap().from, 5_000);
    }

    #[test]
    fn a_clock_that_was_set_is_a_new_one() {
        let mut clock = Clock::default();
        assert!(!clock.observe(1_000, 1_005, 1_010));
        assert!(clock.observe(2_000, 5_602_005, 2_010));
        assert_eq!(clock.steps(), 1);
        let ahead = clock.ahead().unwrap();
        assert!(ahead.from <= 5_600_000 && 5_600_000 <= ahead.to);
        // Absurd ones do no harm.
        clock.observe(3_000, u64::MAX, 3_001);
        clock.observe(4_000, 0, 4_001);
        assert!(clock.ahead().is_some() && clock.steps() == 3);
    }

    #[test]
    fn an_order_is_only_known_where_ranges_do_not_overlap() {
        let [a, b, c] = [(0, 10), (10, 20), (11, 20)].map(|(from, to)| Range { from, to });
        assert!(!a.before(&b) && a.before(&c) && !c.before(&a) && !b.before(&c));
        assert_eq!(a.until(&c), Range { from: 1, to: 20 });
    }
}
