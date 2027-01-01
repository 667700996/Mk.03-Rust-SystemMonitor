//! A slow second opinion: floats of any length, and the functions in the plainest way there is.
//!
//! Nothing here is shared with what it judges. No table, no pair of floats: integers in words, Taylor's series after halving,
//! Newton's iteration for the inverses, and π by a formula of Euler's instead of Machin's.

extern crate std;
use core::cmp::Ordering;
use std::vec;

/// Terms this small no longer matter to the digits that are asked for.
const ENOUGH: i64 = -300;

/// `± 0.words · 2^exponent`, the first bit set; all words zero for zero.
#[derive(Clone, Copy, Debug)]
pub(super) struct Big<const W: usize> {
    negative: bool,
    exponent: i64,
    words: [u64; W],
}

impl<const W: usize> Big<W> {
    const ZERO: Self = Self { negative: false, exponent: 0, words: [0; W] };

    fn normal(negative: bool, exponent: i64, mut words: [u64; W]) -> Self {
        let Some(first) = words.iter().position(|w| *w != 0) else { return Self::ZERO };
        words.rotate_left(first);
        let zeros = words[0].leading_zeros();
        for i in 0..W {
            words[i] = words[i] << zeros | words.get(i + 1).map_or(0, |w| w.unbounded_shr(64 - zeros));
        }
        Self { negative, exponent: exponent - 64 * first as i64 - i64::from(zeros), words }
    }

    pub(super) fn from(x: f64) -> Self {
        let (field, fraction) = ((x.to_bits() >> 52 & 0x7FF) as i64, x.to_bits() & ((1 << 52) - 1));
        let mut words = [0; W];
        words[0] = if field == 0 { fraction } else { fraction | 1 << 52 };
        Self::normal(x < 0.0, field.max(1) - 1075 + 64, words)
    }

    /// Near enough to be printed, or to be compared with a bound.
    pub(super) fn to_f64(self) -> f64 {
        let exponent = (self.exponent - 64).clamp(-1200, 1200) as i32;
        let size = self.words[0] as f64 * 2.0_f64.powi(exponent / 2) * 2.0_f64.powi(exponent - exponent / 2);
        if self.negative { -size } else { size }
    }

    pub(super) fn negated(self) -> Self {
        Self { negative: !self.negative, ..self }
    }

    pub(super) fn doubled(self, times: i64) -> Self {
        Self { exponent: self.exponent + times, ..self }
    }

    fn is_zero(&self) -> bool {
        self.words[0] == 0
    }

    pub(super) fn plus(self, o: Self) -> Self {
        if self.is_zero() || o.is_zero() {
            return if self.is_zero() { o } else { self };
        }
        let (large, small) = if (self.exponent, self.words) >= (o.exponent, o.words) { (self, o) } else { (o, self) };
        let apart = (large.exponent - small.exponent).min(64 * W as i64) as usize;
        let shifted = |i: usize| {
            let word = |back: usize| if i >= back { small.words[i - back] } else { 0 };
            word(apart / 64).unbounded_shr(apart as u32 % 64)
                | word(apart / 64 + 1).unbounded_shl(64 - apart as u32 % 64)
        };
        let (mut words, mut carry) = (large.words, false);
        for i in (0..W).rev() {
            let step = if large.negative == small.negative { u64::overflowing_add } else { u64::overflowing_sub };
            let (part, over) = step(words[i], shifted(i));
            let (part, over_again) = step(part, u64::from(carry));
            (words[i], carry) = (part, over || over_again);
        }
        if carry {
            for i in (0..W).rev() {
                words[i] = words[i] >> 1 | if i == 0 { 1 << 63 } else { words[i - 1] << 63 };
            }
        }
        Self::normal(large.negative, large.exponent + i64::from(carry), words)
    }

    pub(super) fn minus(self, o: Self) -> Self {
        self.plus(o.negated())
    }

    pub(super) fn times(self, o: Self) -> Self {
        let mut product = vec![0_u64; 2 * W];
        for i in (0..W).rev() {
            let mut carry = 0;
            for j in (0..W).rev() {
                let sum = u128::from(self.words[i]) * u128::from(o.words[j]) + u128::from(product[i + j + 1]) + carry;
                product[i + j + 1] = sum as u64;
                carry = sum >> 64;
            }
            product[i] = carry as u64;
        }
        let mut words = [0; W];
        words.copy_from_slice(&product[..W]);
        Self::normal(self.negative != o.negative, self.exponent + o.exponent, words)
    }

    /// Divided by a small number.
    fn shared_by(mut self, n: u64) -> Self {
        let mut left = 0;
        for word in &mut self.words {
            let part = left << 64 | u128::from(*word);
            *word = (part / u128::from(n)) as u64;
            left = part % u128::from(n);
        }
        Self::normal(self.negative, self.exponent, self.words)
    }

    /// Divided bit by bit.
    pub(super) fn over(self, o: Self) -> Self {
        let (mut left, mut above, mut quotient) = (self.words, false, [0; W]);
        for bit in 0..64 * W {
            if above || left.cmp(&o.words) != Ordering::Less {
                let mut borrow = false;
                for i in (0..W).rev() {
                    let (part, under) = left[i].overflowing_sub(o.words[i]);
                    let (part, under_again) = part.overflowing_sub(u64::from(borrow));
                    (left[i], borrow) = (part, under || under_again);
                }
                quotient[bit / 64] |= 1 << (63 - bit % 64);
            }
            above = left[0] >> 63 == 1;
            for i in 0..W {
                left[i] = left[i] << 1 | left.get(i + 1).map_or(0, |w| w >> 63);
            }
        }
        Self::normal(self.negative != o.negative, self.exponent - o.exponent + 1, quotient)
    }

    /// Without what is behind the point, and whether that is odd.
    fn whole(mut self) -> (Self, bool) {
        for (i, word) in self.words.iter_mut().enumerate() {
            let kept = (self.exponent - 64 * i as i64).clamp(0, 64) as u32;
            *word &= u64::MAX.unbounded_shl(64 - kept);
        }
        let last = self.exponent - 1;
        let odd = last >= 0 && self.words[last as usize / 64] >> (63 - last % 64) & 1 == 1;
        (Self::normal(self.negative, self.exponent, self.words), odd)
    }

    /// `first · (1 + x/(n·(n+1)…) + …)`: the sum of terms each of which is the last times `x` over `divisor(n)`.
    fn series(first: Self, x: Self, divisor: impl Fn(u64) -> u64) -> Self {
        let (mut term, mut sum, mut n) = (first, first, 1);
        while !term.is_zero() && term.exponent > ENOUGH + first.exponent {
            term = term.times(x).shared_by(divisor(n));
            sum = sum.plus(term);
            n += 1;
        }
        sum
    }

    pub(super) fn exp(self) -> Self {
        let small = Self::series(Self::from(1.0), self.doubled(-20), |n| n);
        (0..20).fold(small, |power, _| power.times(power))
    }

    /// The logarithm, by Halley's iteration from a guess that is right to 40 bits.
    pub(super) fn ln(self, guess: f64) -> Self {
        (0..2).fold(Self::from(guess), |log, _| {
            let power = log.exp();
            log.plus(self.minus(power).over(self.plus(power)).doubled(1))
        })
    }

    pub(super) fn root(self, guess: f64) -> Self {
        (0..3).fold(Self::from(guess), |root, _| root.plus(self.over(root)).doubled(-1))
    }

    /// π = 20·arctan(1/7) + 8·arctan(3/79).
    pub(super) fn pi() -> Self {
        let arc = |top: u64, bottom: u64| {
            let mut power = Self::from(top as f64).shared_by(bottom);
            let (mut sum, mut odd) = (power, 1);
            while power.exponent > -64 * W as i64 {
                power = power.times(Self::from((top * top) as f64)).shared_by(bottom * bottom).negated();
                odd += 2;
                sum = sum.plus(power.shared_by(odd));
            }
            sum
        };
        arc(1, 7).times(Self::from(20.0)).plus(arc(3, 79).doubled(3))
    }

    pub(super) fn sin_cos(self, pi: Self) -> (Self, Self) {
        let (halves, odd) = self.over(pi).whole();
        let rest = self.minus(halves.times(pi));
        let square = rest.times(rest).negated();
        let sine = Self::series(rest, square, |n| 2 * n * (2 * n + 1));
        let cosine = Self::series(Self::from(1.0), square, |n| 2 * n * (2 * n - 1));
        if odd { (sine.negated(), cosine.negated()) } else { (sine, cosine) }
    }

    /// The angle at which the point `(x, y)` is seen, from a guess: turned back by it, the point is seen at what is missing.
    pub(super) fn angle(y: Self, x: Self, guess: f64, pi: Self) -> Self {
        (0..2).fold(Self::from(guess), |angle, _| {
            let (sine, cosine) = angle.sin_cos(pi);
            let across = y.times(cosine).minus(x.times(sine));
            angle.plus(across.over(x.times(cosine).plus(y.times(sine))))
        })
    }

    /// How far a float is from this number, in units of the float's last place.
    pub(super) fn ulps_to(self, x: f64) -> f64 {
        let last_place = ((x.to_bits() >> 52 & 0x7FF) as i64).max(1) - 1075;
        self.minus(Self::from(x)).doubled(-last_place).to_f64().abs()
    }
}
