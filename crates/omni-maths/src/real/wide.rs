//! A number held as the sum of two floats that has not been rounded: twice the digits, from ordinary arithmetic.
//!
//! What a float operation loses is itself a float, and a few more operations find it (Knuth for the sum[^k], Dekker for the
//! product[^d]). The usual shortcut for the product is a fused multiply-add. It is not used here: not every machine has one.
//!
//! [^k]: D. E. Knuth, *The Art of Computer Programming*, vol. 2, 4.2.2, theorem B.
//! [^d]: T. J. Dekker, *A floating-point technique for extending the available precision*, Numer. Math. 18, 1971.

use omni_core::math::inverse_sqrt;

/// `2^exponent` for the exponents of normal numbers, -1022 to 1023.
pub(super) const fn two_to(exponent: i32) -> f64 {
    f64::from_bits(((exponent + 1023) as u64) << 52)
}

/// Splits a finite number other than zero into a number from 1 up to 2, with the sign, and a power of two.
pub(super) fn split_exponent(x: f64) -> (f64, i32) {
    if x.abs() < f64::MIN_POSITIVE {
        let (unit, exponent) = split_exponent(x * two_to(54));
        return (unit, exponent - 54);
    }
    let field = (x.to_bits() >> 52 & 0x7FF) as i32;
    (f64::from_bits(x.to_bits() & !(0x7FF << 52) | 1023 << 52), field - 1023)
}

/// Splits a number below 2^996 into two of at most 26 digits each, whose products are therefore exact.
const fn halves(x: f64) -> (f64, f64) {
    let shifted = x * 134_217_729.0; // 2^27 + 1
    let high = shifted - (shifted - x);
    (high, x - high)
}

/// The sum of two floats, the second at most half a unit in the last place of the first: `hi` is the sum rounded.
#[derive(Clone, Copy, Debug)]
pub(super) struct Wide {
    pub(super) hi: f64,
    pub(super) lo: f64,
}

impl Wide {
    pub(super) const ONE: Self = Self::exact(1.0);

    pub(super) const fn exact(x: f64) -> Self {
        Self { hi: x, lo: 0.0 }
    }

    /// `a + b`, nothing lost.
    pub(super) const fn sum(a: f64, b: f64) -> Self {
        let hi = a + b;
        let from_b = hi - a;
        Self { hi, lo: (a - (hi - from_b)) + (b - from_b) }
    }

    /// `a + b`, nothing lost, if `a` is zero or not the smaller of the two.
    pub(super) const fn ordered_sum(a: f64, b: f64) -> Self {
        let hi = a + b;
        Self { hi, lo: b - (hi - a) }
    }

    /// `a · b`, nothing lost, unless digits fall below the smallest float.
    pub(super) const fn product(a: f64, b: f64) -> Self {
        let hi = a * b;
        let ((a1, a0), (b1, b0)) = (halves(a), halves(b));
        Self { hi, lo: a0 * b0 - (((hi - a1 * b1) - a0 * b1) - a1 * b0) }
    }

    /// The sum to 2^-105 of the larger number: where the two cancel, digits are missing.
    pub(super) const fn plus(self, o: Self) -> Self {
        let sum = Self::sum(self.hi, o.hi);
        Self::ordered_sum(sum.hi, sum.lo + (self.lo + o.lo))
    }

    pub(super) const fn plus_float(self, x: f64) -> Self {
        let sum = Self::sum(self.hi, x);
        Self::ordered_sum(sum.hi, sum.lo + self.lo)
    }

    pub(super) const fn minus(self, o: Self) -> Self {
        self.plus(o.negated())
    }

    pub(super) const fn negated(self) -> Self {
        Self { hi: -self.hi, lo: -self.lo }
    }

    pub(super) const fn times(self, o: Self) -> Self {
        let product = Self::product(self.hi, o.hi);
        Self::ordered_sum(product.hi, product.lo + (self.hi * o.lo + self.lo * o.hi))
    }

    pub(super) const fn times_float(self, x: f64) -> Self {
        let product = Self::product(self.hi, x);
        Self::ordered_sum(product.hi, product.lo + self.lo * x)
    }

    /// Times a power of two, which changes no digit.
    pub(super) const fn shifted(self, power_of_two: f64) -> Self {
        Self { hi: self.hi * power_of_two, lo: self.lo * power_of_two }
    }

    pub(super) const fn over(self, o: Self) -> Self {
        let quotient = self.hi / o.hi;
        let back = Self::product(quotient, o.hi);
        let left = (self.hi - back.hi) - back.lo + self.lo - quotient * o.lo;
        Self::ordered_sum(quotient, left / o.hi)
    }

    /// The square root of a number from 0 to 1e300: eleven digits from a guess, twice as many from one step of Newton's.
    pub(super) fn root(self) -> Self {
        if self.hi == 0.0 {
            return self;
        }
        let inverse = inverse_sqrt(self.hi);
        let root = self.hi * inverse;
        Self::ordered_sum(root, self.minus(Self::product(root, root)).hi * inverse * 0.5)
    }

    /// Times `2^exponent`, as a float, rounded once even where floats run out of digits towards zero.
    pub(super) fn at_exponent(self, exponent: i32) -> f64 {
        let half = exponent / 2;
        let shift = |x: f64| x * two_to(half) * two_to(exponent - half);
        if exponent < -900 {
            let smallest_normal = two_to(-1022 - exponent);
            if self.hi.abs() < smallest_normal {
                // Next to this number a float ends where the result will have to end.
                let ledge = smallest_normal.copysign(self.hi);
                let sum = Self::ordered_sum(ledge, self.hi);
                return shift(sum.hi + (sum.lo + self.lo) - ledge);
            }
        }
        shift(self.hi)
    }
}

/// `c0 + c1·x + c2·x² + …`
pub(super) fn horner<const N: usize>(x: f64, coefficients: &[f64; N]) -> f64 {
    coefficients.iter().rev().fold(0.0, |sum, c| sum * x + c)
}
