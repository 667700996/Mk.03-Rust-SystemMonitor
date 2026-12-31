//! Pausing real processes: whatever happens to omni or its warden, nobody stays stopped.
#![cfg(unix)]

use omni_collect::hold::{HoldError, Warden, release_forgotten};
use omni_collect::{LiveSource, ProcState, ProcessKey, Source};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const OMNI: &str = env!("CARGO_BIN_EXE_omni");
const LONG: Duration = Duration::from_secs(60);

/// A process of our own that does nothing, and ends with the test.
struct Prey(Child, ProcessKey);

impl Prey {
    fn new() -> Self {
        let child = Command::new("sleep").arg("60").spawn().unwrap();
        let mut source = LiveSource::new();
        let shot = source.sample().unwrap();
        let key = shot.processes.iter().find(|p| p.pid == child.id()).unwrap().key();
        Self(child, key)
    }

    /// As `ps` sees it.
    fn stopped(&self) -> bool {
        let out = Command::new("ps").args(["-o", "stat=", "-p", &self.0.id().to_string()]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().starts_with('T')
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

fn send(signal: &str, pid: u32) {
    assert!(Command::new("kill").args([signal, &pid.to_string()]).status().unwrap().success());
}

#[test]
fn the_live_source_pauses_a_process_and_lets_go_when_it_is_dropped() {
    let prey = Prey::new();
    assert_eq!(LiveSource::new().hold(&[prey.1], LONG), Err(HoldError::Unsupported), "nobody watches over it");
    let mut source = LiveSource::new().guarded_by(OMNI.into());
    assert_eq!(source.hold(&[], Duration::ZERO), Ok(0), "nothing to let go of");
    // On macOS `sysinfo` keeps the state it saw first.
    source.sample().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(source.hold(&[prey.1], LONG), Ok(1));
    assert!(prey.comes_to_be(true));
    let shot = source.sample().unwrap();
    assert_eq!(shot.processes.iter().find(|p| p.key() == prey.1).unwrap().state, ProcState::Stopped);
    assert_eq!(source.hold(&[], Duration::ZERO), Ok(1));
    assert!(prey.comes_to_be(false));
    assert_eq!(source.hold(&[prey.1], LONG), Ok(1));
    assert!(prey.comes_to_be(true));
    drop(source);
    assert!(prey.comes_to_be(false));
}

#[test]
fn a_warden_outlives_the_signals_that_end_omni_and_the_pipe_is_its_end() {
    let prey = Prey::new();
    let mut warden = Command::new(OMNI).arg("--warden").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut orders = warden.stdin.take().unwrap();
    writeln!(orders, "hold 60000 {}:{}", prey.1.pid, prey.1.start_time).unwrap();
    let mut answer = String::new();
    BufReader::new(warden.stdout.take().unwrap()).read_line(&mut answer).unwrap();
    assert_eq!(answer, format!("ok {}\n", prey.1));
    assert!(prey.comes_to_be(true));
    for signal in ["-TERM", "-HUP", "-INT"] {
        send(signal, warden.id());
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(warden.try_wait().unwrap().is_none() && prey.stopped());
    // As the kernel does when omni is gone, whatever ended it.
    drop(orders);
    assert!(prey.comes_to_be(false));
    assert!(warden.wait().unwrap().success());
}

#[test]
fn the_next_omni_lets_go_of_whoever_a_killed_one_left_behind() {
    let prey = Prey::new();
    // Nobody is left who could let go: neither this warden nor the omni that it obeyed.
    let mut warden = Command::new(OMNI).arg("--warden").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    writeln!(warden.stdin.as_ref().unwrap(), "hold 60000 {}", prey.1).unwrap();
    assert!(prey.comes_to_be(true));
    warden.kill().unwrap();
    warden.wait().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(prey.stopped());
    release_forgotten();
    assert!(prey.comes_to_be(false));
}

#[test]
fn omni_lets_go_in_place_of_a_warden_that_was_killed() {
    let prey = Prey::new();
    let mut warden = Warden::spawn(Path::new(OMNI)).unwrap();
    assert_eq!(warden.hold(&[prey.1], LONG), Ok(1));
    assert!(prey.comes_to_be(true));
    send("-KILL", warden.pid());
    assert!(matches!(warden.hold(&[], Duration::ZERO), Err(HoldError::Warden(_))));
    assert!(prey.comes_to_be(false));

    // One of two was stopped by somebody else, and stays so.
    let other = Prey::new();
    send("-STOP", other.1.pid);
    assert!(other.comes_to_be(true));
    let mut warden = Warden::spawn(Path::new(OMNI)).unwrap();
    assert_eq!(warden.hold(&[prey.1, other.1], LONG), Ok(1));
    assert!(prey.comes_to_be(true));
    send("-KILL", warden.pid());
    drop(warden);
    assert!(prey.comes_to_be(false) && other.stopped());
    assert!(Warden::spawn(Path::new("/nowhere/omni")).is_err());
}
