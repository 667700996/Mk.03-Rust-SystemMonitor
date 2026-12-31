//! PID-reuse-safe process signalling.
//!
//! Between the moment a user selects a process and the moment they confirm
//! "kill it", that process may exit and the kernel may hand its PID to
//! something else entirely. Signalling a bare PID would then hit an innocent
//! bystander. We therefore address processes by [`ProcessKey`] — PID **and**
//! start time — and re-verify the pair immediately before signalling.

use crate::model::ProcessKey;
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, Signal, System};

/// Which signal to deliver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Termination {
    /// `SIGTERM`: ask politely; the process may clean up.
    Graceful,
    /// `SIGKILL`: cannot be caught or ignored.
    Forceful,
}

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The signal was delivered.
    Delivered,
    /// The process had already exited (or its PID now belongs to someone else).
    Gone,
    /// The OS refused (usually: not our process).
    Denied,
}

/// The process with this PID, if there is one.
#[must_use]
pub fn key_of(pid: u32) -> Option<ProcessKey> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
        true,
        ProcessRefreshKind::nothing(),
    );
    sys.process(Pid::from_u32(pid)).map(|p| ProcessKey { pid, start_time: p.start_time() })
}

/// Whether this process is stopped, by a signal or by the terminal.
#[must_use]
pub fn is_stopped(key: ProcessKey) -> bool {
    let (pid, mut sys) = (Pid::from_u32(key.pid), System::new());
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    sys.process(pid).is_some_and(|p| p.start_time() == key.start_time && p.status() == ProcessStatus::Stop)
}

/// These processes, as far as they still run, and all their descendants, parents first.
#[must_use]
pub fn with_descendants(mut keys: Vec<ProcessKey>) -> Vec<ProcessKey> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let key = |p: &sysinfo::Process| ProcessKey { pid: p.pid().as_u32(), start_time: p.start_time() };
    keys.retain(|wanted| sys.process(Pid::from_u32(wanted.pid)).is_some_and(|p| key(p) == *wanted));
    let mut next = 0;
    while let Some(parent) = keys.get(next).map(|key| Pid::from_u32(key.pid)) {
        // On Linux threads are listed as well.
        let children = sys.processes().values().filter(|p| p.parent() == Some(parent) && p.thread_kind().is_none());
        let new: Vec<ProcessKey> = children.map(key).filter(|key| !keys.contains(key)).collect();
        keys.extend(new);
        next += 1;
    }
    keys
}

/// Signals the process identified by `key`, unless it is no longer the same process.
#[must_use]
pub fn terminate(key: ProcessKey, how: Termination) -> Outcome {
    let pid = Pid::from_u32(key.pid);
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    let Some(process) = sys.process(pid).filter(|p| p.start_time() == key.start_time) else {
        return Outcome::Gone;
    };
    let delivered = match how {
        // Platforms without SIGTERM (Windows) fall back to a hard kill.
        Termination::Graceful => process.kill_with(Signal::Term).unwrap_or_else(|| process.kill()),
        Termination::Forceful => process.kill(),
    };
    if delivered { Outcome::Delivered } else { Outcome::Denied }
}

// The test spawns `sleep`, so it needs a Unix userland.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;

    fn start_time_of(pid: u32) -> u64 {
        let mut sys = System::new();
        let pid = Pid::from_u32(pid);
        sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        sys.process(pid).unwrap().start_time()
    }

    #[test]
    fn only_signals_the_original_process() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let start_time = start_time_of(child.id());

        let impostor = ProcessKey { pid: child.id(), start_time: start_time + 1 };
        assert_eq!(terminate(impostor, Termination::Forceful), Outcome::Gone);
        assert!(child.try_wait().unwrap().is_none(), "a PID-reuse look-alike must survive");

        let real = ProcessKey { pid: child.id(), start_time };
        assert_eq!(terminate(real, Termination::Graceful), Outcome::Delivered);
        assert!(!child.wait().unwrap().success());
    }
}
