//! The job of `--lull`, with real processes.
#![cfg(unix)]

use omni_collect::ProcessKey;
use omni_collect::signal::{self, Termination};
use omni_tui::app::lull::News;
use omni_tui::job::Job;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const OMNI: &str = env!("CARGO_BIN_EXE_omni");
const PATIENCE: Duration = Duration::from_secs(20);
const LONG: Duration = Duration::from_secs(600);

/// As `ps` sees it. A zombie is gone: only its parent has not noticed yet.
fn stopped(key: ProcessKey) -> Option<bool> {
    let out = Command::new("ps").args(["-o", "stat=", "-p", &key.pid.to_string()]).output().unwrap();
    let status = String::from_utf8(out.stdout).unwrap();
    status.trim().chars().next().filter(|c| *c != 'Z').map(|c| c == 'T')
}

fn becomes(key: ProcessKey, wanted: Option<bool>) -> bool {
    let until = Instant::now() + PATIENCE;
    while stopped(key) != wanted && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    stopped(key) == wanted
}

fn command(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn begin(words: &[&str]) -> (Job, ProcessKey) {
    let mut job = Job::new(&command(words), true, Some(PathBuf::from(OMNI))).unwrap();
    job.wish(false, &[], LONG);
    assert!(job.news().recv_timeout(Duration::from_millis(200)).is_err(), "nothing happens before the first lull");
    job.wish(true, &[], LONG);
    match job.news().recv_timeout(PATIENCE).unwrap() {
        News::Began(key) => (job, key),
        other => panic!("{other:?}"),
    }
}

/// omni with a job that has no time to lose, without a terminal.
fn omni(words: &[&str]) -> Output {
    let mut omni = Command::new(OMNI);
    omni.args(["--interval", "200", "--lull", "3s", "--within", "3s", "--"]).args(words);
    omni.stdin(Stdio::null()).output().unwrap()
}

#[test]
fn a_job_is_paused_and_goes_on_and_never_stays_behind_asleep() {
    let (mut job, key) = begin(&["sh", "-c", "sleep 60 & wait"]);
    for _ in 0..2 {
        job.wish(false, &[key], LONG);
        assert!(becomes(key, Some(true)));
        job.wish(true, &[key], LONG);
        assert!(becomes(key, Some(false)));
    }
    // It is told again and again who has to be held, or it would let go after ten seconds.
    job.wish(false, &[key], LONG);
    assert!(becomes(key, Some(true)));
    std::thread::sleep(Duration::from_secs(12));
    assert_eq!(stopped(key), Some(true));
    // omni goes: the job goes on.
    drop(job);
    assert!(becomes(key, Some(false)));
    let _ = signal::terminate(key, Termination::Forceful);
}

#[test]
fn it_does_not_rest_for_longer_than_it_can_even_if_omni_says_nothing_more() {
    let (mut job, key) = begin(&["sleep", "60"]);
    job.wish(false, &[key], Duration::from_secs(1));
    assert!(becomes(key, Some(true)) && becomes(key, Some(false)));
    assert_eq!(job.news().recv_timeout(PATIENCE), Ok(News::Hurried));
    // Whatever omni thought before it heard of that has no weight.
    job.wish(false, &[key], LONG);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(stopped(key), Some(false));
    let _ = signal::terminate(key, Termination::Forceful);

    // So it is with one that has not begun.
    let mut job = Job::new(&command(&["true"]), true, None).unwrap();
    job.wish(false, &[], Duration::from_millis(300));
    assert_eq!(job.news().recv_timeout(PATIENCE), Ok(News::Hurried));
    assert!(matches!(job.news().recv_timeout(PATIENCE), Ok(News::Began(_))));
}

#[test]
fn a_pause_by_somebody_else_is_no_reason_to_give_up() {
    let (mut job, key) = begin(&["sleep", "60"]);
    let kill =
        |signal: &str| assert!(Command::new("kill").args([signal, &key.pid.to_string()]).status().unwrap().success());
    kill("-STOP");
    assert_eq!(job.news().recv_timeout(PATIENCE), Ok(News::Halted(true)));
    job.wish(false, &[key], LONG);
    std::thread::sleep(Duration::from_millis(500));
    kill("-CONT");
    // It is tried again.
    assert!(becomes(key, Some(true)));
    job.wish(true, &[key], LONG);
    assert!(becomes(key, Some(false)));
    // It was never said that it cannot be paused.
    assert_eq!(job.news().recv_timeout(PATIENCE), Ok(News::Halted(false)));
    assert!(job.news().try_recv().is_err());
    let _ = signal::terminate(key, Termination::Forceful);
}

#[test]
fn children_that_nobody_has_seen_yet_rest_too() {
    let (mut job, key) = begin(&["sh", "-c", "sleep 60 & echo $!; wait"]);
    let News::Said(pid) = job.news().recv_timeout(PATIENCE).unwrap() else { panic!("it says who its child is") };
    let child = signal::key_of(pid.parse().unwrap()).unwrap();
    job.wish(false, &[key], LONG);
    assert!(becomes(key, Some(true)));
    assert!(becomes(child, Some(true)));
    job.wish(true, &[key], LONG);
    assert!(becomes(child, Some(false)) && becomes(key, Some(false)));
    drop(job);
    for key in [key, child] {
        let _ = signal::terminate(key, Termination::Forceful);
    }
}

#[test]
fn whoever_ends_omni_ends_the_job_even_in_its_sleep() {
    let (mut job, key) = begin(&["sh", "-c", "sleep 60 & echo $!; wait"]);
    let News::Said(pid) = job.news().recv_timeout(PATIENCE).unwrap() else { panic!("it says who its child is") };
    let child = signal::key_of(pid.parse().unwrap()).unwrap();
    job.wish(false, &[key], LONG);
    assert!(becomes(key, Some(true)));
    job.end();
    assert!(becomes(key, None) && becomes(child, None));
}

#[test]
fn a_job_that_is_left_alone_can_still_write() {
    let file = std::env::temp_dir().join(format!("omni-test-left-{}", std::process::id()));
    let (job, _) =
        begin(&["sh", "-c", "sleep 1; echo one; echo two >&2; echo three; touch \"$0\"", file.to_str().unwrap()]);
    drop(job);
    let until = Instant::now() + PATIENCE;
    while !file.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::remove_file(&file).expect("it came to its end");
}

#[test]
fn whoever_wants_no_hangup_gets_none() {
    for (ignored, status) in [(true, Some(0)), (false, None)] {
        // What a shell ignores, everybody it begins ignores as well: so does `nohup`.
        let trap = if ignored { "trap '' HUP; exec \"$@\"" } else { "exec \"$@\"" };
        let mut omni = Command::new("sh")
            .args(["-c", trap, "sh", OMNI, "--interval", "200", "--lull", "4s", "--within", "4s", "--", "sh", "-c"])
            .arg("echo on; sleep 3")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        omni.stdout.take().unwrap().read_exact(&mut [0; 3]).unwrap();
        let pid = omni.id().to_string();
        assert!(Command::new("kill").args(["-HUP", &pid]).status().unwrap().success());
        assert_eq!(omni.wait().unwrap().code(), status);
    }
}

#[test]
fn what_became_of_it_is_told_and_what_it_said_last() {
    let (job, _) = begin(&["sh", "-c", "echo one; printf 'two\\rthree\\r' >&2; exit 3"]);
    let mut said = Vec::new();
    loop {
        match job.news().recv_timeout(PATIENCE).unwrap() {
            News::Said(line) => said.push(line),
            News::Ended(status) => break assert_eq!(status, 3),
            other => panic!("{other:?}"),
        }
    }
    said.sort();
    assert_eq!(said, ["one", "three"], "of each stream what it said last");
    let (job, _) = begin(&["sh", "-c", "kill -9 $$"]);
    assert_eq!(job.news().recv_timeout(PATIENCE), Ok(News::Killed(9)));
}

#[test]
fn in_a_script_omni_is_as_if_it_were_not_there() {
    let done = omni(&["sh", "-c", "echo out; echo err >&2; exit 7"]);
    assert_eq!((done.status.code(), &done.stdout[..]), (Some(7), &b"out\n"[..]));
    let told = String::from_utf8(done.stderr).unwrap();
    assert!(told.contains("err\n") && told.contains("status 7"), "{told}");
    // As shells have it: 128 and the signal, and 127 for what cannot be found.
    assert_eq!(omni(&["sh", "-c", "kill -9 $$"]).status.code(), Some(137));
    let lost = omni(&["/nowhere/at-all"]);
    assert_eq!(lost.status.code(), Some(127));
    assert!(String::from_utf8_lossy(&lost.stderr).contains("/nowhere/at-all"));
}

#[test]
fn a_signal_to_omni_ends_the_job_too() {
    let mut omni = Command::new(OMNI)
        .args(["--interval", "200", "--lull", "60s", "--within", "60s", "--", "sh", "-c", "echo $$; exec sleep 60"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = omni.stdout.take().unwrap();
    let mut pid = String::new();
    while !pid.ends_with('\n') {
        let mut byte = [0];
        out.read_exact(&mut byte).unwrap();
        pid.push(char::from(byte[0]));
    }
    let job = signal::key_of(pid.trim().parse().unwrap()).unwrap();
    let me = signal::key_of(omni.id()).unwrap();
    assert_eq!(signal::terminate(me, Termination::Graceful), signal::Outcome::Delivered);
    assert!(!omni.wait().unwrap().success());
    assert!(becomes(job, None));
}
