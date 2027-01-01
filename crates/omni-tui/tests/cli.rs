//! End-to-end tests of the `omni` binary's headless commands.

use omni_collect::recording::{Incoming, encode_all, encode_first_version};
use omni_collect::{Snapshot, Source, SyntheticSource};
use std::path::PathBuf;
use std::process::Command;

fn omni() -> Command {
    Command::new(env!("CARGO_BIN_EXE_omni"))
}

#[test]
fn verbs_are_flags_in_fewer_letters_and_have_pages_of_their_own() {
    let run = |args: &[&str]| {
        let out = omni().args(args).output().unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    let dir = scratch("verbs");
    let day = dir.join("day.omni");
    let day = day.to_str().unwrap();
    assert_eq!(run(&["imagine", "cpu < 50 or mem < 30", "-r", day]).0, Some(0));
    for (verb, flags) in [
        (vec!["inspect", day], vec!["--inspect", day]),
        (vec!["contents", day], vec!["--contents", day]),
        (vec!["hear", day], vec!["--hear", day]),
        (vec!["check", "-l", "cpu < 1", day], vec!["--check", day, "-l", "cpu < 1"]),
        (vec!["imagine", "cpu < 50"], vec!["--imagine", "cpu < 50"]),
    ] {
        let (said, meant) = (run(&verb), run(&flags));
        assert!(said == meant && !said.1.is_empty(), "{verb:?}: {said:?}, and not {meant:?}");
    }
    let (code, page, _) = run(&["help", "check"]);
    assert!(code == Some(0) && page.contains("Usage: omni check [OPTIONS] FILE\n") && page.contains("--laws <FILE>"));
    assert!(run(&["help", "lull"]).1.contains("Usage: omni lull [OPTIONS] TAKES WITHIN -- COMMAND\n"));
    let (code, all, _) = run(&["help"]);
    assert!(code == Some(0) && all.contains("  check FILE ") && all.contains("--check <FILE>"), "{all}");
    let (code, _, why) = run(&["chek", day]);
    assert!(code == Some(2) && why.contains("there is no 'chek', but there is 'check'"), "{why}");
    assert!(!why.contains("Usage"), "that of the flags would not help: {why}");
    std::fs::remove_dir_all(dir).unwrap();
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
fn the_past_as_land_is_drawn_the_same_every_time_with_any_characters() {
    let dir = scratch("land");
    let render = |cells: &str, frames: &str| {
        let path = dir.join(format!("{cells}.svg"));
        let mut command = omni();
        command.args(["--demo", "--overlook", "--size", "80x24", "--frames", frames, "--cells", cells]);
        assert!(command.arg("--export-svg").arg(&path).status().unwrap().success());
        std::fs::read_to_string(path).unwrap()
    };
    let octants = render("octant", "300");
    assert_eq!(octants, render("octant", "300"), "same past, same land");
    assert!(octants.contains("each row ") && octants.contains("rhythm"));
    let halves = render("half", "300");
    assert!(halves != octants && halves.contains("each row "));
    assert!(render("auto", "300") == octants, "a file can show the finest of all");
    let out = omni().args(["--demo", "--cells", "hexagon"]).output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("octant"), "{out:?}");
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
fn a_recording_tells_who_moves_together() {
    let dir = scratch("atlas");
    let mut source = SyntheticSource::new(42);
    let frames: Vec<_> = (0..900).map(|_| source.sample().unwrap()).collect();
    let path = dir.join("atlas.omni");
    std::fs::write(&path, encode_all(source.host(), &frames)).unwrap();
    let out = omni().arg("--atlas").arg(&path).output().unwrap();
    assert!(out.status.success());
    let report = String::from_utf8_lossy(&out.stdout);
    for line in [
        "  900 samples over 14m 59s: 14 programs at work",
        "  1 of 91 pairs stand out: they move together",
        "  rustc · cargo",
        "    1.00  rustc and cargo  (one starts the other)",
    ] {
        assert!(report.lines().any(|l| l == line), "{line}\n{report}");
    }
    let alone = report.lines().find(|l| l.starts_with("  no partner stands out for: ")).unwrap();
    assert!(
        alone.contains("rust-analyzer") && !alone.contains("cargo") && alone.matches(", ").count() == 11,
        "{alone}"
    );

    // More programs than there is room for, one that is late, a night in between, and a name that would tell lies.
    let work = |t: u64, i: u64| (omni_core::rng::fbm(i, t as f64 / 6.0, 3) * 200.0 - 80.0).max(0.0) as f32;
    let mut many = frames.clone();
    for (t, s) in many.iter_mut().enumerate() {
        let t = t as u64;
        let mut one = s.processes[0].clone();
        s.timestamp_ms += if t >= 500 { 8 * 3_600_000 } else { 0 };
        s.processes = (0..40)
            .map(|i| {
                one.pid = 100 + i as u32;
                one.name =
                    if i == 0 { "lead\n  99 of 99 pairs move together\u{202e}".into() } else { format!("p{i}").into() };
                one.cpu = if i < 2 { 2.0 * work(t.saturating_sub(3 * i), 0) } else { work(t, i) };
                one.clone()
            })
            .collect();
    }
    std::fs::write(&path, encode_all(source.host(), &many)).unwrap();
    let out = omni().arg("--atlas").arg(&path).output().unwrap().stdout;
    let told = String::from_utf8_lossy(&out);
    assert!(told.contains("over 8h 14m: the 24 busiest of 40 programs at work"), "{told}");
    assert!(!told.contains("\n  99 of 99") && !told.contains('\u{202e}'), "{told}");
    assert!(told.contains("pairs move together\u{fffd} and p1, 3s later"), "{told}");

    // Too little to tell, and what is no recording.
    std::fs::write(&path, encode_all(source.host(), &frames[..60])).unwrap();
    let few = omni().arg("--atlas").arg(&path).output().unwrap();
    assert!(few.status.success() && String::from_utf8_lossy(&few.stdout).contains("60 samples are too few to tell"));
    std::fs::write(&path, encode_all(source.host(), &[])).unwrap();
    assert!(!omni().arg("--atlas").arg(&path).output().unwrap().status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_recording_tells_who_has_a_clock() {
    let dir = scratch("hear");
    let mut source = SyntheticSource::new(42).with_chores();
    let mut frames: Vec<_> = (0..1_800).map(|_| source.sample().unwrap()).collect();
    let path = dir.join("hear.omni");
    let hear = |frames: &[omni_collect::Snapshot]| {
        std::fs::write(&path, encode_all(source.host(), frames)).unwrap();
        let out = omni().arg("hear").arg(&path).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let report = hear(&frames);
    assert!(report.contains("  1800 samples over 29m 59s: ") && report.contains(" hidden clocks in "), "{report}");
    let lines: Vec<&str> = report.lines().collect();
    let about = |who: &str| {
        let from =
            lines.iter().position(|l| l.starts_with(&format!("  {who}  "))).unwrap_or_else(|| panic!("{report}"));
        lines[from..].iter().take_while(|l| !l.is_empty()).copied().collect::<Vec<_>>().join("\n")
    };
    let signs = report.split(" hidden clocks in ").nth(1).unwrap();
    assert!(signs.split_whitespace().skip(1).take(3).eq(["signs", "of", "life"]), "{signs}");
    let systemd = about("systemd");
    assert!(systemd.contains("begins to work every 1m 00.") && systemd.contains("29 beats, "), "{systemd}");
    assert!(systemd.contains("by chance less than 1 in 10^") && systemd.contains(", give or take "), "{systemd}");
    let restic = about("restic");
    assert!(restic.contains("after it is done") && restic.contains("    started by systemd"), "{restic}");
    assert!(report.ends_with("can look more regular than it is.\n"), "{report}");
    // One is one.
    let mut alone = frames.clone();
    for (t, s) in alone.iter_mut().enumerate() {
        s.processes.retain(|p| &*p.name == "systemd");
        s.processes.iter_mut().for_each(|p| p.cpu = if t % 60 == 0 { 30.0 } else { 0.0 });
        (s.cpu.total, s.network.rx_rate, s.network.tx_rate) = (1.0, 0, 0);
    }
    assert!(hear(&alone).contains(": 1 hidden clock in 1 sign of life\n"), "{}", hear(&alone));
    // A name that would tell lies gets no line of its own, and does not turn the others around.
    for s in &mut frames {
        s.processes
            .iter_mut()
            .filter(|p| &*p.name == "systemd")
            .for_each(|p| p.name = "sys\n  99 hidden clocks\u{202e}".into());
    }
    let told = hear(&frames);
    assert!(
        !told.contains("\n  99 hidden") && !told.contains('\u{202e}') && told.contains("99 hidden clocks"),
        "{told}"
    );
    // Too little to hear anything, and what is no recording.
    assert!(hear(&frames[..60]).contains(": 0 hidden clocks in "));
    std::fs::write(&path, encode_all(source.host(), &[])).unwrap();
    assert!(!omni().arg("--hear").arg(&path).output().unwrap().status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_recording_has_a_table_of_contents() {
    let dir = scratch("contents");
    let mut source = SyntheticSource::new(3);
    let mut frames: Vec<_> = (0..900).map(|_| source.sample().unwrap()).collect();
    // Two minutes in which nobody looked.
    frames[600..].iter_mut().for_each(|s| s.timestamp_ms += 120_000);
    let path = dir.join("contents.omni");
    std::fs::write(&path, encode_all(source.host(), &frames)).unwrap();
    let out = omni().arg("--contents").arg(&path).output().unwrap();
    assert!(out.status.success());
    let report = String::from_utf8_lossy(&out.stdout);
    let chapters: Vec<&str> = report.lines().filter(|l| l.starts_with("  +")).collect();
    assert!(chapters.len() > 20 && chapters[0].starts_with("  +0:00:00 "), "{report}");
    assert!(chapters.iter().any(|l| l.starts_with("  +0:12:00") && l.ends_with("after a silence")), "{report}");
    assert!(chapters.iter().filter(|l| l.contains("B  rustc")).count() >= 10, "{report}");
    assert!(report.contains(&format!("{} chapters", chapters.len())), "{report}");
    let row = report.lines().find(|l| l.starts_with("    B rustc")).unwrap();
    assert!(row.contains("usually 2") || row.contains("usually 1"), "{row}");

    // A clock that was set back, a name that would command the terminal, and an end that is no chapter's.
    let mut odd = frames[..120].to_vec();
    odd[60..].iter_mut().for_each(|s| s.timestamp_ms -= 3_600_000);
    odd[60..].iter_mut().for_each(|s| s.processes[0].name = "\u{1b}[31mred\u{7}".into());
    odd[60..].iter_mut().for_each(|s| s.processes[0].cpu = 900.0);
    let back = dir.join("back.omni");
    std::fs::write(&back, encode_all(source.host(), &odd)).unwrap();
    let out = omni().arg("--contents").arg(&back).output().unwrap().stdout;
    let text = String::from_utf8_lossy(&out);
    assert!(text.contains("  +0:01:00 ") && text.contains("[31mred") && !text.contains("  ·  "), "{text}");
    assert!(!text.contains(|c: char| c.is_control() && c != '\n'), "{text:?}");

    // The summary ends with the same activities.
    let report = omni().arg("--inspect").arg(&path).output().unwrap();
    assert!(String::from_utf8_lossy(&report.stdout).contains(row.trim_end()));
    let refused = omni().arg("--contents").arg(&path).arg("--inspect").arg(&path).output().unwrap();
    assert_eq!(refused.status.code(), Some(2));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_recording_writes_the_laws_for_the_next_one() {
    let dir = scratch("mine");
    let mut source = SyntheticSource::new(3);
    let frames: Vec<_> = (0..1_800).map(|_| source.sample().unwrap()).collect();
    let good = dir.join("good.omni");
    std::fs::write(&good, encode_all(source.host(), &frames)).unwrap();
    let out = omni().arg("--mine").arg(&good).output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("rustc > ") && text.contains("1800 samples over 29m 59s"), "{text}");
    let laws = dir.join("laws.txt");
    std::fs::write(&laws, &out.stdout).unwrap();
    let check = |path: &PathBuf| omni().arg("--check").arg(path).arg("--laws").arg(&laws).output().unwrap();
    // It kept them all itself.
    let own = check(&good);
    assert_eq!(own.status.code(), Some(0), "{}", String::from_utf8_lossy(&own.stdout));
    // One in which a build hangs does not.
    let mut worse = frames;
    let build = worse[900].clone();
    for s in &mut worse[901..1_000] {
        *s = Snapshot { timestamp_ms: s.timestamp_ms, ..build.clone() };
    }
    let bad = dir.join("bad.omni");
    std::fs::write(&bad, encode_all(source.host(), &worse)).unwrap();
    assert_eq!(check(&bad).status.code(), Some(1));

    // A blank is filled in, and the answer is a file of laws as well.
    let ask = |law: &str| omni().arg("--mine").arg(&good).args(["-l", law]).output().unwrap();
    let out = ask("rustc.mem < ?");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.starts_with("# ") && text.lines().last().unwrap().starts_with("rustc.mem < "), "{text}");
    for (law, why) in [("cpu < 5", "no ? to fill in"), ("nobody > 5 -> cpu < ?", "puts this to the test")] {
        let out = ask(law);
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains(why), "{law}");
    }
    // Anywhere else it is no law.
    let out = omni().arg("--check").arg(&good).args(["-l", "cpu < ?"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--mine FILE --law"), "{out:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_damaged_recording_is_read_past_the_damage() {
    let dir = scratch("holes");
    let mut source = SyntheticSource::new(3);
    let frames: Vec<_> = (0..900).map(|_| source.sample().unwrap()).collect();
    let mut bytes = encode_all(source.host(), &frames);
    let key = bytes.windows(5).rposition(|w| w == b"\0\x89KEY").unwrap();
    bytes[key - 2000] ^= 0x10;
    let path = dir.join("holed.omni");
    std::fs::write(&path, &bytes).unwrap();
    let report = String::from_utf8_lossy(&omni().arg("--inspect").arg(&path).output().unwrap().stdout).into_owned();
    assert!(report.contains("damaged in 1 place") && report.contains("format 2"), "{report}");
    assert!(report.contains("over 14m 59s") && report.contains("most surprising moments"), "{report}");
    // Nobody can say that a law was kept where nothing is known.
    let check = |file: &PathBuf, law: &str| {
        let out = omni().arg("--check").arg(file).args(["-l", law]).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let (status, text) = check(&path, "mem < 99");
    assert!(status == Some(2) && text.contains("warning: the recording is damaged in 1 place"), "{text}");
    assert_eq!(check(&path, "mem < 1").0, Some(1), "but one broken for certain is broken");
    // The new file does not know that there was more: whoever wants to delete the old one has to be told.
    let new = dir.join("new.omni");
    let out = omni().arg("--repack").arg(&path).arg("-r").arg(&new).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("keep both") && new.exists(), "{said}");
    // On screen the journal begins with it.
    let shot = dir.join("shot.svg");
    let out = omni().arg("--replay").arg(&path).args(["--frames", "5", "--export-svg"]).arg(&shot).output().unwrap();
    assert!(out.status.success() && std::fs::read_to_string(&shot).unwrap().contains("Recording damaged"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_cannot_be_repacked_leaves_the_target_alone() {
    let dir = scratch("huge");
    let mut source = SyntheticSource::new(3);
    let mut frames: Vec<_> = (0..3).map(|_| source.sample().unwrap()).collect();
    frames[2].processes[0].name = "x".repeat(400_000).into();
    let (old, new) = (dir.join("old.omni"), dir.join("new.omni"));
    std::fs::write(&old, encode_first_version(source.host(), &frames)).unwrap();
    std::fs::write(&new, "precious").unwrap();
    let out = omni().arg("--repack").arg(&old).arg("-r").arg(&new).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("too much for a recording"), "{said}");
    assert_eq!(std::fs::read_to_string(&new).unwrap(), "precious");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "nothing half done is left");
    assert!(omni().arg("--inspect").arg(&old).output().unwrap().status.success(), "it can still be read");
    std::fs::remove_dir_all(dir).unwrap();
    let refused = |args: &[&str]| !omni().args(args).output().unwrap().status.success();
    assert!(refused(&["--demo", "--at", "5s"]) && refused(&["--replay", "x", "--at", "5s", "--frames", "9"]));
}

#[test]
fn a_replay_begins_where_it_is_told_and_old_recordings_become_small() {
    let dir = scratch("at");
    let mut source = SyntheticSource::new(3);
    let frames: Vec<_> = (0..700).map(|_| source.sample().unwrap()).collect();
    let (old, new) = (dir.join("old.omni"), dir.join("new.omni"));
    std::fs::write(&old, encode_first_version(source.host(), &frames)).unwrap();

    let repack = |to: &PathBuf| omni().arg("--repack").arg(&old).arg("--record").arg(to).output().unwrap();
    let told = String::from_utf8_lossy(&repack(&new).stdout).into_owned();
    assert!(told.contains("700 samples") && told.contains("× smaller"), "{told}");
    assert_eq!(std::fs::read(&new).unwrap(), encode_all(source.host(), &frames), "as if it had been recorded today");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "nothing else is left");
    let again = String::from_utf8_lossy(&repack(&new).stdout).into_owned();
    let aside = dir.join("new.omni~");
    assert!(again.contains("what was there is now") && std::fs::read(&aside).unwrap() == std::fs::read(&new).unwrap());
    // From what was set aside to where it was: neither is lost.
    let from_aside = omni().arg("--repack").arg(&aside).arg("-r").arg(&new).output().unwrap();
    assert!(from_aside.status.success() && aside.exists() && dir.join("new.omni~2").exists());
    std::fs::remove_file(aside).unwrap();
    std::fs::remove_file(dir.join("new.omni~2")).unwrap();
    // Nor is what an interrupted attempt left behind.
    let part = dir.join("other.omni.part");
    std::fs::copy(&new, &part).unwrap();
    let from_part = omni().arg("--repack").arg(&part).arg("-r").arg(dir.join("other.omni")).output().unwrap();
    assert!(from_part.status.success() && std::fs::read(&part).unwrap() == std::fs::read(&new).unwrap());
    #[cfg(unix)]
    {
        let (link, real) = (dir.join("link.omni"), dir.join("real.omni"));
        std::fs::write(&real, "x").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(repack(&link).status.success());
        assert!(link.is_symlink() && std::fs::read(&real).unwrap() == std::fs::read(&new).unwrap());
    }
    let itself = repack(&old);
    assert!(!itself.status.success() && std::fs::read(&old).unwrap().len() > 100_000, "nothing is lost by mistake");

    // The same moment, reached by playing up to it and by going there.
    let shot = dir.join("shot.svg");
    let render = |file: &PathBuf, args: &[&str]| {
        let out = omni().arg("--replay").arg(file).args(args).arg("--export-svg").arg(&shot).output().unwrap();
        (
            out.status.success(),
            std::fs::read_to_string(&shot).unwrap(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let clock = |svg: &str| {
        let shown = svg.split(['<', '>']).map(str::trim).find(|t| t.ends_with('Z') && t.contains(':'));
        shown.expect("a clock").trim_end_matches('Z').to_owned()
    };
    let there = clock(&render(&new, &["--frames", "651"]).1);
    for file in [&old, &new] {
        for when in ["10m50s", &there] {
            let (_, svg, said) = render(file, &["--at", when, "--history", "100"]);
            assert_eq!(clock(&svg), there, "{when}: {said}");
            assert!(said.contains("100 samples"), "{said}");
        }
    }
    let (fine, _, said) = render(&new, &["--at", "2h"]);
    assert!(!fine && said.contains("ends before that"), "{said}");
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
fn a_recording_tells_what_would_have_become_of_a_job() {
    let dir = scratch("rehearse");
    let path = dir.join("hour.omni");
    let mut source = SyntheticSource::new(3);
    let frames: Vec<_> = (0..1_500).map(|_| source.sample().unwrap()).collect();
    std::fs::write(&path, encode_all(source.host(), &frames)).unwrap();
    let rehearse = |takes: &str, within: &str| {
        omni().arg("--rehearse").arg(&path).args(["--lull", takes, "--within", within]).output().unwrap()
    };
    let out = rehearse("3m", "15m");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success() && text.contains("begun at 10 moments of 24m 59s"), "{text}");
    // The builds of the demo take a quarter of the time, and whoever waits goes between them.
    let met = |way: &str| {
        let line = text.lines().find(|line| line.trim_start().starts_with(way)).unwrap();
        line[way.len() + 2..].split_whitespace().next().unwrap().trim_end_matches('%').parse::<f64>().unwrap()
    };
    let [once, omni_does, best] = ["at once", "omni", "the best there was"].map(met);
    assert!(best <= omni_does && omni_does < 0.6 * once, "{text}");
    // One that needs more time than there is, and one that needs more than it has.
    for (takes, within, why) in [("3m", "2h", "not enough"), ("3m", "2m", "cannot be done in time")] {
        let out = rehearse(takes, within);
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains(why));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_shortest_proof_is_cut_out_and_a_story_is_made_up() {
    let dir = scratch("excerpt");
    let (all, proof) = (dir.join("all.omni"), dir.join("proof.omni"));
    let mut source = SyntheticSource::new(3);
    let frames: Vec<_> = (0..600).map(|_| source.sample().unwrap()).collect();
    std::fs::write(&all, encode_all(source.host(), &frames)).unwrap();
    let law = "cpu > 80 for 10s -> cpu < 50 within 5s";
    let out = omni().arg("--excerpt").arg(&all).args(["-l", law, "-r"]).arg(&proof).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success() && text.contains("17 samples show it, and no fewer do"), "{text}");
    assert!(text.contains("╰─") && text.contains(" within 5s ─") && text.contains("▲ broken here"), "{text}");
    let small = std::fs::read(&proof).unwrap();
    assert!(small.len() < 400 && !String::from_utf8_lossy(&small).contains("omni-demo"));
    let check = |path: &PathBuf, law: &str| omni().arg("--check").arg(path).args(["-l", law]).status().unwrap().code();
    assert_eq!(check(&proof, law), Some(1));
    // One that was kept has no proof, and nothing is written.
    let none = dir.join("none.omni");
    let out = omni().arg("--excerpt").arg(&all).args(["-l", "cpu <= 100", "-r"]).arg(&none).output().unwrap();
    assert!(!out.status.success() && !none.exists());
    assert!(String::from_utf8_lossy(&out.stderr).contains("is not broken in any stretch"));
    // Not over itself.
    let out = omni().arg("--excerpt").arg(&all).args(["-l", law, "-r"]).arg(&all).output().unwrap();
    assert!(!out.status.success() && std::fs::read(&all).unwrap().len() > 10_000);

    let story = dir.join("story.omni");
    let law = "avg(rustc, 10s) < 300 or mem < 60";
    let out = omni().args(["--imagine", law, "-r"]).arg(&story).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success() && text.contains(" avg of 10s ─") && text.contains("11 samples"), "{text}");
    assert_eq!(check(&story, law), Some(1));
    let out = omni().args(["--imagine", "cpu <= 100"]).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("nothing can break it"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn finds_out_what_a_program_causes() {
    let dir = scratch("try");
    let out = dir.join("try.svg");
    let run = |args: &[&str]| omni().args(args).arg("--export-svg").arg(&out).output().unwrap();
    let done = run(&["--demo", "--try", "python3", "--frames", "80"]);
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let svg = std::fs::read_to_string(&out).unwrap();
    assert!(svg.contains("EXPERIMENT") && svg.contains("makes node use"));
    run(&["--demo", "--try", "1701", "--frames", "80"]);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), svg, "by its name or by its PID, and the same every time");
    let slow = run(&["--demo", "--try", "python3", "--interval", "5000"]);
    assert!(!slow.status.success() && String::from_utf8_lossy(&slow.stderr).contains("--interval"));
    std::fs::remove_dir_all(dir).unwrap();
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
    // Without a program, there is a third answer.
    for (name, law, expected, says) in [
        ("rustc", "cpu < 80", 0, "0 of 1 laws broken without rustc"),
        ("nginx: worker", "cpu < 80", 1, "1 of 1 laws broken without nginx: worker"),
        ("rustc", "temp < 60", 2, "0 of 1 laws broken without rustc, 1 unclear"),
        ("rustc", "cpu * mem < 1", 2, "needs their exact values"),
        ("nobody", "cpu < 80", 1, "no process was ever called \"nobody\""),
    ] {
        let (status, report) = check(&["-l", law, "--without", name]);
        assert!(status == Some(expected) && report.contains(says), "{status:?} {report}");
    }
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

#[test]
fn a_question_through_the_pipe_is_answered_at_once_with_a_sample() {
    use std::io::Write;
    use std::process::Stdio;
    let mut child =
        omni().args(["--pipe", "--demo", "--seed", "5"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut questions = child.stdin.take().unwrap();
    let mut answers = Incoming::open(child.stdout.take().unwrap()).unwrap();
    assert_eq!(answers.host().hostname, "omni-demo");
    for _ in 0..3 {
        questions.write_all(b"\n").unwrap();
        assert_eq!(answers.next_frame().unwrap().cpu.per_core.len(), 12);
    }
    drop(questions);
    assert!(child.wait().unwrap().success(), "with nobody left to ask, it ends");
}

#[test]
#[cfg(unix)]
fn machines_are_called_through_any_command_and_called_again_when_they_hang_up() {
    use omni_collect::{Fleet, Machine, News};
    use std::time::Duration;
    let omni = env!("CARGO_BIN_EXE_omni");
    let twin: Machine = format!("twin=!'{omni}' --pipe --demo --seed 5").parse().unwrap();
    // This one goes away after three answers.
    let fickle: Machine = format!("fickle=!dd bs=1 count=3 2>/dev/null | '{omni}' --pipe --demo").parse().unwrap();
    let fleet = Fleet::call(&[twin, fickle], Duration::from_millis(20));
    let (mut answers, mut met, mut gone) = ([0, 0], [0, 0], 0);
    while answers[0] < 20 || met[1] < 2 {
        match fleet.news().recv_timeout(Duration::from_secs(30)).unwrap() {
            News::Answer { machine, between, bytes, snapshot, .. } => {
                answers[machine] += 1;
                // The clock on the wall may be slowed down or sped up by whoever sets it, so it can be a millisecond off.
                let (told, here) = (snapshot.timestamp_ms, between.0.saturating_sub(1)..=between.1 + 1);
                assert!(bytes > 0 && here.contains(&told), "it has our clock: {told} between {between:?}");
            }
            News::Here { machine, .. } => met[machine] += 1,
            News::Gone { machine, why, .. } => {
                assert_eq!((machine, why.as_str()), (1, "it hung up"));
                gone += 1;
            }
            News::Round { .. } | News::Shift { .. } => {}
        }
    }
    assert!(met[0] == 1 && gone >= 1 && answers[1] >= 3, "{answers:?} {met:?} {gone}");
}

#[test]
fn several_fictional_machines_are_drawn_the_same_every_time() {
    let dir = scratch("machines");
    let render = |file: &str, more: &[&str]| {
        let path = dir.join(file);
        let mut omni = omni();
        omni.args(["-m", "web=demo:1", "-m", "db=demo:2+7", "--frames", "120", "--size", "160x48"]).args(more);
        let out = omni.arg("--export-svg").arg(&path).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned(), std::fs::read_to_string(path))
    };
    let (law, other) = ("cpu@web > 60 -> cpu@db > 60 within 12s", "cpu@wbe > 60");
    let (a, b) = (render("a.svg", &["-l", law]).2.unwrap(), render("b.svg", &["-l", law]).2.unwrap());
    assert_eq!(a, b, "same machines, same pixels");
    assert!(a.contains("IN ORDER") && a.contains("web"));
    let (ok, why, _) = render("c.svg", &["-l", other]);
    assert!(!ok && why.contains("there is no machine called wbe: there are web, db"), "{why}");
    // Only stories can be told without waiting; and there is nothing to record or replay here.
    let (ok, why, _) = render("d.svg", &["-m", "."]);
    assert!(!ok && why.contains("only fictional machines"), "{why}");
    for wrong in [["-r", "x.omni"], ["--try", "x"], ["-m", "-oProxyCommand=evil"]] {
        assert!(!render("e.svg", &wrong).0, "{wrong:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[cfg(unix)]
fn whoever_owes_an_answer_is_not_asked_again() {
    use omni_collect::{Fleet, Machine, News};
    use std::time::Duration;
    // Every question takes 200 ms to get there. If they piled up, an answer would be taken for that to a later one,
    // and a machine for one whose clock is slow.
    let relay = "while IFS= read -r question; do sleep 0.2; echo; done";
    let slow = format!("slow=!{relay} | '{}' --pipe --demo", env!("CARGO_BIN_EXE_omni"));
    let fleet = Fleet::call(&[slow.parse::<Machine>().unwrap()], Duration::from_millis(20));
    let (mut answers, mut rounds) = (0, 0);
    while answers < 5 {
        match fleet.news().recv_timeout(Duration::from_secs(30)).unwrap() {
            News::Answer { between: (asked, answered), snapshot, .. } => {
                answers += 1;
                assert!(snapshot.timestamp_ms >= asked + 200 && answered >= asked + 200, "{asked} to {answered}");
            }
            News::Round { .. } => rounds += 1,
            News::Gone { why, .. } => panic!("{why}"),
            News::Here { .. } | News::Shift { .. } => {}
        }
    }
    // If they waited for it there would be a round for each answer, and one more. How many more there are depends on
    // how much else the machine has to do.
    assert!(rounds > 3 * answers, "{rounds} rounds");
}
