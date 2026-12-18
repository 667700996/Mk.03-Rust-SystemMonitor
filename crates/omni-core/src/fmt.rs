//! Allocation-free human-readable formatting.
//!
//! Each type is a tiny [`Display`](core::fmt::Display) adaptor, so the
//! renderer can `write!` straight into a reused buffer instead of building a
//! fresh `String` for every label of every frame.

use core::fmt;

const IEC: [&str; 7] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];

/// Binary (IEC) byte count: `512 B`, `1.5 KiB`, `16.0 GiB`.
///
/// ```
/// use omni_core::fmt::Bytes;
/// assert_eq!(Bytes(1536).to_string(), "1.5 KiB");
/// assert_eq!(format!("{:>9}", Bytes(512)), "    512 B");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bytes(pub u64);

/// Picks the unit and scaled value for `bytes`.
fn scale(bytes: u64) -> (f64, &'static str) {
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < IEC.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    // Avoid "1024.0 KiB" when rounding to one decimal pushes us over.
    if value >= 1023.95 && unit < IEC.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    (value, IEC[unit])
}

/// Writes `args` honouring the formatter's width / alignment flags.
fn padded(f: &mut fmt::Formatter<'_>, args: fmt::Arguments<'_>) -> fmt::Result {
    if f.width().is_none() {
        return f.write_fmt(args);
    }
    // Render into a small stack buffer so `pad` can align it.
    let mut buf = StackStr::<32>::new();
    fmt::write(&mut buf, args)?;
    f.pad(buf.as_str())
}

impl fmt::Display for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (value, unit) = scale(self.0);
        if unit == "B" {
            padded(f, format_args!("{} B", self.0))
        } else {
            padded(f, format_args!("{value:.1} {unit}"))
        }
    }
}

/// A byte rate: `Bytes` followed by `/s`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate(pub u64);

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (value, unit) = scale(self.0);
        if unit == "B" {
            padded(f, format_args!("{} B/s", self.0))
        } else {
            padded(f, format_args!("{value:.1} {unit}/s"))
        }
    }
}

/// A compact duration: `42s`, `7m 03s`, `3h 07m`, `12d 04h`.
///
/// ```
/// use omni_core::fmt::Uptime;
/// assert_eq!(Uptime(3 * 86_400 + 4 * 3600 + 5).to_string(), "3d 04h");
/// assert_eq!(Uptime(65).to_string(), "1m 05s");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uptime(pub u64);

impl fmt::Display for Uptime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.0;
        let (d, h, m, sec) = (s / 86_400, (s % 86_400) / 3600, (s % 3600) / 60, s % 60);
        if d > 0 {
            padded(f, format_args!("{d}d {h:02}h"))
        } else if h > 0 {
            padded(f, format_args!("{h}h {m:02}m"))
        } else if m > 0 {
            padded(f, format_args!("{m}m {sec:02}s"))
        } else {
            padded(f, format_args!("{sec}s"))
        }
    }
}

/// A wall-clock time of day from seconds since the Unix epoch (UTC offset applied by caller).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock(pub u64);

impl fmt::Display for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.0 % 86_400;
        padded(f, format_args!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60))
    }
}

/// A fixed-capacity, stack-allocated string buffer.
///
/// Writes past the capacity are truncated at a character boundary rather
/// than failing, which is what a label in a fixed-width cell wants.
#[derive(Clone, Copy)]
pub struct StackStr<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackStr<N> {
    /// An empty buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self { buf: [0; N], len: 0 }
    }

    /// The contents written so far.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // Only whole UTF-8 sequences are ever copied in `write_str`.
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or_default()
    }
}

impl<const N: usize> Default for StackStr<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> fmt::Write for StackStr<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let room = N - self.len;
        let mut take = s.len().min(room);
        while !s.is_char_boundary(take) {
            take -= 1;
        }
        self.buf[self.len..self.len + take].copy_from_slice(&s.as_bytes()[..take]);
        self.len += take;
        Ok(())
    }
}

impl<const N: usize> fmt::Debug for StackStr<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<const N: usize> fmt::Display for StackStr<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use core::fmt::Write;
    use std::format;
    use std::string::ToString;

    #[test]
    fn bytes() {
        assert_eq!(Bytes(0).to_string(), "0 B");
        assert_eq!(Bytes(1023).to_string(), "1023 B");
        assert_eq!(Bytes(1024).to_string(), "1.0 KiB");
        assert_eq!(Bytes(16 << 30).to_string(), "16.0 GiB");
        assert_eq!(Bytes(1024 * 1024 - 1).to_string(), "1.0 MiB");
        assert_eq!(Bytes(u64::MAX).to_string(), "16.0 EiB");
        assert_eq!(format!("{:<10}|", Bytes(2048)), "2.0 KiB   |");
    }

    #[test]
    fn rates_and_durations() {
        assert_eq!(Rate(2 << 20).to_string(), "2.0 MiB/s");
        assert_eq!(Uptime(0).to_string(), "0s");
        assert_eq!(Uptime(3600).to_string(), "1h 00m");
        assert_eq!(Clock(86_400 + 3661).to_string(), "01:01:01");
    }

    #[test]
    fn stack_str_truncates_on_char_boundary() {
        let mut s = StackStr::<5>::new();
        write!(s, "ab한글").unwrap();
        assert_eq!(s.as_str(), "ab한");
        write!(s, "zzz").unwrap();
        assert_eq!(s.as_str(), "ab한");
    }
}
