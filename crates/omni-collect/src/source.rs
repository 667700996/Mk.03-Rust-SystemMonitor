//! The [`Source`] abstraction and the string interner sources share.

use crate::hold::HoldError;
use crate::model::{HostInfo, ProcessKey, Snapshot};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

/// Anything that can produce [`Snapshot`]s.
///
/// The sampler thread owns the source exclusively, so implementations may
/// keep whatever mutable state they need (previous counters, caches) without
/// synchronisation.
pub trait Source: Send {
    /// Static facts about the observed machine.
    fn host(&self) -> &HostInfo;

    /// Produces the next snapshot, or `None` when the stream is exhausted
    /// (only finite sources, such as a replay, ever end).
    fn sample(&mut self) -> Option<Snapshot>;

    /// How long to wait before the next [`sample`](Self::sample), given the
    /// interval the user asked for. Live sources honour it; a replay instead
    /// reproduces the cadence it was recorded at.
    fn next_delay(&self, requested: Duration) -> Duration {
        requested
    }

    /// How long to wait after construction before the first sample.
    ///
    /// Counter-based metrics (CPU usage is a difference of two readings)
    /// need a baseline interval before their first value means anything.
    fn warmup(&self) -> Duration {
        Duration::ZERO
    }

    /// A short label for the UI ("live", "demo", "replay").
    fn kind(&self) -> SourceKind;

    /// Pauses the first of `keys` and its descendants, the others, for at most `limit` from now,
    /// or lets everything go if there are none. Returns how many processes that were.
    fn hold(&mut self, _keys: &[ProcessKey], _limit: Duration) -> Result<usize, HoldError> {
        Err(HoldError::Unsupported)
    }
}

/// What kind of data the UI is looking at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// Real measurements of this machine.
    Live,
    /// Deterministic synthetic telemetry.
    Synthetic,
    /// A recorded session being played back.
    Replay,
    /// Real measurements that another process takes, on another machine most of the time.
    Remote,
}

impl SourceKind {
    /// Upper-case label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Live => "LIVE",
            Self::Synthetic => "DEMO",
            Self::Replay => "REPLAY",
            Self::Remote => "REMOTE",
        }
    }
}

/// Deduplicates strings into shared `Arc<str>`s.
///
/// Process names repeat across every snapshot; interning them means a
/// 300-snapshot history stores each distinct name exactly once and a sample
/// allocates only for processes it has never seen before.
#[derive(Debug, Default)]
pub struct Interner {
    set: HashSet<Arc<str>>,
}

impl Interner {
    /// An empty interner.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the shared copy of `s`, inserting it if new.
    pub fn intern(&mut self, s: &str) -> Arc<str> {
        if let Some(existing) = self.set.get(s) {
            return Arc::clone(existing);
        }
        let arc: Arc<str> = Arc::from(s);
        self.set.insert(Arc::clone(&arc));
        arc
    }

    /// Drops strings nobody else references any more.
    pub fn collect_garbage(&mut self) {
        self.set.retain(|s| Arc::strong_count(s) > 1);
    }

    /// Number of distinct strings held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.set.len()
    }

    /// `true` if nothing is interned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interner_shares_and_collects() {
        let mut i = Interner::new();
        let a = i.intern("zsh");
        let b = i.intern("zsh");
        assert!(Arc::ptr_eq(&a, &b));
        drop(i.intern("transient"));
        assert_eq!(i.len(), 2);
        i.collect_garbage();
        assert_eq!(i.len(), 1);
        drop((a, b));
        i.collect_garbage();
        assert!(i.is_empty());
    }
}
