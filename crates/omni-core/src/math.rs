//! Floating point routines that `core` does not ship.
//!
//! `core` deliberately leaves out anything that would normally be lowered to
//! a libm call. The statistics in this crate only need a square root and an
//! absolute value, so instead of pulling in a dependency we implement them
//! here — exactly, and with a test suite that compares against `std`.

/// Absolute value, without relying on `std`.
#[inline]
#[must_use]
pub fn abs(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & !(1 << 63))
}

/// One divided by the square root of `x`, to eleven digits at least, for what is asked for by the hundred thousand: the
/// answer is guessed from the bit pattern and refined four times, without a single division.
///
/// Only for normal numbers up to 1e300; anything else gives a meaningless result.
///
/// ```
/// assert!((omni_core::math::inverse_sqrt(4.0) - 0.5).abs() < 1e-11);
/// ```
#[inline]
#[must_use]
pub fn inverse_sqrt(x: f64) -> f64 {
    let mut y = f64::from_bits(0x5FE6_EB50_C7B5_37A9_u64.wrapping_sub(x.to_bits() >> 1));
    for _ in 0..4 {
        y *= 1.5 - 0.5 * x * y * y;
    }
    y
}

/// Correctly rounded square root for all finite non-negative inputs.
///
/// The initial estimate halves the biased exponent straight in the IEEE-754
/// bit pattern, which lands within a factor of two of the true root. One
/// Newton–Raphson step then puts the estimate *above* the root (by the
/// AM–GM inequality), after which the iteration is strictly decreasing, so
/// we simply iterate until it stops decreasing. A final correction step
/// picks whichever neighbouring float squares closest to `x`.
///
/// Negative inputs and NaN return NaN; `±0` and `+∞` are returned unchanged.
#[must_use]
pub fn sqrt(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 || x.is_infinite() {
        return x;
    }

    // Subnormals have too little exponent for the bit trick; scale them up
    // by 2^108 (an even power, so the root is scaled by exactly 2^54).
    let (x_scaled, unscale) = if x < f64::MIN_POSITIVE {
        (x * f64::from_bits(0x46B0_0000_0000_0000), f64::from_bits(0x3C90_0000_0000_0000))
    } else {
        (x, 1.0)
    };

    let guess = f64::from_bits((x_scaled.to_bits() >> 1) + (0x3FF0_0000_0000_0000 >> 1));
    let mut y = guess.midpoint(x_scaled / guess);
    loop {
        let next = y.midpoint(x_scaled / y);
        if next >= y {
            break;
        }
        y = next;
    }

    // Newton lands within an ulp of the root, but "within an ulp" is not
    // IEEE-754's correctly rounded result. Settle it exactly: √x lies below
    // the midpoint m of two neighbouring floats iff x < m², and m² is an
    // integer of at most 110 bits, so the comparison is exact in u128.
    // (x can never equal m²: m has 54 significant bits, x only 53.)
    for _ in 0..4 {
        let lower = f64::from_bits(y.to_bits() - 1);
        let upper = f64::from_bits(y.to_bits() + 1);
        if midpoint_squared_cmp(lower, y, x_scaled).is_gt() {
            y = lower;
        } else if midpoint_squared_cmp(y, upper, x_scaled).is_lt() {
            y = upper;
        } else {
            break;
        }
    }
    y * unscale
}

/// Splits a positive finite float into `(m, e)` with `value = m · 2^e` exactly.
fn decompose(v: f64) -> (u64, i32) {
    let bits = v.to_bits();
    let exp = ((bits >> 52) & 0x7FF) as i32;
    let frac = bits & ((1 << 52) - 1);
    if exp == 0 { (frac, -1074) } else { (frac | (1 << 52), exp - 1075) }
}

/// Exactly compares `((a + b) / 2)²` with `x` for positive finite floats.
fn midpoint_squared_cmp(a: f64, b: f64, x: f64) -> core::cmp::Ordering {
    let (ma, ea) = decompose(a);
    let (mb, eb) = decompose(b);
    let e = ea.min(eb);
    // a + b = s · 2^e, so the midpoint is s · 2^(e-1) and its square s² · 2^(2e-2).
    let s = (u128::from(ma) << (ea - e)) + (u128::from(mb) << (eb - e));
    let sq = s * s;
    let (mx, ex) = decompose(x);
    let shift = (2 * e - 2) - ex;
    let mx = u128::from(mx);
    if shift >= 0 {
        let shift = shift as u32;
        if sq.leading_zeros() < shift { core::cmp::Ordering::Greater } else { (sq << shift).cmp(&mx) }
    } else {
        let shift = shift.unsigned_abs();
        if mx.leading_zeros() < shift { core::cmp::Ordering::Less } else { sq.cmp(&(mx << shift)) }
    }
}

/// Rounds toward negative infinity (for finite values in the `i64` range).
#[inline]
#[must_use]
pub fn floor(x: f64) -> f64 {
    let t = x as i64 as f64;
    if t > x { t - 1.0 } else { t }
}

/// Clamps `x` into `[lo, hi]`, mapping NaN to `lo`.
#[inline]
#[must_use]
pub fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    if x.is_nan() || x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn sqrt_special_values() {
        assert!(sqrt(-1.0).is_nan());
        assert!(sqrt(f64::NAN).is_nan());
        assert_eq!(sqrt(0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(sqrt(-0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(sqrt(f64::INFINITY), f64::INFINITY);
        assert_eq!(sqrt(4.0), 2.0);
        assert_eq!(sqrt(2.0), std::f64::consts::SQRT_2);
    }

    #[test]
    fn sqrt_matches_std_on_extremes() {
        for x in [f64::MIN_POSITIVE, 5e-324, 1e-310, f64::MAX, 1e300, 1e-300, 0.25, 1.0] {
            assert_eq!(sqrt(x), x.sqrt(), "sqrt({x:e})");
        }
    }

    #[test]
    fn floor_and_clamp() {
        assert_eq!(floor(1.7), 1.0);
        assert_eq!(floor(-1.2), -2.0);
        assert_eq!(floor(-3.0), -3.0);
        assert_eq!(clamp(f64::NAN, 0.0, 1.0), 0.0);
        assert_eq!(clamp(7.0, 0.0, 1.0), 1.0);
    }

    proptest! {
        #[test]
        fn sqrt_is_correctly_rounded(bits in 0u64..0x7FF0_0000_0000_0000) {
            let x = f64::from_bits(bits);
            prop_assert_eq!(sqrt(x), x.sqrt());
        }

        #[test]
        fn abs_matches_std(x in proptest::num::f64::ANY) {
            prop_assert_eq!(abs(x).to_bits(), x.abs().to_bits());
        }
    }
}
