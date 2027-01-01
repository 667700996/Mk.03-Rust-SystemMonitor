//! Powers and logarithms.
//!
//! Both ways rest on a table (P. T. P. Tang, *Table-driven implementation of the exponential function*, 1989, and *of the logarithm*,
//! 1990). A power of e is a power of two in steps of 1/64, looked up, times `e^r` with `|r| ≤ ln 2 / 128`. A logarithm is one of 128
//! that are looked up plus `ln(1 + r)` with `|r| < 1/210`. For numbers that small a few terms of Taylor's series are enough; what
//! the rest of a series can add is said where it is cut off.

use super::constants::{LN_2, LN_2_BITS};
use super::nearest;
use super::wide::{Wide, horner, split_exponent, two_to};

/// Into how many steps the way from one power of two to the next is divided.
const STEPS: usize = 64;
/// How many steps make a factor of e.
pub(super) const STEPS_PER_E: f64 = STEPS as f64 / LN_2.hi;
/// The logarithm of a step in two pieces: the first so short that its products with 17 bits are exact.
const STEP_HEAD: f64 = LN_2_BITS.piece(64, 36) / STEPS as f64;
const STEP_TAIL: f64 = LN_2_BITS.piece(100, 53) / STEPS as f64;

/// `2^(i/64)`.
pub(super) static POWERS: [Wide; STEPS] = {
    let step = LN_2.shifted(1.0 / STEPS as f64);
    let (mut factor, mut n) = (Wide::ONE, 14);
    while n > 0 {
        factor = Wide::ONE.plus(factor.times(step).over(Wide::exact(n as f64)));
        n -= 1;
    }
    let (mut powers, mut i) = ([Wide::ONE; STEPS], 1);
    while i < STEPS {
        powers[i] = powers[i - 1].times(factor);
        i += 1;
    }
    powers
};

/// `value · 2^exponent`, for what a float cannot hold yet, or not in all its digits.
#[derive(Clone, Copy)]
struct Scaled {
    value: Wide,
    exponent: i32,
}

/// Splits `x` into steps and what is left of it, at most half a step.
fn steps_of_e(x: Wide) -> (i64, Wide) {
    let (count, steps) = nearest(x.hi * STEPS_PER_E);
    (count, Wide::sum(x.hi - steps * STEP_HEAD, -steps * STEP_TAIL).plus_float(x.lo))
}

/// `e^r - 1` for `|r| ≤ ln 2 / 128`: the terms left out are below 2^-75.
fn growth(r: Wide) -> Wide {
    const SERIES: [f64; 6] = [1.0 / 2.0, 1.0 / 6.0, 1.0 / 24.0, 1.0 / 120.0, 1.0 / 720.0, 1.0 / 5040.0];
    Wide::ordered_sum(r.hi, r.lo * (1.0 + r.hi) + r.hi * r.hi * horner(r.hi, &SERIES))
}

/// So many steps, and `e^rest` on top. The growth is below 1/184 and so are its rounding errors beside those of the result.
fn climb(count: i64, rest: Wide) -> Scaled {
    let power = POWERS[count as usize % STEPS];
    let value = Wide::ordered_sum(power.hi, power.lo + power.hi * growth(rest).hi);
    Scaled { value, exponent: (count >> 6) as i32 }
}

fn power_of_e(x: Wide) -> Scaled {
    let (count, rest) = steps_of_e(x);
    climb(count, rest)
}

/// `e^x - 1` with all digits also where `e^x` is nearly one.
fn power_of_e_less_one(x: f64) -> Scaled {
    let (count, rest) = steps_of_e(Wide::exact(x));
    if count == 0 {
        return Scaled { value: growth(rest), exponent: 0 };
    }
    // The one takes the leading digits with it, so here the growth is needed to all of its own.
    let (power, exponent) = (POWERS[count as usize % STEPS], (count >> 6) as i32);
    let value = power.plus(power.times(growth(rest)));
    // Beyond 2^120 a one is not felt, not even in the second float.
    Scaled { value: if exponent > 120 { value } else { value.plus_float(-two_to(-exponent)) }, exponent }
}

/// `e^x` as a float, whatever `x` is.
fn rounded_power_of_e(x: Wide) -> f64 {
    if x.hi.is_nan() {
        f64::NAN
    } else if x.hi > 710.0 {
        f64::INFINITY
    } else if x.hi < -746.0 {
        0.0
    } else {
        let Scaled { value, exponent } = power_of_e(x);
        value.at_exponent(exponent)
    }
}

/// `e^x`.
pub fn exp(x: f64) -> f64 {
    rounded_power_of_e(Wide::exact(x))
}

/// `e^x - 1`, also where `e^x` is so near to one that the difference would have no digits left.
pub fn exp_m1(x: f64) -> f64 {
    if x.is_nan() || x.abs() < two_to(-54) {
        x
    } else if x > 710.0 {
        f64::INFINITY
    } else if x < -38.0 {
        -1.0
    } else {
        let Scaled { value, exponent } = power_of_e_less_one(x);
        value.at_exponent(exponent)
    }
}

/// Into how many cells the numbers from 1 to 2 are divided for the logarithm.
const CELLS: usize = 128;
/// The first cell that is counted to the next power of two, so that numbers just below one are near a logarithm of zero.
const UPPER: usize = 53;

/// For the middle of every cell its inverse, rounded to a few bits, and minus the logarithm of that, or from the first upper cell on
/// of twice that.
static CELL_LOGS: [(f64, Wide); CELLS + 1] = {
    let (mut logs, mut cell) = ([(1.0, Wide::exact(0.0)); CELLS + 1], 0);
    while cell <= CELLS {
        let middle = 1.0 + cell as f64 / CELLS as f64;
        let inverse = (512.0 / middle + 0.5) as i64 as f64 / 512.0;
        let c = if cell < UPPER { inverse } else { 2.0 * inverse };
        // -ln c = 2·artanh((1 - c)/(1 + c)), and that fraction is below 0.172: 22 terms are good for 2^-110.
        let t = Wide::exact(1.0 - c).over(Wide::exact(1.0 + c));
        let (square, mut sum, mut n) = (t.times(t), Wide::exact(0.0), 22);
        while n > 0 {
            n -= 1;
            sum = sum.times(square).plus(Wide::ONE.over(Wide::exact((2 * n + 1) as f64)));
        }
        logs[cell] = (inverse, t.times(sum).shifted(2.0));
        cell += 1;
    }
    logs
};

/// The cell of a number from 1 up to 2: its inverse, the logarithm that goes with it, and what the exponent gains.
pub(super) fn cell(unit: f64) -> (f64, Wide, i32) {
    let index = (((unit.to_bits() & ((1 << 52) - 1)) + (1 << 44)) >> 45) as usize;
    let (inverse, log) = CELL_LOGS[index];
    (inverse, log, i32::from(index >= UPPER))
}

/// `ln(1 + r)` for `|r| < 1/210`, up to r⁹/9: the rest is below 2^-70 of it. `square` is r², as exact as the result has to be.
fn log_near_one(r: Wide, square: Wide) -> Wide {
    const SERIES: [f64; 7] = [1.0 / 3.0, -1.0 / 4.0, 1.0 / 5.0, -1.0 / 6.0, 1.0 / 7.0, -1.0 / 8.0, 1.0 / 9.0];
    r.plus(Wide { hi: -0.5 * square.hi, lo: -0.5 * square.lo + r.hi * square.hi * horner(r.hi, &SERIES) })
}

/// The logarithm of `unit · 2^exponent`, with `unit` from 1 to 2. To be rounded it is good enough with `r²` as a float; a power
/// multiplies it by up to 2^63 and needs the square exact.
fn log(unit: Wide, exponent: i32, square: impl Fn(Wide) -> Wide) -> Wide {
    let (inverse, cell_log, gained) = cell(unit.hi);
    let product = Wide::product(unit.hi, inverse);
    let r = Wide::sum(product.hi - 1.0, product.lo + unit.lo * inverse);
    let steps = f64::from(exponent + gained) * STEPS as f64;
    Wide::sum(steps * STEP_HEAD, steps * STEP_TAIL).plus(cell_log).plus(log_near_one(r, square(r)))
}

fn rounded_square(r: Wide) -> Wide {
    Wide::exact(r.hi * r.hi)
}

/// `finish` of the logarithm of `x`, and what every logarithm says of numbers that have none.
fn log_of(x: f64, finish: impl Fn(Wide) -> Wide) -> f64 {
    if x == 0.0 {
        f64::NEG_INFINITY
    } else if x.is_nan() || x < 0.0 {
        f64::NAN
    } else if x.is_infinite() {
        x
    } else {
        let (unit, exponent) = split_exponent(x);
        finish(log(Wide::exact(unit), exponent, rounded_square)).hi
    }
}

/// The natural logarithm.
pub fn ln(x: f64) -> f64 {
    log_of(x, |log| log)
}

/// `ln(1 + x)`, also for an `x` so small that `1 + x` would lose it.
pub fn ln_1p(x: f64) -> f64 {
    if x.abs() < two_to(-54) {
        return x;
    }
    if x.is_nan() || x <= -1.0 || x > two_to(60) {
        return ln(1.0 + x);
    }
    let sum = Wide::sum(1.0, x);
    let (unit, exponent) = split_exponent(sum.hi);
    log(Wide { hi: unit, lo: sum.lo * two_to(-exponent) }, exponent, rounded_square).hi
}

fn is_whole(x: f64) -> bool {
    x.abs() >= two_to(52) || nearest(x).1 == x
}

fn is_odd(x: f64) -> bool {
    is_whole(x) && x.abs() < two_to(53) && x as i64 % 2 != 0
}

/// `x^y`, with the special cases of IEEE 754: anything to the 0 is 1, and 1 to anything is 1, even to what is not a number.
pub fn pow(x: f64, y: f64) -> f64 {
    if y == 0.0 || x == 1.0 {
        return 1.0;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let sign = if x.is_sign_negative() && is_odd(y) { -1.0 } else { 1.0 };
    let base = x.abs();
    if base == 0.0 || base.is_infinite() || y.is_infinite() {
        let grows = (base > 1.0) == (y > 0.0);
        return if base == 1.0 { 1.0 } else { sign * if grows { f64::INFINITY } else { 0.0 } };
    }
    if x < 0.0 && !is_whole(y) {
        return f64::NAN;
    }
    let (unit, exponent) = split_exponent(base);
    let log = log(Wide::exact(unit), exponent, |r| r.times(r));
    let rough = y * log.hi;
    // Far out of range the exact product may itself overflow, and is not needed.
    sign * rounded_power_of_e(if rough.abs() < 800.0 { log.times_float(y) } else { Wide::exact(rough) })
}
