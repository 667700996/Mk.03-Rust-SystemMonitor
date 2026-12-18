<div align="center">

# omni

**A real-time system observatory for the terminal — with a memory.**

`omni` watches your machine at up to 10 Hz, remembers the last ten minutes in
constant memory, notices when something unusual happens and tells you *who did it*,
lets you pause and scrub back through time while sampling continues, and can record the
whole session to a checksummed, delta-compressed file that replays bit-for-bit.

[![CI](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml/badge.svg)](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml)
![MSRV 1.87](https://img.shields.io/badge/MSRV-1.87-informational)
![no_std core](https://img.shields.io/badge/omni--core-no__std-blueviolet)
![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success)
![License MIT](https://img.shields.io/badge/license-MIT-blue)

<img src="docs/screenshot.svg" alt="omni during a compile storm: CPU chart with anomaly markers, per-core heatmap, memory, network, storage and sensors, a process tree with per-process CPU trends, an inspector and an event journal" width="100%">

<sub>Not a mock-up: this image is <code>omni --demo --frames 192 --tree --export-svg docs/screenshot.svg</code>,
rendered by the same <code>view</code> function the terminal uses, from a deterministic synthetic workstation.</sub>

</div>

---

## Contents

- [Quick start](#quick-start)
- [What it does](#what-it-does)
- [Architecture](#architecture)
- [The algorithms](#the-algorithms)
- [The `.omni` session format](#the-omni-session-format)
- [Rendering](#rendering)
- [Correctness](#correctness)
- [Performance](#performance)
- [Key bindings](#key-bindings)
- [Project layout](#project-layout)

## Quick start

```sh
cargo install --path crates/omni-tui     # or: cargo run --release

omni                                     # observe this machine
omni --demo                              # a deterministic synthetic workstation (no host access needed)
omni -r today.omni                       # observe and record
omni --replay today.omni --speed 4       # play it back at 4×
omni --inspect today.omni                # summarise a recording without a terminal
omni --demo --export-svg shot.svg        # render one frame to SVG
```

`omni` runs on Linux, macOS and Windows; its algorithm crate also builds for bare-metal
Cortex-M (`thumbv7em-none-eabihf`).

## What it does

| | |
|---|---|
| **Remembers** | Every chart is backed by a ring of the last *N* samples (`--history`, default 600) with running mean, σ, p95 (P²), sliding-window peak and EWMA, all O(1) per sample. |
| **Notices** | Per-metric anomaly detectors (adaptive z-score with warm-up, noise floor and refractory period; log-space for network; hysteresis for memory; per-core runaway detection) write to an event journal and drop markers on the CPU chart. |
| **Explains** | Each event names a likely culprit: a CPU surge reports the process that contributed most, a pinned core reports the process consistent with it. |
| **Travels in time** | `space` freezes the *view*, not the sampler. Step with `←`/`→`, jump with `Home`, or click any chart to seek. Every panel, including the process table and inspector, shows the moment under the cursor; events after it are dimmed and marked `+`. |
| **Records** | `-r file.omni` streams about 4.4 bytes per running process per sample: 355 B a frame for the 46-process demo machine (1.2 MiB an hour), 3.4 KiB for a real 783-process macOS laptop (12 MiB an hour at 1 Hz). Every frame is checksummed, and a recording survives a crash. |
| **Replays** | `--replay` feeds the file back through the same pipeline; the integration tests prove the replayed session's statistics, anomalies and rendered frames are identical to the original. |
| **Finds** | `/` filters processes with an fzy-style optimal fuzzy matcher, highlighting the matched characters; in tree view, ancestors of matches stay visible. |
| **Acts, safely** | `x` sends SIGTERM/SIGKILL to the selected process (Windows: terminate). Identity is `(pid, start time)`: if the PID is reused between selection and confirmation, the signal is refused rather than delivered to a stranger. Signals are refused in demo and replay mode and while time-travelling. |
| **Degrades** | Truecolor, or the xterm-256 palette (auto-detected; Apple Terminal is handled). Layouts reflow from 200+ columns down to 60×16, dropping whole words, never half of one. |

<img src="docs/time-travel.svg" alt="Time travel: the view is paused 25 seconds in the past during a compile storm, with a cursor line on every chart and future events dimmed" width="100%">

<sub><code>--rewind 25 --theme aurora</code>: paused 25 s in the past. The cursor runs through every chart; the
cores heatmap, process table and inspector all show that moment.</sub>

## Architecture

```mermaid
flowchart LR
    subgraph collect["omni-collect"]
        direction TB
        live["LiveSource<br/><sub>sysinfo</sub>"]
        synth["SyntheticSource<br/><sub>PCG32 + fBm noise</sub>"]
        replay["ReplaySource<br/><sub>.omni decoder</sub>"]
        sampler(["Sampler thread<br/><sub>deadline pacing</sub>"])
        rec[("RecordingWriter<br/><sub>.omni encoder</sub>")]
        live & synth & replay -- "dyn Source" --> sampler
        sampler --> rec
    end

    subgraph tui["omni-tui"]
        direction TB
        input(["Input thread<br/><sub>crossterm</sub>"])
        evloop{{"Event loop<br/><sub>select! · batch drain</sub>"}}
        update["model.update(msg)<br/><sub>pure reducer</sub>"]
        view["view(model)<br/><sub>pure render</sub>"]
        effects["Effects<br/><sub>signal · interval · quit</sub>"]
        input --> evloop --> update --> view
        update --> effects
    end

    core["omni-core<br/><sub>#![no_std] · forbid(unsafe)</sub><br/>Ring · Welford · P² · SlidingMax<br/>SpikeDetector · FuzzyMatcher<br/>BrailleCanvas · varint · CRC-32"]

    sampler -- "bounded channel<br/>SamplerEvent" --> evloop
    effects -- "Control" --> sampler
    core -.-> collect & tui
```

**Three crates, three responsibilities.**

- **`omni-core`** is the algorithmic heart: `#![no_std]`, `forbid(unsafe_code)`, no dependencies.
  Every type is a streaming algorithm with O(1) amortised update and bounded memory, so every
  piece can be property-tested in isolation, benchmarked, and dropped onto a microcontroller.
- **`omni-collect`** turns the world into `Snapshot`s. A `Source` trait has three implementations
  (live, synthetic, replay); the `Sampler` runs one on its own thread, paces it against absolute
  deadlines (so sampling never drifts), tees snapshots into an optional recorder and hands them to
  the UI over a bounded channel. Values are quantised *at the source*, which is what makes the
  recording format exactly lossless.
- **`omni-tui`** is The Elm Architecture in Rust. `Model::update(Msg) -> Option<Effect>` is a
  pure reducer: no I/O, no clock, no terminal, so every interaction (confirm-kill surviving a
  re-sort, time travel while data keeps arriving, an evicted cursor clamping to the oldest sample)
  is an ordinary unit test. `view(&Model)` is a pure function of the model, which is why the same
  code renders to a terminal, to a test buffer, and to the SVGs on this page.

**The event loop** blocks in a single `crossbeam::select!` over input, sampler and a slow ticker:
when nothing happens, `omni` uses no CPU at all. When things *do* happen, it drains every pending
message (up to a batch limit) before drawing once, so a burst of mouse-move events or a 1000×
replay costs one frame, not hundreds. Frame time is measured and shown in the header (`frame`,
`p99`), estimated with the same P² algorithm the charts use.

**Terminal state is RAII.** A `TerminalGuard` enters raw mode, the alternate screen and mouse
capture, and restores all three on drop *and* from a chained panic hook, so a panic prints a
readable backtrace on a sane terminal instead of garbage on a raw one.

## The algorithms

All of these live in `omni-core` and are documented at the module level with references.

| | Algorithm | Why this one |
|---|---|---|
| `Ring<T>` | Fixed-capacity circular buffer addressed by **lifetime sequence numbers** | A time-travel cursor is a sequence number, so it stays valid while new samples arrive and old ones are evicted; exact-size, double-ended iteration. |
| `SlidingMax` / `SlidingMin` | **Monotonic deque**, direction chosen by a const generic | Window peaks in amortised O(1) instead of O(window) per sample. |
| `Welford` | **Welford's online moments** + **Chan et al.'s parallel merge** | Numerically stable mean/variance in one pass; merge lets per-core statistics roll up. |
| `Ewma`, `EwmStats` | Exponentially weighted mean and **variance (West, 1979)** | Baselines that adapt to a machine's changing "normal". |
| `P2Quantile` | **P² (Jain & Chlamtac, 1985)** | p95/p99 with five markers and no stored samples; within 2 % of the exact tail quantiles of skewed test data. |
| `SpikeDetector` | EWMA z-score, scored **before** folding in, with warm-up, noise floor and refractory period | A spike can't mask itself, an idle machine doesn't cry "40σ" at a 0.3 % blip, and one sustained burst is one event. |
| `FuzzyMatcher` | **fzy's optimal DP** over two score matrices with backtracking | The best alignment, not the first; returns match positions for highlighting; reuses its scratch, so filtering allocates nothing after warm-up. |
| `BrailleCanvas` | 2×4 sub-cell rasteriser, **Bresenham** lines, column fills | 8× the vertical resolution of character cells for chart crests. |
| `codec` | **LEB128** varints, **zig-zag** signed coding, **CRC-32** (IEEE) with the table built in a `const fn` | Compact, self-delimiting, checksummed frames; the CRC table costs nothing at runtime. |
| `math::sqrt` | Newton–Raphson **plus an exact u128 midpoint test** | `core` has no `sqrt`. This one is *correctly rounded*: a property test checks it against `std` bit-for-bit. |
| `Pcg32`, `fbm` | **PCG-XSH-RR** and fractal value noise | A synthetic workstation that's deterministic per seed but looks organic: diurnal load, compile storms, download bursts, process churn. |
| `fmt` | Allocation-free `Display` for bytes, rates, durations, clocks | Formatting in the render loop shouldn't allocate. |

## The `.omni` session format

```text
┌──────────┬─────┬──────────────────────────┬────────────────────────────┬─────┐
│ magic(8) │ ver │ len │ header │ crc32(4)  │ len │ frame │ crc32(4)    │ ... │
└──────────┴─────┴──────────────────────────┴────────────────────────────┴─────┘
  "OMNI\x89REC"     varint                    varint            little-endian
```

- **Stateful deltas.** Every frame is encoded against the previous one: scalars as zig-zag varints
  of their change, per-core CPU as the change of a 0.01 %-resolution integer, processes as PID gaps
  in sorted order. A process seen in the previous frame costs a tag byte and two deltas, typically
  4 bytes instead of ~50.
- **In-band string interning.** Process names, mount points and sensor labels are spelled out once
  per recording and referenced by id afterwards.
- **Exactly lossless.** Because the model is quantised at the source, `decode(encode(s)) == s` bit
  for bit. Property tests check this on arbitrary snapshots; the end-to-end test checks it across a
  real file written by the real sampler thread.
- **Defensive.** The `0x89` byte (borrowed from PNG) catches 7-bit-stripping transports, per-frame
  CRC-32 catches corruption, every length is bounds-checked and every addition `checked_`, and a
  file cut short by a crash is recovered up to its last intact frame. `omni --inspect` reports
  exactly where and how a damaged file ends. Three libFuzzer targets hammer the decoder, the varint
  codec and the fuzzy matcher.

```text
$ omni --inspect hour.omni
  host       omni-demo · Linux 6.12 (synthetic) · Synthetic Workstation 12-Core @ 4.6 GHz ×12
  frames     3600 over 59m 59s (peak 46 processes)
  size       1.2 MiB (355 B per frame)
  integrity  clean

  metric             mean          p50          p95          p99          max
  cpu               30.1%        11.3%        93.2%        94.0%        96.6%
  memory            49.6%        46.5%        68.7%        70.7%        72.3%
  net ↓         3.2 MiB/s   20.1 KiB/s   30.1 MiB/s   54.4 MiB/s   67.9 MiB/s
  net ↑       262.2 KiB/s    7.2 KiB/s    1.6 MiB/s    2.1 MiB/s    2.2 MiB/s
  temp             52.6°C       45.1°C       79.0°C       80.3°C       80.8°C

  quantiles: P² streaming estimates · moments: Welford · constant memory

  101 anomalies (64 warnings or worse)
    +57s      Download burst 11.8 MiB/s              628× baseline of 19.2 KiB/s
    +1m 46s   CPU surge 92% (+4.0σ)                  top: rust-analyzer (158%) · baseline 18%
    +5m 29s   Core 8 pinned at 100%                  likely rustc (pid 20321, 100%)
    …
```

The inspector streams: it decodes, summarises and runs the anomaly detectors frame by frame in
constant memory, whatever the file's length.

## Rendering

No chart widgets from a library: every panel is drawn cell by cell into ratatui's buffer.

- **Area charts** combine a solid body, shaded bottom-up through a gradient, with a
  Braille crest that carries 4× the vertical resolution of the cell grid.
- **Gradients are interpolated in OKLab** (Ottosson, 2020), a perceptually uniform space, so a
  cyan→magenta ramp doesn't pass through mud. Each is baked into a 256-entry LUT once; per-cell
  lookup is an index.
- **The per-core heatmap** packs up to two cores per character row using `▀` with independent
  foreground/background colours; with more cores than pixel rows, neighbours merge by their
  *maximum*, so a single pegged core is never averaged away.
- **256-colour fallback** is a single post-pass over the finished buffer that maps every RGB to the
  nearest xterm-256 colour under a redmean-weighted distance. Widgets never know.
- **SVG export** walks the same buffer, merges runs of identical style into `<text>` spans, and
  turns block elements (`█ ▀ ▄ ▐ ▁…▇ ▏…▉`) into exact `<rect>`s so fills tile without seams.

<img src="docs/paper.svg" alt="The paper theme at 120×36" width="72%">

<sub>The <code>paper</code> theme at 120×36: the inspector stays, the per-core labels go, the header drops the CPU brand
and keeps the OS name.</sub>

## Correctness

```text
cargo test --workspace         # 111 unit + property tests, 11 doctests, 6 integration tests
OMNI_MONKEY_CASES=1000 cargo test --profile deep -p omni-tui --test state_machine   # optimised + overflow checks
cargo +nightly fuzz run decode_recording   # (in fuzz/) or fuzzy_match, varint
```

- **Property tests** (proptest) pit each algorithm against a naive oracle or an invariant: ring vs.
  a bounded `VecDeque`, sliding max vs. a brute-force window scan, Welford vs. two-pass variance,
  Chan's merge vs. concatenation, P² markers stay ordered and within the extremes, fuzzy match
  positions spell the needle, Bresenham lines are connected, `sqrt` vs. `std` *bit-exactly*,
  varints round-trip, and whole sessions of arbitrary snapshots encode and decode losslessly.
- **The reducer is tested like a state machine**: selection survives re-sorting and filtering by
  process identity, a kill confirmation targets the identity it was opened for, time travel pins a
  moment while samples keep arriving and clamps when that moment is evicted.
- **End-to-end equivalence** (`crates/omni-tui/tests/replay_equivalence.rs`): run the real sampler
  thread with a real recorder into a real file; replay the file through the real replay source and
  a second sampler; require identical snapshots, identical statistics, identical anomalies and an
  identical rendered frame.
- **The reducer under random abuse** (`crates/omni-tui/tests/state_machine.rs`): proptest drives
  the model with long random interleavings of keystrokes, clicks and scrolls (routed through the
  real hit map of the last rendered frame), samples, ticks, source exhaustion and terminal resizes,
  renders after every step, and checks the invariants: the cursor never dangles, the selected row
  *is* the selected process, a synthetic machine can never be signalled, nothing but `q` quits. On
  its first run it found a real bug: `bool::then_some` evaluates its argument eagerly, so
  `rows.len() - 1` underflowed whenever the table was empty, which meant a search with no matches
  crashed debug builds (release builds wrapped silently). It is now a named regression test.
- **CLI tests** run the built binary: SVG export is deterministic byte for byte, `--inspect`
  detects a torn file and reports the last good frame, bad input fails with a message.
- **Fuzzing**: the decoder must never panic, hang or over-allocate on arbitrary bytes (half of all
  inputs get a valid signature so the fuzzer reaches frame decoding); the fuzzy matcher must agree
  with a naive oracle and return strictly increasing, correctly folded match positions.
- **CI** runs fmt, clippy (pedantic, `-D warnings`), rustdoc (`-D warnings`), tests on Linux,
  macOS and Windows, an MSRV check, a bare-metal `no_std` build, 2 000 random sessions of the
  state-machine test under the `deep` profile, and a timed run of every fuzz target. (No Miri: every workspace
  crate forbids `unsafe`, so there is no undefined behaviour for it to find.)

## Performance

Criterion medians on an Apple M4 laptop, rustc 1.87, release profile. Reproduce with
`cargo bench -p omni-core --bench core -p omni-collect --bench codec -p omni-tui --bench frame`.

| Benchmark | Work | Median | Per item |
|---|---|---:|---:|
| `Ring::push` (cap 600) | 10 000 samples | 52 µs | 5.2 ns |
| `SlidingMax` (window 600) | 10 000 samples | 88 µs | 8.8 ns |
| `Welford::push` | 10 000 samples | 125 µs | 12.5 ns |
| `P2Quantile` (p99) | 10 000 samples | 606 µs | 61 ns |
| `SpikeDetector::observe` | 10 000 samples | 974 µs | 97 ns |
| `FuzzyMatcher::score`, `"gchrnd"` | 1 000 process names | 116 µs | 116 ns |
| `BrailleCanvas` area chart | 200×20 cells | 176 µs | 44 ns / cell |
| `.omni` encode | 600 frames, 46 processes | 1.50 ms | 2.5 µs / frame |
| `.omni` decode + CRC check | 600 frames | 2.09 ms | 3.5 µs / frame |
| `Model::update(Sample)` | 1 snapshot into 600-sample history | 10 µs | |
| full `view` + buffer diff, 120×36 | 1 frame | 0.69 ms | |
| full `view` + buffer diff, 200×60 | 1 frame | 1.51 ms | |

At the default 1 Hz, the reducer and a full 200×60 frame together cost about 1.5 ms of CPU per
second. The sampler's cost is dominated by the OS calls `sysinfo` makes, which the storage panel reports as
`collect`. When live, the header shows `omni`'s own CPU, memory and frame-time p99 at all times,
so you don't have to take this table's word for it. (Headless SVG renders have no terminal to time, so
they leave the frame time out rather than invent one.)

The release profile builds with fat LTO, one codegen unit, and stripped symbols.

## Key bindings

| Processes | | Time travel | | View | |
|---|---|---|---|---|---|
| `↑ ↓` `j k` | select | `space` | pause / resume | `+ -` | sampling interval |
| `PgUp PgDn` | page | `← →` `h l` | step one sample | `T` | next theme |
| `g G` | top / bottom | `⇧← ⇧→` `H L` | step ten samples | `?` | help |
| `/` | fuzzy search | `Home End` | oldest / live | `q` | quit |
| `s` · `c m p n` | sort cycle · cpu/mem/pid/name | click | seek on any chart | | |
| `t` | process tree | | | | |
| `x` | signal (TERM / KILL) | | | | |

The mouse works too: click a process to select it, scroll the table, click a chart to seek.

## Project layout

```text
crates/
├── omni-core/          #![no_std] streaming algorithms (no dependencies)
│   ├── src/            ring · window · stats · quantile · anomaly · fuzzy · braille · codec · rng · fmt · math
│   └── benches/
├── omni-collect/       sources, sampler thread, .omni codec, process signals
│   ├── src/            model · source · live · synthetic · replay · recording · sampler · signal
│   ├── examples/synth.rs   write a synthetic session without a terminal
│   └── benches/
└── omni-tui/           the `omni` binary
    ├── src/app/        Model · Msg · Effect · history · process view · event journal
    ├── src/ui/         view · widgets · OKLab themes · SVG export
    ├── src/            cli · runtime · terminal guard · headless (svg, inspect)
    ├── tests/          replay equivalence · CLI
    └── benches/
fuzz/                   libFuzzer targets: decode_recording · fuzzy_match · varint
```

## License

MIT, see [LICENSE](LICENSE).
