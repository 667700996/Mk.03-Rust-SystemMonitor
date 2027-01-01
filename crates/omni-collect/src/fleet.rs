//! Several machines, asked for the time and how they are at the same moments.
//!
//! There is no server, no port and no protocol of omni's own. The other machine's `omni --pipe` is started over ssh, or
//! by any command that connects two pipes, and what it writes is a `.omni` recording, as it would write into a file.
//! Every byte that goes the other way asks for one sample. So
//!
//! * whoever watches sets the pace, and a slow line is asked less often instead of piling up answers;
//! * a sample was taken between its question and its answer, whatever the other clock says, and that is also all that
//!   [`Clock`](omni_core::clock::Clock) needs to know how far it is off;
//! * nothing is left behind: when the pipe closes, the other end is done.
//!
//! One thread begins a round every interval, and asks everybody who does not owe an answer. Every machine has a thread
//! that waits for it, so none can hold up the others.

use crate::live::LiveSource;
use crate::model::{HostInfo, ProcessSample, Snapshot};
use crate::recording::{Incoming, IncomingError, RecordingWriter, first_line};
use crate::source::{Source, SourceKind};
use crate::synthetic::SyntheticSource;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, bounded, never, select, unbounded};
use omni_core::Pcg32;
use std::fmt;
use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a machine may owe an answer before the line is given up.
const PATIENCE: Duration = Duration::from_secs(20);
/// Most programs of a far machine that are looked at. Whatever is sent costs time and memory here, so there has to be a
/// limit.
pub const MOST_PROGRAMS: usize = 1 << 12;
/// Longest pause before the next attempt to reach a machine that is gone.
const LONGEST_PAUSE: Duration = Duration::from_secs(30);
/// Where omni may be besides the search path, which is short for commands over ssh.
const FAR_COMMAND: &str =
    r#"sh -c 'PATH="$PATH:$HOME/.cargo/bin:$HOME/.local/bin:/usr/local/bin:/opt/homebrew/bin"; exec omni --pipe'"#;

// ───────────────────────────────────── the other end ────────────────────────

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Brings a story to the present, as if its sample had been taken at `now`. Everything in it moves by the same whole
/// seconds as the first one did, so that a program stays the one that was started then.
fn redate(snapshot: &mut Snapshot, now: u64, moved: &mut Option<i64>) {
    let by = *moved.get_or_insert((now as i64 - snapshot.timestamp_ms as i64) / 1_000);
    for p in &mut snapshot.processes {
        p.start_time = p.start_time.saturating_add_signed(by);
    }
    // Nobody had to look around.
    (snapshot.timestamp_ms, snapshot.collect_us) = (now, 0);
}

/// Answers every byte of `questions` with a sample of `source`, written to `out` as a recording, until there are no more.
///
/// A fictional machine lives at a fictional time; it is given the real one here.
///
/// # Errors
///
/// If `questions` cannot be read or `out` not be written, unless that is because nobody is there any more.
pub fn serve(source: &mut dyn Source, mut questions: impl Read, out: impl Write) -> io::Result<()> {
    let mut writer = RecordingWriter::new(out, source.host())?;
    std::thread::sleep(source.warmup());
    let (mut asked, mut moved) = ([0; 64], None);
    loop {
        let count = match questions.read(&mut asked) {
            Ok(0) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            read => read?,
        };
        for _ in 0..count {
            let Some(mut snapshot) = source.sample() else { return Ok(()) };
            if source.kind() == SourceKind::Synthetic {
                redate(&mut snapshot, unix_ms(), &mut moved);
            }
            match writer.write(&snapshot) {
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(()),
                written => written?,
            };
        }
    }
}

// ───────────────────────────────────── whom to ask ──────────────────────────

/// How a machine is reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// This one: `.`
    Here,
    /// A destination for ssh: `web1`, `me@example.org`
    Ssh(String),
    /// A command that connects to an `omni --pipe` somewhere: `!docker exec -i db omni --pipe`
    Command(String),
    /// A fictional workstation, whose story runs so many seconds late: `demo:7`, `demo:7+4`
    Fiction(u64, u32),
}

/// A machine to watch, and what to call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    /// Letters, digits, dots, hyphens and underscores.
    pub name: String,
    /// How it is reached.
    pub target: Target,
}

fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_alphanumeric() || c == '_')
        && text.chars().all(|c| c.is_alphanumeric() || "._-".contains(c))
}

impl std::str::FromStr for Machine {
    type Err = String;

    /// Reads `TARGET` or `NAME=TARGET`.
    fn from_str(text: &str) -> Result<Self, String> {
        let (name, target) = match text.split_once('=') {
            Some((name, target)) if is_name(name) => (Some(name), target),
            Some((name, _)) if !name.starts_with('!') => {
                return Err(format!("{name:?} cannot be a name: letters, digits, dots and hyphens can"));
            }
            _ => (None, text),
        };
        let (short, target) = if target == "." {
            ("here".to_owned(), Target::Here)
        } else if let Some(command) = target.strip_prefix('!') {
            if command.trim().is_empty() {
                return Err("a command should follow the !".into());
            }
            let first = command.split_whitespace().next().unwrap_or_default();
            (first.rsplit('/').next().unwrap_or_default().to_owned(), Target::Command(command.to_owned()))
        } else if let Some(story) = target.strip_prefix("demo:") {
            let (seed, late) = story.split_once('+').unwrap_or((story, "0"));
            let wrong = || format!("demo:{story} should be a number, such as demo:7 or demo:7+4");
            let (seed, late) = (seed.parse().map_err(|_| wrong())?, late.parse().map_err(|_| wrong())?);
            if late > 3_600 {
                return Err("a story can be an hour late at most".into());
            }
            (format!("demo{seed}"), Target::Fiction(seed, late))
        } else {
            // It must not be taken for an option of ssh, nor for two words.
            if target.is_empty()
                || target.starts_with('-')
                || target.contains(|c: char| c.is_whitespace() || c.is_control())
            {
                return Err(format!("{target:?} is not a destination for ssh"));
            }
            let host = target.rsplit(['@', '/']).next().unwrap_or(target);
            (host.split(':').next().unwrap_or(host).to_owned(), Target::Ssh(target.to_owned()))
        };
        let name = name.unwrap_or(&short);
        if !is_name(name) {
            return Err(format!("{text:?} needs a name: NAME={text}"));
        }
        Ok(Self { name: name.to_owned(), target })
    }
}

/// Gives machines of the same name a number each.
pub fn tell_apart(machines: &mut [Machine]) {
    for i in 1..machines.len() {
        let taken = |name: &str| machines[..i].iter().any(|m| m.name == name);
        if taken(&machines[i].name) {
            // Of so many numbers one is free.
            let numbers = 2..machines.len() * 2 + 2;
            let name = numbers.map(|n| format!("{}-{n}", machines[i].name)).find(|name| !taken(name));
            machines[i].name = name.unwrap_or_default();
        }
    }
}

// ───────────────────────────────────── what they say ────────────────────────

/// What there is to tell about the machines. Times are in milliseconds by this machine's clock, which never goes back.
#[derive(Debug)]
pub enum News {
    /// Everybody who does not owe an answer is asked now.
    Round {
        /// Its number, counted from 0.
        round: u64,
        /// When it began.
        asked: u64,
        /// What the clock on the wall said then. It may be set back, while the times of all news only go forwards.
        wall: u64,
    },
    /// A machine can be asked now.
    Here {
        /// Which one.
        machine: usize,
        /// Since when.
        at: u64,
        /// What it says about itself.
        host: Box<HostInfo>,
        /// Whether it is real.
        kind: SourceKind,
    },
    /// A machine has answered.
    Answer {
        /// Which one.
        machine: usize,
        /// In which round it was asked.
        round: u64,
        /// When the question left, and when the answer was here.
        between: (u64, u64),
        /// How many bytes that took.
        bytes: u64,
        /// The answer, dated by its own clock.
        snapshot: Box<Snapshot>,
    },
    /// A machine cannot be reached.
    Gone {
        /// Which one.
        machine: usize,
        /// Why not.
        why: String,
        /// When that was found out.
        at: u64,
        /// When it is tried again.
        again: u64,
    },
    /// This machine was asleep, or somebody has set its clock.
    Shift {
        /// By how many milliseconds it was suddenly later than was measured, or earlier.
        by: i64,
    },
}

/// Our time: that of the system when it was begun, and from then on only forwards. What it is made of stands still while
/// this machine sleeps, so it is held against the clock on the wall whenever somebody looks at it.
#[derive(Clone)]
struct Watch(Arc<Mutex<Time>>);

struct Time {
    base: u64,
    since: Instant,
    /// How far the wall is ahead: a little if one of the two runs fast, and far behind if it was set back.
    wall: i64,
    /// By how much it was set back, and not yet put right again.
    owed: i64,
    /// By how much it was suddenly later than was measured, or earlier, since that was last asked.
    shift: i64,
}

/// Milliseconds by which the clock on the wall has to jump for that to mean something.
const SHIFT: u64 = 1_000;

impl Time {
    /// What time it is, now that the wall says `wall`.
    fn at(&mut self, wall: u64) -> u64 {
        let now = self.base + self.since.elapsed().as_millis() as u64;
        let by = (wall as i64 - now as i64) - self.wall;
        self.wall += by;
        if by.unsigned_abs() < SHIFT {
            return now;
        }
        self.shift += by;
        // It went on while we slept, unless it only was put right again. But if it was set back, no time was undone.
        let slept = (by - self.owed).max(0);
        self.owed = (self.owed - by).max(0);
        self.wall -= slept;
        self.base += slept as u64;
        now + slept as u64
    }
}

impl Watch {
    fn start() -> Self {
        // It began with a whole millisecond, or it would tick later than the wall by the part that was cut off.
        let (now, wall) = (Instant::now(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default());
        let since = now.checked_sub(Duration::from_nanos(u64::from(wall.subsec_nanos() % 1_000_000))).unwrap_or(now);
        Self(Arc::new(Mutex::new(Time { base: wall.as_millis() as u64, since, wall: 0, owed: 0, shift: 0 })))
    }

    fn time(&self) -> std::sync::MutexGuard<'_, Time> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self) -> u64 {
        self.time().at(unix_ms())
    }
}

/// Asks several machines how they are, for as long as it lives.
pub struct Fleet {
    news: Option<Receiver<News>>,
    pace: Option<Sender<Duration>>,
    threads: Vec<JoinHandle<()>>,
}

impl Fleet {
    /// Begins to ask `machines` every `interval`.
    ///
    /// # Panics
    ///
    /// Panics if the OS refuses to create a thread.
    #[must_use]
    pub fn call(machines: &[Machine], interval: Duration) -> Self {
        let watch = Watch::start();
        // Enough for a few rounds: if nobody takes them, nobody is asked.
        let (tell, news) = bounded(machines.len() * 4 + 4);
        let (pace, paced) = unbounded();
        let (mut threads, mut asks) = (Vec::new(), Vec::new());
        for (machine, of) in machines.iter().enumerate() {
            let (ask, asked) = unbounded();
            asks.push(ask);
            let (target, tell) = (of.target.clone(), tell.clone());
            let caller = Caller { machine, asked, tell, watch: watch.clone() };
            threads.push(spawn(format!("omni-{}", of.name), move || caller.keep_calling(&target)));
        }
        threads.push(spawn("omni-rounds".into(), move || rounds(&asks, &tell, &paced, &watch, interval)));
        Self { news: Some(news), pace: Some(pace), threads }
    }

    /// What there is to tell.
    ///
    /// # Panics
    ///
    /// Never: it is there until this is dropped.
    #[must_use]
    pub fn news(&self) -> &Receiver<News> {
        self.news.as_ref().expect("only dropping takes it away")
    }

    /// Asks every `interval` from now on.
    pub fn set_interval(&self, interval: Duration) {
        let _ = self.pace.as_ref().map(|pace| pace.send(interval));
    }
}

impl Drop for Fleet {
    fn drop(&mut self) {
        // With nobody left to hear and nobody to set the pace, the rounds end, then the calls.
        (self.news, self.pace) = (None, None);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn spawn(name: String, work: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
    std::thread::Builder::new().name(name).spawn(work).expect("failed to spawn a thread")
}

fn rounds(asks: &[Sender<u64>], tell: &Sender<News>, pace: &Receiver<Duration>, watch: &Watch, mut interval: Duration) {
    for round in 0.. {
        let began = Instant::now();
        let (asked, wall, shift) = {
            let (mut time, wall) = (watch.time(), unix_ms());
            (time.at(wall), wall, std::mem::take(&mut time.shift))
        };
        if shift != 0 && tell.send(News::Shift { by: shift }).is_err() {
            return;
        }
        if tell.send(News::Round { round, asked, wall }).is_err() {
            return;
        }
        for ask in asks {
            let _ = ask.send(round);
        }
        loop {
            match pace.recv_deadline(began + interval) {
                Ok(new) => interval = new,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// The thread that waits for one machine.
struct Caller {
    machine: usize,
    /// The rounds, as they begin. It is closed at the end.
    asked: Receiver<u64>,
    tell: Sender<News>,
    watch: Watch,
}

/// Nobody wants to know any more.
struct Over;

/// Why a line was given up.
struct Lost(String);

impl Caller {
    fn keep_calling(&self, target: &Target) {
        let mut pause = Duration::from_secs(1);
        loop {
            let Ok(Lost(why)) = self.call(target, &mut pause) else { return };
            let at = self.watch.now();
            let again = at + pause.as_millis() as u64;
            if self.tell.send(News::Gone { machine: self.machine, why, at, again }).is_err() {
                return;
            }
            let until = Instant::now() + pause;
            loop {
                match self.asked.recv_deadline(until) {
                    Ok(_) => {}
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }

    /// Keeps one line up for as long as it holds.
    fn call(&self, target: &Target, pause: &mut Duration) -> Result<Lost, Over> {
        match target {
            Target::Here => self.ask_here(LiveSource::new()),
            Target::Fiction(seed, late) => self.ask_fiction(Fiction::new(self.machine as u64, *seed, *late)),
            Target::Ssh(to) => {
                let mut ssh = Command::new("ssh");
                // No passwords: they would be asked for on the terminal that omni draws on.
                ssh.args(["-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"]);
                ssh.args(["-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=3", "--", to, FAR_COMMAND]);
                self.ask_far(ssh, pause)
            }
            Target::Command(line) => {
                let mut shell = Command::new(if cfg!(windows) { "cmd" } else { "sh" });
                shell.args([if cfg!(windows) { "/C" } else { "-c" }, line]);
                self.ask_far(shell, pause)
            }
        }
    }

    fn here(&self, host: &HostInfo, kind: SourceKind) -> Result<(), Over> {
        let at = self.watch.now();
        self.tell.send(News::Here { machine: self.machine, at, host: Box::new(host.clone()), kind }).map_err(|_| Over)
    }

    fn answer(&self, round: u64, between: (u64, u64), bytes: u64, snapshot: Snapshot) -> Result<(), Over> {
        let snapshot = Box::new(snapshot);
        self.tell.send(News::Answer { machine: self.machine, round, between, bytes, snapshot }).map_err(|_| Over)
    }

    fn ask_here(&self, mut source: LiveSource) -> Result<Lost, Over> {
        std::thread::sleep(source.warmup());
        self.here(source.host(), SourceKind::Remote)?;
        for round in &self.asked {
            let asked = self.watch.now();
            let Some(snapshot) = source.sample() else { break };
            self.answer(round, (asked, self.watch.now()), 0, snapshot)?;
        }
        Err(Over)
    }

    fn ask_fiction(&self, mut fiction: Fiction) -> Result<Lost, Over> {
        self.here(fiction.host(), SourceKind::Synthetic)?;
        for round in &self.asked {
            let asked = self.watch.now();
            let (way, snapshot) = fiction.answer(asked);
            std::thread::sleep(Duration::from_millis(way));
            self.answer(round, (asked, self.watch.now()), 0, snapshot)?;
        }
        Err(Over)
    }

    fn ask_far(&self, command: Command, pause: &mut Duration) -> Result<Lost, Over> {
        let mut line = match Line::open(command, self.watch.clone()) {
            Ok(line) => line,
            Err(e) => return Ok(Lost(e.to_string())),
        };
        // The round that is owed an answer, and when that was asked for; at first a word is owed.
        let (mut owed, mut since, mut greeted) = (None, Instant::now(), false);
        loop {
            let limit = if owed.is_some() || !greeted { crossbeam_channel::at(since + PATIENCE) } else { never() };
            select! {
                recv(self.asked) -> round => {
                    let round = round.map_err(|_| Over)?;
                    if greeted && owed.is_none() {
                        (owed, since) = (Some((round, self.watch.now())), Instant::now());
                        if !line.ask() {
                            return Ok(Lost(line.last_words("it does not read what it is asked")));
                        }
                    }
                }
                recv(line.said) -> said => match said {
                    Ok(Said::Hello(host)) => {
                        greeted = true;
                        self.here(&host, SourceKind::Remote)?;
                    }
                    Ok(Said::Sample(mut snapshot, bytes, answered)) => {
                        keep_busiest(&mut snapshot.processes);
                        let Some((round, asked)) = owed.take() else {
                            return Ok(Lost("it answers without being asked".into()));
                        };
                        *pause = Duration::from_secs(1);
                        self.answer(round, (asked, answered), bytes, *snapshot)?;
                    }
                    Ok(Said::Nonsense(IncomingError::End)) | Err(_) => return Ok(Lost(line.last_words("it hung up"))),
                    Ok(Said::Nonsense(e)) => return Ok(Lost(e.to_string())),
                },
                recv(limit) -> _ => {
                    return Ok(Lost(line.last_words(&format!("no answer for {} s", PATIENCE.as_secs()))));
                }
            }
        }
    }
}

/// Leaves the programs that use the most CPU, or else memory, if there are too many. They stay in their order.
fn keep_busiest(programs: &mut Vec<ProcessSample>) {
    if programs.len() <= MOST_PROGRAMS {
        return;
    }
    let mut order: Vec<usize> = (0..programs.len()).collect();
    let busier = |a: &ProcessSample, b: &ProcessSample| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory));
    order.select_nth_unstable_by(MOST_PROGRAMS, |a, b| busier(&programs[*a], &programs[*b]));
    let mut kept = vec![false; programs.len()];
    order[..MOST_PROGRAMS].iter().for_each(|i| kept[*i] = true);
    let mut kept = kept.into_iter();
    programs.retain(|_| kept.next() == Some(true));
}

/// What comes over a line.
enum Said {
    Hello(Box<HostInfo>),
    /// A sample, how many bytes it took, and when it was here.
    Sample(Box<Snapshot>, u64, u64),
    Nonsense(IncomingError),
}

/// A program that connects this machine with another one. It is ended when this is dropped, with all it has started.
struct Line {
    child: Child,
    questions: Option<Sender<()>>,
    said: Receiver<Said>,
    /// What it complained of last.
    complaint: Arc<Mutex<String>>,
    /// Closed as soon as nobody can say anything any more.
    open: Receiver<Never>,
}

/// Something that never comes.
enum Never {}

impl Line {
    fn open(mut command: Command, watch: Watch) -> io::Result<Self> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        {
            // It must not take the keyboard, and a ^C for omni is not meant for it. And so all of it can be ended.
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn()?;
        let gone = || io::Error::other("it has no pipes");
        let (out, err) = (child.stdout.take().ok_or_else(gone)?, child.stderr.take().ok_or_else(gone)?);
        let mut pipe = child.stdin.take().ok_or_else(gone)?;
        let (questions, asked) = bounded(1);
        let (say, said) = bounded(2);
        let (opened, open) = bounded(0);
        // Whoever answers without reading would hold up whoever writes. None of the three is waited for at the end:
        // they are done when the program is.
        spawn("omni-ask".into(), move || {
            for () in asked {
                if pipe.write_all(b"\n").and_then(|()| pipe.flush()).is_err() {
                    return;
                }
            }
        });
        let held = opened.clone();
        spawn("omni-line".into(), move || {
            let _held = held;
            listen(out, &say, &watch);
        });
        let complaint = Arc::new(Mutex::new(String::new()));
        let heard = Arc::clone(&complaint);
        spawn("omni-stderr".into(), move || {
            let _held = opened;
            hear(err, &heard);
        });
        Ok(Self { child, questions: Some(questions), said, complaint, open })
    }

    /// Asks for one more sample, unless it has not even read the last question.
    fn ask(&self) -> bool {
        self.questions.as_ref().is_some_and(|questions| questions.try_send(()).is_ok())
    }

    /// Why it ended, in its own words if it left any.
    fn last_words(&mut self, otherwise: &str) -> String {
        // They may arrive a moment after the end.
        self.hang_up(Duration::from_millis(300));
        let complaint = self.complaint.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if complaint.is_empty() { otherwise.to_owned() } else { complaint }
    }

    /// Asks nothing any more, and waits so long for it to fall silent.
    fn hang_up(&mut self, grace: Duration) {
        (self.questions, self.said) = (None, never());
        let _ = self.open.recv_timeout(grace);
    }

    /// Sends a signal to everything that was started with it. Until it is waited for, no other can have its number.
    #[cfg(unix)]
    fn signal(&self, signal: &str) {
        let group = self.child.id().to_string();
        let mut shell = Command::new("sh");
        shell.args(["-c", r#"kill -s "$0" -- "-$1""#, signal, &group]);
        let _ = shell.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.hang_up(Duration::from_millis(200));
        #[cfg(unix)]
        {
            self.signal("TERM");
            // Time to put things in order; most have nothing to.
            let _ = self.open.recv_timeout(Duration::from_millis(200));
            std::thread::sleep(Duration::from_millis(10));
            self.signal("KILL");
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Passes on what is said over a line, until it ends or nobody listens.
fn listen(out: impl Read, say: &Sender<Said>, watch: &Watch) {
    let mut incoming = match Incoming::open(out) {
        Ok(incoming) => incoming,
        Err(e) => return drop(say.send(Said::Nonsense(e))),
    };
    if say.send(Said::Hello(Box::new(incoming.host().clone()))).is_err() {
        return;
    }
    loop {
        let before = incoming.bytes();
        let (word, last) = match incoming.next_frame() {
            Ok(snapshot) => (Said::Sample(Box::new(snapshot), incoming.bytes() - before, watch.now()), false),
            Err(e) => (Said::Nonsense(e), true),
        };
        if say.send(word).is_err() || last {
            return;
        }
    }
}

/// Remembers the last line of all complaints.
fn hear(mut err: impl Read, heard: &Mutex<String>) {
    let (mut rest, mut chunk, mut much) = (Vec::new(), [0; 4096], 0);
    let remember = |line: &[u8]| {
        let line = first_line(line);
        if !line.is_empty() {
            *heard.lock().unwrap_or_else(PoisonError::into_inner) = line;
        }
    };
    while let Ok(n @ 1..) = err.read(&mut chunk) {
        rest.extend_from_slice(&chunk[..n]);
        while let Some(end) = rest.iter().position(|b| *b == b'\n') {
            remember(&rest[..end]);
            rest.drain(..=end);
        }
        // Nobody needs more of a line than fits on the screen.
        rest.truncate(4096);
        much += n;
        if much > 1 << 16 {
            // Whoever has so much to say will have to wait.
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    remember(&rest);
}

// ───────────────────────────────────── stories ──────────────────────────────

/// A fictional machine far away: its clock is wrong, and its answers take their time. It is the same every time.
pub struct Fiction {
    source: SyntheticSource,
    host: HostInfo,
    /// How far its clock is ahead of ours, in milliseconds.
    ahead: i64,
    ways: Pcg32,
    moved: Option<i64>,
}

impl Fiction {
    /// Machine number `machine`, driven by `seed`, whose story runs `late` seconds behind that of the others.
    #[must_use]
    pub fn new(machine: u64, seed: u64, late: u32) -> Self {
        let mut source = SyntheticSource::new(seed);
        // The story repeats itself every 75 seconds: so many seconds late is the rest of that early.
        for _ in 0..(75 - late % 75) % 75 {
            source.sample();
        }
        let mut ways = Pcg32::new(seed, machine);
        let ahead = i64::from(ways.below(8_000)) - 4_000;
        let host = source.host().clone();
        Self { source, host, ahead, ways, moved: None }
    }

    /// What it says about itself.
    #[must_use]
    pub const fn host(&self) -> &HostInfo {
        &self.host
    }

    /// How far its clock is ahead of ours, in milliseconds: what everybody else has to find out.
    #[must_use]
    pub const fn ahead(&self) -> i64 {
        self.ahead
    }

    /// Asks it at `asked`. Returns how many milliseconds the answer takes, and the answer.
    ///
    /// # Panics
    ///
    /// Never: its story has no end.
    pub fn answer(&mut self, asked: u64) -> (u64, Snapshot) {
        let mut way = || 3 + u64::from(self.ways.below(9)) + if self.ways.below(12) == 0 { 60 } else { 0 };
        let (there, back) = (way(), way());
        let mut snapshot = self.source.sample().expect("a story without an end");
        redate(&mut snapshot, (asked + there).saturating_add_signed(self.ahead), &mut self.moved);
        (there + back, snapshot)
    }
}

impl fmt::Debug for Fiction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fiction").field("host", &self.host).field("ahead", &self.ahead).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_core::clock::Clock;
    use proptest::prelude::*;

    #[test]
    fn machines_are_named_after_where_they_are_unless_told_otherwise() {
        let read = |text: &str| text.parse::<Machine>().map(|m| (m.name, m.target));
        let ssh = |to: &str| Target::Ssh(to.to_owned());
        assert_eq!(read("web1"), Ok(("web1".into(), ssh("web1"))));
        assert_eq!(read("db=me@db.example.org"), Ok(("db".into(), ssh("me@db.example.org"))));
        assert_eq!(read("ssh://me@10.0.0.7:2222"), Ok(("10.0.0.7".into(), ssh("ssh://me@10.0.0.7:2222"))));
        assert_eq!(read("."), Ok(("here".into(), Target::Here)));
        assert_eq!(read("demo:7+4"), Ok(("demo7".into(), Target::Fiction(7, 4))));
        let command = Target::Command("LANG=C /usr/bin/docker exec -i db omni --pipe".into());
        assert_eq!(read("db=!LANG=C /usr/bin/docker exec -i db omni --pipe"), Ok(("db".into(), command)));
        for wrong in [
            "",
            "x=",
            "-oProxyCommand=evil",
            "x=-oProxyCommand=evil",
            "a b",
            "!",
            "x= ",
            "demo:x",
            "a b=c",
            "demo:1+9999",
            "x=a\u{1b}b",
        ] {
            assert!(read(wrong).is_err(), "{wrong:?} was taken for {:?}", read(wrong));
        }
        let mut all: Vec<Machine> = ["a", "a", "a-2", "b", "a"].map(|t| t.parse().unwrap()).into();
        tell_apart(&mut all);
        let mut names: Vec<_> = all.iter().map(|m| m.name.as_str()).collect();
        assert_eq!((names[0], names[3]), ("a", "b"));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 5, "{names:?}");
    }

    #[test]
    fn a_question_is_answered_by_one_sample_and_silence_by_the_end() {
        let mut sent = Vec::new();
        let before = unix_ms();
        serve(&mut SyntheticSource::new(3), &b"???"[..], &mut sent).unwrap();
        let (mut incoming, mut first) = (Incoming::open(&sent[..]).unwrap(), None);
        for _ in 0..3 {
            let sample = incoming.next_frame().unwrap();
            assert!((before..=unix_ms()).contains(&sample.timestamp_ms), "it is dated today");
            let init = sample.process(1).unwrap();
            let age = sample.timestamp_ms / 1_000 - init.start_time;
            assert!((250_000..270_000).contains(&age), "{age} s old, like in the story");
            assert_eq!(*first.get_or_insert(init.key()), init.key(), "it stays the same one");
        }
        assert!(matches!(incoming.next_frame(), Err(IncomingError::End)));
    }

    #[test]
    fn a_reader_who_has_left_is_no_error() {
        struct Closed(usize);
        impl Write for Closed {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0 = self.0.checked_sub(1).ok_or(io::ErrorKind::BrokenPipe)?;
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        assert!(serve(&mut SyntheticSource::new(3), &b"???"[..], Closed(2)).is_ok());
    }

    proptest! {
        /// Whatever the ways and the clock of a fictional machine are, what is known of its clock is true, and so is
        /// when the samples were taken.
        #[test]
        fn the_clock_of_a_story_is_found_out(seed in 0u64..1_000, machine in 0u64..16) {
            let mut fiction = Fiction::new(machine, seed, 0);
            let mut clock = Clock::default();
            for i in 0..100u64 {
                let asked = 1_700_000_000_000 + i * 1_000;
                let (way, snapshot) = fiction.answer(asked);
                prop_assert!(!clock.observe(asked, snapshot.timestamp_ms, asked + way));
                let ahead = clock.ahead().unwrap();
                prop_assert!(ahead.from <= fiction.ahead() && fiction.ahead() <= ahead.to);
                prop_assert!(ahead.width() as u64 <= way + 2);
            }
        }
    }

    /// What is heard until `enough` says so, or too much time has passed.
    #[cfg(unix)]
    fn hear_news(fleet: &Fleet, mut enough: impl FnMut(&News) -> bool) -> Vec<News> {
        let (mut heard, until) = (Vec::new(), Instant::now() + Duration::from_secs(20));
        while let Ok(news) = fleet.news().recv_deadline(until) {
            let done = enough(&news);
            heard.push(news);
            if done {
                return heard;
            }
        }
        panic!("not in time: {heard:?}");
    }

    #[test]
    #[cfg(unix)]
    fn one_that_hangs_or_fails_holds_nobody_up_and_says_why() {
        let machines: Vec<Machine> =
            ["demo:1", "stuck=!sleep 30", "odd=!echo Last login: never", "no=!echo nobody home >&2; exit 3"]
                .map(|t| t.parse().unwrap())
                .into();
        let fleet = Fleet::call(&machines, Duration::from_millis(50));
        let (mut answers, mut reasons) = (0, Vec::new());
        let heard = hear_news(&fleet, |news| {
            match news {
                News::Answer { machine: 0, .. } => answers += 1,
                News::Gone { machine, why, again, .. } => reasons.push((*machine, why.clone(), *again)),
                _ => {}
            }
            // Each of the two is tried again.
            answers >= 20 && [2, 3].iter().all(|m| reasons.iter().filter(|r| r.0 == *m).count() >= 2)
        });
        assert!(heard.iter().all(|n| !matches!(n, News::Answer { machine: 1.., .. })));
        // The second pause is longer, but not by much.
        let again: Vec<u64> = reasons.iter().filter(|r| r.0 == 3).map(|r| r.2).collect();
        assert!((2_000..6_000).contains(&(again[1] - again[0])), "{again:?}");
        for (machine, why, _) in reasons {
            match machine {
                2 => assert_eq!(why, "said \"Last login: never\" instead of sending a recording"),
                3 => assert_eq!(why, "nobody home"),
                other => panic!("{other} was given up: {why}"),
            }
        }
        // Nobody waits for the one that hangs, at the end either.
        let end = Instant::now();
        drop(fleet);
        assert!(end.elapsed() < Duration::from_secs(5), "{:?}", end.elapsed());
    }

    #[test]
    fn rounds_go_on_at_the_pace_that_is_asked_for() {
        let fleet = Fleet::call(&["demo:1".parse().unwrap()], Duration::from_secs(3_600));
        assert!(matches!(fleet.news().recv(), Ok(News::Round { round: 0, .. } | News::Here { .. })));
        fleet.set_interval(Duration::from_millis(5));
        let mut answered = Vec::new();
        while answered.len() < 5 {
            if let News::Answer { round, between, .. } = fleet.news().recv_timeout(Duration::from_secs(20)).unwrap() {
                assert!(between.0 <= between.1);
                answered.push(round);
            }
        }
        assert!(answered.windows(2).all(|w| w[0] < w[1]), "{answered:?}");
    }

    #[test]
    fn our_clock_never_goes_back_and_does_not_forget_that_it_slept() {
        let wall = 1_700_000_000_000;
        let mut time = Time { base: wall, since: Instant::now(), wall: 0, owed: 0, shift: 0 };
        let shift = |time: &mut Time| std::mem::take(&mut time.shift);
        // One of the two runs a little fast. However long that goes on, it is nothing.
        for step in 1..=40 {
            assert!(time.at(wall + step * 200) < wall + 900);
        }
        assert_eq!(shift(&mut time), 0);
        // It slept for an hour, and that is known at once.
        let slept = wall + 8_000 + 3_600_000;
        assert!(time.at(slept) >= wall + 3_600_000);
        assert!((3_599_000..=3_600_000).contains(&shift(&mut time)));
        time.at(slept);
        assert_eq!(shift(&mut time), 0, "that is said once");
        // It was set back by a minute, and put right again: no time was lost or won.
        let now = time.at(slept);
        assert!(time.at(slept - 60_000) >= now);
        assert!((-61_000..=-60_000).contains(&shift(&mut time)));
        assert!(time.at(slept) < now + 1_000);
        assert!((59_000..=60_000).contains(&shift(&mut time)));
    }

    /// Whether there is a process with this number.
    #[cfg(unix)]
    fn lives(pid: &str) -> bool {
        Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
    }

    #[test]
    #[cfg(unix)]
    fn a_line_ends_with_everything_it_has_started() {
        let note = std::env::temp_dir().join(format!("omni-line-{}", std::process::id()));
        let path = note.display();
        // One child in the background that holds on to the pipes, one that wants to stay, and one that is waited for.
        let script = format!(
            "sleep 300 & echo $! > '{path}'; (trap '' TERM; echo $(exec sh -c 'echo $PPID') >> '{path}'; \
             while :; do sleep 300; done) >/dev/null 2>&1 & sleep 300; true"
        );
        let mut shell = Command::new("sh");
        shell.args(["-c", &script]);
        let line = Line::open(shell, Watch::start()).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        let pids = loop {
            let pids = std::fs::read_to_string(&note).unwrap_or_default();
            if pids.lines().count() == 2 {
                break pids;
            }
            assert!(Instant::now() < until, "{pids:?}");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(pids.lines().all(lives), "{pids}");
        let end = Instant::now();
        drop(line);
        assert!(end.elapsed() < Duration::from_secs(5), "{:?}", end.elapsed());
        // Whoever has lost its parent is cleared away by the system, in its own time.
        while pids.lines().any(lives) {
            assert!(Instant::now() < until, "left behind: {pids}");
            std::thread::sleep(Duration::from_millis(10));
        }
        // They are asked to leave before they are made to.
        let mut shell = Command::new("sh");
        shell.args([
            "-c",
            &format!("trap 'echo goodbye > \"{path}\"; exit' TERM; echo > '{path}'; while :; do sleep 0.01; done"),
        ]);
        let line = Line::open(shell, Watch::start()).unwrap();
        while std::fs::read_to_string(&note).unwrap() != "\n" {
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(line);
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "goodbye\n");
        std::fs::remove_file(note).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn whoever_does_not_read_or_has_too_much_to_say_costs_nothing() {
        let shell = |script: &str| {
            let mut shell = Command::new("sh");
            shell.args(["-c", script]);
            Line::open(shell, Watch::start()).unwrap()
        };
        // The pipe is full some time, and then a question is one too many, but nobody hangs.
        let (line, mut asked, mut refused) = (shell("exec sleep 300"), 0u32, 0);
        while refused < 200 {
            if line.ask() {
                (asked, refused) = (asked + 1, 0);
            } else {
                refused += 1;
                std::thread::sleep(Duration::from_micros(if refused > 20 { 1_000 } else { 1 }));
            }
        }
        assert!((512..1 << 20).contains(&asked), "{asked}");
        let end = Instant::now();
        drop(line);
        assert!(end.elapsed() < Duration::from_secs(5), "{:?}", end.elapsed());
        // An endless stream of complaints is read, but at leisure.
        let mut read = 0;
        let endless = std::iter::repeat_with(|| b"no\n").flatten().copied().take(200_000).collect::<Vec<u8>>();
        let counted = Counted(&endless, &mut read);
        let (heard, began) = (Mutex::new(String::new()), Instant::now());
        hear(counted, &heard);
        assert!(read == 200_000 && began.elapsed() > Duration::from_millis(500), "{:?}", began.elapsed());
        assert_eq!(*heard.lock().unwrap(), "no");
    }

    #[cfg(unix)]
    struct Counted<'a>(&'a [u8], &'a mut usize);

    #[cfg(unix)]
    impl Read for Counted<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.read(buf)?;
            *self.1 += n;
            Ok(n)
        }
    }

    #[test]
    fn of_too_many_programs_the_busiest_are_kept() {
        let one = SyntheticSource::new(1).sample().unwrap().processes[0].clone();
        let program = |pid: u32| {
            // Every fourth works, and of the others the late ones are large.
            let (cpu, memory) = if pid % 4 == 0 { (1.0, 0) } else { (0.0, u64::from(pid)) };
            ProcessSample { pid, cpu, memory, ..one.clone() }
        };
        let count = MOST_PROGRAMS as u32 * 2;
        let mut programs: Vec<_> = (0..count).map(program).collect();
        keep_busiest(&mut programs);
        assert_eq!(programs.len(), MOST_PROGRAMS);
        assert_eq!(programs.iter().filter(|p| p.cpu > 0.0).count(), count as usize / 4);
        assert!(programs.windows(2).all(|two| two[0].pid < two[1].pid));
        let idle = programs.iter().filter(|p| p.cpu == 0.0).map(|p| p.pid).min().unwrap();
        assert!((count / 3 * 2 - 2..).contains(&idle), "{idle}");
        let few = programs[..100].to_vec();
        let mut same = few.clone();
        keep_busiest(&mut same);
        assert_eq!(same, few);
    }

    #[test]
    #[cfg(unix)]
    fn a_machine_with_too_many_programs_is_watched_all_the_same() {
        let mut source = SyntheticSource::new(1);
        let mut snapshot = source.sample().unwrap();
        let one = snapshot.processes[0].clone();
        snapshot.processes = (0..20_000).map(|pid| ProcessSample { pid, ..one.clone() }).collect();
        let mut sent = Vec::new();
        let mut writer = RecordingWriter::new(&mut sent, source.host()).unwrap();
        let header = writer.bytes_written() as usize;
        writer.write(&snapshot).unwrap();
        drop(writer);
        let name = |part: &str| std::env::temp_dir().join(format!("omni-{part}-{}", std::process::id()));
        let (head, tail) = (name("head"), name("tail"));
        std::fs::write(&head, &sent[..header]).unwrap();
        std::fs::write(&tail, &sent[header..]).unwrap();
        let line = format!("crowd=!cat '{}'; read -r question; cat '{}'; sleep 9", head.display(), tail.display());
        let fleet = Fleet::call(&[line.parse().unwrap()], Duration::from_millis(50));
        let heard = hear_news(&fleet, |news| matches!(news, News::Answer { .. }));
        let Some(News::Answer { snapshot, .. }) = heard.last() else { panic!() };
        assert_eq!(snapshot.processes.len(), MOST_PROGRAMS);
        drop(fleet);
        [head, tail].iter().for_each(|file| std::fs::remove_file(file).unwrap());
    }
}
