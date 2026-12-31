//! An adaptive arithmetic coder that learns what it is given.
//!
//! A [`Predictor`] guesses every bit before it is coded. Several *contexts* (what came before, seen
//! from different sides) each remember how often the bit was a one; a small online logistic regression
//! mixes their opinions, leaning on those that have been right. The better the guess, the shorter the
//! code: a bit expected with probability *p* costs −log₂ *p* bits, so what was certain is free.
//!
//! What happens to the bit then is up to a [`Port`]: [`BitWriter`] stores it, [`BitReader`] brings it
//! back and [`Scale`] only weighs it. All three are driven by the same code, so a model of the data is
//! written once and reads, writes and measures with one function.
//!
//! Everything is integer arithmetic (the tables are computed at compile time), so a file written on one
//! machine means the same on any other.

use alloc::vec::Vec;

/// Opinions mixed for each bit.
pub const CONTEXTS: usize = 6;

/// How many of them are asked about the low digits of a number, which are nearly chance.
const LOW: usize = 2;

/// How far the logistic scale reaches: ±12 in units of 1/256, odds of 160,000 to 1.
const REACH: i32 = 3071;

/// eˣ, for the tables: halved until the series is short, then squared back.
const fn exp(x: f64) -> f64 {
    let y = x / 4096.0;
    let mut term = 1.0;
    let mut sum = 1.0;
    let mut n = 1.0;
    while n < 12.0 {
        term *= y / n;
        sum += term;
        n += 1.0;
    }
    let mut i = 0;
    while i < 12 {
        sum *= sum;
        i += 1;
    }
    sum
}

/// Logistic position (1/256ths, from −`REACH`) to probability (1/65536ths).
static SQUASH: [u16; (2 * REACH + 1) as usize] = {
    let mut table = [0; (2 * REACH + 1) as usize];
    let mut i = 0;
    while i < table.len() {
        let x = (i as i32 - REACH) as f64 / 256.0;
        let p = (65536.0 / (1.0 + exp(-x))) as u32;
        table[i] = if p < 1 {
            1
        } else if p > 65535 {
            65535
        } else {
            p as u16
        };
        i += 1;
    }
    table
};

/// Probability (1/4096ths) to logistic position: the inverse of [`SQUASH`].
static STRETCH: [i16; 4096] = {
    let mut table = [0; 4096];
    let mut at = 0;
    let mut p = 0;
    while p < 4096 {
        while at < 2 * REACH as usize && (SQUASH[at] as usize) < p * 16 + 8 {
            at += 1;
        }
        table[p] = (at as i32 - REACH) as i16;
        p += 1;
    }
    table
};

/// −log₂ of a probability (1/4096ths), in 1/256ths of a bit.
static COST: [u16; 4096] = {
    let mut table = [0; 4096];
    let mut p = 0;
    while p < 4096 {
        // The integer part from the leading zeros, the fraction by squaring.
        let v = (2 * p + 1) as u64;
        let whole = 63 - v.leading_zeros();
        let mut m = (v << 31) >> whole;
        let mut log = whole;
        let mut k = 0;
        while k < 8 {
            m = (m * m) >> 31;
            log <<= 1;
            if m >= 1 << 32 {
                m >>= 1;
                log |= 1;
            }
            k += 1;
        }
        table[p] = (13 * 256 - log) as u16;
        p += 1;
    }
    table
};

#[inline]
fn squash(x: i32) -> u32 {
    u32::from(SQUASH[(x.clamp(-REACH, REACH) + REACH) as usize])
}

#[inline]
fn stretch(p: u32) -> i32 {
    i32::from(STRETCH[(p >> 4) as usize & 4095])
}

/// Where the bits go, or come from.
pub trait Port {
    /// Passes one bit that is a one with probability `one` / 65536 (from 1 to 65535).
    ///
    /// Whoever writes gets back the bit they gave. Whoever reads gets the bit that was written, whatever
    /// they gave.
    fn bit(&mut self, bit: bool, one: u32) -> bool;

    /// What the bits so far have cost, in 1/256ths of a bit, if the port keeps count.
    fn spent(&self) -> u64 {
        0
    }

    /// Whether what is being read cannot have been written: time to stop.
    fn broken(&self) -> bool {
        false
    }
}

/// Stores the bits: an arithmetic coder with a 32-bit range and no carries.
#[derive(Debug)]
pub struct BitWriter<'a> {
    low: u32,
    high: u32,
    out: &'a mut Vec<u8>,
}

impl<'a> BitWriter<'a> {
    /// A writer that appends to `out`.
    pub fn new(out: &'a mut Vec<u8>) -> Self {
        Self { low: 0, high: u32::MAX, out }
    }

    /// Ends the code with as few bytes as identify it, which is one or none: a reader takes what is missing for
    /// zeros, and the first bytes of the two ends always differ, so a round number lies between them.
    pub fn finish(self) {
        if self.low > 0 {
            self.out.push((self.low >> 24) as u8 + 1);
        }
    }
}

/// Where a range is divided: the part up to here is for ones.
#[inline]
fn split(low: u32, high: u32, one: u32) -> u32 {
    low + ((u64::from(high - low) * u64::from(one)) >> 16) as u32
}

impl Port for BitWriter<'_> {
    #[inline]
    fn bit(&mut self, bit: bool, one: u32) -> bool {
        let mid = split(self.low, self.high, one);
        if bit {
            self.high = mid;
        } else {
            self.low = mid + 1;
        }
        while (self.low ^ self.high) >> 24 == 0 {
            self.out.push((self.high >> 24) as u8);
            self.low <<= 8;
            self.high = self.high << 8 | 255;
        }
        bit
    }
}

/// Brings the bits back.
#[derive(Debug)]
pub struct BitReader<'a> {
    low: u32,
    high: u32,
    code: u32,
    bytes: &'a [u8],
    missing: usize,
}

impl<'a> BitReader<'a> {
    /// A reader of what a [`BitWriter`] wrote.
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Self {
        let mut reader = Self { low: 0, high: u32::MAX, code: 0, bytes, missing: 0 };
        for _ in 0..4 {
            reader.shift();
        }
        reader
    }

    fn shift(&mut self) {
        let next = if let Some((&first, rest)) = self.bytes.split_first() {
            self.bytes = rest;
            first
        } else {
            self.missing += 1;
            0
        };
        self.code = self.code << 8 | u32::from(next);
    }

    /// Whether every byte has been taken in.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

impl Port for BitReader<'_> {
    #[inline]
    fn bit(&mut self, _: bool, one: u32) -> bool {
        let mid = split(self.low, self.high, one);
        let bit = self.code <= mid;
        if bit {
            self.high = mid;
        } else {
            self.low = mid + 1;
        }
        while (self.low ^ self.high) >> 24 == 0 {
            self.low <<= 8;
            self.high = self.high << 8 | 255;
            self.shift();
        }
        bit
    }

    fn broken(&self) -> bool {
        self.missing > 4
    }
}

/// Weighs the bits without keeping them: what would they cost?
#[derive(Clone, Copy, Debug, Default)]
pub struct Scale {
    cost: u64,
}

impl Scale {
    /// The cost so far, in bits.
    #[must_use]
    pub fn bits(&self) -> f32 {
        self.cost as f32 / 256.0
    }
}

impl Port for Scale {
    #[inline]
    fn bit(&mut self, bit: bool, one: u32) -> bool {
        let p = if bit { one } else { 65536 - one };
        self.cost += u64::from(COST[(p >> 4) as usize & 4095]);
        bit
    }

    fn spent(&self) -> u64 {
        self.cost
    }
}

/// What the next bit will be, learnt from the bits before it.
#[derive(Clone, Debug)]
pub struct Predictor {
    /// For each context: the probability of a one (22 bits) and how often it was seen (10 bits).
    slots: Vec<u32>,
    /// For each kind of decision: how much each opinion counts, in 1/65536ths.
    weights: Vec<[i32; CONTEXTS]>,
    shift: u32,
}

/// After this many sightings a memory stops slowing down: it follows what changes.
const MEMORY: u32 = 30;

/// 65536 / (n + 1.6): how far the n-th sighting moves a probability.
static STEP: [u32; 64] = {
    let mut table = [0; 64];
    let mut n = 0;
    while n < 64 {
        table[n] = (655_360 / (n * 10 + 16)) as u32;
        n += 1;
    }
    table
};

impl Predictor {
    /// A predictor that knows nothing yet: 2^`bits` memories, and `kinds` kinds of decision.
    #[must_use]
    pub fn new(bits: u32, kinds: usize) -> Self {
        let mut new = Self { slots: Vec::new(), weights: Vec::new(), shift: 32 - bits };
        new.slots.resize(1 << bits, 0);
        new.weights.resize(kinds, [0; CONTEXTS]);
        new.forget();
        new
    }

    /// Forgets everything it has learnt.
    pub fn forget(&mut self) {
        self.slots.fill(1 << 31);
        self.weights.fill([65536 / 4; CONTEXTS]);
    }

    /// Predicts the next bit, passes it through `port` and learns from it.
    ///
    /// `contexts` are hashes of what the bit may depend on; `node` says which bit of a longer symbol it is
    /// and `kind` which weights to use.
    #[inline]
    pub fn code(
        &mut self,
        port: &mut impl Port,
        bit: bool,
        kind: usize,
        contexts: &[u32; CONTEXTS],
        node: u32,
    ) -> bool {
        self.ask::<CONTEXTS>(port, bit, kind, contexts, node)
    }

    /// Asks only the first `N` contexts.
    #[inline]
    fn ask<const N: usize>(
        &mut self,
        port: &mut impl Port,
        bit: bool,
        kind: usize,
        contexts: &[u32; CONTEXTS],
        node: u32,
    ) -> bool {
        let mut at = [0usize; N];
        let mut opinion = [0i32; N];
        let weights = &mut self.weights[kind];
        let mut sum = 0i64;
        for i in 0..N {
            at[i] = ((contexts[i] ^ node.wrapping_mul(0x9E37_79B1)).wrapping_mul(0x85EB_CA77) >> self.shift) as usize;
            let slot = self.slots[at[i]];
            // Nothing seen, nothing to say; a single sighting is a rumour.
            let sure = [0, 160, 210, 230][(slot & 1023).min(3) as usize];
            opinion[i] = (stretch(slot >> 16) * if slot & 1023 > 3 { 256 } else { sure }) >> 8;
            sum += i64::from(opinion[i]) * i64::from(weights[i]);
        }
        let position = (sum >> 16).clamp(i64::from(-REACH), i64::from(REACH)) as i32;
        let one = squash(position).clamp(1, 65535);
        let bit = port.bit(bit, one);

        let error = (i32::from(bit) << 16) - one as i32;
        for i in 0..N {
            weights[i] += (opinion[i] * (error >> 4) + (1 << 12)) >> 13;
            let slot = &mut self.slots[at[i]];
            let (p, n) = (i64::from(*slot >> 10), *slot & 1023);
            let target = if bit { (1 << 22) - 1 } else { 0 };
            let p = p + (((target - p) * i64::from(STEP[n as usize])) >> 16);
            *slot = (p as u32) << 10 | (n + 1).min(MEMORY);
        }
        bit
    }

    /// Passes a whole number through `port`: first how long it is, then its digits from the top.
    ///
    /// It uses three kinds of decision, from `kind` on. Two numbers of the same length share what is learnt about their first digits, and the contexts
    /// learn which lengths to expect, so a number costs what it surprises, not what it measures.
    pub fn number(&mut self, port: &mut impl Port, value: u64, kind: usize, contexts: &[u32; CONTEXTS]) -> u64 {
        let length = 64 - value.leading_zeros();
        let mut node = 1u32;
        for i in (0..7).rev() {
            let bit = self.code(port, length >> i & 1 == 1, kind, contexts, node);
            node = node << 1 | u32::from(bit);
        }
        // A reader can be told a length that no number has.
        let length = (node & 127).min(64);
        if length == 0 {
            return 0;
        }
        let mut got = 1u64;
        for i in (0..length - 1).rev() {
            let read = length - 1 - i;
            // The first three digits depend on each other; the rest only on their place.
            let node = if read <= 3 { length << 8 | 128 | (got as u32) } else { (length << 8) | (192 + i) };
            let bit = value >> i & 1 == 1;
            let bit = if read <= 3 {
                self.code(port, bit, kind + 1, contexts, node)
            } else {
                self.ask::<LOW>(port, bit, kind + 2, contexts, node)
            };
            got = got << 1 | u64::from(bit);
        }
        got
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pcg32;
    use proptest::prelude::*;

    #[test]
    fn tables_are_what_they_claim() {
        for x in (-3000..=3000).step_by(250) {
            let p = 65536.0 / (1.0 + (-f64::from(x) / 256.0).exp());
            assert!((f64::from(squash(x)) - p).abs() <= 1.0, "{x}: {} {p}", squash(x));
        }
        for p in (64..65536u32).step_by(997) {
            let x = 256.0 * (f64::from(p) / f64::from(65536 - p)).ln();
            assert!((f64::from(stretch(p)) - x).abs() < 20.0 + x.abs() / 40.0, "{p}: {} {x}", stretch(p));
            let bits = -(f64::from(p) / 65536.0).log2();
            assert!((f64::from(COST[(p >> 4) as usize]) / 256.0 - bits).abs() < 0.2, "{p}: {bits}");
        }
    }

    /// The numbers one at a time, each expected to be like the one before.
    fn pass(port: &mut impl Port, given: &[u64], n: usize) -> Vec<u64> {
        let mut predictor = Predictor::new(14, 3);
        let mut last = 0u64;
        (0..n)
            .map(|i| {
                let contexts = [last as u32, 1, (last >> 8) as u32, 3, i as u32 % 7, 5];
                last = predictor.number(port, given.get(i).copied().unwrap_or(0), 0, &contexts);
                last
            })
            .collect()
    }

    fn written(numbers: &[u64]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut writer = BitWriter::new(&mut out);
        pass(&mut writer, numbers, numbers.len());
        writer.finish();
        out
    }

    #[test]
    fn what_repeats_is_nearly_free_and_noise_is_not_made_worse() {
        let rhythm: Vec<u64> = (0..7_000).map(|i| [3, 1_000_000, 0, 42, 42, 7, 1 << 40][i % 7]).collect();
        // Less than a bit each.
        assert!(written(&rhythm).len() < 875, "{} bytes for 7,000 numbers", written(&rhythm).len());
        let mut rng = Pcg32::new(1, 1);
        let noise: Vec<u64> = (0..4_000).map(|_| u64::from(rng.next_u32()) | 1 << 32).collect();
        // Four bytes of chance each, and what it takes to learn that they are.
        let size = written(&noise).len();
        assert!((15_900..17_600).contains(&size), "{size}");
    }

    /// However little there is, the last byte is chosen so that nothing after it matters.
    #[test]
    fn short_codes_end_where_they_may() {
        let mut rng = Pcg32::new(3, 3);
        for _ in 0..40_000 {
            let bits: Vec<(bool, u32)> = (0..rng.next_u32() % 9)
                .map(|_| (rng.next_u32() & 1 == 1, 1 + (rng.next_u32() & 0xFFFE).min(65_534)))
                .collect();
            let mut out = Vec::new();
            let mut writer = BitWriter::new(&mut out);
            for &(bit, one) in &bits {
                writer.bit(bit, one);
            }
            writer.finish();
            let mut reader = BitReader::new(&out);
            assert!(bits.iter().all(|&(bit, one)| reader.bit(false, one) == bit) && reader.is_empty(), "{bits:?}");
        }
    }

    #[test]
    fn the_scale_shows_what_is_written() {
        let numbers: Vec<u64> = (0..5_000u64).map(|i| i * i % 1009).collect();
        let mut scale = Scale::default();
        pass(&mut scale, &numbers, numbers.len());
        let (weighed, stored) = (f64::from(scale.bits()) / 8.0, written(&numbers).len() as f64);
        assert!((weighed - stored).abs() < stored * 0.01, "{weighed} {stored}");
    }

    proptest! {
        /// What goes in comes out, and nothing is left over.
        #[test]
        fn numbers_come_back(numbers in proptest::collection::vec(
            prop_oneof![0u64..4, any::<u64>(), any::<u16>().prop_map(u64::from)], 0..200)) {
            let bytes = written(&numbers);
            let mut reader = BitReader::new(&bytes);
            prop_assert_eq!(pass(&mut reader, &[], numbers.len()), numbers);
            prop_assert!(reader.is_empty() && !reader.broken());
        }

        /// No bytes make a reader do anything but notice.
        #[test]
        fn garbage_is_read_without_harm(bytes in proptest::collection::vec(any::<u8>(), 0..60)) {
            let mut reader = BitReader::new(&bytes);
            pass(&mut reader, &[], 2_000);
        }
    }
}
