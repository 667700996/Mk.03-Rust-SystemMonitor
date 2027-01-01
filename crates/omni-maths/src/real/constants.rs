//! π and the logarithm of 2, worked out while the program is compiled.
//!
//! A sine of 1e300 needs π to more than a thousand digits after the binary point. They are not typed in from somewhere: all of them
//! follow from the series of the arc tangent, `1/n - 1/3n³ + 1/5n⁵ - …`, by Machin's formula (1706), and the logarithms from the same
//! series with every sign a plus.

use super::wide::{Wide, two_to};

/// A number from 0 up to 2^64, in words of 64 bits: the first is the whole part, the others follow the binary point.
#[derive(Clone, Copy)]
pub(super) struct Fixed<const N: usize>([u64; N]);

impl<const N: usize> Fixed<N> {
    const fn whole(x: u64) -> Self {
        let mut words = [0; N];
        words[0] = x;
        Self(words)
    }

    const fn plus(mut self, o: &Self) -> Self {
        let (mut i, mut carry) = (N, 0);
        while i > 0 {
            i -= 1;
            let sum = self.0[i] as u128 + o.0[i] as u128 + carry;
            self.0[i] = sum as u64;
            carry = sum >> 64;
        }
        self
    }

    const fn minus(mut self, o: &Self) -> Self {
        let (mut i, mut borrow) = (N, false);
        while i > 0 {
            i -= 1;
            let (part, below) = self.0[i].overflowing_sub(o.0[i]);
            let (part, below_again) = part.overflowing_sub(borrow as u64);
            self.0[i] = part;
            borrow = below || below_again;
        }
        self
    }

    const fn times(mut self, factor: u64) -> Self {
        let (mut i, mut carry) = (N, 0);
        while i > 0 {
            i -= 1;
            let product = self.0[i] as u128 * factor as u128 + carry;
            self.0[i] = product as u64;
            carry = product >> 64;
        }
        self
    }

    const fn over(mut self, divisor: u64) -> Self {
        let (mut i, mut left) = (0, 0);
        while i < N {
            let part = left << 64 | self.0[i] as u128;
            self.0[i] = (part / divisor as u128) as u64;
            left = part % divisor as u128;
            i += 1;
        }
        self
    }

    const fn is_below(&self, o: &Self) -> bool {
        let mut i = 0;
        while i < N - 1 && self.0[i] == o.0[i] {
            i += 1;
        }
        self.0[i] < o.0[i]
    }

    /// The arc tangent of `1/n`, or with `hyperbolic` its area tangent, to the last word but for some units.
    const fn arc(n: u64, hyperbolic: bool) -> Self {
        let zero = Self::whole(0);
        let mut power = Self::whole(1).over(n);
        let (mut sum, mut odd) = (power, 3);
        while zero.is_below(&power) {
            power = power.over(n * n);
            let term = power.over(odd);
            sum = if hyperbolic || odd % 4 == 1 { sum.plus(&term) } else { sum.minus(&term) };
            odd += 2;
        }
        sum
    }

    /// One divided by a number above one, bit by bit as on paper.
    const fn inverse(&self) -> Self {
        let mut quotient = Self::whole(0);
        let mut left = Self::whole(1);
        let mut bit = 64;
        while bit < 64 * N {
            left = left.times(2);
            if !left.is_below(self) {
                left = left.minus(self);
                quotient.0[bit / 64] |= 1 << (63 - bit % 64);
            }
            bit += 1;
        }
        quotient
    }

    /// 64 bits from a place on: place 63 is worth one, 64 a half, and so on.
    pub(super) const fn bits(&self, from: usize) -> u64 {
        let (word, shift) = (from / 64, from % 64);
        let next = if word + 1 < N { self.0[word + 1] } else { 0 };
        (((self.0[word] as u128) << 64 | next as u128) << shift >> 64) as u64
    }

    /// Up to 53 bits from a place on, as the float they are worth.
    pub(super) const fn piece(&self, from: usize, count: usize) -> f64 {
        (self.bits(from) >> (64 - count)) as f64 * two_to(64 - (from + count) as i32)
    }

    /// The number to 106 bits, given the place of its first.
    const fn wide(&self, first: usize) -> Wide {
        Wide::ordered_sum(self.piece(first, 53), self.piece(first + 53, 53))
    }
}

/// Enough for the largest float: 971 bits behind which its last bit reaches, 192 that are used, and some to spare.
const LONG: usize = 21;

/// π = 16·arctan(1/5) - 4·arctan(1/239).
pub(super) const PI_BITS: Fixed<LONG> = Fixed::arc(5, false).times(16).minus(&Fixed::arc(239, false).times(4));
/// How much of a turn a radian is: 1/2π.
pub(super) static TURNS: Fixed<LONG> = PI_BITS.times(2).inverse();
/// ln 2 = 2·artanh(1/3).
pub(super) const LN_2_BITS: Fixed<4> = Fixed::arc(3, true).times(2);

pub(super) const PI: Wide = PI_BITS.wide(62);
pub(super) const LN_2: Wide = LN_2_BITS.wide(64);
