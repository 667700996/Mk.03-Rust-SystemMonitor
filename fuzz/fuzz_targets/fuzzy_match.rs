//! The fuzzy matcher must agree with a naive subsequence test, and its
//! alignment must spell the needle in strictly increasing positions.
#![no_main]

use libfuzzer_sys::fuzz_target;
use omni_core::FuzzyMatcher;

fn fold(c: char) -> char {
    if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) }
}

fuzz_target!(|input: (&str, &str)| {
    let (needle, hay) = input;
    let needle: String = needle.chars().take(16).collect();
    let hay: String = hay.chars().take(omni_core::fuzzy::MAX_LEN).collect();
    let folded: Vec<char> = needle.chars().filter(|c| !c.is_whitespace()).map(fold).collect();
    let mut it = hay.chars().map(fold);
    let naive = folded.iter().all(|n| it.any(|h| h == *n));

    let mut m = FuzzyMatcher::new(&needle);
    assert_eq!(m.score(&hay).is_some(), naive || folded.is_empty());
    let mut positions = Vec::new();
    m.positions(&hay, &mut positions);
    if naive && !folded.is_empty() {
        let chars: Vec<char> = hay.chars().collect();
        assert_eq!(positions.len(), folded.len());
        assert!(positions.windows(2).all(|w| w[0] < w[1]));
        for (p, n) in positions.iter().zip(&folded) {
            assert_eq!(fold(chars[*p]), *n);
        }
    }
});
