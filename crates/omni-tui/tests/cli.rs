//! End-to-end tests of the `omni` binary's headless commands.

use omni_collect::recording::encode_all;
use omni_collect::{Source, SyntheticSource};
use std::path::PathBuf;
use std::process::Command;

fn omni() -> Command {
    Command::new(env!("CARGO_BIN_EXE_omni"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("omni-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn version_and_help() {
    let out = omni().arg("--version").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("omni "));
    let out = omni().arg("--help").output().unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("--replay") && help.contains("Examples:"));
}

#[test]
fn exports_a_deterministic_svg() {
    let dir = scratch("svg");
    let render = |file: &str| {
        let path = dir.join(file);
        let status = omni()
            .args(["--demo", "--seed", "7", "--frames", "60", "--size", "120x36", "--tree", "--export-svg"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        std::fs::read_to_string(path).unwrap()
    };
    let (a, b) = (render("a.svg"), render("b.svg"));
    assert!(a.starts_with("<svg"));
    assert_eq!(a, b, "same seed, same pixels");
    assert!(a.contains("├─") || a.contains("└─"), "--tree should draw guides");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compares_a_replay_with_an_earlier_recording() {
    let dir = scratch("against");
    let mut source = SyntheticSource::new(3);
    let frames: Vec<_> = (0..150).map(|_| source.sample().unwrap()).collect();
    let (old, new) = (dir.join("old.omni"), dir.join("new.omni"));
    std::fs::write(&old, encode_all(source.host(), &frames)).unwrap();
    std::fs::write(&new, encode_all(source.host(), &frames[9..])).unwrap();

    let svg = dir.join("versus.svg");
    let run = |against: &PathBuf| {
        let mut omni = omni();
        omni.arg("--replay").arg(&new).arg("--against").arg(against).args(["--frames", "141", "--export-svg"]);
        omni.arg(&svg).output().unwrap()
    };
    assert!(run(&old).status.success());
    let picture = std::fs::read_to_string(&svg).unwrap();
    assert!(picture.contains("VERSUS") && picture.contains("old.omni at 2m 29s"));
    let missing = run(&dir.join("missing.omni"));
    assert!(!missing.status.success() && String::from_utf8_lossy(&missing.stderr).contains("missing.omni"));
    // There is nothing to compare a live machine with.
    assert!(!omni().arg("--against").arg(&old).output().unwrap().status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inspects_recordings_and_reports_damage() {
    let dir = scratch("inspect");
    let mut source = SyntheticSource::new(3);
    let frames: Vec<_> = (0..200).map(|_| source.sample().unwrap()).collect();
    let mut bytes = encode_all(source.host(), &frames);
    let clean = dir.join("clean.omni");
    std::fs::write(&clean, &bytes).unwrap();

    let out = omni().arg("--inspect").arg(&clean).output().unwrap();
    assert!(out.status.success());
    let report = String::from_utf8_lossy(&out.stdout);
    assert!(report.contains("frames     200"), "{report}");
    assert!(report.contains("integrity  clean"));
    assert!(report.contains("p99"));

    bytes.truncate(bytes.len() - 3);
    let torn = dir.join("torn.omni");
    std::fs::write(&torn, &bytes).unwrap();
    let report = String::from_utf8_lossy(&omni().arg("--inspect").arg(&torn).output().unwrap().stdout).into_owned();
    assert!(report.contains("frames     199") && report.contains("truncated"), "{report}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn renders_the_future_deterministically() {
    let dir = scratch("ahead");
    let render = |file: &str, extra: &[&str]| {
        let path = dir.join(file);
        let status =
            omni().args(["--demo", "--frames", "442", "--export-svg"]).arg(&path).args(extra).status().unwrap();
        assert!(status.success());
        std::fs::read_to_string(path).unwrap()
    };
    let (a, b) = (render("a.svg", &["--ahead", "42"]), render("b.svg", &["--ahead", "42"]));
    assert_eq!(a, b, "same samples, same forecast");
    assert!(a.contains("T+42s") && a.contains("TWINS"));
    let off = render("off.svg", &["--no-forecast"]);
    assert!(off.contains("DEMO") && !off.contains("promised"));
    std::fs::remove_dir_all(dir).unwrap();

    let refused = |args: &[&str]| !omni().args(args).output().unwrap().status.success();
    assert!(refused(&["--demo", "--ahead", "61"]) && refused(&["--demo", "--ahead", "5", "--no-forecast"]));
}

#[test]
fn backtests_a_recording() {
    let dir = scratch("backtest");
    let mut source = SyntheticSource::new(11);
    let frames: Vec<_> = (0..420).map(|_| source.sample().unwrap()).collect();
    let path = dir.join("s.omni");
    std::fs::write(&path, encode_all(source.host(), &frames)).unwrap();
    let out = omni().arg("--backtest").arg(&path).output().unwrap();
    assert!(out.status.success());
    let report = String::from_utf8_lossy(&out.stdout);
    let score = |method: &str| -> f64 {
        let line = report.lines().find(|l| l.trim_start().starts_with(method)).unwrap();
        line.split_whitespace().last().unwrap().parse().unwrap()
    };
    // The demo repeats itself, which only the twins can notice.
    for simple in ["smoothed", "usual range", "usual change"] {
        assert!(score("omni") < 0.7 * score(simple), "{simple}:\n{report}");
    }

    std::fs::write(&path, encode_all(source.host(), &frames[..100])).unwrap();
    let out = omni().arg("--backtest").arg(&path).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("a backtest needs more than 180"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_recording_is_judged_by_its_exit_status() {
    let dir = scratch("check");
    let mut source = SyntheticSource::new(42);
    let frames: Vec<_> = (0..200).map(|_| source.sample().unwrap()).collect();
    let path = dir.join("s.omni");
    std::fs::write(&path, encode_all(source.host(), &frames)).unwrap();
    let laws = dir.join("laws.txt");
    std::fs::write(&laws, "# always\nmem < 85\n").unwrap();
    let check = |extra: &[&str]| {
        let out = omni().arg("--check").arg(&path).args(extra).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
    };
    let file = laws.to_str().unwrap();
    let (status, report) = check(&["--laws", file, "--law", "cpu > 80 -> cpu < 50 within 30s"]);
    assert_eq!(status, Some(0), "{report}");
    assert!(report.contains("0 of 2 laws broken") && report.contains("200 samples"), "{report}");
    let (status, report) = check(&["--laws", file, "-l", "cpu > 80 -> cpu < 50 within 10s"]);
    assert_eq!(status, Some(1), "{report}");
    assert!(report.contains("BROKEN") && report.contains("1 of 2 laws broken"), "{report}");
    // Trouble is not a verdict.
    for (extra, hint) in
        [(vec![], "needs a law"), (vec!["-l", "cpu <"], "stops short"), (vec!["--laws", "gone"], "gone")]
    {
        let (status, report) = check(&extra);
        assert!(status == Some(2) && report.contains(hint), "{status:?} {report}");
    }

    let svg = dir.join("laws.svg");
    let mut shot = omni();
    shot.args(["--frames", "200", "-l", "temp < 60", "--export-svg"]).arg(&svg).arg("--replay").arg(&path);
    assert!(shot.status().unwrap().success());
    assert!(std::fs::read_to_string(&svg).unwrap().contains("LAWS"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rejects_bad_input_with_a_message() {
    let dir = scratch("bad");
    let fake = dir.join("fake.omni");
    std::fs::write(&fake, b"definitely not a recording").unwrap();
    let out = omni().arg("--inspect").arg(&fake).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("bad magic"));

    let out = omni().args(["--demo", "--replay", "x.omni"]).output().unwrap();
    assert!(!out.status.success(), "--demo and --replay conflict");
    std::fs::remove_dir_all(dir).unwrap();
}
