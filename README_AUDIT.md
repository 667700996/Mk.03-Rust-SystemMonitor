# Audit of the previous README

Target: `README.backup.md` (943 lines, 49 841 bytes; the README of commit `5add7fa`). Line numbers
refer to that file. Verdicts:

* **✓ verified**: re-checked today against code or a fresh run;
* **✎ fix**: wrong, stale or overstated, corrected in the new README;
* **≈ not reproducible**: depends on a machine or a moment that cannot be recreated exactly; the
  measurement environment is given, and the owner decides (README_FACTS §16).

## 1. Numbers

| Line | Claim | Verdict | Evidence / correction |
|---:|---|---|---|
| 19 | badge "tests 128 + 3 fuzzers" | ✓ | 117 `--all-targets` + 11 doctests; `fuzz/fuzz_targets/*.rs` = 3 |
| 16 | MSRV 1.87 | ✓ | `Cargo.toml` `rust-version = "1.87"`; CI job `msrv` |
| 46 | 6.1× smaller "measured on a real 783-process Mac" | ✓ ratio / ✎ wording | 20 844.8 B ÷ 3 420.9 B = 6.09×. That recording has 783–801 processes (mean 790.1, frame 0 = 801), so "783" is its minimum. New text: "~790 processes". |
| 47 | 1.5 ms to lay out and diff a 200×60 frame | ✎ | Today 0.94 ms (run 1) and 0.80 ms (run 2). New text: "under 1 ms". |
| 49 | "1 bug found by the state-machine property test on its very first run" | ✓ bug / ≈ "first run" | Commit `ca268a8` "state-machine property test; fix an eager-evaluation underflow"; the regression seed is in `tests/state_machine.proptest-regressions`. Git cannot show that it was the first run. The new README says "found a real bug" and links to the commit. |
| 52 | "O(1) per sample for every statistic … sliding peak" | ✎ | The sliding window is O(1) **amortised** (monotonic deque). |
| 55 | 1.5 MB stripped release binary | ✓ | 1 554 048 B |
| 109 | interval 100 ms to 60 s, default 1000 | ✓ | `cli.rs` `range(100..=60_000)` |
| 113 | history default 600 | ✓ | the range 16..=100 000 is missing; added |
| 117 | `--frames 150`, `--rewind 0`, `--size 164x50` | ✓ | `cli.rs` |
| 126 | ring of the last N samples, default 600 | ✓ | |
| 130 | ~4 B per process, ~350 B a demo frame, 3.4 KiB for 783 processes, 12 MiB an hour | ✓ / ✎ | 4.09 B; 355.1 B; 3 420.9 B = 3.34 KiB; 11.7 MiB per hour. "783" as at line 46. |
| 134 | reflows down to 60×16 | ✓ | `ui/mod.rs` `MIN_SIZE` |
| 142 | time-travel shot is `--rewind 25 --theme aurora` | ✎ incomplete | It reproduces byte for byte only with `--frames 220 --rewind 25 --theme aurora --tree`. |
| 144 | paper shot is `--theme paper --size 120x36` | ✓ | byte-identical |
| 3 | hero screenshot (alt says "a process tree") | ✓ | reproduces with `--demo --frames 192 --tree` |
| 256–258 | "when nothing happens, omni uses no CPU at all" | ✎ overstated | The loop wakes on a 500 ms ticker (`runtime.rs`), and the sampler wakes each interval. New text: "sleeps in one `select!`". |
| 459–461 | z = (x − μ)/max(σ, floor) | ✓ | `anomaly.rs` |
| 490–494 | detector table (span, threshold, floor, refractory, 90/85 hysteresis) | ✓ | `app/events.rs` |
| 497 | `synth -- hour.omni 3600 1` | ✓ | prints `3600 frames, 1279255 bytes (355 B/frame)` |
| 499–511 | timeline "minutes 0 to 6" | ✓ data / ✎ completeness | Matches `--inspect`, but leaves out the `+5m48s` download burst, which is within minute 6. |
| 566–571 | xychart 20 838 vs 3 415 B | ✎ | Fresh: 20 844.8 vs 3 420.9 B, framed. The old figures mixed framed and unframed sizes. |
| 586 | context-free 1 105 B / 20 838 B | ✎ | 1 110.8 / 20 844.8 B |
| 587 | delta frame 349 B (3.2×) / 3 415 B (6.1×) | ✎ / ✓ | 355.1 B (3.13×) / 3 420.9 B (6.09×) |
| 588–591 | processes 232 / 3 231, devices 51 / 128, scalars 45 / 38, per-core 21 / 18 | ✓ | 231.9 / 3 230.9; 51.0 / 128.0; 45.3 / 38.4; 20.9 / 17.5 |
| 592 | framing 5 B | ✎ | 6 B: frames of 128–16 383 bytes need a 2-byte length varint, plus 4 for the CRC (`codec::uvarint_len`). |
| 599 | "every addition is `checked_`" | ✎ overstated | Additions of decoded values are checked (`recording.rs` `checked_u32`, `pid.checked_add`); constant offsets such as `MAGIC.len() + 1` are not. New text: "every decoded delta is added with `checked_`". |
| 622–623 | `--inspect` runs "in constant memory, whatever the file's length" | ✎ | `headless::inspect` reads the whole file (`std::fs::read`). Its statistics are streaming, the input is not (README_FACTS §13). |
| 626–655 | `omni --inspect hour.omni` output | ✓ | byte-identical to a fresh run |
| 128 | "a pinned core reports the process consistent with it" | ✎ overstated | `events.rs` names the machine's top-CPU process as "likely", without checking it runs on that core |
| 690–691 | OKLab means "a blue-to-cyan ramp doesn't pass through mud" | ✎ | The test `oklab_midpoint_is_not_muddy` checks blue ↔ yellow (OKLab midpoint L 0.71 vs sRGB grey L 0.60). For the themes' blue-to-cyan ramps the two interpolations differ by ≤ 0.005 in L. New text uses the blue ↔ yellow case. |
| 716 | P² within 2 % of exact tail quantiles | ✓ | `quantile.rs` test asserts `< 0.02` |
| 718 | fuzzy matching allocates nothing after warm-up | ✓ | `fuzzy.rs` reuses `clear()`ed scratch vectors |
| 729–757 | benchmark table | ≈ / ✎ | Same machine, today, under unrelated load (load average 27–73). Every figure differs, some by 2–6×: ring 5.2 → 5.5–6.1 ns, SlidingMax 8.8 → 6.6–9.3, Welford 12.5 → 7.6–13.0, P² 61 → 10–18, spike 97 → 28–59, fuzzy "gchrnd" 116 → 59–72 ns, Braille 44 → 16–34 ns/cell, encode 2.5 → 2.5–2.9 µs, decode 3.5 → 3.9–5.4 µs, update 10 → 5.2–7.0 µs, view 0.69 → 0.23–0.33 ms and 1.51 → 0.80–0.94 ms. The new README publishes both of today's runs and names the environment. |
| 759 | "about 1.5 ms of CPU per second" | ✎ | ≈ 0.8–0.95 ms for a 200×60 frame plus 5–7 µs for the reducer |
| 760–761 | a sysinfo refresh of 783 processes takes ~96 ms | ✓ | `collect_us` mean 95.8 ms in that recording (783–801 processes) |
| 774 | 111 unit and property, 11 doctests, 6 integration | ✓ | 48 + 21 + 42, 11, 4 + 1 + 1 |
| 778 | `OMNI_MONKEY_CASES=1000` | ✓ | valid; CI uses 2 000 |
| 808–811 | pie: 48 / 42 / 21 / 11 / 6 | ✓ | |
| 861 | "monkey: 2 000 random sessions" | ✓ | `ci.yml` |
| 869 | fuzz 60 s each | ✓ | `-max_total_time=60` |
| 908–911 | LoC pie: tui 4 801, core 2 661, collect 2 379, fuzz 73 | ✎ tui | omni-tui is now 4 796 (the lint fix `7879622` removed 5 lines) |

## 2. Links and images

| Line | Target | Owner / existence | Verdict |
|---:|---|---|---|
| 3 | `docs/screenshot.svg` | exists | ✓ |
| 14 | `github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml` (badge and link) | 667700996, the workflow file exists | ✓ link; the badge currently shows **failing** (README_FACTS §11) |
| 15–21 | shields.io static badges | no repository URL | ✓ (static, truthful) |
| 25–33, 434 | `#-quick-start`, `#-a-tour`, `#-architecture`, `#-time-travel`, `#-anomaly-detection`, `#-the-omni-session-format`, `#-rendering`, `#-performance`, `#-correctness` | GitHub slug rules (emoji removed, leading `-` kept) | ✓ all 10 resolve (checked with a github-slugger re-implementation) |
| 138 | `docs/time-travel.svg` | exists | ✓ |
| 139 | `docs/paper.svg` | exists | ✓ |
| 939 | `LICENSE` | exists | ✓ |

No link points to another account or an old repository name. Gaps: no source-file links, so no
claim links to its evidence.

## 3. Commands

| Line | Command | Verdict |
|---:|---|---|
| 97 | `cargo install --path crates/omni-tui` | ✓ (run into a scratch `--root`, see the final report) |
| 97 | `cargo run --release` | ✓ (`default-members = ["crates/omni-tui"]`) |
| 99–104 | `omni`, `--demo`, `-r`, `--replay … --speed 4`, `--inspect`, `--export-svg` | ✓ |
| 497 | `cargo run -p omni-collect --example synth -- hour.omni 3600 1` | ✓ |
| 732 | `cargo bench -p omni-core --bench core -p omni-collect --bench codec -p omni-tui --bench frame` | ✓ |
| 775 | `cargo test --workspace` | ✓ |
| 778 | `OMNI_MONKEY_CASES=1000 cargo test --profile deep -p omni-tui --test state_machine` | ✓ |
| 781 | `cd fuzz && cargo +nightly fuzz run decode_recording` | ✓, but the prerequisites (`rustup toolchain install nightly`, `cargo install cargo-fuzz`) are missing |

## 4. Diagrams

22 Mermaid blocks of 10 types: flowchart ×8 (lines 154, 463, 520, 544, 603, 665, 839, 857),
stateDiagram-v2 ×3 (281, 420, 438), pie ×3 (574, 803, 905), xychart-beta ×2 (565, 735), and one
each of mindmap (59), sequenceDiagram (215), erDiagram (304), classDiagram (374), timeline (499)
and quadrantChart (784).

| Issue | Lines | Verdict |
|---|---|---|
| The same data shown three times: an xychart, a pie and a table of the Mac frame's bytes | 565, 574, 584 | ✎ duplication: keep one chart plus the table |
| A benchmark xychart repeats the table under it | 735, 744 | ✎ duplication |
| The test pie repeats the counts in the comment at line 774 | 803, 774 | minor |
| Every diagram uses dark "tiles" (dark fills on any page background) | all | readable on both backgrounds, but on GitHub's light theme every diagram is a dark slab. The new README uses a palette that works on both. |
| Beta syntax (`xychart-beta`) | 565, 735 | the old README did not say whether GitHub renders it; the new one ships SVG fallbacks |
| Data errors inside diagrams | 566–571, 908–911 | ✎ as in §1 |
| Render check (mermaid-cli 12.4.1, white and `#0d1117` backgrounds) | all | see §7 |

## 5. Outdated information

* The LoC pie (lint fix `7879622`), the benchmark figures and the 1.5 ms claims (§1).
* The CI badge was green when it was written and is red now (Clippy lint, §1 line 14).

## 6. Missing

* Installation per OS and prerequisites (Rust 1.87+ via rustup; a C toolchain is not needed).
* A table of contents, "back to top" links, a light-mode hero, an animated demo, a gallery of all
  four themes and of the tree, search, help, compact and 256-colour views.
* The complete `.omni` byte layout: the old README never lists the header fields, the frame field
  order, the tag byte or the `Tail` outcomes.
* Full key reference (`F1`, `Ctrl-C`, `x X K Delete`, `+ =` and `- _`, search and confirm keys,
  mouse wheel steps), environment variables, `--size` and `--history` ranges.
* Development workflow (the exact CI commands to run locally), fuzzing prerequisites.
* FAQ and troubleshooting, glossary, design decisions, accessibility notes, history, roadmap
  (only from things the code or docs already mention), the Mk series, social preview.
* Math notation for the algorithms (the old README describes them in words only).
* Links from claims to their source and tests.

## 7. Render results of the old diagrams

mermaid-cli 12.4.1 (Chrome headless), each block on white and on `#0d1117`: **22 of 22 render with
0 errors** on both backgrounds (44 renders). mermaid-cli renders the beta types (xychart-beta), but
that does not prove GitHub's bundled Mermaid version does.
