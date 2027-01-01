//! Sines, tangents and the arc sine.
//!
//! An angle is so many 128ths of a turn, whose sines are looked up, and a rest of at most π/128, for which a few terms of
//! Taylor's series do. The rest has to be right in its *own* last digit, and that is the hard part: next to a multiple of π
//! nearly all of an angle cancels. Up to 50 000 radians π in three pieces is enough, except next to such a multiple. There, and for
//! all larger angles, the angle is multiplied by 1/2π in whole numbers, and only with those digits of it that do not merely add
//! full turns (M. Payne and R. Hanek, *Radian reduction for trigonometric functions*, 1983).

use super::constants::{PI, PI_BITS, TURNS};
use super::nearest;
use super::wide::{Wide, horner, split_exponent, two_to};

/// How many steps make a quarter turn.
const QUARTER: usize = 32;
/// How many steps make a radian.
pub(super) const STEPS_PER_RADIAN: f64 = 2.0 * QUARTER as f64 / PI.hi;
/// A step in three pieces, π/64 together: the products of the first two with 20 bits are exact.
pub(super) const STEP: [f64; 3] =
    [PI_BITS.piece(62, 33) / 64.0, PI_BITS.piece(95, 33) / 64.0, PI_BITS.piece(128, 53) / 64.0];

/// The sine of every step of the first quarter.
static SINES: [Wide; QUARTER + 1] = {
    let (mut sines, mut i) = ([Wide::exact(0.0); QUARTER + 1], 1);
    while i <= QUARTER {
        let angle = PI.times(Wide::exact(i as f64 / 64.0));
        let square = angle.times(angle);
        let (mut sum, mut n) = (Wide::ONE, 32);
        while n > 0 {
            sum = Wide::ONE.minus(sum.times(square).over(Wide::exact((n * (n + 1)) as f64)));
            n -= 2;
        }
        sines[i] = angle.times(sum);
        i += 1;
    }
    sines
};

/// The sine of any number of steps.
pub(super) fn sine_of_steps(steps: i64) -> Wide {
    let steps = steps as usize % (4 * QUARTER);
    let half = steps % (2 * QUARTER);
    let sine = SINES[if half > QUARTER { 2 * QUARTER - half } else { half }];
    if steps < 2 * QUARTER { sine } else { sine.negated() }
}

/// Splits a finite angle into steps and a rest of at most half a step.
fn steps_and_rest(x: f64) -> (i64, Wide) {
    if x.abs() < 50_000.0 {
        let (count, steps) = nearest(x * STEPS_PER_RADIAN);
        let rest = Wide::sum(x - steps * STEP[0], -steps * STEP[1]).plus_float(-steps * STEP[2]);
        // The three pieces are good to 2^-104. That is 74 digits of this rest; of a smaller one it would be too few.
        if count == 0 || rest.hi.abs() > two_to(-30) {
            return (count, rest);
        }
    }
    let (steps, rest) = exact_steps_and_rest(x.abs());
    if x < 0.0 { (-steps, rest.negated()) } else { (steps, rest) }
}

/// The same for any angle from half a step to the largest float, without the full turns.
fn exact_steps_and_rest(x: f64) -> (i64, Wide) {
    let (unit, exponent) = split_exponent(x);
    let digits = (unit * two_to(52)) as u64;
    // x is digits · 2^(exponent - 52), and the bits of 1/2π worth 2^(52 - exponent) or more only make full turns.
    let first = (64 + exponent - 52) as usize;
    let mut turn = [TURNS.bits(first), TURNS.bits(first + 64), TURNS.bits(first + 128)];
    let mut carry = 0;
    for word in turn.iter_mut().rev() {
        let product = u128::from(*word) * u128::from(digits) + carry;
        *word = product as u64;
        carry = product >> 64;
    }
    // The nearest 128th of a turn, and what is left: negative if the first bit is set.
    let steps = (turn[0] >> 56).div_ceil(2);
    let mut high = u128::from(turn[0].wrapping_sub(steps << 57)) << 64 | u128::from(turn[1]);
    let mut low = turn[2];
    let negative = high >> 127 == 1;
    if negative {
        low = low.wrapping_neg();
        high = (!high).wrapping_add(u128::from(low == 0));
    }
    // No float comes nearer to a multiple of a quarter turn than 4.6e-19 (J.-M. Muller, Elementary Functions, ch. 11), so none
    // comes nearer to a multiple of a step than a 32nd of that: at most 70 zeros, and digits enough behind them.
    let zeros = high.leading_zeros();
    let digits = high << zeros | (u128::from(low) << 64).unbounded_shr(128 - zeros);
    let rest = Wide::ordered_sum((digits >> 75) as f64, (digits >> 22 & ((1 << 53) - 1)) as f64 * two_to(-53));
    let radians = rest.shifted(two_to(-53 - zeros as i32)).times(PI.shifted(2.0));
    (steps as i64, if negative { radians.negated() } else { radians })
}

/// An angle that has been reduced, and what the rest `r` of it needs to be put back on.
struct Reduced {
    steps: i64,
    sine: Wide,
    /// `1 - cos r`.
    versine: f64,
}

impl Reduced {
    fn new(x: f64) -> Self {
        // Up to r⁹/9! and r⁸/8!: what is left out is below 2^-74.
        const SINE: [f64; 4] = [-1.0 / 6.0, 1.0 / 120.0, -1.0 / 5040.0, 1.0 / 362_880.0];
        const VERSINE: [f64; 4] = [1.0 / 2.0, -1.0 / 24.0, 1.0 / 720.0, -1.0 / 40_320.0];
        let (steps, Wide { hi: r, lo }) = steps_and_rest(x);
        let square = r * r;
        Self {
            steps,
            sine: Wide::ordered_sum(r, lo + r * square * horner(square, &SINE)),
            versine: square * horner(square, &VERSINE) + r * lo,
        }
    }

    /// The sine of the angle and as many more steps: `sin(a + r) = sin a + cos a · sin r - sin a · (1 - cos r)`.
    fn sine_after(&self, steps: usize) -> Wide {
        let here = sine_of_steps(self.steps + steps as i64);
        let ahead = sine_of_steps(self.steps + (steps + QUARTER) as i64);
        let Wide { hi, lo } = ahead.times(self.sine);
        here.plus(Wide { hi, lo: lo - here.hi * self.versine })
    }
}

/// Below this an angle, its sine and its tangent are the same float.
const TINY: f64 = two_to(-27);

/// Sine and cosine of an angle in radians, for less than the price of both.
pub fn sin_cos(x: f64) -> (f64, f64) {
    if !x.is_finite() {
        return (f64::NAN, f64::NAN);
    }
    let reduced = Reduced::new(x);
    let sine = if x.abs() < TINY { x } else { reduced.sine_after(0).hi };
    (sine, reduced.sine_after(QUARTER).hi)
}

/// The cosine of an angle in radians.
pub fn cos(x: f64) -> f64 {
    if x.is_finite() { Reduced::new(x).sine_after(QUARTER).hi } else { f64::NAN }
}

/// The tangent of an angle in radians.
pub fn tan(x: f64) -> f64 {
    if x.abs() < TINY {
        x
    } else if x.is_finite() {
        let reduced = Reduced::new(x);
        reduced.sine_after(0).over(reduced.sine_after(QUARTER)).hi
    } else {
        f64::NAN
    }
}

/// Into how many steps the slopes from 0 to 1 are divided for the arc tangent.
const SLOPES: usize = 64;

/// The arc tangent of `i/64`, each from the one before: `arctan a - arctan b = arctan((a - b)/(1 + a·b))`.
static ARCS: [Wide; SLOPES + 1] = {
    let (mut arcs, mut i) = ([Wide::exact(0.0); SLOPES + 1], 1);
    while i <= SLOPES {
        let slope = Wide::exact(SLOPES as f64).over(Wide::exact((SLOPES * SLOPES + i * (i - 1)) as f64));
        let square = slope.times(slope);
        let (mut sum, mut n) = (Wide::exact(0.0), 10);
        while n > 0 {
            n -= 1;
            sum = Wide::ONE.over(Wide::exact((2 * n + 1) as f64)).minus(sum.times(square));
        }
        arcs[i] = arcs[i - 1].plus(slope.times(sum));
        i += 1;
    }
    arcs
};

/// The arc tangent of `y / x` for `0 ≤ y ≤ x`, by the same formula as the table and with a single division.
fn arc(y: Wide, x: Wide) -> Wide {
    // Up to r⁹/9: the rest is below 2^-72 of r.
    const SERIES: [f64; 4] = [-1.0 / 3.0, 1.0 / 5.0, -1.0 / 7.0, 1.0 / 9.0];
    let (index, steps) = nearest(y.hi / x.hi * SLOPES as f64);
    let slope = steps / SLOPES as f64;
    let r = y.minus(x.times_float(slope)).over(x.plus(y.times_float(slope)));
    let square = r.hi * r.hi;
    ARCS[index as usize].plus(r).plus_float(r.hi * square * horner(square, &SERIES))
}

/// The other short side of a triangle whose long side is one.
fn other_leg(x: f64) -> Wide {
    Wide::ONE.minus(Wide::product(x, x)).root()
}

/// The angle of a corner up to a right one, whose opposite and other side are `y` and `x`, not both zero.
fn angle(y: Wide, x: Wide) -> Wide {
    if y.hi > x.hi { PI.shifted(0.5).minus(arc(x, y)) } else { arc(y, x) }
}

/// The arc sine, from -π/2 to π/2.
pub fn asin(x: f64) -> f64 {
    if x.abs() < TINY {
        x
    } else if x.abs() <= 1.0 {
        angle(Wide::exact(x.abs()), other_leg(x)).hi.copysign(x)
    } else {
        f64::NAN
    }
}
