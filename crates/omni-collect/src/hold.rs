//! Pausing processes for a moment, with a dead man's switch.
//!
//! A process stopped with `SIGSTOP` stays stopped until somebody sends
//! `SIGCONT`. If omni were killed in between, nobody would. So omni never stops
//! anything itself: a second, tiny process does, the *warden*. It holds what
//! it is told to hold and lets go when it is told to, when the time it was given
//! runs out, and when the pipe it listens to closes, which the kernel sees to
//! however omni ends. If the warden is the one that is killed, omni lets go in its place.

use crate::model::ProcessKey;
use crossbeam_channel::{Receiver, RecvTimeoutError, bounded, unbounded};
use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, Signal, System};

/// The longest wait for the warden's answer.
const PATIENCE: Duration = Duration::from_secs(3);

/// Why processes could not be held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoldError {
    /// Neither this platform nor this source can pause a process.
    Unsupported,
    /// The process has ended.
    Gone,
    /// The operating system does not allow it.
    Denied,
    /// Somebody else has stopped it already.
    Stopped,
    /// The time ran out, and it was let go early.
    Expired,
    /// The warden is in trouble.
    Warden(String),
}

impl fmt::Display for HoldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unsupported => "processes cannot be paused here",
            Self::Gone => "it has ended",
            Self::Denied => "permission denied",
            Self::Stopped => "it was stopped already",
            Self::Expired => "it was let go early, because omni had stalled",
            Self::Warden(e) => return write!(f, "the process that does the pausing failed: {e}"),
        })
    }
}

impl std::error::Error for HoldError {}

/// Everything currently stopped by this process.
#[derive(Default)]
struct Grip {
    sys: System,
    held: Vec<ProcessKey>,
}

impl Grip {
    fn refresh(&mut self, keys: &[ProcessKey]) {
        let pids: Vec<Pid> = keys.iter().map(|k| Pid::from_u32(k.pid)).collect();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing());
    }

    fn process(&self, key: ProcessKey) -> Option<&sysinfo::Process> {
        self.sys.process(Pid::from_u32(key.pid)).filter(|p| p.start_time() == key.start_time)
    }

    /// Holds `keys` on top of what is held already. The first one matters: without
    /// it there is no hold. Of the others, its descendants, some may have ended or be stopped anyway.
    fn hold(&mut self, keys: &[ProcessKey]) -> Result<usize, HoldError> {
        self.refresh(keys);
        for (i, &key) in keys.iter().enumerate() {
            if self.held.contains(&key) {
                continue;
            }
            let trouble = match self.process(key) {
                None => HoldError::Gone,
                Some(p) if p.status() == ProcessStatus::Stop => HoldError::Stopped,
                Some(p) => match p.kill_with(Signal::Stop) {
                    Some(true) => {
                        self.held.push(key);
                        continue;
                    }
                    Some(false) => HoldError::Denied,
                    None => HoldError::Unsupported,
                },
            };
            if i == 0 || !matches!(trouble, HoldError::Gone | HoldError::Stopped) {
                self.free();
                return Err(trouble);
            }
        }
        Ok(self.held.len())
    }

    /// Lets go of everything, the last one first: a parent wakes up to children that run.
    fn free(&mut self) -> usize {
        let held = std::mem::take(&mut self.held);
        self.refresh(&held);
        held.iter().rev().filter(|k| self.process(**k).and_then(|p| p.kill_with(Signal::Continue)) == Some(true)).count()
    }
}

/// The warden's whole life: it obeys the lines from `orders` and answers on `answers`,
/// and lets go of everything before it returns.
///
/// `hold <ms> <pid>:<start> …` stops processes for at most that long and `free` lets them go.
pub fn warden(orders: impl BufRead + Send + 'static, mut answers: impl Write) {
    let (tx, rx) = unbounded();
    std::thread::spawn(move || orders.lines().map_while(Result::ok).all(|line| tx.send(line).is_ok()));
    let mut grip = Grip::default();
    let mut until: Option<Instant> = None;
    let mut expired = false;
    loop {
        let order = match until {
            Some(until) => rx.recv_deadline(until),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let answer = match order {
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                grip.free();
                (until, expired) = (None, true);
                continue;
            }
            Ok(line) => match line.strip_prefix("hold ").and_then(parse_hold) {
                Some(_) if expired => Err(HoldError::Expired),
                Some((limit, keys)) => {
                    let held = grip.hold(&keys);
                    until = held.is_ok().then(|| Instant::now() + limit);
                    held
                }
                None => {
                    let freed = grip.free();
                    until = None;
                    if std::mem::take(&mut expired) { Err(HoldError::Expired) } else { Ok(freed) }
                }
            },
        };
        let word = match answer {
            Ok(n) => format!("ok {n}"),
            Err(HoldError::Gone) => "gone".into(),
            Err(HoldError::Denied) => "denied".into(),
            Err(HoldError::Stopped) => "stopped".into(),
            Err(HoldError::Expired) => "expired".into(),
            Err(_) => "unsupported".into(),
        };
        // Whoever no longer listens has closed the other pipe too.
        let _ = writeln!(answers, "{word}").and_then(|()| answers.flush());
    }
    grip.free();
}

fn parse_hold(order: &str) -> Option<(Duration, Vec<ProcessKey>)> {
    let mut words = order.split(' ');
    let limit = Duration::from_millis(words.next()?.parse().ok()?);
    let key = |word: &str| {
        let (pid, start) = word.split_once(':')?;
        Some(ProcessKey { pid: pid.parse().ok()?, start_time: start.parse().ok()? })
    };
    Some((limit, words.map(key).collect::<Option<Vec<_>>>()?))
}

/// omni's end of the pipe to a running warden.
pub struct Warden {
    child: Child,
    orders: Option<ChildStdin>,
    answers: Receiver<String>,
    held: Vec<ProcessKey>,
}

impl Warden {
    /// Starts `program`, which has to call [`warden`] when it is given `--warden`.
    pub fn spawn(program: &Path) -> io::Result<Self> {
        let mut command = Command::new(program);
        command.arg("--warden").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // Out of reach of the signals a closing terminal sends to omni's group.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn()?;
        let orders = child.stdin.take();
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let (tx, answers) = bounded(1);
        std::thread::spawn(move || {
            BufReader::new(output).lines().map_while(Result::ok).all(|line| tx.send(line).is_ok())
        });
        Ok(Self { child, orders, answers, held: Vec::new() })
    }

    fn ask(&mut self, order: &str) -> Result<usize, HoldError> {
        let trouble = |e: &dyn fmt::Display| HoldError::Warden(e.to_string());
        let pipe = self.orders.as_mut().ok_or(HoldError::Gone)?;
        writeln!(pipe, "{order}").map_err(|e| trouble(&e))?;
        let answer = self.answers.recv_timeout(PATIENCE).map_err(|e| trouble(&e))?;
        match answer.as_str() {
            "gone" => Err(HoldError::Gone),
            "denied" => Err(HoldError::Denied),
            "stopped" => Err(HoldError::Stopped),
            "expired" => Err(HoldError::Expired),
            "unsupported" => Err(HoldError::Unsupported),
            ok => ok.strip_prefix("ok ").and_then(|n| n.parse().ok()).ok_or_else(|| trouble(&"it does not make sense")),
        }
    }

    /// Holds the first of `keys` and those of its descendants, the others, that still run, for at
    /// most `limit` from now; without any keys, lets go. Returns how many processes that were.
    pub fn hold(&mut self, keys: &[ProcessKey], limit: Duration) -> Result<usize, HoldError> {
        let order = if keys.is_empty() {
            "free".to_owned()
        } else {
            let keys: String = keys.iter().map(|k| format!(" {}:{}", k.pid, k.start_time)).collect();
            format!("hold {}{keys}", limit.as_millis())
        };
        self.held.extend(keys);
        let answer = self.ask(&order);
        if matches!(answer, Err(HoldError::Warden(_))) {
            self.rescue();
        } else if keys.is_empty() || answer.is_err() {
            self.held.clear();
        }
        answer
    }

    /// Does the warden's work when it cannot: lets go of whatever it may have held.
    fn rescue(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        Grip { sys: System::new(), held: std::mem::take(&mut self.held) }.free();
    }
}

impl Drop for Warden {
    fn drop(&mut self) {
        // The closing pipe is its signal to let go and leave.
        self.orders = None;
        let until = Instant::now() + PATIENCE;
        while !matches!(self.child.try_wait(), Ok(Some(_)) | Err(_)) {
            if Instant::now() > until {
                self.rescue();
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if !self.held.is_empty() {
            self.rescue();
        }
    }
}

// The tests hold a `sleep`, so they need a Unix userland.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{PipeReader, PipeWriter, pipe};

    /// A process to be held, which ends with the test.
    struct Prey(Child);

    impl Prey {
        fn new() -> Self {
            Self(Command::new("sleep").arg("60").spawn().unwrap())
        }

        fn key(&self) -> ProcessKey {
            let mut grip = Grip::default();
            grip.refresh(&[ProcessKey { pid: self.0.id(), start_time: 0 }]);
            ProcessKey { pid: self.0.id(), start_time: grip.sys.process(Pid::from_u32(self.0.id())).unwrap().start_time() }
        }

        fn stopped(&self) -> bool {
            let mut grip = Grip::default();
            grip.refresh(&[self.key()]);
            grip.process(self.key()).unwrap().status() == ProcessStatus::Stop
        }

        fn comes_to_be(&self, stopped: bool) -> bool {
            let until = Instant::now() + Duration::from_secs(10);
            while self.stopped() != stopped && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            self.stopped() == stopped
        }
    }

    impl Drop for Prey {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// A warden on a thread of this process.
    fn start() -> (PipeWriter, BufReader<PipeReader>, std::thread::JoinHandle<()>) {
        let (orders, tx) = pipe().unwrap();
        let (rx, answers) = pipe().unwrap();
        (tx, BufReader::new(rx), std::thread::spawn(move || warden(BufReader::new(orders), answers)))
    }

    fn ask(orders: &mut PipeWriter, answers: &mut BufReader<PipeReader>, order: &str) -> String {
        writeln!(orders, "{order}").unwrap();
        let mut answer = String::new();
        answers.read_line(&mut answer).unwrap();
        answer.trim_end().to_owned()
    }

    fn hold(limit: u64, keys: &[ProcessKey]) -> String {
        keys.iter().fold(format!("hold {limit}"), |order, k| format!("{order} {}:{}", k.pid, k.start_time))
    }

    #[test]
    fn what_is_held_is_let_go_on_demand_and_when_the_pipe_closes() {
        let (a, b) = (Prey::new(), Prey::new());
        let (mut orders, mut answers, warden) = start();
        let both = hold(60_000, &[a.key(), b.key()]);
        assert_eq!(ask(&mut orders, &mut answers, &both), "ok 2");
        assert!(a.comes_to_be(true) && b.comes_to_be(true));
        assert_eq!(ask(&mut orders, &mut answers, &both), "ok 2", "holding on is not holding twice");
        assert_eq!(ask(&mut orders, &mut answers, "free"), "ok 2");
        assert!(a.comes_to_be(false) && b.comes_to_be(false));

        assert_eq!(ask(&mut orders, &mut answers, &both), "ok 2");
        assert!(a.comes_to_be(true));
        drop(orders);
        warden.join().unwrap();
        assert!(a.comes_to_be(false) && b.comes_to_be(false));
    }

    #[test]
    fn nobody_is_held_for_longer_than_agreed() {
        let a = Prey::new();
        let (mut orders, mut answers, _warden) = start();
        assert_eq!(ask(&mut orders, &mut answers, &hold(300, &[a.key()])), "ok 1");
        assert!(a.comes_to_be(true) && a.comes_to_be(false));
        assert_eq!(ask(&mut orders, &mut answers, &hold(300, &[a.key()])), "expired");
        assert!(!a.stopped());
        assert_eq!(ask(&mut orders, &mut answers, "free"), "expired");
        assert_eq!(ask(&mut orders, &mut answers, "free"), "ok 0");
    }

    #[test]
    fn strangers_and_those_already_stopped_are_left_alone() {
        let (a, b) = (Prey::new(), Prey::new());
        let (mut orders, mut answers, _warden) = start();
        let impostor = ProcessKey { start_time: a.key().start_time + 1, ..a.key() };
        assert_eq!(ask(&mut orders, &mut answers, &hold(9_000, &[impostor])), "gone");
        assert_eq!(ask(&mut orders, &mut answers, &hold(9_000, &[b.key(), impostor])), "ok 1");
        assert!(!a.stopped());
        assert_eq!(ask(&mut orders, &mut answers, "free"), "ok 1");

        let mut other = Grip::default();
        other.hold(&[a.key()]).unwrap();
        assert!(a.comes_to_be(true));
        assert_eq!(ask(&mut orders, &mut answers, &hold(9_000, &[a.key()])), "stopped");
        assert_eq!(ask(&mut orders, &mut answers, &hold(9_000, &[b.key(), a.key()])), "ok 1");
        assert_eq!(ask(&mut orders, &mut answers, "free"), "ok 1");
        assert!(a.stopped(), "it is not ours to continue");
        other.free();
    }
}
