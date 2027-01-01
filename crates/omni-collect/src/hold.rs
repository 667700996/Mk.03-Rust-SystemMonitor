//! Pausing processes for a moment, with a dead man's switch.
//!
//! A process stopped with `SIGSTOP` stays stopped until somebody sends
//! `SIGCONT`. If omni were killed in between, nobody would. So omni never stops
//! anything itself: a second, tiny process does, the *warden*. It holds what
//! it is told to hold and lets go when it is told to, when the time it was given
//! runs out, and when the pipe it listens to closes, which the kernel sees to
//! however omni ends. If the warden is the one that is killed, omni lets go in its place.
//! And should both be killed at the same moment, a note is left behind that says who is
//! stopped, and the next omni lets them go ([`release_forgotten`]).

use crate::model::ProcessKey;
use crossbeam_channel::{Receiver, RecvTimeoutError, bounded, unbounded};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::iter;
use std::path::{Path, PathBuf};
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
    /// It could not be written down whom to let go of if everything fails.
    Note,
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
            Self::Note => "no note could be left in the temporary folder about whom to let go of",
            Self::Warden(e) => return write!(f, "the process that does the pausing failed: {e}"),
        })
    }
}

impl std::error::Error for HoldError {}

/// The note a warden leaves for as long as it has stopped somebody: the first line
/// is the warden itself, and then there is one for every process.
struct Note(PathBuf);

impl Note {
    const PREFIX: &'static str = "omni-holds-";

    /// Where only this user looks, if the system has such a place.
    fn folder() -> PathBuf {
        std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from)
    }

    /// Whole or not at all, and never through a link that somebody else has put there.
    fn write(&self, warden: ProcessKey, held: &[ProcessKey]) -> io::Result<()> {
        let lines: Vec<String> = iter::once(&warden).chain(held).map(ToString::to_string).collect();
        let draft = self.0.with_extension("new");
        let _ = fs::remove_file(&draft);
        File::create_new(&draft)?.write_all(lines.join("\n").as_bytes())?;
        fs::rename(&draft, &self.0)
    }

    fn read(path: &Path) -> Option<(ProcessKey, Vec<ProcessKey>)> {
        let text = fs::read_to_string(path).ok()?;
        let mut keys = text.lines().map(str::parse).collect::<Result<Vec<_>, _>>().ok()?.into_iter();
        Some((keys.next()?, keys.collect()))
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Whether the file is one that this user wrote: nobody else says whom omni should wake.
#[cfg(unix)]
fn is_ours(file: &fs::DirEntry) -> bool {
    use std::os::unix::fs::MetadataExt;
    let me = Pid::from_u32(std::process::id());
    let mut sys = System::new();
    let kind = ProcessRefreshKind::nothing().with_user(sysinfo::UpdateKind::Always);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[me]), true, kind);
    let user = sys.process(me).and_then(|p| p.effective_user_id().or(p.user_id()).map(|user| **user));
    // Of the entry itself, not of what a link points to.
    file.metadata().is_ok_and(|m| m.is_file() && Some(m.uid()) == user)
}

#[cfg(not(unix))]
fn is_ours(_: &fs::DirEntry) -> bool {
    false
}

/// Lets go of processes that were left behind when an omni and its warden were killed together.
/// Returns how many there were.
pub fn release_forgotten() -> usize {
    release_noted(&Note::folder(), None)
}

/// The same for the notes in `folder`, or only for that of the warden with the PID `only`.
fn release_noted(folder: &Path, only: Option<u32>) -> usize {
    let prefix = only.map_or(Note::PREFIX.to_owned(), |pid| format!("{}{pid}-", Note::PREFIX));
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let notes = entries.filter(|e| e.file_name().to_string_lossy().starts_with(&prefix) && is_ours(e));
    notes.map(|note| release(&note.path())).sum()
}

fn release(note: &Path) -> usize {
    let Some((warden, held)) = Note::read(note) else { return 0 };
    let mut grip = Grip::default();
    grip.refresh(&[warden]);
    if grip.process(warden).is_some() {
        return 0; // It is at work, for another omni.
    }
    grip.refresh(&held);
    let stopped = |key: &ProcessKey| grip.process(*key).is_some_and(|p| p.status() == ProcessStatus::Stop);
    grip.held = held.into_iter().filter(stopped).collect();
    let _ = fs::remove_file(note);
    grip.free()
}

/// Everything currently stopped by this process.
#[derive(Default)]
struct Grip {
    sys: System,
    held: Vec<ProcessKey>,
    /// Who holds, and where it writes down whom.
    note: Option<(ProcessKey, Note)>,
}

impl Grip {
    fn refresh(&mut self, keys: &[ProcessKey]) {
        // On macOS `sysinfo` looks up only once whether a process is stopped, so nothing is kept.
        self.sys = System::new();
        let pids: Vec<Pid> = keys.iter().map(|k| Pid::from_u32(k.pid)).collect();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing());
    }

    /// A grip that leaves a note in `folder` for as long as it holds somebody.
    fn noted(folder: &Path) -> Self {
        let mut me = Self::default();
        let pid = std::process::id();
        me.refresh(&[ProcessKey { pid, start_time: 0 }]);
        let start_time = me.sys.process(Pid::from_u32(pid)).map_or(0, sysinfo::Process::start_time);
        let name = format!("{}{pid}-{start_time}", Note::PREFIX);
        me.note = Some((ProcessKey { pid, start_time }, Note(folder.join(name))));
        me
    }

    /// Stops `key`, once it is written down.
    fn stop(&mut self, key: ProcessKey) -> Result<(), HoldError> {
        match self.process(key) {
            None => return Err(HoldError::Gone),
            Some(p) if p.status() == ProcessStatus::Stop => return Err(HoldError::Stopped),
            Some(_) => self.held.push(key),
        }
        let noted = self.note.as_ref().map_or(Ok(()), |(me, note)| note.write(*me, &self.held));
        let sent = noted.map(|()| self.process(key).and_then(|p| p.kill_with(Signal::Stop)));
        let trouble = match sent {
            Ok(Some(true)) => return Ok(()),
            Ok(Some(false)) => HoldError::Denied,
            Ok(None) => HoldError::Unsupported,
            Err(_) => HoldError::Note,
        };
        self.held.pop();
        Err(trouble)
    }

    /// Stops whoever was born below the held ones before they stopped, and is on no list yet.
    fn stop_newborn(&mut self) -> Result<(), HoldError> {
        // Whoever is held has no more children: this ends as soon as nobody new is found.
        for _ in 0..8 {
            self.sys = System::new();
            self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
            let born: Vec<ProcessKey> = self
                .sys
                .processes()
                .values()
                .filter(|p| p.thread_kind().is_none() && p.pid().as_u32() != std::process::id())
                .filter(|p| p.status() != ProcessStatus::Stop)
                .filter(|p| p.parent().is_some_and(|parent| self.held.iter().any(|k| k.pid == parent.as_u32())))
                .map(|p| ProcessKey { pid: p.pid().as_u32(), start_time: p.start_time() })
                .filter(|key| !self.held.contains(key))
                .collect();
            if born.is_empty() {
                break;
            }
            for key in born {
                match self.stop(key) {
                    Ok(()) | Err(HoldError::Gone | HoldError::Stopped) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(())
    }

    fn process(&self, key: ProcessKey) -> Option<&sysinfo::Process> {
        self.sys.process(Pid::from_u32(key.pid)).filter(|p| p.start_time() == key.start_time)
    }

    /// Holds `keys`, and whoever is found below them, on top of what is held already. The first one
    /// matters: without it there is no hold. Of the others, its descendants, some may have ended or be stopped anyway.
    fn hold(&mut self, keys: &[ProcessKey]) -> Result<(), HoldError> {
        self.refresh(keys);
        for (i, &key) in keys.iter().enumerate() {
            if self.held.contains(&key) {
                continue;
            }
            match self.stop(key) {
                Ok(()) => {}
                Err(HoldError::Gone | HoldError::Stopped) if i > 0 => {}
                Err(e) => {
                    self.free();
                    return Err(e);
                }
            }
        }
        self.stop_newborn().inspect_err(|_| {
            self.free();
        })
    }

    /// Lets go of everything, the last one first: a parent wakes up to children that run.
    fn free(&mut self) -> usize {
        let held = std::mem::take(&mut self.held);
        self.refresh(&held);
        let freed =
            held.iter().rev().filter(|k| self.process(**k).and_then(|p| p.kill_with(Signal::Continue)) == Some(true));
        let freed = freed.count();
        if let Some((_, note)) = &self.note {
            let _ = fs::remove_file(&note.0);
        }
        freed
    }
}

/// The warden's whole life: it obeys the lines from `orders` and answers on `answers`,
/// and lets go of everything before it returns.
///
/// `hold <ms> <pid>:<start> …` stops processes and everybody below them for at most that long,
/// and `free` lets them go. The answer to both is `ok` with all processes concerned, or a word for what is wrong.
pub fn warden(orders: impl BufRead + Send + 'static, answers: impl Write) {
    watch(orders, answers, &Note::folder());
}

fn watch(orders: impl BufRead + Send + 'static, mut answers: impl Write, notes: &Path) {
    let (tx, rx) = unbounded();
    std::thread::spawn(move || orders.lines().map_while(Result::ok).all(|line| tx.send(line).is_ok()));
    let mut grip = Grip::noted(notes);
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
                    held.map(|()| grip.held.clone())
                }
                None => {
                    let held = grip.held.clone();
                    grip.free();
                    until = None;
                    if std::mem::take(&mut expired) { Err(HoldError::Expired) } else { Ok(held) }
                }
            },
        };
        let word = match answer {
            Ok(keys) => keys.iter().fold("ok".to_owned(), |all, key| format!("{all} {key}")),
            Err(HoldError::Gone) => "gone".into(),
            Err(HoldError::Denied) => "denied".into(),
            Err(HoldError::Stopped) => "stopped".into(),
            Err(HoldError::Expired) => "expired".into(),
            Err(HoldError::Note) => "note".into(),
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
    Some((limit, words.map(str::parse).collect::<Result<_, _>>().ok()?))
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

    fn ask(&mut self, order: &str) -> Result<Vec<ProcessKey>, HoldError> {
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
            "note" => Err(HoldError::Note),
            ok => {
                let keys = ok.strip_prefix("ok").map(|keys| keys.split_whitespace().map(str::parse).collect());
                keys.and_then(Result::ok).ok_or_else(|| trouble(&"it does not make sense"))
            }
        }
    }

    /// Holds the first of `keys` and those of its descendants, the others, that still run, for at
    /// most `limit` from now; without any keys, lets go. Returns how many processes that were.
    pub fn hold(&mut self, keys: &[ProcessKey], limit: Duration) -> Result<usize, HoldError> {
        let order = if keys.is_empty() {
            "free".to_owned()
        } else {
            keys.iter().fold(format!("hold {}", limit.as_millis()), |order, key| format!("{order} {key}"))
        };
        match self.ask(&order) {
            Ok(concerned) => {
                let n = concerned.len();
                self.held = if keys.is_empty() { Vec::new() } else { concerned };
                Ok(n)
            }
            Err(e) => {
                if matches!(e, HoldError::Warden(_)) {
                    self.rescue();
                }
                self.held.clear();
                Err(e)
            }
        }
    }

    /// Its PID.
    #[must_use]
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Everybody it holds.
    #[must_use]
    pub fn held(&self) -> &[ProcessKey] {
        &self.held
    }

    /// Does the warden's work when it cannot: lets go of whomever it held.
    fn rescue(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Its note also knows those of an order that it never answered.
        release_noted(&Note::folder(), Some(self.child.id()));
        Grip { held: std::mem::take(&mut self.held), ..Grip::default() }.free();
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
    use std::io::{PipeReader, PipeWriter, Read, pipe};

    /// A process to be held, which ends with the test.
    struct Prey(Child);

    impl Prey {
        fn new() -> Self {
            Self(Command::new("sleep").arg("60").spawn().unwrap())
        }

        fn key(&self) -> ProcessKey {
            let mut grip = Grip::default();
            grip.refresh(&[ProcessKey { pid: self.0.id(), start_time: 0 }]);
            ProcessKey {
                pid: self.0.id(),
                start_time: grip.sys.process(Pid::from_u32(self.0.id())).unwrap().start_time(),
            }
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

    /// A folder of its own for every test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("omni-hold-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn notes(&self) -> usize {
            fs::read_dir(&self.0).unwrap().count()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A warden on a thread of this process.
    fn start(folder: &Folder) -> (PipeWriter, BufReader<PipeReader>, std::thread::JoinHandle<()>) {
        let (orders, tx) = pipe().unwrap();
        let (rx, answers) = pipe().unwrap();
        let notes = folder.0.clone();
        (tx, BufReader::new(rx), std::thread::spawn(move || watch(BufReader::new(orders), answers, &notes)))
    }

    /// The answer that names `keys`.
    fn ok(keys: &[ProcessKey]) -> String {
        keys.iter().fold("ok".to_owned(), |all, key| format!("{all} {key}"))
    }

    fn ask(orders: &mut PipeWriter, answers: &mut BufReader<PipeReader>, order: &str) -> String {
        writeln!(orders, "{order}").unwrap();
        let mut answer = String::new();
        answers.read_line(&mut answer).unwrap();
        answer.trim_end().to_owned()
    }

    fn hold(limit: u64, keys: &[ProcessKey]) -> String {
        keys.iter().fold(format!("hold {limit}"), |order, k| format!("{order} {k}"))
    }

    #[test]
    fn what_is_held_is_let_go_on_demand_and_when_the_pipe_closes() {
        let (a, b) = (Prey::new(), Prey::new());
        let folder = Folder::new("demand");
        let (mut orders, mut answers, warden) = start(&folder);
        let all = ok(&[a.key(), b.key()]);
        let both = hold(60_000, &[a.key(), b.key()]);
        assert_eq!(ask(&mut orders, &mut answers, &both), all);
        assert!(a.comes_to_be(true) && b.comes_to_be(true));
        assert_eq!(ask(&mut orders, &mut answers, &both), all, "holding on is not holding twice");
        assert_eq!(ask(&mut orders, &mut answers, "free"), all);
        assert!(a.comes_to_be(false) && b.comes_to_be(false));

        assert_eq!(ask(&mut orders, &mut answers, &both), all);
        assert!(a.comes_to_be(true));
        assert_eq!(folder.notes(), 1, "it is written down who is held");
        drop(orders);
        warden.join().unwrap();
        assert!(a.comes_to_be(false) && b.comes_to_be(false));
        assert_eq!(folder.notes(), 0);
    }

    #[test]
    fn nobody_is_held_for_longer_than_agreed() {
        let a = Prey::new();
        let folder = Folder::new("limit");
        let (mut orders, mut answers, _warden) = start(&folder);
        assert_eq!(ask(&mut orders, &mut answers, &hold(300, &[a.key()])), ok(&[a.key()]));
        assert!(a.comes_to_be(true) && a.comes_to_be(false));
        assert_eq!(ask(&mut orders, &mut answers, &hold(300, &[a.key()])), "expired");
        assert!(!a.stopped());
        assert_eq!(ask(&mut orders, &mut answers, "free"), "expired");
        assert_eq!(ask(&mut orders, &mut answers, "free"), "ok");
    }

    #[test]
    fn strangers_and_those_already_stopped_are_left_alone() {
        let (a, b) = (Prey::new(), Prey::new());
        let folder = Folder::new("strangers");
        let (mut orders, mut answers, _warden) = start(&folder);
        let impostor = ProcessKey { start_time: a.key().start_time + 1, ..a.key() };
        assert_eq!(ask(&mut orders, &mut answers, &hold(9_000, &[impostor])), "gone");
        assert_eq!(ask(&mut orders, &mut answers, &hold(9_000, &[b.key(), impostor])), ok(&[b.key()]));
        assert!(!a.stopped());
        assert_eq!(ask(&mut orders, &mut answers, "free"), ok(&[b.key()]));

        let mut other = Grip::default();
        other.hold(&[a.key()]).unwrap();
        assert!(a.comes_to_be(true));
        assert_eq!(ask(&mut orders, &mut answers, &hold(9_000, &[a.key()])), "stopped");
        assert_eq!(ask(&mut orders, &mut answers, &hold(9_000, &[b.key(), a.key()])), ok(&[b.key()]));
        assert_eq!(ask(&mut orders, &mut answers, "free"), ok(&[b.key()]));
        assert!(a.stopped(), "it is not ours to continue");
        other.free();
    }

    #[test]
    fn whoever_is_left_behind_is_let_go_by_the_next_omni() {
        let (a, b) = (Prey::new(), Prey::new());
        let folder = Folder::new("forgotten");
        let mut grip = Grip::noted(&folder.0);
        grip.hold(&[a.key()]).unwrap();
        assert!(a.comes_to_be(true));
        assert_eq!(release_noted(&folder.0, None), 0, "a warden at work is not disturbed");
        assert!(a.stopped());

        // The same note, by a warden that is no more.
        let dead = ProcessKey { start_time: 1, ..grip.note.as_ref().unwrap().0 };
        let note = Note(folder.0.join("omni-holds-1-1"));
        note.write(dead, &[a.key(), b.key()]).unwrap();
        assert_eq!(release_noted(&folder.0, Some(11)), 0, "somebody else's");
        assert_eq!(release_noted(&folder.0, Some(1)), 1, "one of the two was stopped");
        assert!(a.comes_to_be(false) && !b.stopped());
        assert_eq!(release_noted(&folder.0, None), 0);
        fs::write(folder.0.join("omni-holds-x"), "no note\n").unwrap();
        assert_eq!(release_noted(&folder.0, None), 0);
    }

    #[test]
    fn those_who_were_born_since_the_list_was_made_are_held_too() {
        let mut parent =
            Command::new("sh").args(["-c", "sleep 60 & sleep 60 & echo; wait"]).stdout(Stdio::piped()).spawn().unwrap();
        // The line comes when both are born, however long that takes.
        parent.stdout.as_mut().unwrap().read_exact(&mut [0]).unwrap();
        let folder = Folder::new("newborn");
        let mut grip = Grip::noted(&folder.0);
        grip.refresh(&[ProcessKey { pid: parent.id(), start_time: 0 }]);
        let start_time = grip.sys.process(Pid::from_u32(parent.id())).unwrap().start_time();
        grip.hold(&[ProcessKey { pid: parent.id(), start_time }]).unwrap();
        let held = grip.held.clone();
        assert_eq!(grip.free(), 3);
        // Children first: they would outlive the test.
        for key in held.iter().skip(1) {
            Command::new("kill").arg(key.pid.to_string()).status().unwrap();
        }
        parent.kill().unwrap();
        parent.wait().unwrap();
        assert_eq!(held.len(), 3, "{held:?}");
    }
}
