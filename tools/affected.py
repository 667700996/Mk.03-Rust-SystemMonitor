#!/usr/bin/env python3
"""Checks only what a change can have touched: the crates that changed, and all that need them.

    tools/affected.py            what changed since the last commit
    tools/affected.py main       what changed since main
    tools/affected.py --list     name the crates and do nothing
"""

import json
import subprocess
import sys


def out(*command):
    return subprocess.run(command, capture_output=True, text=True, check=True).stdout


def affected(since):
    """The members whose files changed since `since`, and everybody above them; all if the workspace itself did."""
    changed = out("git", "diff", "--name-only", "-z", since).split("\0")
    changed += out("git", "ls-files", "--others", "--exclude-standard", "-z").split("\0")
    packages = json.loads(out("cargo", "metadata", "--no-deps", "--format-version=1"))["packages"]
    needs = {p["name"]: {d["name"] for d in p["dependencies"]} for p in packages}
    if {"Cargo.toml", "Cargo.lock", "clippy.toml", "rustfmt.toml"} & set(changed):
        return sorted(needs)
    touched = {name for name in needs if any(path.startswith(f"crates/{name}/") for path in changed)}
    while more := {name for name in needs if needs[name] & touched} - touched:
        touched |= more
    return sorted(touched)


def main():
    words = [word for word in sys.argv[1:] if word != "--list"]
    crates = affected(words[0] if words else "HEAD")
    print("affected:", " ".join(crates) or "nothing")
    if not crates or "--list" in sys.argv:
        return 0
    chosen = [part for crate in crates for part in ("-p", crate)]
    steps = [
        ["cargo", "fmt", "--all", "--check"],
        ["cargo", "clippy", *chosen, "--all-targets", "--locked", "--", "-D", "warnings"],
        ["cargo", "test", *chosen, "--locked"],
    ]
    return next((code for step in steps if (code := subprocess.run(step).returncode)), 0)


if __name__ == "__main__":
    sys.exit(main())
