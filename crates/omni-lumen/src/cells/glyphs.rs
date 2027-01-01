//! Which character shows which pattern.
//!
//! A pattern has a bit for every subpixel of a cell, row by row from the top left, the first in the lowest bit; it is
//! set where the character is drawn. The sextants and the octants of Unicode are numbered by exactly these patterns,
//! only that those were left out for which there was a character already. So the older ones are the whole table:
//! every other character follows from how many of them come before it. Halves and quadrants are octants too, and need
//! none.

use super::{Cell, Family, letters};

/// A block of characters in the order of their patterns, and the patterns that are missing in it.
struct Block {
    first: u32,
    older: &'static [(u8, char)], // in ascending order; the last one is the full block
}

const SEXTANTS: Block = Block { first: 0x1FB00, older: &[(0, ' '), (21, '▌'), (42, '▐'), (63, '█')] };

const OCTANTS: Block = Block {
    first: 0x1CD00,
    older: &[
        (0x00, ' '),
        (0x01, '\u{1CEA8}'),
        (0x02, '\u{1CEAB}'),
        (0x03, '\u{1FB82}'),
        (0x05, '▘'),
        (0x0A, '▝'),
        (0x0F, '▀'),
        (0x14, '\u{1FBE6}'),
        (0x28, '\u{1FBE7}'),
        (0x3F, '\u{1FB85}'),
        (0x40, '\u{1CEA3}'),
        (0x50, '▖'),
        (0x55, '▌'),
        (0x5A, '▞'),
        (0x5F, '▛'),
        (0x80, '\u{1CEA0}'),
        (0xA0, '▗'),
        (0xA5, '▚'),
        (0xAA, '▐'),
        (0xAF, '▜'),
        (0xC0, '▂'),
        (0xF0, '▄'),
        (0xF5, '▙'),
        (0xFA, '▟'),
        (0xFC, '▆'),
        (0xFF, '█'),
    ],
};

/// The octants that each half covers, and each quadrant.
const HALVES: [u8; 2] = [0x0F, 0xF0];
const QUADRANTS: [u8; 4] = [0x05, 0x0A, 0x50, 0xA0];
/// The bit of each dot in the numbers of the Braille patterns: down the left, down the right, then the fourth row,
/// which was added later.
const DOTS: [u8; 8] = [0x01, 0x08, 0x02, 0x10, 0x04, 0x20, 0x40, 0x80];

impl Block {
    fn glyph(&self, pattern: u8) -> char {
        match self.older.binary_search_by_key(&pattern, |older| older.0) {
            Ok(at) => self.older[at].1,
            Err(before) => char::from_u32(self.first + u32::from(pattern) - before as u32).unwrap_or(' '),
        }
    }

    fn pattern(&self, glyph: char) -> Option<u8> {
        if let Some(older) = self.older.iter().find(|older| older.1 == glyph) {
            return Some(older.0);
        }
        let place = u32::from(glyph).checked_sub(self.first)?;
        let pattern = self.older.iter().fold(place, |at, older| at + u32::from(u32::from(older.0) <= at));
        u8::try_from(pattern).ok().filter(|pattern| *pattern < self.older[self.older.len() - 1].0)
    }
}

/// The union of the parts that a pattern has.
fn join(parts: &[u8], pattern: u8) -> u8 {
    parts.iter().enumerate().filter(|(bit, _)| pattern >> bit & 1 == 1).fold(0, |all, (_, part)| all | part)
}

/// The pattern whose parts make up just this.
fn part(parts: &[u8], whole: u8) -> Option<u8> {
    let pattern = parts.iter().enumerate().fold(0, |all, (bit, part)| all | u8::from(whole & part == *part) << bit);
    (join(parts, pattern) == whole).then_some(pattern)
}

impl Family {
    /// The character for a pattern, or for the number of a letter.
    pub(super) fn glyph(self, pattern: u8) -> char {
        match self {
            Self::Half => OCTANTS.glyph(join(&HALVES, pattern)),
            Self::Quadrant => OCTANTS.glyph(join(&QUADRANTS, pattern)),
            Self::Sextant => SEXTANTS.glyph(pattern),
            Self::Octant => OCTANTS.glyph(pattern),
            Self::Braille => omni_core::braille::to_char(join(&DOTS, pattern)),
            Self::Letters => letters::glyph(pattern),
        }
    }

    /// The pattern of a character, if it belongs to the family: a bit for every subpixel that is drawn, row by row from
    /// the top left, the first in the lowest bit. For a letter it is only a number. A space belongs to every family.
    pub fn pattern(self, glyph: char) -> Option<u8> {
        match self {
            Self::Half => part(&HALVES, OCTANTS.pattern(glyph)?),
            Self::Quadrant => part(&QUADRANTS, OCTANTS.pattern(glyph)?),
            Self::Sextant => SEXTANTS.pattern(glyph),
            Self::Octant => OCTANTS.pattern(glyph),
            Self::Braille if glyph == ' ' => Some(0),
            Self::Braille => {
                let dots = u32::from(glyph).checked_sub(omni_core::braille::BRAILLE_BASE)?;
                part(&DOTS, u8::try_from(dots).ok()?)
            }
            Self::Letters => letters::number(glyph),
        }
    }

    /// A cell in two colours. Where they are the same, or only one of them is to be seen, it is left empty.
    pub(super) fn paint(self, pattern: u8, front: [u8; 3], back: [u8; 3]) -> Cell {
        let glyph = self.glyph(pattern);
        match glyph {
            '█' | '⣿' => Cell { glyph: ' ', front: None, back: Some(front) },
            _ if pattern == 0 || front == back => Cell { glyph: ' ', front: None, back: Some(back) },
            _ => Cell { glyph, front: Some(front), back: Some(back) },
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_pattern_has_a_character_of_its_own() {
        for (family, patterns) in [
            (Family::Half, 4),
            (Family::Quadrant, 16),
            (Family::Sextant, 64),
            (Family::Octant, 256),
            (Family::Braille, 256),
        ] {
            let glyphs: BTreeSet<char> = (0..patterns).map(|p| family.glyph(p as u8)).collect();
            assert_eq!(glyphs.len(), patterns, "{family:?}");
            assert!((0..patterns).all(|p| family.pattern(family.glyph(p as u8)) == Some(p as u8)), "{family:?}");
            // And nothing else belongs to the family.
            let known = |c: &char| family.pattern(*c).is_some();
            let found: BTreeSet<char> = ('\0'..='\u{1FFFF}').filter(known).collect();
            assert!(found.is_superset(&glyphs) && found.len() <= patterns + 1, "{family:?}: {}", found.len());
        }
    }

    /// The names in the standard list the subpixels that are drawn, counted from one.
    #[test]
    fn characters_are_those_that_unicode_names() {
        let named = |digits: &str| digits.bytes().fold(0, |all, digit| all | 1 << (digit - b'1'));
        for (family, glyph, digits) in [
            (Family::Octant, '\u{1CD00}', "3"),
            (Family::Octant, '\u{1CD01}', "23"),
            (Family::Octant, '\u{1CD05}', "124"),
            (Family::Octant, '\u{1CDE5}', "2345678"),
            (Family::Octant, '\u{1FBE6}', "35"),
            (Family::Octant, '\u{1CEA0}', "8"),
            (Family::Sextant, '\u{1FB00}', "1"),
            (Family::Sextant, '\u{1FB14}', "235"),
            (Family::Sextant, '\u{1FB3B}', "23456"),
            (Family::Quadrant, '▞', "23"),
            (Family::Half, '▀', "1"),
            (Family::Braille, '⡁', "17"),
            (Family::Braille, '⠒', "34"),
        ] {
            assert_eq!(family.glyph(named(digits)), glyph, "{digits}");
        }
    }
}
