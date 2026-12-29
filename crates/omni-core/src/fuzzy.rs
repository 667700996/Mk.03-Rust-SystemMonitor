//! Optimal fuzzy matching, in the style of [fzy](https://github.com/jhawthorn/fzy).
//!
//! A query matches a candidate when its characters appear in order (a
//! subsequence). Among all the ways to place them, we want the *best* one:
//! consecutive runs and characters that start a "word" (after `/`, `-`, `_`,
//! `.`, a space, or a lower→upper camelCase transition) are rewarded, gaps
//! are penalised. Finding the optimum is a dynamic programme over two
//! matrices:
//!
//! * `D[i][j]` — best score with needle char `i` matched **exactly at** `j`;
//! * `M[i][j]` — best score with needle char `i` matched **at or before** `j`.
//!
//! which runs in O(|needle| · |haystack|). The full matrices are kept so the
//! winning alignment can be recovered for highlighting.
//!
//! [`FuzzyMatcher`] owns all scratch space and reuses it across candidates, so
//! filtering a thousand process names allocates nothing after warm-up.

use alloc::vec::Vec;

/// Score of a match. Higher is better.
pub type Score = f64;

const SCORE_GAP_LEADING: Score = -0.005;
const SCORE_GAP_TRAILING: Score = -0.005;
const SCORE_GAP_INNER: Score = -0.01;
const SCORE_MATCH_CONSECUTIVE: Score = 1.0;
const SCORE_MATCH_SLASH: Score = 0.9;
const SCORE_MATCH_WORD: Score = 0.8;
const SCORE_MATCH_CAPITAL: Score = 0.7;
const SCORE_MATCH_DOT: Score = 0.6;

/// Score assigned when the needle equals the haystack (ignoring case).
pub const SCORE_EXACT: Score = Score::INFINITY;
const SCORE_MIN: Score = Score::NEG_INFINITY;

/// Haystacks longer than this are matched as a subsequence but scored
/// coarsely, bounding the DP to `needle × MAX_LEN` cells.
pub const MAX_LEN: usize = 256;

#[inline]
fn fold(c: char) -> char {
    if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) }
}

#[inline]
fn bonus(prev: char, c: char) -> Score {
    if !c.is_alphanumeric() {
        return 0.0;
    }
    match prev {
        '/' | '\\' => SCORE_MATCH_SLASH,
        '-' | '_' | ' ' | ':' => SCORE_MATCH_WORD,
        '.' => SCORE_MATCH_DOT,
        p if p.is_lowercase() && c.is_uppercase() => SCORE_MATCH_CAPITAL,
        p if !p.is_alphanumeric() => SCORE_MATCH_WORD,
        _ => 0.0,
    }
}

/// A reusable fuzzy matcher for one needle.
///
/// ```
/// use omni_core::FuzzyMatcher;
///
/// let mut m = FuzzyMatcher::new("wsr");
/// // "WindowServer": W + S(capital) + r — scores higher than a scattered match.
/// let good = m.score("WindowServer").unwrap();
/// let poor = m.score("browsertools").unwrap();
/// assert!(good > poor);
/// assert!(m.score("finder").is_none());
///
/// let mut hits = Vec::new();
/// m.positions("WindowServer", &mut hits);
/// assert_eq!(hits, [0, 6, 8]);
/// ```
#[derive(Clone, Debug, Default)]
pub struct FuzzyMatcher {
    needle: Vec<char>,
    hay: Vec<char>,
    bonus: Vec<Score>,
    d: Vec<Score>,
    m: Vec<Score>,
}

impl FuzzyMatcher {
    /// Prepares a matcher. Whitespace in the needle is ignored.
    #[must_use]
    pub fn new(needle: &str) -> Self {
        let mut matcher = Self::default();
        matcher.set_needle(needle);
        matcher
    }

    /// Replaces the needle, keeping the scratch allocations.
    pub fn set_needle(&mut self, needle: &str) {
        self.needle.clear();
        self.needle.extend(needle.chars().filter(|c| !c.is_whitespace()).map(fold));
    }

    /// `true` when the needle is empty (everything matches with score 0).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.needle.is_empty()
    }

    /// Fast subsequence test without scoring.
    #[must_use]
    pub fn is_match(&self, haystack: &str) -> bool {
        let mut needle = self.needle.iter().copied().peekable();
        for c in haystack.chars() {
            match needle.peek() {
                Some(&n) if n == fold(c) => {
                    needle.next();
                }
                Some(_) => {}
                None => break,
            }
        }
        needle.peek().is_none()
    }

    fn load(&mut self, haystack: &str) {
        self.hay.clear();
        self.hay.extend(haystack.chars().take(MAX_LEN));
        self.bonus.clear();
        let mut prev = '/';
        for &c in &self.hay {
            self.bonus.push(bonus(prev, c));
            prev = c;
        }
    }

    /// Fills `D` and `M` (row-major, `needle.len() × hay.len()`).
    fn run_dp(&mut self) {
        let (n, m) = (self.needle.len(), self.hay.len());
        self.d.clear();
        self.d.resize(n * m, SCORE_MIN);
        self.m.clear();
        self.m.resize(n * m, SCORE_MIN);

        for i in 0..n {
            let mut prev_score = SCORE_MIN;
            let gap = if i == n - 1 { SCORE_GAP_TRAILING } else { SCORE_GAP_INNER };
            let row = i * m;
            for j in 0..m {
                let idx = row + j;
                if self.needle[i] == fold(self.hay[j]) {
                    let score = if i == 0 {
                        j as Score * SCORE_GAP_LEADING + self.bonus[j]
                    } else if j > 0 {
                        let up = idx - m - 1;
                        (self.m[up] + self.bonus[j]).max(self.d[up] + SCORE_MATCH_CONSECUTIVE)
                    } else {
                        SCORE_MIN
                    };
                    self.d[idx] = score;
                    prev_score = score.max(prev_score + gap);
                } else {
                    prev_score += gap;
                }
                self.m[idx] = prev_score;
            }
        }
    }

    /// Scores `haystack`, or returns `None` if it does not match.
    ///
    /// An empty needle matches everything with score `0`.
    pub fn score(&mut self, haystack: &str) -> Option<Score> {
        if self.needle.is_empty() {
            return Some(0.0);
        }
        if !self.is_match(haystack) {
            return None;
        }
        self.load(haystack);
        let (n, m) = (self.needle.len(), self.hay.len());
        if n > m {
            // Only possible when the haystack was truncated to MAX_LEN.
            return Some(SCORE_MIN);
        }
        if n == m {
            return Some(SCORE_EXACT);
        }
        self.run_dp();
        Some(self.m[n * m - 1])
    }

    /// Writes the char indices of the optimal alignment into `out`.
    ///
    /// `out` is cleared first and left empty if there is no match, or none
    /// within the first [`MAX_LEN`] characters.
    pub fn positions(&mut self, haystack: &str, out: &mut Vec<usize>) {
        out.clear();
        if self.needle.is_empty() || !self.is_match(haystack) {
            return;
        }
        self.load(haystack);
        let (n, m) = (self.needle.len(), self.hay.len());
        if n > m {
            return;
        }
        if n == m {
            out.extend(0..n);
            return;
        }
        self.run_dp();
        if self.m[n * m - 1] == SCORE_MIN {
            // The match needs characters past MAX_LEN: there is no alignment.
            return;
        }

        out.resize(n, 0);
        let mut match_required = false;
        let mut j_end = m;
        for i in (0..n).rev() {
            let mut j = j_end;
            while j > 0 {
                j -= 1;
                let idx = i * m + j;
                let d = self.d[idx];
                if d != SCORE_MIN && (match_required || d == self.m[idx]) {
                    // If this cell was reached by extending a consecutive run,
                    // the previous needle char *must* sit immediately before it.
                    match_required = i > 0 && j > 0 && self.m[idx] == self.d[idx - m - 1] + SCORE_MATCH_CONSECUTIVE;
                    out[i] = j;
                    j_end = j;
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use proptest::prelude::*;
    use std::string::String;

    fn score(needle: &str, hay: &str) -> Option<Score> {
        FuzzyMatcher::new(needle).score(hay)
    }

    #[test]
    fn subsequence_semantics() {
        assert!(score("abc", "a_b_c").is_some());
        assert!(score("abc", "acb").is_none());
        assert_eq!(score("", "anything"), Some(0.0));
        assert_eq!(score("Kernel", "kernel_task"), score("kernel", "kernel_task"));
    }

    #[test]
    fn exact_match_wins() {
        assert_eq!(score("zsh", "ZSH"), Some(SCORE_EXACT));
        assert!(score("zsh", "zsh") > score("zsh", "zshd"));
    }

    #[test]
    fn prefers_consecutive_and_word_starts() {
        assert!(score("chr", "chrome") > score("chr", "cache_rotor"));
        assert!(score("gh", "git-helper") > score("gh", "laughing"));
        assert!(score("vsc", "VisualStudioCode") > score("vsc", "vasectomy"));
    }

    #[test]
    fn positions_follow_the_best_alignment() {
        let mut m = FuzzyMatcher::new("amor");
        let mut out = std::vec::Vec::new();
        m.positions("app/models/order", &mut out);
        assert_eq!(out, [0, 4, 11, 12]);
        m.set_needle("xyz");
        m.positions("abc", &mut out);
        assert_eq!(out.len(), 0);
    }

    #[test]
    fn a_match_past_max_len_scores_lowest_and_highlights_nothing() {
        let hay = std::format!("{}zsh", "a".repeat(MAX_LEN - 1)); // only the z is scored
        let mut m = FuzzyMatcher::new("zsh");
        assert_eq!(m.score(&hay), Some(SCORE_MIN));
        let mut out = std::vec![7];
        m.positions(&hay, &mut out);
        assert_eq!(out.len(), 0);
    }

    proptest! {
        #[test]
        fn positions_spell_the_needle(hay in "[a-zA-Z_./ -]{0,40}", picks in proptest::collection::vec(any::<prop::sample::Index>(), 0..6)) {
            // Build a needle that is guaranteed to be a subsequence of `hay`.
            let chars: std::vec::Vec<char> = hay.chars().collect();
            let mut idx: std::vec::Vec<usize> = picks.iter().map(|p| p.index(chars.len().max(1))).collect();
            idx.sort_unstable();
            idx.dedup();
            let needle: String = idx.iter().filter_map(|&i| chars.get(i)).filter(|c| !c.is_whitespace()).collect();

            let mut m = FuzzyMatcher::new(&needle);
            prop_assert!(m.score(&hay).is_some());
            let mut out = std::vec::Vec::new();
            m.positions(&hay, &mut out);
            let spelled: String = out.iter().map(|&i| chars[i].to_ascii_lowercase()).collect();
            prop_assert_eq!(spelled, needle.to_ascii_lowercase());
            prop_assert!(out.windows(2).all(|w| w[0] < w[1]));
        }

        #[test]
        fn non_subsequences_never_match(hay in "[a-c]{0,12}", needle in "[d-f]{1,4}") {
            prop_assert!(FuzzyMatcher::new(&needle).score(&hay).is_none());
        }
    }
}
