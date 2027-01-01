//! The shape of the workspace: which crate may need which.
//!
//! Every crate says in its `Cargo.toml` in which layer it lies. It may need only what lies below it, never what lies
//! beside or above it. So whoever reads a layer has to know only those under it, and a change is felt only above.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The layers up to this one work without an operating system.
const BARE: u32 = 2;

struct Member {
    layer: u32,
    needs: Vec<String>,
    root: PathBuf,
}

/// The lines of a section of a `Cargo.toml`, up to the next one.
fn section<'a>(manifest: &'a str, header: &'a str) -> impl Iterator<Item = &'a str> {
    let lines = manifest.lines().skip_while(move |line| *line != header).skip(1);
    lines.take_while(|line| !line.starts_with('['))
}

/// The crates of the workspace by name.
fn members() -> BTreeMap<String, Member> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let roots = fs::read_dir(crates).unwrap().map(|entry| entry.unwrap().path());
    let read = |root: PathBuf| {
        let manifest = fs::read_to_string(root.join("Cargo.toml")).ok()?;
        let layer = section(&manifest, "[package.metadata.omni]").find_map(|line| line.strip_prefix("layer = "));
        let name = root.file_name().unwrap().to_str().unwrap().to_owned();
        let layer = layer.unwrap_or_else(|| panic!("{name} does not say in which layer it lies"));
        let needs = section(&manifest, "[dependencies]").filter_map(|line| line.split(['.', ' ']).next());
        let needs = needs.filter(|line| !line.is_empty()).map(str::to_owned).collect();
        Some((name, Member { layer: layer.parse().unwrap(), needs, root }))
    };
    roots.filter_map(read).collect()
}

/// Every Rust file below `root`.
fn sources(root: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn crates_need_only_what_lies_below_them() {
    let members = members();
    assert!(members.len() >= 5, "only {} crates were found", members.len());
    for (name, member) in &members {
        for need in &member.needs {
            match members.get(need) {
                Some(below) => assert!(
                    below.layer < member.layer,
                    "{name} (layer {}) must not need {need} (layer {})",
                    member.layer,
                    below.layer
                ),
                None => assert!(member.layer > BARE, "{name} is in a bare layer and must not need {need}"),
            }
        }
    }
}

#[test]
fn bare_crates_do_without_an_operating_system() {
    for (name, member) in members().iter().filter(|(_, member)| member.layer <= BARE) {
        let lib = fs::read_to_string(member.root.join("src/lib.rs")).unwrap();
        assert!(lib.contains("#![no_std]"), "{name} is in a bare layer and has to be no_std");
    }
}

#[test]
fn nobody_reaches_for_unsafe_code() {
    for (name, member) in members() {
        let mut files = Vec::new();
        sources(&member.root.join("src"), &mut files);
        let lib = fs::read_to_string(member.root.join("src/lib.rs")).unwrap();
        let manifest = fs::read_to_string(member.root.join("Cargo.toml")).unwrap();
        assert!(
            lib.contains("#![forbid(unsafe_code)]") || section(&manifest, "[lints]").any(|l| l == "workspace = true"),
            "{name} does not forbid unsafe code"
        );
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            assert!(!text.contains("allow(unsafe_code)"), "{} allows unsafe code", file.display());
        }
    }
}
