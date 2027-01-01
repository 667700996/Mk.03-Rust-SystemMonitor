//! The cube root.

use super::wide::{Wide, split_exponent, two_to};

/// The cube root, of negative numbers too.
pub fn cbrt(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let (unit, exponent) = split_exponent(x.abs());
    let cube = unit * two_to(exponent.rem_euclid(3));
    // A third of the bit pattern is nearly a third of the logarithm. With this constant it is within 5 %…
    let mut root = f64::from_bits(cube.to_bits() / 3 + 0x2A9F_7893_0000_0000);
    // …Halley's step makes that 1e-4 and then 1e-12, and one of Newton's, with an exact cube, more than a float can hold.
    for _ in 0..2 {
        let third = root * root * root;
        root *= (third + 2.0 * cube) / (2.0 * third + cube);
    }
    let missing = Wide::exact(cube).minus(Wide::product(root, root).times_float(root)).hi;
    Wide::ordered_sum(root, missing / (3.0 * root * root)).at_exponent(exponent.div_euclid(3)).copysign(x)
}
