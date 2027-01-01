//! Elementary functions.
//!
//! `core` has none of these, and what a platform's library has differs from machine to machine in the last digit. These come
//! to the same bits everywhere: they use nothing but the four operations, which IEEE 754 fixes to the last bit, and no fused
//! multiply-add, which some machines lack. All tables and constants are worked out while the program is compiled.
//!
//! A result that is the nearest float to the truth is off by up to half a unit in the last place. Beside numbers of 320 bits from
//! other algorithms (`real/oracle.rs`), with 200 000 arguments for each function, the largest errors found were:
//!
//! | units | functions |
//! |---|---|
//! | 0.501 | `sqrt` (always the nearest), `cbrt`, `ln`, `ln_1p`, `sin_cos`, `cos`, `tan`, `asin` |
//! | 0.503 | `exp_m1` |
//! | 0.509 | `exp` |
//! | 0.511 | `pow`, where a number near one is raised to a large power |
//!
//! Zeros keep their sign, infinities and what is no number are treated as IEEE 754 has it, and results too small for all their digits are
//! still rounded only once. Where a picture is drawn and seven digits do, [`swift`] is several times quicker.
//!
//! ```
//! use omni_maths::real::{asin, exp, ln, sin_cos};
//!
//! assert_eq!(sin_cos(1e22).0, -0.8522008497671888); // some 1.6e21 turns, and not a digit lost
//! assert_eq!(ln(exp(1.0)), 1.0);
//! assert_eq!(asin(-1.0), -core::f64::consts::FRAC_PI_2);
//! ```

pub use circle::{asin, cos, sin_cos, tan};
pub use exponential::{exp, exp_m1, ln, ln_1p, pow};
pub use omni_core::math::sqrt;
pub use roots::cbrt;

mod circle;
mod constants;
mod exponential;
#[cfg(test)]
mod oracle;
mod roots;
pub mod swift;
#[cfg(test)]
mod tests;
mod wide;

/// The nearest whole number to an `x` below 2^51, twice; of two that are as near the even one. Adding a large number pushes
/// the digits behind the point out of the float, which is quicker than asking.
fn nearest(x: f64) -> (i64, f64) {
    const LARGE: f64 = 1.5 * wide::two_to(52);
    let whole = (x + LARGE) - LARGE;
    (whole as i64, whole)
}
