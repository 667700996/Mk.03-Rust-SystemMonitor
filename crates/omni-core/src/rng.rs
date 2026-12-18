//! Deterministic randomness for synthetic workloads.
//!
//! * [`Pcg32`] — Melissa O'Neill's PCG-XSH-RR 64/32 generator: tiny state,
//!   excellent statistical quality, and — crucially for reproducible demos
//!   and golden tests — bit-for-bit identical output on every platform.
//! * [`value_noise`] / [`fbm`] — smooth 1-D value noise and its fractal
//!   Brownian motion sum, which make synthetic CPU load *look* organic:
//!   slow drifts with fast jitter layered on top.

/// PCG-XSH-RR with 64-bit state and 32-bit output.
///
/// ```
/// use omni_core::Pcg32;
///
/// let mut a = Pcg32::new(42, 54);
/// let mut b = Pcg32::new(42, 54);
/// assert_eq!(a.next_u32(), b.next_u32());
/// // Reference value from the PCG paper's demo program (seed 42, stream 54).
/// assert_eq!(Pcg32::new(42, 54).next_u32(), 0xa15c02b7);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pcg32 {
    state: u64,
    inc: u64,
}

const MULTIPLIER: u64 = 6_364_136_223_846_793_005;

impl Pcg32 {
    /// Seeds a generator; different `stream`s yield independent sequences.
    #[must_use]
    pub const fn new(seed: u64, stream: u64) -> Self {
        let mut rng = Self { state: 0, inc: (stream << 1) | 1 };
        rng.step();
        rng.state = rng.state.wrapping_add(seed);
        rng.step();
        rng
    }

    #[inline]
    const fn step(&mut self) {
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(self.inc);
    }

    /// Next 32 uniformly distributed bits.
    #[inline]
    pub const fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.step();
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// Next 64 uniformly distributed bits.
    #[inline]
    pub const fn next_u64(&mut self) -> u64 {
        ((self.next_u32() as u64) << 32) | self.next_u32() as u64
    }

    /// Uniform in `[0, 1)` with 53 bits of precision.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Uniform integer in `[0, bound)` without modulo bias (Lemire's method).
    ///
    /// # Panics
    ///
    /// Panics if `bound` is zero.
    pub fn below(&mut self, bound: u32) -> u32 {
        assert!(bound > 0, "bound must be non-zero");
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let m = u64::from(self.next_u32()) * u64::from(bound);
            if (m as u32) >= threshold {
                return (m >> 32) as u32;
            }
        }
    }
}

/// A stateless 64-bit mixer (`SplitMix64` finaliser) used to hash lattice points.
#[inline]
#[must_use]
pub const fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn lattice(seed: u64, i: i64) -> f64 {
    (mix64(seed ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth 1-D value noise in `[0, 1]`, C¹-continuous (quintic fade).
#[must_use]
pub fn value_noise(seed: u64, t: f64) -> f64 {
    let i = crate::math::floor(t);
    let f = t - i;
    let fade = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let (a, b) = (lattice(seed, i as i64), lattice(seed, i as i64 + 1));
    a + (b - a) * fade
}

/// Fractal Brownian motion: `octaves` layers of [`value_noise`], each at
/// twice the frequency and half the amplitude of the last. Output in `[0, 1]`.
#[must_use]
pub fn fbm(seed: u64, t: f64, octaves: u32) -> f64 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..octaves.max(1) {
        sum += amp * value_noise(seed.wrapping_add(u64::from(o)), t * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reference_sequence() {
        // First outputs of pcg32-demo with seed 42, stream 54.
        let mut rng = Pcg32::new(42, 54);
        let expected = [0xa15c_02b7, 0x7b47_f409, 0xba1d_3330, 0x83d2_f293, 0xbfa4_784b, 0xcbed_606e];
        for e in expected {
            assert_eq!(rng.next_u32(), e);
        }
    }

    #[test]
    fn below_is_in_range_and_roughly_uniform() {
        let mut rng = Pcg32::new(1, 2);
        let mut buckets = [0u32; 6];
        for _ in 0..60_000 {
            buckets[rng.below(6) as usize] += 1;
        }
        assert!(buckets.iter().all(|&b| (9_000..11_000).contains(&b)), "{buckets:?}");
    }

    #[test]
    fn unit_interval() {
        let mut rng = Pcg32::new(3, 4);
        for _ in 0..10_000 {
            let x = rng.next_f64();
            assert!((0.0..1.0).contains(&x));
        }
    }

    #[test]
    fn noise_is_continuous_and_bounded() {
        let mut prev = fbm(7, 0.0, 4);
        for k in 1..10_000 {
            let t = f64::from(k) * 0.001;
            let v = fbm(7, t, 4);
            assert!((0.0..=1.0).contains(&v));
            assert!(crate::math::abs(v - prev) < 0.05, "jump at t={t}");
            prev = v;
        }
    }
}
