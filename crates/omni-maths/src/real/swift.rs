//! The same for drawing, where a picture asks a million times and nobody sees the eighth digit.
//!
//! The tables are those of the exact functions; only the series are shorter and what was rounded off is let go. Every result is within
//! 1e-7 of the truth: relative to it, but for sine and cosine absolute, for near their zeros a small number is as good as none.
//! What the short way cannot do, zero, infinity, the ends of the range, goes the long way, so these functions take whatever the exact ones do.

use super::circle::{STEP, STEPS_PER_RADIAN, sine_of_steps};
use super::constants::LN_2;
use super::exponential::{POWERS, STEPS_PER_E, cell};
use super::nearest;
use super::wide::{horner, split_exponent, two_to};
use omni_core::math::inverse_sqrt;

/// The square root.
#[inline]
pub fn sqrt(x: f64) -> f64 {
    if (f64::MIN_POSITIVE..1e300).contains(&x) { x * inverse_sqrt(x) } else { super::sqrt(x) }
}

/// `e^x`.
#[inline]
pub fn exp(x: f64) -> f64 {
    if x.abs() < 700.0 { short_exp(x) } else { super::exp(x) }
}

/// `e^r` as `1 + r + r²/2`: the next term is below 2.7e-8.
fn short_exp(x: f64) -> f64 {
    let (count, steps) = nearest(x * STEPS_PER_E);
    let r = x - steps * (1.0 / STEPS_PER_E);
    POWERS[count as usize % POWERS.len()].hi * (1.0 + r + 0.5 * r * r) * two_to((count >> 6) as i32)
}

/// `x^y`.
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    if (f64::MIN_POSITIVE..f64::INFINITY).contains(&x) {
        let log = y * short_ln(x);
        if log.abs() < 700.0 {
            return short_exp(log);
        }
    }
    super::pow(x, y)
}

/// The logarithm up to `r⁵/5`: the next term is below 1e-12 of it, and that times 700 is what [`pow`] sees.
fn short_ln(x: f64) -> f64 {
    const SERIES: [f64; 5] = [1.0, -1.0 / 2.0, 1.0 / 3.0, -1.0 / 4.0, 1.0 / 5.0];
    let (unit, exponent) = split_exponent(x);
    let (inverse, log, gained) = cell(unit);
    let r = unit * inverse - 1.0;
    f64::from(exponent + gained) * LN_2.hi + log.hi + r * horner(r, &SERIES)
}

/// Sine and cosine of an angle in radians.
#[inline]
pub fn sin_cos(x: f64) -> (f64, f64) {
    if x.abs() < 1e6 { short_sin_cos(x) } else { super::sin_cos(x) }
}

/// The rest with `r - r³/6` and `1 - r²/2`: the next terms are below 1.6e-8.
fn short_sin_cos(x: f64) -> (f64, f64) {
    let (count, steps) = nearest(x * STEPS_PER_RADIAN);
    let r = x - steps * STEP[0] - steps * STEP[1];
    let half_square = 0.5 * r * r;
    let (sine_rest, cosine_rest) = (r - r * half_square * (1.0 / 3.0), 1.0 - half_square);
    let (sine, cosine) = (sine_of_steps(count).hi, sine_of_steps(count + 32).hi);
    (sine * cosine_rest + cosine * sine_rest, cosine * cosine_rest - sine * sine_rest)
}
