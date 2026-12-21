# README facts

Every statement the README makes, with the file or the command that proves it. Measurements were
taken on 2026-12-21 unless noted, on an Apple M4 MacBook Air (`hw.model` Mac16,12, 10 cores),
macOS 26.6.2, rustc 1.87.0 (17067e9ac 2025-05-09), cargo 1.87.0.

## 1. Identity

| Fact | Value | Evidence |
|---|---|---|
| Repository | `https://github.com/667700996/Mk.03-Rust-SystemMonitor` | `git remote -v`; `gh repo view` |
| Owner | `667700996` | same |
| Product name | `omni` (binary), crates `omni-core`, `omni-collect`, `omni-tui` | `Cargo.toml` `[workspace] members`; `crates/omni-tui/Cargo.toml` `[[bin]] name = "omni"` |
| Version | 1.0.0 | `Cargo.toml` `[workspace.package] version`; `omni --version` → `omni 1.0.0` |
| License | MIT, © Hwan | `LICENSE`; `Cargo.toml` `license = "MIT"`, `authors = ["Hwan"]` |
| Edition / MSRV / resolver | 2024 / 1.87 / 3 | `Cargo.toml` `edition`, `rust-version`, `resolver` |
| One-line definition | "a real-time system observatory for the terminal" | `omni --help`, first line; `crates/omni-tui/src/lib.rs` |
| GitHub About / topics | empty for all three Mk repositories | `gh repo view 667700996/<repo> --json description,repositoryTopics` |
| Releases, packages, crates.io | none | `gh release list` (empty); crates have `publish` unset but were never published |

**Problem it solves.** Ordinary monitors show the present moment and forget it. omni keeps a ring of
history (`--history`, default 600 samples), detects anomalies against an adaptive baseline, names a
likely culprit process, lets the user rewind the whole UI to any retained sample while sampling
continues, and records sessions to a compact, lossless file that replays through the same pipeline.
Evidence: `crates/omni-tui/src/app/mod.rs` (`cursor`, `seek`), `app/events.rs`, `crates/omni-collect/src/recording.rs`.

**Who it is for.** Developers who watch builds and services in a terminal; anyone who wants to
capture "what happened at 3 a.m." and replay it; readers interested in streaming algorithms
(the `no_std` crate). This is an inference from the feature set, not a claim about real users:
the project has no published user base.

**Top five differentiators (each verified in code).**

1. Time travel across every panel, by lifetime sequence number (`crates/omni-core/src/ring.rs` `first_seq`, `app/mod.rs` `seek`).
2. Anomaly detection with culprit attribution (`app/events.rs`, `crates/omni-core/src/anomaly.rs`).
3. Exactly lossless delta-coded recordings, replayed through the same pipeline (`recording.rs`, `tests/replay_equivalence.rs`).
4. A `no_std`, dependency-free, `unsafe`-forbidden algorithm crate, built for `thumbv7em-none-eabihf` in CI (`crates/omni-core/src/lib.rs`, `.github/workflows/ci.yml` job `no-std`).
5. Deterministic headless rendering to SVG with the same `view` function (`crates/omni-tui/src/headless.rs`, `tests/cli.rs`).

## 2. Stack and dependencies

| Crate | Direct dependencies | Evidence |
|---|---|---|
| `omni-core` | none (`#![no_std]`) | `crates/omni-core/Cargo.toml`; dev: criterion, proptest |
| `omni-collect` | `omni-core`, `crossbeam-channel`, `sysinfo` | `crates/omni-collect/Cargo.toml` |
| `omni-tui` | `omni-core`, `omni-collect`, `anyhow`, `clap`, `crossbeam-channel`, `ratatui` | `crates/omni-tui/Cargo.toml` |
| `fuzz` (outside the workspace) | `libfuzzer-sys` 0.4, `omni-core`, `omni-collect` | `fuzz/Cargo.toml`; workspace `exclude = ["fuzz"]` |

Locked versions (`Cargo.lock`): ratatui 0.29.0 (with crossterm 0.28.1), sysinfo 0.36.1, clap 4.5.60,
crossbeam-channel 0.5.17, anyhow 1.0.105, criterion 0.5.1, proptest 1.11.0.

Runtime dependency count: `cargo tree -p omni-tui -e normal --prefix none | sort -u` → 72 unique
crates on macOS, of which 3 are this workspace's, so **69 third-party crates** (platform-dependent).

## 3. Build, profiles, lints

| Item | Value | Evidence |
|---|---|---|
| Release profile | `lto = "fat"`, `codegen-units = 1`, `strip = true` | `Cargo.toml` `[profile.release]` |
| `deep` profile | inherits release, `lto = false`, `codegen-units = 16`, `overflow-checks = true`, `debug-assertions = true` | `Cargo.toml` `[profile.deep]` |
| Bench profile | `debug = true` | `Cargo.toml` `[profile.bench]` |
| Rust lints | `unsafe_code = "forbid"`, `missing_docs = "warn"`, `unreachable_pub`, `rust_2018_idioms` | `Cargo.toml` `[workspace.lints.rust]` |
| Clippy | `all` and `pedantic` warn (with listed `allow`s for casts and doc nits) | `[workspace.lints.clippy]` |
| `unsafe` in the code | 0 occurrences | `grep -rn "unsafe" crates fuzz --include=*.rs` → only the `forbid` attributes and lint config |
| Release binary size | 1,554,048 B (1.48 MiB, "1.5 MB") | `cargo build --release --locked && stat -f%z target/release/omni` |
| rustfmt | `max_width = 120` | `rustfmt.toml` |

## 4. Commands (all executed)

| Command | Result |
|---|---|
| `cargo build --release --locked` | OK |
| `cargo test --workspace --all-targets --locked` | 117 passed, 0 failed |
| `cargo test --workspace --doc --locked` | 11 passed |
| `cargo run -p omni-collect --example synth -- hour.omni 3600 1` | `hour.omni: 3600 frames, 1279255 bytes (355 B/frame)` |
| `omni --inspect hour.omni` | output identical to the old README's sample (see README_AUDIT) |
| `omni --demo --export-svg …` | deterministic; reproduces `docs/screenshot.svg` byte for byte with `--frames 192 --tree` and `docs/time-travel.svg` with `--frames 220 --rewind 25 --theme aurora --tree` |
| `cargo bench --locked -p omni-core --bench core -p omni-collect --bench codec -p omni-tui --bench frame` | run twice; see §9 |
| `cargo clippy --workspace --all-targets --locked` (CI flags) | **fails** on `clippy::needless_range_loop` at `crates/omni-collect/src/recording.rs:256` with newer Clippy (see §13) |

## 5. CLI (`crates/omni-tui/src/cli.rs`, verified with `omni --help`)

| Flag | Default | Range / values | Notes |
|---|---|---|---|
| `-i, --interval <ms>` | 1000 | 100..=60000 | |
| `--demo` | | | conflicts with `--replay` |
| `--seed <n>` | 42 | u64 | |
| `-r, --record <FILE>` | | | conflicts with `--replay` |
| `--replay <FILE>` | | | |
| `--speed <x>` | 1 | f64 | anything not `> 0` (zero, negative, NaN) → 1 (`replay.rs` `from_bytes`) |
| `--history <n>` | 600 | 16..=100000 | |
| `-t, --theme` | nebula | nebula, aurora, ember, paper | |
| `--tree` | off | | |
| `--sort` | cpu | cpu, mem, pid, name | |
| `--color` | auto | auto, truecolor, 256 | |
| `--export-svg <FILE>` | | | synthetic source unless `--replay` |
| `--frames <n>` | 150 | | |
| `--rewind <n>` | 0 | | |
| `--size <COLSxROWS>` | 164x50 | ≥ 20x8; separator `x`, `X` or `×` | |
| `--inspect <FILE>` | | | conflicts with `--replay`, `--record`, `--export-svg` |

Environment variables: `COLORTERM` (`truecolor`/`24bit` → truecolor), `TERM_PROGRAM=Apple_Terminal`
→ 256 colours (`ui/theme.rs` `ColorDepth::detect`); `OMNI_MONKEY_CASES` (state-machine test case
count, default 24, `tests/state_machine.rs`).

## 6. Keys and mouse (`crates/omni-tui/src/app/mod.rs` `on_key`, `on_normal_key`, `on_search_key`, `on_confirm_key`)

| Context | Keys | Action |
|---|---|---|
| any | `Ctrl-C` | quit |
| normal | `q` | quit |
| normal | `Esc` | back to live if paused, else clear the filter |
| normal | `?`, `F1` | help overlay (any key closes; `q` quits) |
| normal | `/` | search |
| normal | `↓ j` / `↑ k`, `PgDn` / `PgUp` (±10), `g` / `G` | move selection |
| normal | `s`; `c m p n` | cycle sort; sort by cpu / mem / pid / name |
| normal | `t` / `T` | tree view / next theme |
| normal | `space` | pause / resume |
| normal | `← h` / `→ l` (±1), `⇧←` `⇧→` `H` `L` (±10), `Home`, `End` | time travel |
| normal | `+ =` / `- _` | interval through presets 100, 250, 500, 1000, 2000, 3000, 5000, 10000 ms (refused in replay) |
| normal | `x X K Delete` | signal prompt (only live, not paused) |
| search | `Enter` keep, `Esc` clear, `Backspace`, `Ctrl-U`, `Ctrl-W`, `↑ ↓` | |
| confirm | `y Y Enter` SIGTERM, `K` SIGKILL, `Esc n N q` cancel | |
| mouse | click row selects; click chart seeks; wheel on table ±3; wheel on chart ±1 | `ui/mod.rs` `hit_test` |

## 7. Architecture

* Threads: main/UI, `omni-input` (crossterm `event::read`, bounded(128)), `omni-sampler`
  (`runtime.rs`, `sampler.rs`).
* Event loop: `crossbeam::select!` over input, sampler events and a 500 ms ticker; drains up to
  `MAX_BATCH` = 256 messages per wake, then draws once (`runtime.rs`).
* Reducer: `Model::update(Msg) -> Option<Effect>`; effects `Quit`, `SetInterval`, `Signal`
  (`app/mod.rs`).
* Terminal: `TerminalGuard` enters raw mode, alternate screen, mouse capture; restores on drop and
  from a chained panic hook (`terminal.rs`).
* Sampler: events channel bounded(2); control channel unbounded (`SetInterval`, `Shutdown`);
  deadline = start of previous sample + `next_delay(interval)`; warm-up waits
  `sysinfo::MINIMUM_CPU_UPDATE_INTERVAL` for the live source; recorder failure → `RecorderFailed`,
  sampling continues; exhausted source → `Finished`; `Drop` sends `Shutdown` and joins (`sampler.rs`).
* Sources (`source.rs` trait `Source`): `LiveSource` (sysinfo; `SLOW_REFRESH` 900 ms for processes,
  disks, sensors; Linux threads filtered; macOS `/System/Volumes` hidden; quantised values),
  `SyntheticSource` (12 cores, 32 GiB, host `omni-demo`, "Linux 6.12 (synthetic)", epoch
  2026-01-05 09:00 UTC, 1 s/step, build storms every 75 s lasting 22 s from offset 28, PCG32 stream
  `0x0DD5EED5`, 32 resident processes), `ReplaySource` (delay = gap / speed clamped to 10 ms..10 s).
* Signals: `signal::terminate` re-checks `(pid, start_time)` → `Gone`, `Denied` or `Delivered`;
  `Graceful` sends `Signal::Term` and falls back to `kill()` where the platform has no SIGTERM
  (Windows) (`signal.rs` lines 43–44).
* History: `PROCESS_HISTORY` = 90 samples per process; each metric `Series` keeps a `SlidingMax`,
  `Welford`, `P2Quantile(0.95)` and an `Ewma` (span 8) (`app/history.rs`).
* Events: journal ring of 256, CPU marks ring of 64 (`app/events.rs`).
* Layout: below 60×16 a message; compact when width < 120 or height < 34 (`ui/mod.rs`).

## 8. Algorithms and their formulas (checked against code)

| Module | Algorithm | Formula / constants as implemented |
|---|---|---|
| `stats.rs` `Welford` | Welford 1962 | δ = x − μ; μ ← μ + δ/n; M₂ ← M₂ + δ(x − μ_new) |
| `stats.rs` merge | Chan, Golub & LeVeque 1979 | μ = μa + δ·nb/n; M₂ = M₂a + M₂b + δ²·na·nb/n |
| `stats.rs` `Ewma` | EWMA | α = 2/(N + 1); v ← v + α(x − v) |
| `stats.rs` `EwmStats` | West 1979 | d = x − μ; i = αd; μ ← μ + i; σ² ← (1 − α)(σ² + d·i) |
| `quantile.rs` | P², Jain & Chlamtac, CACM 28(10) 1985 | 5 markers; desired n′ = [1, 1+2p, 1+4p, 3+2p, 5]; increments [0, p/2, p, (1+p)/2, 1]; parabolic update with linear fallback |
| `window.rs` | monotonic deque | `SlidingExtremum<const MAX: bool>` |
| `ring.rs` | ring with lifetime sequence numbers | `first_seq = pushed − len` |
| `anomaly.rs` | EWMA z-score | z = (x − μ)/max(σ, floor); scored before learning; warm-up = max(span, 2); refractory; upward only by default; NaN ignored |
| `fuzzy.rs` | fzy (jhawthorn) | gaps lead/trail −0.005, inner −0.01; bonus consecutive 1.0, slash 0.9, word 0.8, capital 0.7, dot 0.6; exact match = +∞; `MAX_LEN` 256; D/M matrices with backtracking |
| `braille.rs` | 2×4 dot cells, Bresenham | dot bits `[[0x01,0x08],[0x02,0x10],[0x04,0x20],[0x40,0x80]]` from U+2800 |
| `codec.rs` | LEB128, zig-zag, CRC-32 | zigzag `(v << 1) ^ (v >> 63)`; CRC poly `0xEDB88320` reflected, `const fn` table, check value `0xCBF43926` |
| `math.rs` `sqrt` | Newton + exact correction | bit-trick seed, Newton steps, then a `u128` midpoint-squared test for correct rounding; subnormals scaled by 2¹⁰⁸ |
| `rng.rs` | PCG-XSH-RR, Lemire, SplitMix64, value noise | multiplier 6364136223846793005; O'Neill reference value `0xa15c02b7`; quintic fade; fbm |
| `ui/theme.rs` | OKLab (Ottosson 2020), redmean | 256-entry gradient LUT; ANSI distance ((512+r̄)ΔR²>>8) + 4ΔG² + ((767−r̄)ΔB²>>8) against the 6×6×6 cube and the 24-step grey ramp |

Detector configuration (`app/events.rs`). A detector fires when z is strictly greater than the
threshold; it learns from every value, including ones it flags and ones inside the refractory period:

| Detector | Signal | Span | Threshold σ | Floor | Refractory |
|---|---|---:|---:|---:|---:|
| CPU surge | total % | 45 | 3.5 | 4.0 | 20 (critical above 90 %, else warning; names the top-CPU process) |
| Runaway core | each core % | 30 | 4.5 | 9.0 | 25 (only while total < 60 %; warning; names the top-CPU process as "likely") |
| Download burst | ln(1 + rx B/s) | 45 | 4.0 | 0.9 | 15 (info; reported as a multiple of `exp_m1(baseline)`) |
| Thermal rise | hottest °C | 60 | 4.0 | 1.5 | 30 (warning) |
| Memory pressure | used % | | raises at ≥ 90 % (critical) | | clears at ≤ 85 % (info) |

## 9. Measurements

### Benchmarks (Criterion medians, two full runs)

The machine was shared with an unrelated process using up to ~620 % CPU (`uptime` load average
27–73 during the runs), so run-to-run variation is large. The README publishes both runs.

| Benchmark | Work | Run 1 | Run 2 |
|---|---|---:|---:|
| `streaming/ring_push` | 10 000 | 60.6 µs (6.1 ns) | 54.5 µs (5.5 ns) |
| `streaming/sliding_max_600` | 10 000 | 66.4 µs (6.6 ns) | 93.4 µs (9.3 ns) |
| `streaming/welford` | 10 000 | 75.8 µs (7.6 ns) | 130.4 µs (13.0 ns) |
| `streaming/p2_quantile_p99` | 10 000 | 99.8 µs (10.0 ns) | 180.6 µs (18.1 ns) |
| `streaming/spike_detector` | 10 000 | 282.5 µs (28.3 ns) | 589.6 µs (59.0 ns) |
| `fuzzy/score_1000_names/c` | 1 000 | 63.8 µs | 86.8 µs |
| `fuzzy/score_1000_names/chr` | 1 000 | 79.9 µs | 66.8 µs |
| `fuzzy/score_1000_names/gchrnd` | 1 000 | 59.0 µs | 72.2 µs |
| `braille/area_chart_200x20` | 4 000 cells | 62.6 µs (15.7 ns) | 137.7 µs (34.4 ns) |
| `omni_codec/encode_600_frames` | 600 | 1.75 ms (2.92 µs) | 1.50 ms (2.50 µs) |
| `omni_codec/decode_600_frames` | 600 | 2.33 ms (3.88 µs) | 3.24 ms (5.40 µs) |
| `frame/update_sample` | 1 | 5.22 µs | 7.04 µs |
| `frame/view_120x36` | 1 | 0.225 ms | 0.334 ms |
| `frame/view_200x60` | 1 | 0.943 ms | 0.804 ms |

Evidence: `target/criterion/**/new/estimates.json` (run 2), a copy of run 1 kept outside the repo.

### Recording size (`docs/media/tools/capture`, `cargo run --release -- measure <file>`)

| Steady-state frame (frame 0 excluded), framed | Demo, `hour.omni` (33–46 processes, 12 cores, 3 599 frames) | Real Mac, `omni -r` (783–801 processes, mean 790.1, 10 cores, 31 frames) |
|---|---:|---:|
| context-free (fresh encoder per frame) | 1 110.8 B | 20 844.8 B |
| `.omni` delta frame | 355.1 B (3.13×) | 3 420.9 B (6.09×) |
| processes | 231.9 B | 3 230.9 B (4.09 B per process) |
| disks + sensors | 51.0 B | 128.0 B |
| scalars and timestamps | 45.3 B | 38.4 B |
| per-core CPU | 20.9 B | 17.5 B |
| framing (length varint + CRC-32) | 6.0 B | 6.0 B |

* Method: the stream is re-encoded with each section removed; the difference is that section's cost.
* `hour.omni`: 1 279 255 B / 3 600 frames = 355 B including the header.
* At 1 Hz, 3 420.9 B × 3 600 = 12.3 MB ≈ 11.7 MiB per hour.
* Live `collect_us` on the Mac: mean 95.8 ms, p50 96.5 ms, max 155.4 ms per sample.

## 10. Tests and code size

`cargo test --workspace --all-targets -- --list` and `cargo test --workspace --doc`:

| Suite | Tests |
|---|---:|
| `omni-core` unit + property | 48 |
| `omni-collect` unit + property | 21 |
| `omni-tui` unit | 42 |
| `tests/cli.rs` | 4 |
| `tests/replay_equivalence.rs` | 1 |
| `tests/state_machine.rs` | 1 |
| doctests (`omni-core`) | 11 |
| **total** | **128** |

* 18 property tests: core 15 (braille 1, codec 3, fuzzy 2, math 2, quantile 2, ring 1, stats 3,
  window 1), recording 2 (128 cases each), state machine 1.
* 3 fuzz targets: `decode_recording`, `fuzzy_match`, `varint` (`fuzz/fuzz_targets`).
* 14 benchmark functions: core 9, codec 2, frame 3.
* Two proptest regression files are committed: `crates/omni-core/proptest-regressions/math.txt`
  (a `sqrt` input, bits 646742238037476573 ≈ 1.99 × 10⁻²⁶⁵) and
  `crates/omni-tui/tests/state_machine.proptest-regressions` (seed 0, history 4, key `j`).
* State-machine bug: commit `ca268a8` "test(tui): state-machine property test; fix an
  eager-evaluation underflow".

Lines (`python3 loc.py .`, method: a line is test code if it is in `tests/` or at or after a
top-level `#[cfg(test)]`/`#[cfg(all(test` in a source file; a line whose trimmed text starts with
`//` is a comment):

| Part | Files | Code | Comment | Blank | Total |
|---|---:|---:|---:|---:|---:|
| `omni-core` src / tests / bench | 12 / – / 1 | 1 243 / 552 / 87 | 501 / 7 / 3 | 209 / 52 / 7 | 1 953 / 611 / 97 |
| `omni-collect` src / tests / bench / example | 9 / – / 1 / 1 | 1 411 / 342 / 35 / 23 | 336 / 6 / 1 / 6 | 179 / 33 / 4 / 3 | 1 926 / 381 / 40 / 32 |
| `omni-tui` src / tests / bench | 14 / 3 / 1 | 2 961 / 937 / 36 | 456 / 39 / 1 | 275 / 88 / 3 | 3 692 / 1 064 / 40 |
| `fuzz` | 3 | 60 | 5 | 8 | 73 |
| **total** | **45** | **7 687** | **1 361** | **861** | **9 909** |

Per crate: core 2 661, collect 2 379, tui 4 796, fuzz 73.

## 11. CI (`.github/workflows/ci.yml`)

Env `RUSTFLAGS=-D warnings`, `RUSTDOCFLAGS=-D warnings`. Jobs: `lint` (fmt, clippy, doc),
`test` (ubuntu, macos, windows × all targets + doctests), `monkey` (`OMNI_MONKEY_CASES=2000`,
`--profile deep`), `msrv` (1.87 `cargo check`), `no-std` (`thumbv7em-none-eabihf`), `fuzz`
(nightly, 3 targets × 60 s, `-max_len=8192`), `bench` (`--no-run`).

Latest run on `main` (`gh run list`, run 50771616667 at `5add7fa`): every job passes except
**lint**, which fails on the Clippy lint above. Job durations in that run: lint 28 s, ubuntu 28 s,
macos 60 s, windows 98 s, MSRV 17 s, no_std 10 s, state machine 64 s, bench 87 s,
fuzz decode_recording 107 s, fuzz fuzzy_match 128 s, fuzz varint 138 s.

## 12. History (`git log --date=short`)

* 65 commits when first counted; 68 by the end of this work, because the owner commits work in
  progress ("-" messages) on 2026-12-21. The README therefore gives no total and no count for that day.
  The initial commit (LICENSE only) is by `Hwan`; the rest are by `667700996`.
* 2025-12-19: 33 commits, a single-crate prototype `system_monitor_core` (tokio, parking_lot, chrono).
* 2026-01-05: 5 commits; 2026-12-16: 2 commits.
* 2026-12-18: 20 commits, the three-crate rewrite: core `03169ca`, collect `9f79241`, tui `17f4f38`,
  tests and fuzzers `82c78fc`, prototype removed `7a839f6`, first README and CI `7515e09`,
  state-machine test `ca268a8`, `deep` profile `cace3ad`, Miri dropped `282db5d`, real-machine
  recording measured `d8bb3be`.
* 2026-12-21: the lint fix `7879622`, which fixed most lints from a newer Clippy but not
  `needless_range_loop` at `recording.rs:256` (CI run 50771616667 at `5add7fa`, a later commit, still
  fails lint), the Mermaid README `5add7fa`, and the owner's work-in-progress commits.

## 12a. Measurements added during the review rounds

| Claim | Value | How measured |
|---|---|---|
| Clean release build | 17.3 s wall (34.6 s user) | `rm -rf $T; time CARGO_TARGET_DIR=$T cargo build --release --locked --offline` on an Apple M4 (10 cores), load average 4.1 |
| First build from a fresh clone | 20.8 s wall (40.8 s user), 69 crates downloaded | `git clone` of origin (`574c800`), then `CARGO_HOME=<empty> CARGO_TARGET_DIR=<empty> cargo build --release --locked`, Apple M4, load average 3.8; binary 1 554 048 B |
| Later CI runs on main | 50777635556 (`70df724`), 50780132680 (`186a5f5`), 50784294290 (`574c800`): every job succeeded except `fmt · clippy · doc` | `gh run list --branch main`, `gh run view <id> --json jobs` |
| Control channel | `unbounded()` at `sampler.rs:81`; events `bounded(2)` at `sampler.rs:80` | source |
| Synthetic hour | 0.02 s warm (0.36 s first run) | `time target/release/examples/synth h.omni 3600 1`, three runs |
| Demo processes per frame | 36.08 mean over frames 1–3599 | `docs/media/tools/omni_decode.py hour.omni` |
| Demo bytes per process | 6.4 B | 231.9 B processes section ÷ 36.08 |
| Tests | 128 passed, 0 failed | `cargo test --workspace --all-targets --locked` + `--doc` (re-run at the end) |
| Install | `omni 1.0.0`, 1 554 048 B | `cargo install --path crates/omni-tui --root $R --locked` and `cargo install --locked --git https://github.com/667700996/Mk.03-Rust-SystemMonitor omni-tui --root $R` (commit 186a5f50) |
| Screenshots | byte-identical | the seven `--export-svg` commands under "Regenerating the images", compared with `cmp` |
| Interactive tour | exit 0; alternate screen and mouse capture restored | the Quick start keys sent through a pseudo-terminal (160 × 50) |
| Contrast of page text | #707893: 4.38:1 on #ffffff, 4.32:1 on #0d1117 | WCAG relative luminance; the maximum of min(white, dark) over the grey family |

## 13. Problems found in the code (reported, not fixed)

1. CI is red: `clippy::needless_range_loop` at `crates/omni-collect/src/recording.rs:256`
   (indexing `self.ctx.cores` by range) fails `lint` under `-D warnings` with current stable Clippy.
2. `headless::inspect` reads the whole file with `std::fs::read`, although its doc comment and its
   output line say "constant memory". The statistics are streaming; the input buffer is not.
3. `busiest_minute` (a `SlidingMax(60)`) is computed in `inspect` but never printed.
4. `inspect` counts anomalies through an `EventLog` ring of 256, so a recording with more than 256
   events under-reports the total, and the "first 12" listed are then the oldest *retained* events.
5. `render_svg`'s doc comment says "The busiest process is selected"; the code relies on the
   default sort putting it first (true for `--sort cpu`, not for other sorts).
6. A CRC-valid frame whose payload fails a length check (`Reader::len` returns `UnexpectedEof`)
   is reported as `Tail::Truncated`, not `Corrupt`, because `RecordingReader::next_frame` maps every
   `Decode(UnexpectedEof)` to `Truncated` (`recording.rs` `next_frame`).
7. `ReplaySource::open` also reads the whole recording into memory (`replay.rs`), so replay memory
   grows with file size.
8. Outside this repository: the Mk.01 README's CI badge points at the `299-792-458` account.

## 14. Existing docs and self-screenshots

* `docs/screenshot.svg`, `docs/time-travel.svg`, `docs/paper.svg`, made by `omni --demo --export-svg`.
* `tests/cli.rs` checks that the export is deterministic (seed 7, 60 frames, 120x36, `--tree`).
* New for this README (`docs/media/`): 10 screens, `demo.webp`, banner, stat cards, divider,
  18 icons, social preview, generated by `docs/media/tools/`.

## 15. The Mk series (quoted from each repository's README)

| | Repository | One-liner |
|---|---|---|
| Mk.01 | `667700996/Mk.01-SvelteKit-WebStudio` | "A design engineering portfolio in which every interactive piece runs on an engine written for it." |
| Mk.02 | `667700996/Mk.02-React-WebStudio` | "A design-engineering portfolio that proves every claim it makes — in code the site typesets itself." |
| Mk.03 | this repository | "A real-time system observatory for the terminal, with a memory." |

## 16. Questions for the owner

1. Should the README name a person as author (the LICENSE says "Hwan"), or only the GitHub handle?
2. Benchmarks were measured on a loaded machine. Re-run them on an idle machine before publishing,
   or keep both runs as published here?
3. The `lint` job is red until `recording.rs:256` is changed. Fix it (one-line change) before pushing the README, so the CI badge shows passing?
4. Set the GitHub About line, topics and social preview (suggestions in the final report)?
