//! How likely something is: Student's distribution, and the functions under it.
//!
//! Whoever learns a mean and a spread from a few numbers and foretells the next one has to say by how much it may
//! miss. With a known spread that would be the normal distribution. With one that was itself learned from `n` numbers it
//! is Student's with `n` degrees of freedom, whose tails are the fatter the less has been seen.

use crate::real::{exp, ln, ln_1p};
use omni_core::math::abs;

/// The logarithm of the gamma function, for `x` above 0.
///
/// Stirling's series, which gets better the larger `x` is; so a small one is moved up first, by `Γ(x + 1) = x Γ(x)`.
#[must_use]
pub fn ln_gamma(x: f64) -> f64 {
    /// Bernoulli's numbers of even order, `B₂ₖ / (2k (2k − 1))`.
    const SERIES: [f64; 7] =
        [1.0 / 12.0, -1.0 / 360.0, 1.0 / 1260.0, -1.0 / 1680.0, 1.0 / 1188.0, -691.0 / 360_360.0, 1.0 / 156.0];
    /// Half the logarithm of a full turn.
    const HALF_LN_TURN: f64 = 0.918_938_533_204_672_8;
    let (mut x, mut below) = (x, 1.0);
    while x < 12.0 {
        below *= x;
        x += 1.0;
    }
    let square = 1.0 / (x * x);
    let tail = SERIES.iter().rev().fold(0.0, |sum, term| sum * square + term) / x;
    (x - 0.5) * ln(x) - x + HALF_LN_TURN + tail - ln(below)
}

/// Which part of Euler's integral `∫ tᵃ⁻¹ (1 − t)ᵇ⁻¹ dt` from 0 to 1 lies below `x`: the regularised incomplete beta
/// function, for `a` and `b` above 0. `rest` is `1 − x`, which the caller often knows better than a subtraction would, and `whole` the
/// logarithm of the integral up to 1.
fn beta_part(a: f64, b: f64, x: f64, rest: f64, whole: f64) -> f64 {
    if x <= 0.0 || rest <= 0.0 {
        return if x <= 0.0 { 0.0 } else { 1.0 };
    }
    // The fraction converges quickly below the mean. Beyond it the other end is asked.
    if x * (a + b + 2.0) > a + 1.0 { 1.0 - lower_part(b, a, rest, x, whole) } else { lower_part(a, b, x, rest, whole) }
}

/// The same below the mean, by Gauss's continued fraction, worked out from the front (Lentz, 1976).
fn lower_part(a: f64, b: f64, x: f64, rest: f64, whole: f64) -> f64 {
    /// Stands for 0 where one is divided by.
    const TINY: f64 = 1e-300;
    let front = exp(a * ln(x) + b * ln(rest) - whole) / a;
    let safe = |v: f64| if abs(v) < TINY { TINY } else { v };
    let (mut value, mut c, mut d) = (1.0, 1.0, 0.0);
    // It takes some √(a + b) steps; so many are enough for a million.
    for step in 0..2_000 {
        let m = f64::from(step / 2);
        let term = match step {
            0 => 1.0,
            _ if step % 2 == 0 => m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m)),
            _ => -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0)),
        };
        d = 1.0 / safe(1.0 + term * d);
        c = safe(1.0 + term / c);
        value *= c * d;
        if abs(c * d - 1.0) < 1e-15 {
            break;
        }
    }
    front * (value - 1.0)
}

/// Student's distribution with so many degrees of freedom, around 0 and as wide as 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Student {
    freedom: f64,
    /// The logarithm of the density at 0.
    peak: f64,
    /// That of Euler's integral behind the tails.
    whole: f64,
}

impl Student {
    /// The one with `freedom` degrees of freedom, which is above 0.
    #[must_use]
    pub fn new(freedom: f64) -> Self {
        const HALF_LN_PI: f64 = 0.572_364_942_924_700_1; // that is, ln Γ(½)
        let whole = ln_gamma(freedom / 2.0) + HALF_LN_PI - ln_gamma(f64::midpoint(freedom, 1.0));
        Self { freedom, peak: -whole - 0.5 * ln(freedom), whole }
    }

    /// The logarithm of the density at `x`.
    #[must_use]
    pub fn ln_density(&self, x: f64) -> f64 {
        self.peak - f64::midpoint(self.freedom, 1.0) * ln_1p(x * x / self.freedom)
    }

    /// How likely a value above `x` is.
    #[must_use]
    pub fn above(&self, x: f64) -> f64 {
        let sum = self.freedom + x * x;
        let both = beta_part(self.freedom / 2.0, 0.5, self.freedom / sum, x * x / sum, self.whole);
        if x < 0.0 { 1.0 - 0.5 * both } else { 0.5 * both }
    }

    /// How likely a value between `low` and `high` is. Far out it is a small number and not the difference of two
    /// large ones.
    #[must_use]
    pub fn between(&self, low: f64, high: f64) -> f64 {
        if low < 0.0 && high <= 0.0 { self.above(-high) - self.above(-low) } else { self.above(low) - self.above(high) }
    }

    /// The value that so large a share of all lies above, for a share between 0 and 1.
    #[must_use]
    pub fn exceeded_by(&self, share: f64) -> f64 {
        if share > 0.5 {
            return -self.exceeded_by(1.0 - share);
        }
        let mut high = 1.0;
        while self.above(high) > share {
            high *= 2.0;
        }
        // Newton's steps, and halves where one would leave the range that is known to hold it.
        let (mut low, mut x) = (0.0, high / 2.0);
        for _ in 0..200 {
            let over = self.above(x) - share;
            if over > 0.0 {
                low = x;
            } else {
                high = x;
            }
            let next = x + over * exp(-self.ln_density(x));
            let next = if next > low && next < high { next } else { f64::midpoint(low, high) };
            if abs(next - x) <= 1e-14 * x + 1e-300 {
                break;
            }
            x = next;
        }
        x
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use proptest::prelude::*;
    use std::f64::consts::PI;

    /// Of whole numbers the gamma function is a factorial, and of halves one with a root of π.
    #[test]
    fn gamma_is_the_factorial_and_goes_on_between() {
        let (mut whole, mut half) = (0.0f64, PI.sqrt().ln());
        for n in 1..=170 {
            let n = f64::from(n);
            for (x, truth) in [(n, whole), (n - 0.5, half)] {
                let error = (ln_gamma(x) - truth).abs();
                assert!(error <= 2e-14 * truth.abs().max(1.0), "{x}: {error:e}");
            }
            whole += n.ln();
            half += (n - 0.5).ln();
        }
    }

    /// For few degrees of freedom the integral has a closed form.
    #[test]
    fn students_tail_equals_its_closed_forms() {
        for i in -400..=400 {
            let x = f64::from(i) / 20.0;
            let truth = [
                (1.0, 0.5 - x.atan() / PI),
                (2.0, 0.5 - x / (2.0 * (2.0 + x * x).sqrt())),
                (3.0, 0.5 - ((x / 3f64.sqrt()).atan() + x * 3f64.sqrt() / (3.0 + x * x)) / PI),
                (4.0, 0.5 - x * (6.0 + x * x) / (2.0 * (4.0 + x * x).powf(1.5))),
            ];
            for (freedom, truth) in truth {
                let error = (Student::new(freedom).above(x) - truth).abs();
                assert!(error < 3e-14, "{freedom} at {x}: {error:e}");
            }
        }
    }

    /// Far out the closed forms above lose all their digits, and the series of the tail has them.
    #[test]
    fn a_small_chance_has_as_many_digits_as_a_large_one() {
        // With two degrees of freedom and u = 2 / x²: ½ (1 − 1 / √(1 + u)) = u/4 − 3u²/16 + 5u³/32 − …
        for x in [1e3, 1e5, 1e8] {
            let u = 2.0 / (x * x);
            let truth = u / 4.0 - 3.0 * u * u / 16.0 + 5.0 * u * u * u / 32.0;
            let ours = Student::new(2.0).above(x);
            assert!((ours / truth - 1.0).abs() < 1e-12, "{x}: {ours:e}, {truth:e}");
        }
    }

    #[test]
    fn with_much_freedom_it_is_normal() {
        let normal = [(1.0, 0.158_655_253_931_457), (1.959_963_984_540_054, 0.025), (4.0, 3.167_124_183_311_99e-5)];
        for (x, tail) in normal {
            // The difference falls with the freedom.
            assert!((Student::new(1e7).above(x) / tail - 1.0).abs() < 1e-5, "{x}");
        }
    }

    #[test]
    fn at_the_ends_there_is_nothing_or_all() {
        assert_eq!((beta_part(2.0, 3.0, 0.0, 1.0, 0.0), beta_part(2.0, 3.0, 1.0, 0.0, 0.0)), (0.0, 1.0));
        let t = Student::new(3.0);
        assert_eq!(
            (t.above(0.0), t.above(f64::MAX.sqrt() / 2.0) < 1e-300, t.exceeded_by(0.5) < 1e-30),
            (0.5, true, true)
        );
    }

    /// The logarithm of Euler's integral up to 1.
    fn whole(a: f64, b: f64) -> f64 {
        ln_gamma(a) + ln_gamma(b) - ln_gamma(a + b)
    }

    proptest! {
        /// The part below grows as the density says: compared with Simpson's rule over the density itself.
        #[test]
        fn what_lies_between_is_the_area_under_the_density(
            freedom in 1u32..200, from in -8.0f64..8.0, wide in 0.01f64..3.0,
        ) {
            let t = Student::new(f64::from(freedom));
            let steps = 2_000;
            let h = wide / f64::from(steps);
            let weight = |i| if i == 0 || i == steps { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
            let area: f64 = (0..=steps).map(|i| weight(i) * t.ln_density(from + f64::from(i) * h).exp()).sum::<f64>() * h / 3.0;
            let ours = t.between(from, from + wide);
            prop_assert!((ours - area).abs() < 1e-12 + 1e-10 * area, "{} and {}", ours, area);
        }

        #[test]
        fn the_two_ends_of_beta_make_up_the_whole(a in 0.1f64..300.0, b in 0.1f64..300.0, x in 0.0f64..1.0) {
            let all = whole(a, b);
            let (low, high) = (beta_part(a, b, x, 1.0 - x, all), beta_part(b, a, 1.0 - x, x, all));
            prop_assert!((low + high - 1.0).abs() < 1e-12 && (0.0..=1.0).contains(&low), "{} and {}", low, high);
            // From one a to the next: Iₓ(a + 1, b) = Iₓ(a, b) − xᵃ (1 − x)ᵇ / (a B(a, b)).
            let step = (a * x.ln() + b * (1.0 - x).ln() - all).exp() / a;
            let next = beta_part(a + 1.0, b, x, 1.0 - x, whole(a + 1.0, b));
            prop_assert!((low - step - next).abs() < 1e-12, "{} less {} is not {}", low, step, next);
        }

        #[test]
        fn a_share_leads_to_a_value_and_back(freedom in 1u32..500, share in 1e-9f64..1.0) {
            let t = Student::new(f64::from(freedom));
            let x = t.exceeded_by(share);
            prop_assert!((t.above(x) / share - 1.0).abs() < 1e-9, "{} leads to {}", share, t.above(x));
        }
    }

    #[test]
    fn what_lies_far_to_the_left_is_as_exact_as_what_lies_far_to_the_right() {
        for freedom in [3.0, 12.0, 80.0] {
            let t = Student::new(freedom);
            for (low, high) in [(20.0, 21.0), (40.0, 50.0), (200.0, 1e3)] {
                assert_eq!(
                    t.between(-high, -low).to_bits(),
                    t.between(low, high).to_bits(),
                    "{freedom}: {low}..{high}"
                );
                assert!(t.between(-high, -low) > 0.0, "{freedom}: {low}..{high}");
            }
        }
    }
}
