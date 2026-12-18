//! Compact binary primitives for the `.omni` session format.
//!
//! * **LEB128 varints** — 7 bits per byte, high bit = "more follows". Small
//!   numbers (the common case for deltas) cost a single byte.
//! * **Zig-zag** — maps signed integers onto unsigned ones so that values of
//!   small *magnitude* are small: `0, -1, 1, -2, 2 … → 0, 1, 2, 3, 4 …`.
//!
//! Together they make delta-encoded telemetry very cheap: a CPU core that
//! moved from 12.34 % to 12.81 % is stored as `zigzag(47)` — one byte.
//!
//! [`Reader`] is a zero-copy cursor that validates everything: truncated
//! input, overlong varints and invalid UTF-8 are reported as
//! [`DecodeError`], never as a panic.

use alloc::vec::Vec;
use core::fmt;

/// Why a decode failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The input ended in the middle of a value.
    UnexpectedEof,
    /// A varint did not fit in 64 bits.
    Overflow,
    /// A string was not valid UTF-8.
    InvalidUtf8,
    /// A structurally valid value was semantically impossible.
    Invalid(&'static str),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => f.write_str("unexpected end of input"),
            Self::Overflow => f.write_str("varint overflows 64 bits"),
            Self::InvalidUtf8 => f.write_str("string is not valid UTF-8"),
            Self::Invalid(what) => write!(f, "invalid data: {what}"),
        }
    }
}

impl core::error::Error for DecodeError {}

/// Zig-zag encodes a signed integer.
#[inline]
#[must_use]
pub const fn zigzag(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

/// Inverse of [`zigzag`].
#[inline]
#[must_use]
pub const fn unzigzag(v: u64) -> i64 {
    ((v >> 1) as i64) ^ -((v & 1) as i64)
}

/// Number of bytes [`put_uvarint`] will emit for `v`.
#[inline]
#[must_use]
pub const fn uvarint_len(v: u64) -> usize {
    // ceil(significant_bits / 7), with 0 taking one byte.
    let bits = 64 - (v | 1).leading_zeros() as usize;
    bits.div_ceil(7)
}

/// Appends an unsigned LEB128 varint.
#[inline]
pub fn put_uvarint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// Appends a zig-zag encoded signed varint.
#[inline]
pub fn put_ivarint(out: &mut Vec<u8>, v: i64) {
    put_uvarint(out, zigzag(v));
}

/// Appends a length-prefixed UTF-8 string.
pub fn put_str(out: &mut Vec<u8>, s: &str) {
    put_uvarint(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

/// The CRC-32 (IEEE 802.3, reflected) lookup table, generated at compile time.
static CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// CRC-32 (IEEE) of `data`, as used by zlib, PNG and Ethernet.
///
/// The `.omni` format checksums every frame so a recording torn by a crash
/// or a full disk is detected — and recovered up to the last intact frame —
/// instead of being decoded into garbage.
///
/// ```
/// assert_eq!(omni_core::codec::crc32(b"123456789"), 0xCBF4_3926);
/// ```
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, &b| CRC32_TABLE[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8))
}

/// A validating, zero-copy cursor over encoded bytes.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Starts reading at the beginning of `buf`.
    #[must_use]
    pub const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    /// Bytes consumed so far.
    #[must_use]
    pub const fn position(&self) -> usize {
        self.pos
    }

    /// Bytes left.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    /// `true` once every byte has been consumed.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    /// Reads one byte.
    pub fn u8(&mut self) -> Result<u8, DecodeError> {
        let b = *self.buf.get(self.pos).ok_or(DecodeError::UnexpectedEof)?;
        self.pos += 1;
        Ok(b)
    }

    /// Reads exactly `n` bytes.
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self.pos.checked_add(n).ok_or(DecodeError::UnexpectedEof)?;
        let out = self.buf.get(self.pos..end).ok_or(DecodeError::UnexpectedEof)?;
        self.pos = end;
        Ok(out)
    }

    /// Reads an unsigned LEB128 varint, rejecting encodings wider than 64 bits.
    pub fn uvarint(&mut self) -> Result<u64, DecodeError> {
        let mut result = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.u8()?;
            let payload = u64::from(byte & 0x7F);
            if shift == 63 && payload > 1 {
                return Err(DecodeError::Overflow);
            }
            result |= payload << shift;
            if byte & 0x80 == 0 {
                return Ok(result);
            }
        }
        Err(DecodeError::Overflow)
    }

    /// Reads a zig-zag signed varint.
    pub fn ivarint(&mut self) -> Result<i64, DecodeError> {
        self.uvarint().map(unzigzag)
    }

    /// Reads a varint that must fit in `u32`.
    pub fn u32(&mut self) -> Result<u32, DecodeError> {
        u32::try_from(self.uvarint()?).map_err(|_| DecodeError::Invalid("value exceeds u32"))
    }

    /// Reads a length that is plausible for the remaining input.
    ///
    /// Each element needs at least `min_elem_bytes`, so a corrupt length can
    /// never trigger a huge allocation before the data runs out.
    pub fn len(&mut self, min_elem_bytes: usize) -> Result<usize, DecodeError> {
        let n = usize::try_from(self.uvarint()?).map_err(|_| DecodeError::Invalid("length"))?;
        if n.saturating_mul(min_elem_bytes.max(1)) > self.remaining() {
            return Err(DecodeError::UnexpectedEof);
        }
        Ok(n)
    }

    /// Reads a length-prefixed UTF-8 string without copying.
    pub fn str(&mut self) -> Result<&'a str, DecodeError> {
        let n = self.len(1)?;
        core::str::from_utf8(self.bytes(n)?).map_err(|_| DecodeError::InvalidUtf8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn zigzag_table() {
        let pairs = [(0, 0), (-1, 1), (1, 2), (-2, 3), (2, 4), (i64::MAX, u64::MAX - 1), (i64::MIN, u64::MAX)];
        for (signed, unsigned) in pairs {
            assert_eq!(zigzag(signed), unsigned);
            assert_eq!(unzigzag(unsigned), signed);
        }
    }

    #[test]
    fn rejects_malformed_input() {
        assert_eq!(Reader::new(&[0x80]).uvarint(), Err(DecodeError::UnexpectedEof));
        assert_eq!(Reader::new(&[0xFF; 11]).uvarint(), Err(DecodeError::Overflow));
        // 10th byte may only carry the single remaining bit.
        let mut too_wide = [0xFF; 10];
        too_wide[9] = 0x02;
        assert_eq!(Reader::new(&too_wide).uvarint(), Err(DecodeError::Overflow));
        assert_eq!(Reader::new(&[2, 0xC3, 0x28]).str(), Err(DecodeError::InvalidUtf8));
        assert_eq!(Reader::new(&[0xFF, 0xFF, 0x03]).len(8), Err(DecodeError::UnexpectedEof));
    }

    proptest! {
        #[test]
        fn uvarint_roundtrip(v in any::<u64>()) {
            let mut buf = Vec::new();
            put_uvarint(&mut buf, v);
            prop_assert_eq!(buf.len(), uvarint_len(v));
            let mut r = Reader::new(&buf);
            prop_assert_eq!(r.uvarint(), Ok(v));
            prop_assert!(r.is_empty());
        }

        #[test]
        fn mixed_stream_roundtrip(xs in proptest::collection::vec((any::<i64>(), "\\PC{0,12}"), 0..40)) {
            let mut buf = Vec::new();
            for (i, s) in &xs {
                put_ivarint(&mut buf, *i);
                put_str(&mut buf, s);
            }
            let mut r = Reader::new(&buf);
            for (i, s) in &xs {
                prop_assert_eq!(r.ivarint(), Ok(*i));
                prop_assert_eq!(r.str(), Ok(s.as_str()));
            }
            prop_assert!(r.is_empty());
        }

        #[test]
        fn decoder_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
            let mut r = Reader::new(&bytes);
            while !r.is_empty() {
                if r.uvarint().is_err() || r.str().is_err() {
                    break;
                }
            }
        }
    }
}
