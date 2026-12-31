//! The job of `--lull`: a real process that is begun, paused, and let go on.
//!
//! A thread of its own looks after it, so that neither a slow frame nor a slow sample is in its way. To pause it, it asks the
//! warden, the small process that lets go of everybody when omni is gone, however that came about: a
//! job never stays paused because nobody is left to wake it.
//!
//! While omni draws on the terminal, the job writes into files without a name, and omni reads there what it said last.
//! As soon as omni leaves the screen it passes everything on. A pipe would do as well, but then the job
//! would write to nobody when omni ends, and that ends most programs. If omni does not draw, it has no part in this.

use crate::app::lull::News;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use omni_collect::ProcessKey;
use omni_collect::hold::{HoldError, Warden};
use omni_collect::signal::{self, Termination};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::iter;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How often it is looked whether the job has ended.
const LOOK: Duration = Duration::from_millis(50);
/// The warden lets go after so long without a word, and has to be told again in time.
const HOLD: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(3);
/// The most that is told of a line the job writes, in letters.
const LINE: usize = 400;
/// So much of the output is passed on in one go, in bytes.
const PIECE: u64 = 1 << 16;

enum Order {
    Run,
    /// Rest, and whoever belongs to it, but not for longer than until then.
    Rest(Vec<ProcessKey>, Instant),
    /// End it, as politely as omni itself was asked to end, with these and whoever else it has begun.
    End(Vec<ProcessKey>),
}

/// What one of the two streams of a job has written, as omni looks through it for what was said last.
struct Tail {
    file: File,
    /// How long it was when it was last looked at, and where the first line begins that had no end then.
    long: u64,
    told: u64,
}

impl Tail {
    const fn new(file: File) -> Self {
        Self { file, long: 0, told: 0 }
    }

    /// The last line that is complete, if there is a new one. However much was written, only the end of it is read.
    fn look(&mut self) -> Option<String> {
        let long = self.file.metadata().ok()?.len();
        if long == self.long {
            return None;
        }
        self.long = long;
        self.told = self.told.max(long.saturating_sub(4 * LINE as u64));
        let mut new = Vec::new();
        self.file.seek(SeekFrom::Start(self.told)).ok()?;
        (&self.file).take(long - self.told).read_to_end(&mut new).ok()?;
        // Whoever draws a bar of progress begins the same line anew.
        let end = new.iter().rposition(|byte| matches!(byte, b'\n' | b'\r'))?;
        self.told += end as u64 + 1;
        let lines = new[..end].rsplit(|byte| matches!(byte, b'\n' | b'\r'));
        lines.map(|line| plain(&String::from_utf8_lossy(line))).find(|line| !line.is_empty())
    }
}

/// Passes on to the terminal what the job writes into its files, from the beginning, for as long as somebody wants to
/// know how far it is. It has a thread of its own: a terminal that nobody reads makes it wait for ever, and nothing else.
fn pass_on(mut files: Vec<File>, shown: &Weak<[AtomicU64; 2]>) {
    while let Some(shown) = shown.upgrade() {
        let mut idle = true;
        for (i, (file, shown)) in files.iter_mut().zip(&*shown).enumerate() {
            let mut out: Box<dyn Write> = if i == 0 { Box::new(io::stdout()) } else { Box::new(io::stderr()) };
            let copied = io::copy(&mut file.take(PIECE), &mut out).and_then(|n| out.flush().map(|()| n));
            idle &= !matches!(copied, Ok(1..));
            match copied {
                Ok(n) => shown.fetch_add(n, Relaxed),
                // Nobody reads it any more, and that is no reason to end the job.
                Err(_) => shown.swap(u64::MAX / 2, Relaxed),
            };
        }
        drop(shown);
        if idle {
            std::thread::sleep(LOOK);
        }
    }
}

/// A file to write to and the same to read from twice, which only this process can reach and which is gone with it.
fn nameless() -> io::Result<(File, [File; 2])> {
    let folder = std::env::temp_dir();
    for n in 0..100 {
        let path = folder.join(format!("omni-job-{}-{n}", std::process::id()));
        let mut options = File::options();
        options.append(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(&path) {
            Ok(to) => {
                let from = [File::open(&path), File::open(&path)];
                // Where an open file cannot be removed it stays, and holds nothing but the output.
                let _ = std::fs::remove_file(&path);
                let [one, other] = from;
                return Ok((to, [one?, other?]));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// The time, as samples have it.
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

/// A line without its colours and other orders to the terminal, for omni writes it in a place of its own.
fn plain(line: &str) -> String {
    let (mut out, mut letters) = (String::new(), line.chars());
    while let Some(c) = letters.next() {
        // An order begins with ESC [ and ends with the first letter, or the like.
        if c == '\u{1b}' {
            if letters.next() == Some('[') {
                letters.by_ref().find(|c| ('@'..='~').contains(c));
            }
        } else if !c.is_control() {
            out.push(c);
        } else if c == '\t' {
            out.push(' ');
        }
    }
    out.trim().chars().take(LINE).collect()
}

/// The job, and the thread that looks after it.
pub struct Job {
    orders: Option<Sender<Order>>,
    news: Receiver<News>,
    /// What it has written while omni draws, to be passed on afterwards, and how much of it has been.
    output: Vec<File>,
    shown: Arc<[AtomicU64; 2]>,
    keeper: Option<JoinHandle<()>>,
    /// What it was told last, and which processes were known to be part of it.
    told: Option<bool>,
    family: Vec<ProcessKey>,
}

impl Job {
    /// Makes ready to run `command`, which is not begun yet. If `hidden`, omni draws on the terminal: then the job reads
    /// nothing, and what it writes is kept until [`Job::uncover`]. `omni` is this program, which is its own warden.
    pub fn new(command: &[String], hidden: bool, omni: Option<PathBuf>) -> io::Result<Self> {
        let (tx, orders) = unbounded();
        let (tell, news) = unbounded();
        let (mut tails, mut files, mut output) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..if hidden { 2 } else { 0 } {
            let (to, [look, pass]) = nameless()?;
            files.push(to);
            tails.push(Tail::new(look));
            output.push(pass);
        }
        let command = command.to_vec();
        let keeper = std::thread::Builder::new().name("omni-job".into()).spawn(move || {
            Keeper { command, files, tails, omni, news: tell, child: None, key: None, warden: None, able: true }
                .keep(&orders);
        })?;
        let shown = Arc::default();
        Ok(Self { orders: Some(tx), news, output, shown, keeper: Some(keeper), told: None, family: Vec::new() })
    }

    /// What becomes of it.
    #[must_use]
    pub const fn news(&self) -> &Receiver<News> {
        &self.news
    }

    /// Whether it should run from now on. `family` are the processes that are known to belong to it, and `spare` is for how
    /// long it may still rest: if nobody says anything else until then, for omni is stuck, it runs all the same.
    pub fn wish(&mut self, run: bool, family: &[ProcessKey], spare: Duration) {
        if self.family != family {
            self.family = family.to_vec();
        }
        if run && self.told == Some(true) {
            return;
        }
        self.told = Some(run);
        self.order(if run { Order::Run } else { Order::Rest(family.to_vec(), Instant::now() + spare) });
    }

    fn order(&self, order: Order) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(order);
        }
    }

    /// omni no longer draws: what the job has written and will write goes to the terminal.
    pub fn uncover(&mut self) {
        let files: io::Result<Vec<File>> = self.output.iter().map(File::try_clone).collect();
        let (Ok(files), shown) = (files, Arc::downgrade(&self.shown)) else { return };
        let passing = std::thread::Builder::new().name("omni-output".into()).spawn(move || pass_on(files, &shown));
        // What omni says next comes after it, unless there is a lot.
        let until = Instant::now() + 10 * LOOK;
        while passing.is_ok() && !self.is_shown() && Instant::now() < until {
            std::thread::sleep(LOOK / 10);
        }
    }

    /// Whether everything it has written so far is where it belongs.
    #[must_use]
    pub fn is_shown(&self) -> bool {
        let long = |file: &File| file.metadata().map_or(0, |of| of.len());
        self.output.iter().zip(&*self.shown).all(|(file, shown)| shown.load(Relaxed) >= long(file))
    }

    /// Asks the job and everybody who belongs to it to end, awake. What comes of that will be news.
    pub fn end(&self) {
        self.order(Order::End(self.family.clone()));
    }
}

impl Drop for Job {
    /// A job that goes on without omni goes on awake.
    fn drop(&mut self) {
        self.orders = None;
        if let Some(keeper) = self.keeper.take() {
            let _ = keeper.join();
        }
    }
}

struct Keeper {
    command: Vec<String>,
    /// What it writes to, if omni draws, and where omni reads it.
    files: Vec<File>,
    tails: Vec<Tail>,
    omni: Option<PathBuf>,
    news: Sender<News>,
    child: Option<Child>,
    key: Option<ProcessKey>,
    warden: Option<Warden>,
    /// Whether it can be paused.
    able: bool,
}

impl Keeper {
    fn keep(mut self, orders: &Receiver<Order>) {
        // Whom to hold, and when the warden has to hear it again.
        let mut resting: Option<(Vec<ProcessKey>, Instant)> = None;
        // When it has to run, and whether nothing holds it any more.
        let (mut until, mut hurried) = (None, false);
        // Whether somebody else has stopped it, and when that is looked at next.
        let (mut halted, mut look) = (false, Instant::now());
        loop {
            match orders.recv_timeout(LOOK) {
                Ok(Order::Run) => {
                    (resting, until) = (None, None);
                    if !self.run() {
                        return;
                    }
                }
                Ok(Order::Rest(family, latest)) if self.able && !hurried => {
                    until = Some(latest);
                    // Itself first: without it there is nobody to hold.
                    if let (Some(first), None) = (self.key, &resting) {
                        let others = family.into_iter().filter(|key| *key != first);
                        resting = Some((iter::once(first).chain(others).collect(), Instant::now()));
                    }
                }
                Ok(Order::Rest(..)) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Order::End(known)) => {
                    let all: Vec<ProcessKey> = self.key.into_iter().chain(known).collect();
                    // Looked up first: whoever loses its parent cannot be found any more.
                    let all = signal::with_descendants(all);
                    self.hold(&[]);
                    for key in all {
                        let _ = signal::terminate(key, Termination::Graceful);
                    }
                    (resting, until, hurried) = (None, None, true);
                    if self.child.is_none() {
                        return;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.hold(&[]);
                    return;
                }
            }
            if until.is_some_and(|until| Instant::now() >= until) {
                (resting, until, hurried) = (None, None, true);
                let _ = self.news.send(News::Hurried);
                if !self.run() {
                    return;
                }
            }
            if let Some((family, again)) = &mut resting {
                if Instant::now() >= *again {
                    *again = Instant::now() + AGAIN;
                    let family = std::mem::take(family);
                    self.hold(&family);
                    // If somebody else holds it at the moment there is nothing to be done, but later there may be.
                    resting = self.able.then_some((family, Instant::now() + AGAIN));
                }
            }
            if resting.is_none() && Instant::now() >= look {
                look = Instant::now() + Duration::from_secs(1);
                let now = self.key.is_some_and(signal::is_stopped);
                if now != halted {
                    halted = now;
                    let _ = self.news.send(News::Halted(halted));
                }
            }
            if self.ended() {
                return;
            }
        }
    }

    /// Begins it, or lets it go on. Whether there is a job.
    fn run(&mut self) -> bool {
        if self.child.is_some() {
            self.hold(&[]);
            return true;
        }
        let begun = self.begin();
        if let Err(e) = &begun {
            let _ = self.news.send(News::Failed(e.to_string()));
        }
        begun.is_ok()
    }

    fn begin(&mut self) -> io::Result<()> {
        let (program, args) = self.command.split_first().ok_or(io::ErrorKind::InvalidInput)?;
        let mut command = Command::new(program);
        command.args(args);
        if let (Some(error), Some(out)) = (self.files.pop(), self.files.pop()) {
            command.stdin(Stdio::null()).stdout(out).stderr(error);
            // The keys are for omni. Whoever is not in the foreground is stopped if it reads the terminal behind omni's
            // back, to ask for a password perhaps, and that is seen.
            #[cfg(unix)]
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
        }
        let child = command.spawn().map_err(|e| io::Error::new(e.kind(), format!("{program}: {e}")))?;
        self.key = signal::key_of(child.id());
        self.child = Some(child);
        // It may be over before anybody could look at it.
        if let Some(key) = self.key {
            let _ = self.news.send(News::Began(key));
        }
        Ok(())
    }

    /// Holds the processes, or lets go of all. Whether that is how it is now.
    fn hold(&mut self, family: &[ProcessKey]) -> bool {
        if self.warden.is_none() {
            if family.is_empty() {
                return true;
            }
            self.warden = self.omni.as_deref().and_then(|omni| Warden::spawn(omni).ok());
        }
        let Some(warden) = &mut self.warden else {
            self.give_up(&HoldError::Unsupported);
            return false;
        };
        match warden.hold(family, HOLD) {
            Ok(_) => true,
            // It has ended just now, as will be seen soon, or it is stopped already, by whomever.
            Err(HoldError::Gone | HoldError::Stopped) => false,
            // omni was asleep. Everybody is awake; from here on as before.
            Err(HoldError::Expired) => {
                family.is_empty() || {
                    let _ = warden.hold(&[], HOLD);
                    warden.hold(family, HOLD).is_ok()
                }
            }
            Err(e) => {
                self.give_up(&e);
                false
            }
        }
    }

    fn give_up(&mut self, why: &HoldError) {
        if self.able {
            self.able = false;
            let _ = self.news.send(News::Unstoppable(why.to_string()));
        }
    }

    /// Passes on what it has written, and says what it said last.
    fn listen(&mut self) {
        for tail in &mut self.tails {
            if let Some(line) = tail.look() {
                let _ = self.news.send(News::Said(line));
            }
        }
    }

    /// Whether it has ended, which is told once everything it wrote has been read.
    fn ended(&mut self) -> bool {
        let status = self.child.as_mut().and_then(|child| child.try_wait().ok().flatten());
        self.listen();
        if let Some(status) = status {
            let _ = self.news.send(verdict(status));
        }
        status.is_some()
    }
}

#[cfg(unix)]
fn verdict(status: ExitStatus) -> News {
    use std::os::unix::process::ExitStatusExt;
    status.signal().map_or_else(|| News::Ended(status.code().unwrap_or(1)), News::Killed)
}

#[cfg(not(unix))]
fn verdict(status: ExitStatus) -> News {
    News::Ended(status.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_told_without_what_the_terminal_makes_of_it() {
        assert_eq!(plain("\u{1b}[1;32m  ok\u{1b}[0m\tnine of ten\u{7} "), "ok nine of ten");
        assert_eq!(plain("\u{1b}[2"), "");
        assert_eq!(plain("\u{1b}"), "");
    }

    #[test]
    fn much_is_written_and_only_the_end_is_told() {
        let (mut to, [look, _]) = nameless().unwrap();
        let mut tail = Tail::new(look);
        assert_eq!(tail.look(), None);
        write!(to, "one\ntwo\n\nthr").unwrap();
        assert_eq!(tail.look().as_deref(), Some("two"));
        assert_eq!(tail.look(), None);
        // The rest of a line comes later, and a bar of progress begins anew without ever ending one.
        write!(to, "ee\r10%\r20").unwrap();
        assert_eq!(tail.look().as_deref(), Some("10%"));
        to.write_all(&vec![b'x'; 3_000_000]).unwrap();
        assert_eq!(tail.look(), None);
        write!(to, "\nlast\n").unwrap();
        assert_eq!(tail.look().as_deref(), Some("last"));
        assert!(tail.told == 3_000_000 + 27 && tail.long == tail.told, "{}", tail.told);
    }

    #[test]
    fn what_a_job_writes_is_for_nobody_else() {
        let (to, _) = nameless().unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::MetadataExt::mode(&to.metadata().unwrap()) & 0o777, 0o600);
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::MetadataExt::nlink(&to.metadata().unwrap()), 0, "it has no name");
    }
}
