//! The process table: sorting, fuzzy filtering and the process tree.
//!
//! The view never copies process data. A [`Row`] is a 24-byte index into the
//! displayed snapshot plus the tree geometry needed to draw its guides — the
//! "is there another sibling below me at depth *d*?" bits are packed into a
//! single `u64`, so the `├─ │  └─` art is reconstructed at render time
//! without a `String` per row.
//!
//! Selection is tracked by [`ProcessKey`] — identity, not position — so the
//! highlighted process stays highlighted while the table re-sorts under it
//! every second, and disappears (rather than silently jumping to a stranger)
//! when the process exits.

use omni_collect::{ProcessKey, ProcessSample, Snapshot};
use omni_core::FuzzyMatcher;
use std::cmp::Ordering;
use std::collections::HashMap;

/// Column the table is ordered by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    /// CPU usage.
    Cpu,
    /// Resident memory.
    Memory,
    /// Process ID.
    Pid,
    /// Executable name.
    Name,
}

impl SortKey {
    /// Column header label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "MEM",
            Self::Pid => "PID",
            Self::Name => "NAME",
        }
    }

    /// The direction that is most useful by default.
    const fn natural_descending(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory)
    }

    fn next(self) -> Self {
        match self {
            Self::Cpu => Self::Memory,
            Self::Memory => Self::Pid,
            Self::Pid => Self::Name,
            Self::Name => Self::Cpu,
        }
    }
}

/// Deepest tree level whose guide lines are drawn.
pub const MAX_GUIDE_DEPTH: usize = 63;

/// One visible line of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// Index into the snapshot's process list.
    pub index: u32,
    /// Tree depth (0 for roots or in flat mode).
    pub depth: u16,
    /// Bit `d` set ⇔ the ancestor at depth `d + 1` has a later sibling, so a
    /// `│` continues through this row at that column.
    pub guides: u64,
    /// `true` if this row is its parent's last child (`└─` instead of `├─`).
    pub last: bool,
    /// Fuzzy score when a query is active.
    pub score: f32,
    /// `false` for ancestors shown only to keep a matching row in context.
    pub matched: bool,
}

/// Table state.
#[derive(Debug)]
pub struct ProcessView {
    /// Ordering column.
    pub sort: SortKey,
    /// Ordering direction.
    pub descending: bool,
    /// Hierarchical display.
    pub tree: bool,
    query: String,
    matcher: FuzzyMatcher,
    rows: Vec<Row>,
    selected: Option<ProcessKey>,
    /// Remembered so selection can fall back to the same *position* when
    /// the selected process exits.
    selected_index: usize,
}

impl Default for ProcessView {
    fn default() -> Self {
        Self {
            sort: SortKey::Cpu,
            descending: true,
            tree: false,
            query: String::new(),
            matcher: FuzzyMatcher::default(),
            rows: Vec::new(),
            selected: None,
            selected_index: 0,
        }
    }
}

fn compare(key: SortKey, a: &ProcessSample, b: &ProcessSample) -> Ordering {
    match key {
        SortKey::Cpu => a.cpu.total_cmp(&b.cpu),
        SortKey::Memory => a.memory.cmp(&b.memory),
        SortKey::Pid => a.pid.cmp(&b.pid),
        SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    }
    // Ties broken by PID so the order is total and stable frame to frame.
    .then_with(|| a.pid.cmp(&b.pid))
}

impl ProcessView {
    /// A view starting in the given layout.
    #[must_use]
    pub fn new(tree: bool, sort: SortKey) -> Self {
        Self { tree, sort, descending: sort.natural_descending(), ..Self::default() }
    }

    /// The active query.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Replaces the query.
    pub fn set_query(&mut self, query: String) {
        self.matcher.set_needle(&query);
        self.query = query;
    }

    /// Visible rows.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Sorts by `key`; choosing the active key again flips the direction.
    pub fn sort_by(&mut self, key: SortKey) {
        if self.sort == key {
            self.descending = !self.descending;
        } else {
            self.sort = key;
            self.descending = key.natural_descending();
        }
    }

    /// Advances to the next sort column.
    pub fn cycle_sort(&mut self) {
        let next = self.sort.next();
        self.sort = next;
        self.descending = next.natural_descending();
    }

    /// Identity of the selected process.
    #[must_use]
    pub fn selected(&self) -> Option<ProcessKey> {
        self.selected
    }

    /// Position of the selection in [`rows`](Self::rows).
    #[must_use]
    pub fn selected_index(&self) -> Option<usize> {
        // `then`, not `then_some`: the argument must not be evaluated for an empty table.
        (!self.rows.is_empty()).then(|| self.selected_index.min(self.rows.len() - 1))
    }

    /// Selects the row at `index` (clamped).
    pub fn select_index(&mut self, index: usize, snapshot: &Snapshot) {
        if self.rows.is_empty() {
            self.selected = None;
            self.selected_index = 0;
            return;
        }
        let index = index.min(self.rows.len() - 1);
        self.selected_index = index;
        self.selected = Some(snapshot.processes[self.rows[index].index as usize].key());
    }

    /// Selects the process `key`; the next [`rebuild`](Self::rebuild) finds its row.
    pub fn select(&mut self, key: ProcessKey) {
        self.selected = Some(key);
    }

    /// Moves the selection by `delta` rows.
    pub fn move_selection(&mut self, delta: isize, snapshot: &Snapshot) {
        let current = self.selected_index().unwrap_or(0);
        self.select_index(current.saturating_add_signed(delta), snapshot);
    }

    /// Recomputes the visible rows for `snapshot`.
    pub fn rebuild(&mut self, snapshot: &Snapshot) {
        self.rows.clear();
        let procs = &snapshot.processes;

        // 1. Score every process against the query.
        let mut scores: Vec<Option<f32>> = Vec::with_capacity(procs.len());
        for p in procs {
            let s = self.matcher.score(&p.name).or_else(|| {
                // PIDs match by prefix, so "12" finds 12, 120, 1234…
                (!self.query.is_empty() && p.pid.to_string().starts_with(self.query.trim())).then_some(0.5)
            });
            // The infinities are meaningful and survive the cast: +∞ is an exact
            // match, −∞ one that needs letters past the matcher's `MAX_LEN`.
            scores.push(s.map(|s| s as f32));
        }

        let key = self.sort;
        let desc = self.descending;
        let by_key = |a: &u32, b: &u32| {
            let ord = compare(key, &procs[*a as usize], &procs[*b as usize]);
            if desc { ord.reverse() } else { ord }
        };

        if self.tree {
            self.build_tree(snapshot, &scores, &by_key);
        } else {
            let mut idx: Vec<u32> = (0..procs.len() as u32).filter(|&i| scores[i as usize].is_some()).collect();
            if self.query.is_empty() {
                idx.sort_unstable_by(by_key);
            } else {
                // A query ranks by match quality first, like fzf.
                idx.sort_unstable_by(|a, b| {
                    scores[*b as usize]
                        .unwrap_or(0.0)
                        .total_cmp(&scores[*a as usize].unwrap_or(0.0))
                        .then_with(|| by_key(a, b))
                });
            }
            self.rows.extend(idx.into_iter().map(|i| Row {
                index: i,
                depth: 0,
                guides: 0,
                last: false,
                score: scores[i as usize].unwrap_or(0.0),
                matched: true,
            }));
        }

        // 2. Re-anchor the selection on the same process, or the same slot.
        if let Some(key) = self.selected {
            if let Some(pos) = self.rows.iter().position(|r| procs[r.index as usize].key() == key) {
                self.selected_index = pos;
                return;
            }
        }
        if self.rows.is_empty() {
            self.selected = None;
        } else {
            let idx = self.selected_index.min(self.rows.len() - 1);
            self.selected_index = idx;
            self.selected = Some(procs[self.rows[idx].index as usize].key());
        }
    }

    fn build_tree(&mut self, snapshot: &Snapshot, scores: &[Option<f32>], by_key: &dyn Fn(&u32, &u32) -> Ordering) {
        let procs = &snapshot.processes;
        let pos: HashMap<u32, u32> = procs.iter().enumerate().map(|(i, p)| (p.pid, i as u32)).collect();
        let mut children: Vec<Vec<u32>> = vec![Vec::new(); procs.len()];
        let mut roots = Vec::new();
        for (i, p) in procs.iter().enumerate() {
            match p.parent.and_then(|pp| pos.get(&pp)).filter(|&&parent| parent as usize != i) {
                Some(&parent) => children[parent as usize].push(i as u32),
                None => roots.push(i as u32),
            }
        }

        // Keep a node if it matches or any descendant does (post-order).
        let mut keep: Vec<bool> = scores.iter().map(Option::is_some).collect();
        if self.query.is_empty() {
            keep.fill(true);
        } else {
            let mut order = Vec::with_capacity(procs.len());
            let mut stack: Vec<u32> = roots.clone();
            let mut seen = vec![false; procs.len()];
            while let Some(n) = stack.pop() {
                if std::mem::replace(&mut seen[n as usize], true) {
                    continue;
                }
                order.push(n);
                stack.extend(&children[n as usize]);
            }
            for &n in order.iter().rev() {
                if children[n as usize].iter().any(|&c| keep[c as usize]) {
                    keep[n as usize] = true;
                }
            }
        }

        for list in &mut children {
            list.retain(|&c| keep[c as usize]);
            list.sort_unstable_by(by_key);
        }
        roots.retain(|&r| keep[r as usize]);
        roots.sort_unstable_by(by_key);

        // Iterative DFS; the visited set makes cyclic parent links (possible
        // when PIDs are reused mid-enumeration) harmless. Nodes only reachable
        // through a cycle have no root, so they are promoted to roots afterwards.
        let mut visited = vec![false; procs.len()];
        let mut stack: Vec<(u32, u16, u64, bool)> = roots.iter().rev().map(|&r| (r, 0, 0, false)).collect();
        let mut leftovers = (0..procs.len() as u32).filter(|&n| keep[n as usize]);
        loop {
            while let Some((n, depth, guides, last)) = stack.pop() {
                if std::mem::replace(&mut visited[n as usize], true) {
                    continue;
                }
                self.rows.push(Row {
                    index: n,
                    depth,
                    guides,
                    last,
                    score: scores[n as usize].unwrap_or(0.0),
                    matched: scores[n as usize].is_some(),
                });
                let kids = &children[n as usize];
                // Children inherit our guides, plus a continuing line at our
                // depth if *we* have siblings still to come.
                let child_guides = if depth > 0 && !last && (depth as usize) <= MAX_GUIDE_DEPTH {
                    guides | (1 << (depth - 1))
                } else {
                    guides
                };
                for (k, &c) in kids.iter().enumerate().rev() {
                    stack.push((c, depth.saturating_add(1), child_guides, k == kids.len() - 1));
                }
            }
            match leftovers.find(|&n| !visited[n as usize]) {
                Some(n) => stack.push((n, 0, 0, false)),
                None => break,
            }
        }
    }
}

/// Renders the tree guide prefix for `row` into `out` (e.g. `"│  ├─ "`).
pub fn tree_prefix(row: &Row, out: &mut String) {
    out.clear();
    if row.depth == 0 {
        return;
    }
    for d in 0..(row.depth as usize - 1).min(MAX_GUIDE_DEPTH) {
        out.push_str(if row.guides & (1 << d) != 0 { "│ " } else { "  " });
    }
    out.push_str(if row.last { "└─" } else { "├─" });
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::ProcState;

    fn p(pid: u32, parent: Option<u32>, name: &str, cpu: f32, memory: u64) -> ProcessSample {
        ProcessSample {
            pid,
            parent,
            name: name.into(),
            cpu,
            memory,
            start_time: u64::from(pid),
            state: ProcState::Running,
        }
    }

    fn snapshot(processes: Vec<ProcessSample>) -> Snapshot {
        Snapshot { processes, ..Snapshot::default() }
    }

    fn pids(v: &ProcessView, s: &Snapshot) -> Vec<u32> {
        v.rows().iter().map(|r| s.processes[r.index as usize].pid).collect()
    }

    fn sample_tree() -> Snapshot {
        snapshot(vec![
            p(1, None, "init", 0.1, 10),
            p(2, Some(1), "sshd", 0.0, 20),
            p(3, Some(1), "shell", 2.0, 30),
            p(4, Some(3), "cargo", 9.0, 40),
            p(5, Some(4), "rustc", 80.0, 500),
            p(6, Some(3), "vim", 1.0, 60),
            p(7, Some(99), "orphan", 5.0, 5),
        ])
    }

    #[test]
    fn flat_sorting_and_direction() {
        let s = sample_tree();
        let mut v = ProcessView::default();
        v.rebuild(&s);
        assert_eq!(pids(&v, &s), [5, 4, 7, 3, 6, 1, 2]);
        v.sort_by(SortKey::Pid);
        v.rebuild(&s);
        assert_eq!(pids(&v, &s), [1, 2, 3, 4, 5, 6, 7]);
        v.sort_by(SortKey::Pid);
        v.rebuild(&s);
        assert_eq!(pids(&v, &s), [7, 6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn tree_layout_and_guides() {
        let s = sample_tree();
        let mut v = ProcessView { tree: true, sort: SortKey::Pid, descending: false, ..Default::default() };
        v.rebuild(&s);
        assert_eq!(pids(&v, &s), [1, 2, 3, 4, 5, 6, 7]);
        let mut prefix = String::new();
        let drawn: Vec<String> = v
            .rows()
            .iter()
            .map(|r| {
                tree_prefix(r, &mut prefix);
                format!("{prefix}{}", s.processes[r.index as usize].name)
            })
            .collect();
        assert_eq!(drawn, ["init", "├─sshd", "└─shell", "  ├─cargo", "  │ └─rustc", "  └─vim", "orphan"]);
    }

    #[test]
    fn fuzzy_filter_keeps_ancestors_in_tree_mode() {
        let s = sample_tree();
        let mut v = ProcessView { tree: true, ..Default::default() };
        v.set_query("rsc".into());
        v.rebuild(&s);
        assert_eq!(pids(&v, &s), [1, 3, 4, 5]);
        assert_eq!(v.rows().iter().filter(|r| r.matched).count(), 1);

        v.tree = false;
        v.set_query("sh".into());
        v.rebuild(&s);
        // "shell" (prefix) outranks "sshd" (scattered).
        assert_eq!(pids(&v, &s), [3, 2]);
    }

    #[test]
    fn selection_follows_identity_across_resorts() {
        let mut s = sample_tree();
        let mut v = ProcessView::default();
        v.rebuild(&s);
        v.select_index(3, &s); // pid 3 "shell"
        assert_eq!(v.selected().unwrap().pid, 3);
        s.processes[2].cpu = 99.0; // shell becomes the top consumer
        v.rebuild(&s);
        assert_eq!(v.selected_index(), Some(0));
        assert_eq!(v.selected().unwrap().pid, 3);

        // When it exits, the selection stays at the same position.
        s.processes.remove(2);
        v.rebuild(&s);
        assert_eq!(v.selected_index(), Some(0));
        assert_eq!(v.selected().unwrap().pid, 5);
    }

    #[test]
    fn pid_prefix_search() {
        let s = sample_tree();
        let mut v = ProcessView::default();
        v.set_query("7".into());
        v.rebuild(&s);
        assert_eq!(pids(&v, &s), [7]);
    }

    #[test]
    fn a_match_past_the_scored_prefix_ranks_last() {
        let long = format!("{}zsh", "a".repeat(omni_core::fuzzy::MAX_LEN));
        let s = snapshot(vec![
            p(1, None, &long, 99.0, 0),
            p(2, None, "zsh-helper", 1.0, 0),
            p(3, None, "zsh", 0.0, 0),
            p(4, None, "z-a-s-a-h", 2.0, 0),
        ]);
        let mut v = ProcessView::default();
        v.set_query("zsh".into());
        v.rebuild(&s);
        assert_eq!(pids(&v, &s), [3, 2, 4, 1]);
    }

    #[test]
    fn parent_cycles_terminate() {
        let s = snapshot(vec![p(1, Some(2), "a", 0.0, 0), p(2, Some(1), "b", 0.0, 0)]);
        let mut v = ProcessView { tree: true, ..Default::default() };
        v.rebuild(&s);
        // A pure cycle has no root; it is still shown, and nothing hangs.
        assert_eq!(v.rows().len(), 2);
    }
}
