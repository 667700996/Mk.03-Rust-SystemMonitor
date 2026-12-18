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
