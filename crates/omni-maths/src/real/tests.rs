extern crate std;

use super::oracle::Big;
use super::*;
use core::f64::consts;
use omni_core::{Pcg32, rng::mix64};
use proptest::prelude::*;

/// 320 bits: five times what a float holds.
type Real = Big<5>;

type Of1 = fn(f64) -> f64;
type Of2 = fn(f64, f64) -> f64;
/// Draws where to try a function, and gives that, our answer and the truth.
type Attempt<'a> = &'a dyn Fn(&mut Pcg32) -> ((f64, f64), f64, Real);
/// A function of one number: its name, ours, the truth from the argument and our answer as a first guess, and where to try it.
type Unary = (&'static str, Of1, fn(Real, f64) -> Real, fn(&mut Pcg32) -> f64);
/// The same of two.
type Binary = (&'static str, Of2, fn(Real, Real, f64) -> Real, fn(&mut Pcg32) -> (f64, f64));

/// A number whose size is drawn evenly from all orders of magnitude between two.
fn sized(rng: &mut Pcg32, from: f64, to: f64) -> f64 {
    exp(ln(from) + (ln(to) - ln(from)) * rng.next_f64())
}

/// The same with either sign.
fn signed(rng: &mut Pcg32, from: f64, to: f64) -> f64 {
    sized(rng, from, to).copysign(rng.next_f64() - 0.5)
}

/// One of two ways to draw a number.
fn either(rng: &mut Pcg32, this: fn(&mut Pcg32) -> f64, that: fn(&mut Pcg32) -> f64) -> f64 {
    if rng.below(2) == 0 { this(rng) } else { that(rng) }
}

/// Any size at all, or near one, where a logarithm is near zero.
fn for_a_logarithm(rng: &mut Pcg32) -> f64 {
    either(rng, |r| sized(r, 5e-324, 1.7e308), |r| 1.0 + signed(r, 1e-16, 0.5))
}

/// Anything up to a hundred thousand, or a float next to a multiple of a quarter turn, where nearly everything cancels.
fn for_a_sine(rng: &mut Pcg32) -> f64 {
    either(rng, |r| signed(r, 1e-9, 1e5), |r| f64::from(r.below(60_000)) * consts::FRAC_PI_2)
}

fn for_an_arc(rng: &mut Pcg32) -> f64 {
    either(rng, |r| signed(r, 1e-9, 1.0), |r| (1.0 - sized(r, 1e-16, 0.5)).copysign(r.next_f64() - 0.5))
}

fn one() -> Real {
    Real::from(1.0)
}

/// The other short side of a triangle whose long side is one.
fn leg(x: Real) -> Real {
    let square = one().minus(x.times(x));
    if square.to_f64() == 0.0 { square } else { square.root(square.to_f64().sqrt()) }
}

/// Where `y³` is nearly `x` the cube root is `(x - y³)/3y²` away, but for the square of that.
fn cube_root(x: Real, y: f64) -> Real {
    let (y, square) = (Real::from(y), Real::from(y).times(Real::from(y)));
    y.plus(x.minus(square.times(y)).over(square.times(Real::from(3.0))))
}

fn tangent(x: Real) -> Real {
    let (sine, cosine) = x.sin_cos(Real::pi());
    sine.over(cosine)
}

const UNARY: [Unary; 10] = [
    ("exp", exp, |x, _| x.exp(), |r| either(r, |r| signed(r, 1e-10, 709.7), |r| -sized(r, 708.4, 712.0))),
    (
        "exp_m1",
        exp_m1,
        |x, _| x.exp().minus(one()),
        |r| either(r, |r| signed(r, 1e-17, 709.7), |r| signed(r, 4e-3, 5.4e-3)),
    ),
    ("ln", ln, |x, y| x.ln(y), for_a_logarithm),
    ("ln_1p", ln_1p, |x, y| one().plus(x).ln(y), |r| either(r, |r| signed(r, 1e-17, 0.999), |r| sized(r, 0.5, 1e300))),
    ("sin_cos", |x| sin_cos(x).0, |x, _| x.sin_cos(Real::pi()).0, for_a_sine),
    ("cos", cos, |x, _| x.sin_cos(Real::pi()).1, for_a_sine),
    ("tan", tan, |x, _| tangent(x), for_a_sine),
    ("asin", asin, |x, y| Real::angle(x, leg(x), y, Real::pi()), for_an_arc),
    ("cbrt", cbrt, cube_root, |r| signed(r, 5e-324, 1.7e308)),
    ("sqrt", sqrt, Real::root, |r| sized(r, 5e-324, 1.7e308)),
];

const BINARY: [Binary; 2] = [
    (
        "pow",
        pow,
        |x, y, _| x.ln(ln(x.to_f64())).times(y).exp(),
        |r| {
            let x = for_a_logarithm(r);
            (x, if x == 1.0 { 0.5 } else { signed(r, 1e-3, 709.0) / ln(x) })
        },
    ),
    (
        "pow of nearly one",
        pow,
        |x, y, _| x.ln(ln(x.to_f64())).times(y).exp(),
        |r| {
            let x = 1.0 + signed(r, 1e-3, 5e-3);
            (x, signed(r, 300.0, 709.0) / ln(x))
        },
    ),
];

/// The largest error of so many tries, in units of the last place, and where: to be told and to stay below the bound.
fn survey(tries: u32, tell: fn(&str, f64, (f64, f64))) {
    let worst = |name: &str, attempt: Attempt<'_>| {
        let mut rng = Pcg32::new(0x5EED, name.len() as u64);
        let mut worst = (0.0, (0.0, 0.0));
        for _ in 0..tries {
            let (at, ours, truth) = attempt(&mut rng);
            let error = truth.ulps_to(ours);
            if error.is_nan() || error > worst.0 {
                worst = (error, at);
            }
        }
        tell(name, worst.0, worst.1);
        assert!(worst.0 < BOUND, "{name} is {} units off at {:e}", worst.0, worst.1.0);
    };
    for (name, ours, truth, pick) in UNARY {
        worst(name, &|rng| {
            let x = pick(rng);
            ((x, 0.0), ours(x), truth(Real::from(x), ours(x)))
        });
    }
    for (name, ours, truth, pick) in BINARY {
        worst(name, &|rng| {
            let (x, y) = pick(rng);
            ((x, y), ours(x, y), truth(Real::from(x), Real::from(y), ours(x, y)))
        });
    }
}

/// Half a unit is what rounding costs; all else together may cost a fiftieth of a unit.
const BOUND: f64 = 0.52;

#[test]
fn errors_stay_near_half_a_unit() {
    survey(250, |_, _, _| ());
}

/// Prints the figures of the module's documentation; to be run in release mode.
#[test]
#[ignore = "takes minutes"]
fn long_survey() {
    survey(200_000, |name, error, at| std::println!("{name:8} {error:.4} at {:e}, {:e}", at.0, at.1));
}

/// Angles of which next to nothing is left, or whose digits all lie far before the point: 1536 bits hold them, turns and all.
#[test]
fn hard_and_huge_angles_are_reduced_exactly() {
    let pi = Big::<24>::pi();
    let mut rng = Pcg32::new(1, 1);
    // The float that comes nearest of all to a multiple of a quarter turn, from J.-M. Muller, Elementary Functions, ch. 11.
    let hardest = 6_381_956_970_095_103.0 * wide::two_to(797);
    // And those that π in three pieces would do for were they not so near to a multiple.
    let gap = |x: f64| sin_cos(x).0.abs().min(cos(x).abs());
    let multiples = (1..32_000).map(|n| constants::PI.shifted(0.5).times_float(f64::from(n)).hi);
    let near = multiples.filter(|x| gap(*x) < 1e-19 * x);
    let drawn = (0..60).map(|_| signed(&mut rng, 1e4, 1.7e308));
    for x in [hardest, -hardest, f64::MAX, 1e22].into_iter().chain(drawn).chain(near) {
        let (sine, cosine) = Big::from(x).sin_cos(pi);
        let ours = sin_cos(x);
        assert_eq!(cos(x), ours.1);
        for (truth, ours) in [(sine, ours.0), (cosine, ours.1), (sine.over(cosine), tan(x))] {
            assert!(truth.ulps_to(ours) < BOUND, "{ours:e} at {x:e}");
        }
    }
    assert_eq!(cos(hardest), -4.687_165_924_254_628e-19);
    assert_eq!(sin_cos(1e22).0, -0.852_200_849_767_188_8);
    assert_eq!(cos(1e22), 0.523_214_785_395_139);
    assert_eq!(sin_cos(consts::PI).0, 1.224_646_799_147_353_2e-16);
}

/// The unary functions, each beside that of the standard library.
const PAIRS: [(Of1, Of1); 10] = [
    (exp, f64::exp),
    (exp_m1, f64::exp_m1),
    (ln, f64::ln),
    (ln_1p, f64::ln_1p),
    (|x| sin_cos(x).0, f64::sin),
    (cos, f64::cos),
    (tan, f64::tan),
    (asin, f64::asin),
    (cbrt, f64::cbrt),
    (sqrt, f64::sqrt),
];

/// Two results that differ by some units in the last place at most; signs, infinities and what is no number have to be the same.
fn agree(a: f64, b: f64, units: u64) -> bool {
    let near = a.to_bits().abs_diff(b.to_bits()) <= if a.is_finite() && b.is_finite() { units } else { 0 };
    a.is_nan() && b.is_nan() || a.is_sign_negative() == b.is_sign_negative() && near
}

#[test]
fn special_values() {
    const NAN: f64 = f64::NAN;
    const INF: f64 = f64::INFINITY;
    let ends = [0.0, -0.0, 1.0, -1.0, INF, -INF, NAN, 5e-324, -5e-324, f64::MIN_POSITIVE, f64::MAX, f64::MIN];
    for (i, (ours, theirs)) in PAIRS.iter().enumerate() {
        for x in ends {
            assert!(agree(ours(x), theirs(x), 1), "function {i} at {x:e}: {:e}, not {:e}", ours(x), theirs(x));
        }
    }
    // IEEE 754-2019, 9.2.1: what a power is where arithmetic alone does not say.
    let powers = [
        (NAN, 0.0, 1.0),
        (1.0, NAN, 1.0),
        (NAN, 1.0, NAN),
        (-1.0, INF, 1.0),
        (-0.0, -3.0, -INF),
        (-0.0, -2.0, INF),
        (-0.0, 3.0, -0.0),
        (-0.0, 0.5, 0.0),
        (0.5, -INF, INF),
        (-2.0, -INF, 0.0),
        (-2.0, INF, INF),
        (-INF, 3.0, -INF),
        (-INF, -3.0, -0.0),
        (-INF, 0.5, INF),
        (INF, -1.0, 0.0),
        (-8.0, 1.0 / 3.0, NAN),
        (-2.0, 3.0, -8.0),
        (-2.0, 1e300, INF),
        (1.000_000_000_000_000_2, 1e300, INF),
        (0.999_999_999_999_999_9, f64::MAX, 0.0),
        (-1.0, 9_007_199_254_740_991.0, -1.0),
    ];
    for (x, y, expected) in powers {
        assert!(agree(pow(x, y), expected, 0), "{x:e} to the {y:e}: {:e}", pow(x, y));
    }
}

/// Where the answer is a float it has to be that float.
#[test]
fn exact_answers_are_exact() {
    for n in 1..2000 {
        let x = f64::from(n);
        assert_eq!((cbrt(x * x * x), cbrt(-x * x * x)), (x, -x));
        assert_eq!((pow(-x, 3.0), pow(x * x, 0.5)), (-x * x * x, x));
    }
}

/// Where one entry of a table ends and the next begins two different sums have to meet without a step back.
#[test]
fn no_step_back_between_table_entries() {
    let borders: [(Of1, f64, f64, u32); 6] = [
        (exp, consts::LN_2 / 64.0, 0.0, 2000),
        (exp_m1, consts::LN_2 / 64.0, 0.0, 2000),
        (ln, 1.0 / 128.0, 1.0, 128),
        (ln, 1.0 / 256.0, 0.5, 128),
        (|x| sin_cos(x).0, consts::PI / 64.0, 0.0, 31),
        (tan, consts::PI / 64.0, 0.0, 31),
    ];
    for (i, (function, step, from, count)) in borders.iter().enumerate() {
        for entry in 0..*count {
            let border = from + (f64::from(entry) + 0.5) * step;
            let around = (0..40).map(|n| function(f64::from_bits(border.to_bits() - 20 + n)));
            assert!(around.is_sorted(), "function {i} falls near {border}");
        }
    }
}

/// Every machine that runs the tests has to come to this same number: it depends on every bit of a hundred thousand results.
#[test]
fn the_same_bits_everywhere() {
    let mut rng = Pcg32::new(7, 7);
    let mut digest = 0;
    let mut note = |x: f64| digest = mix64(digest ^ if x.is_nan() { 0 } else { x.to_bits() });
    for _ in 0..4000 {
        let (any, small) = (f64::from_bits(rng.next_u64()), 40.0 * rng.next_f64() - 20.0);
        for x in [any, small] {
            PAIRS.iter().for_each(|(ours, _)| note(ours(x)));
            note(pow(x.abs(), small));
            [swift::exp(x), swift::pow(x.abs(), small), swift::sin_cos(x).0, swift::sqrt(x)].map(&mut note);
        }
    }
    assert_eq!(digest, 0xe0ba_f3aa_b721_4cbc);
}

/// How far `x` is from `truth`, as a part of it.
fn relative(x: f64, truth: f64) -> f64 {
    if x == truth { 0.0 } else { ((x - truth) / truth).abs() }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// The standard library's functions come from the platform and may be some units off, but not where it counts.
    #[test]
    fn near_the_standard_library_everywhere(x in proptest::num::f64::ANY, y in proptest::num::f64::ANY, small in -30.0..30.0) {
        for x in [x, small] {
            for (i, (ours, theirs)) in PAIRS.iter().enumerate() {
                prop_assert!(agree(ours(x), theirs(x), 4), "function {} at {:e}", i, x);
            }
            for y in [y, small] {
                prop_assert!(agree(pow(x, y), x.powf(y), 4));
            }
        }
    }

    #[test]
    fn swift_ones_are_right_to_seven_digits(x in -740.0..740.0, turn in -2e6..2e6, size in proptest::num::f64::POSITIVE) {
        prop_assert!(relative(swift::exp(x), exp(x)) < 1e-7);
        prop_assert!(relative(swift::sqrt(size), sqrt(size)) < 1e-7);
        let power = x / ln(size);
        prop_assert!(relative(swift::pow(size, power), pow(size, power)) < 1e-7);
        let ((sine, cosine), truth) = (swift::sin_cos(turn), sin_cos(turn));
        prop_assert!((sine - truth.0).abs() < 1e-7 && (cosine - truth.1).abs() < 1e-7);
    }
}
