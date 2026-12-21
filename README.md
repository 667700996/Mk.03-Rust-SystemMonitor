<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/banner-dark.svg">
  <img src="docs/media/banner-light.svg" width="100%" alt="omni: a real-time system observatory for the terminal, with a memory. The wordmark sits beside a Braille-style area chart of the demo machine's CPU history with anomaly markers, per-core heat rows and a time-travel cursor.">
</picture>

# omni

**A real-time system observatory for the terminal, with a memory.**

<sub>It watches your machine, remembers what it saw, notices what was unusual, names who did it,<br>and lets you rewind the whole screen while it keeps watching.</sub>

<br>

[![CI](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml)
[![Tests: 128](https://img.shields.io/badge/tests-128-16A34A)](#-quality-and-correctness)
[![Property tests: 18](https://img.shields.io/badge/property_tests-18-8B5CF6)](#property-tests-and-their-oracles)
[![libFuzzer targets: 3](https://img.shields.io/badge/libFuzzer_targets-3-EA580C)](#fuzzing)
[![unsafe: forbidden](https://img.shields.io/badge/unsafe-forbidden-16A34A)](Cargo.toml)
<br>
[![Rust 2024 edition](https://img.shields.io/badge/Rust-2024_edition-E43717?logo=rust&logoColor=white)](Cargo.toml)
[![MSRV 1.87](https://img.shields.io/badge/MSRV-1.87-3B82F6)](Cargo.toml)
[![omni-core: no_std, 0 dependencies](https://img.shields.io/badge/omni--core-no__std%20%C2%B7%200%20deps-8B5CF6)](crates/omni-core/Cargo.toml)
[![CI on Linux, macOS and Windows](https://img.shields.io/badge/CI-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-0891B2)](.github/workflows/ci.yml)
<br>
[![License: MIT](https://img.shields.io/badge/license-MIT-D97706)](LICENSE)
[![9.9k lines of Rust](https://img.shields.io/badge/Rust-9.9k_lines-737B96)](#-codebase)
[![Release binary: 1.5 MB](https://img.shields.io/badge/release_binary-1.5_MB-737B96)](#-performance)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/stats-dark.svg">
  <img src="docs/media/stats-light.svg" width="100%" alt="Eight measured numbers: 6.1 times smaller recordings than context-free encoding on a ~790-process Mac; 4.1 bytes per process per frame; under 1 ms to lay out and diff a full 200 by 60 frame; a 1.5 MB stripped release binary; 128 tests; 3 libFuzzer targets; 0 lines of unsafe Rust; 0 dependencies in the no_std algorithm crate.">
</picture>

**[Quick start](#-quick-start)** ·
**[Gallery](#-gallery)** ·
**[Architecture](#-architecture)** ·
**[Deep dives](#-deep-dives)** ·
**[`.omni` format](#-the-omni-session-format)** ·
**[Keys](#keyboard-and-mouse)** ·
**[Performance](#-performance)** ·
**[Quality](#-quality-and-correctness)** ·
**[FAQ](#-faq-and-troubleshooting)**

</div>

<br>

**omni** is a terminal system monitor that remembers. It keeps the last ten minutes of every metric
(600 samples at the default 1 Hz), flags unusual moments and names the process behind them, and lets
you rewind every panel while sampling carries on. It is for people who watch builds and servers from
a terminal and want to see what *just* happened, not only what is happening, and sessions record to a
compact, exactly lossless file that replays through the same code.

> [!NOTE]
> Every image on this page is real output. The screenshots and the demo below are rendered by the
> same `view` function that draws the terminal, from a deterministic synthetic workstation
> (`omni --demo`, seed 42). The commands that produce each one are under [Gallery](#-gallery) and
> [Regenerating the images](#regenerating-the-images).

<div align="center">

<img src="docs/media/demo.webp" width="100%" alt="An animated tour of omni --demo: live charts scroll; the view pauses and steps back through a compile storm one sample and then ten samples at a time, with a cursor line through every chart; a fuzzy search for rust narrows the process table to rust-analyzer; the view returns to live and cycles through the nebula, aurora, ember and paper themes; finally the process tree view.">

<sub>63 frames rendered from the real model and view (<a href="docs/media/tools/capture/src/main.rs">docs/media/tools/capture</a>): live → <kbd>space</kbd> pause → <kbd>←</kbd> ×16 → <kbd>H</kbd> ×3 → <kbd>/</kbd> rust → <kbd>End</kbd> → <kbd>T</kbd> ×4 → <kbd>t</kbd>. 33 seconds, 3.1 MB.</sub>

</div>

## Contents

<table>
<tr>
<td valign="top" width="33%">

### Start

- [At a glance](#-at-a-glance)
- [Why omni](#-why-omni)
- [Quick start](#-quick-start)
- [Installation](#-installation)
- [Usage, from first run to forensics](#-usage-from-first-run-to-forensics)
- [Gallery](#-gallery)

</td>
<td valign="top" width="33%">

### Understand

- [Architecture](#-architecture)
- [Deep dives](#-deep-dives) (14)
- [The `.omni` session format](#-the-omni-session-format)
- [Reference](#-reference)
- [Performance](#-performance)
- [Quality and correctness](#-quality-and-correctness)

</td>
<td valign="top" width="33%">

### Context

- [Accessibility](#-accessibility)
- [Design decisions](#-design-decisions)
- [Lineage](#-lineage)
- [Codebase](#-codebase) · [Development](#-development)
- [History](#-history) · [Known limitations and roadmap](#-known-limitations-and-roadmap)
- [FAQ](#-faq-and-troubleshooting) · [Glossary](#-glossary) · [The Mk series](#-the-mk-series)

</td>
</tr>
</table>

## ◆ At a glance

Seven verbs describe everything omni does; the map below is the whole feature set.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","cScale0":"#1E3A8A","cScaleLabel0":"#E0FBFF","cScalePeer0":"#8B93B0","cScale1":"#3B0F6B","cScaleLabel1":"#F5EEFF","cScalePeer1":"#8B93B0","cScale2":"#064E3B","cScaleLabel2":"#ECFDF5","cScalePeer2":"#8B93B0","cScale3":"#7C2D12","cScaleLabel3":"#FFF1E6","cScalePeer3":"#8B93B0","cScale4":"#4A0F1D","cScaleLabel4":"#FFE4EA","cScalePeer4":"#8B93B0","cScale5":"#0E3A4A","cScaleLabel5":"#E0FBFF","cScalePeer5":"#8B93B0","cScale6":"#262E52","cScaleLabel6":"#E4E9F5","cScalePeer6":"#8B93B0","cScale7":"#3B2F6B","cScaleLabel7":"#E4E9F5","cScalePeer7":"#8B93B0","cScale8":"#1E3A8A","cScaleLabel8":"#E0FBFF","cScalePeer8":"#8B93B0","cScale9":"#3B0F6B","cScaleLabel9":"#F5EEFF","cScalePeer9":"#8B93B0","cScale10":"#064E3B","cScaleLabel10":"#ECFDF5","cScalePeer10":"#8B93B0","cScale11":"#7C2D12","cScaleLabel11":"#FFF1E6","cScalePeer11":"#8B93B0"}}}%%
mindmap
  root((omni))
    Observes
      total and per-core CPU, load
      memory and swap
      network rates and totals
      disks and temperature sensors
      every process and its parent
    Remembers
      600 samples by default
      mean, σ, p95, peak, EWMA
      90-sample trace per process
    Notices
      EWMA z-score detectors
      log-space network bursts
      memory hysteresis
      runaway single cores
    Explains
      names the top process
      event journal with severity
      markers on the CPU chart
    Travels in time
      pause the view, not the sampler
      step, jump or click to seek
      every panel follows the cursor
    Records and replays
      delta-coded .omni files
      CRC-32 on every frame
      bit-exact replay at any speed
    Acts safely
      PID-reuse-proof signals
      refused in demo, replay and time travel
```

| | In one line |
|---|---|
| **Remembers** | Every chart is backed by a ring of the last *N* samples (`--history`, default 600) with running mean, σ, p95, sliding-window peak and EWMA, each updated in O(1) (amortised for the window). |
| **Notices** | One detector per metric scores each sample against an adaptive baseline, then writes to an event journal and marks the CPU chart. |
| **Explains** | A CPU surge names the busiest process at that moment and the baseline it rose from. |
| **Travels in time** | <kbd>space</kbd> freezes the *view*; samples, the recorder and the detectors keep running underneath. |
| **Records** | `-r file.omni` writes about 4 bytes per process per sample, with a CRC-32 on every frame. |
| **Replays** | `--replay` feeds the file back through the same pipeline; a test proves statistics, anomalies and frames are identical. |
| **Finds** | <kbd>/</kbd> filters processes with an fzy-style optimal fuzzy matcher; PIDs match by prefix. |
| **Acts, safely** | <kbd>x</kbd> sends SIGTERM or SIGKILL only to the exact `(pid, start time)` that was selected. |

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Why omni

A classic process monitor shows the present moment and forgets it; omni is built around three
different principles.

1. **The past is a first-class view.** A spike that lasted four seconds is usually gone by the time
   you look. omni keeps every sample in a ring addressed by lifetime sequence numbers, so the whole UI
   (charts, heatmap, process table, inspector, events) can be moved to any retained moment without
   stopping collection.
2. **Unusual is relative.** A fixed "CPU above 90 %" alarm is either noisy or blind. omni learns an
   exponentially weighted baseline for each metric and reports deviations measured in standard
   deviations, with the guards real telemetry needs: warm-up, a noise floor and a refractory period.
3. **What you saw can be shown again, exactly.** Values are quantised where they are collected, so a
   recording is lossless by construction, and a replay drives the same reducer and the same view.

| What omni does | How it is guaranteed | Where |
|---|---|---|
| Rewinds every panel to any retained sample | the cursor is a sequence number, clamped on eviction; a property test checks it never dangles | [`ring.rs`](crates/omni-core/src/ring.rs), [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs) |
| Detects anomalies and names a culprit | EWMA z-score scored before learning | [`anomaly.rs`](crates/omni-core/src/anomaly.rs), [`events.rs`](crates/omni-tui/src/app/events.rs) |
| Records sessions 6.1× smaller than context-free encoding | stateful delta frames, interned strings, PID gaps | [`recording.rs`](crates/omni-collect/src/recording.rs) |
| Replays bit for bit | quantised model; end-to-end equivalence test | [`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs) |
| Runs its algorithms anywhere | `#![no_std]`, zero dependencies, built for a Cortex-M target in CI | [`omni-core`](crates/omni-core/src/lib.rs), [`ci.yml`](.github/workflows/ci.yml) |

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Quick start

From a clone to a running demo takes three commands and needs only a Rust toolchain (1.87 or newer).

```sh
git clone https://github.com/667700996/Mk.03-Rust-SystemMonitor.git
cd Mk.03-Rust-SystemMonitor
cargo run --release -- --demo
```

Then try the five-minute tour, in the running demo:

- [ ] Press <kbd>space</kbd> to pause, then <kbd>←</kbd> a few times: every panel moves back in time.
- [ ] Press <kbd>End</kbd> to return to live, then <kbd>/</kbd> and type `rustc` during a build storm.
- [ ] Press <kbd>T</kbd> to cycle the four themes and <kbd>t</kbd> for the process tree.
- [ ] Press <kbd>?</kbd> for every key binding, and <kbd>q</kbd> to quit.
- [ ] Run `cargo run --release` without `--demo` to observe your own machine.

> [!TIP]
> `cargo run --release` works from the repository root because `omni-tui` is the workspace's
> default member. To put `omni` on your `PATH`, see [Installation](#-installation).

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Installation

omni is distributed as source (there are no prebuilt binaries or crates.io releases), so every
route below builds it with Cargo.

<details>
<summary>macOS (Apple silicon and Intel)</summary>

```sh
# 1. Rust, if you don't have it (https://rustup.rs)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# 2. Build and install omni into ~/.cargo/bin
cargo install --locked --git https://github.com/667700996/Mk.03-Rust-SystemMonitor omni-tui
omni --version
```

Apple Terminal is detected (`TERM_PROGRAM=Apple_Terminal`) and gets the 256-colour palette, because
it mangles 24-bit escapes; every other terminal gets truecolor unless you pass `--color 256`.

</details>

<details>
<summary>Linux</summary>

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cargo install --locked --git https://github.com/667700996/Mk.03-Rust-SystemMonitor omni-tui
omni --version
```

Threads are filtered out of the process table, because Linux lists them as tasks and they would
double count. Machines that expose no temperature sensors simply show none.

</details>

<details>
<summary>Windows</summary>

```powershell
# Install Rust from https://rustup.rs (it also offers the MSVC build tools), then:
cargo install --locked --git https://github.com/667700996/Mk.03-Rust-SystemMonitor omni-tui
omni --version
```

Windows has no SIGTERM, so both "terminate" and "kill" stop the process forcefully. Colour depth
defaults to truecolor; use `--color 256` on consoles that cannot show it.

</details>

<details>
<summary>From a local clone (any platform)</summary>

```sh
git clone https://github.com/667700996/Mk.03-Rust-SystemMonitor.git
cd Mk.03-Rust-SystemMonitor
cargo install --locked --path crates/omni-tui   # installs the `omni` binary
# or, without installing:
cargo build --release --locked && ./target/release/omni --demo
```

The release profile uses fat LTO and a single codegen unit, so a release build takes longer than a
debug build; the result is a 1.5 MB stripped binary.

</details>

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Usage, from first run to forensics

Eight scenarios, from looking around to analysing a recording without a terminal.

**1. Watch this machine.**

```sh
omni
```

**2. Explore without touching the host.** The synthetic workstation has 12 cores, 32 GiB, 32
resident processes and a compile storm every 75 seconds; the same seed always gives the same session.

```sh
omni --demo --seed 7
```

**3. Sample faster, keep more history.** The interval is 100 ms to 60 s; history is 16 to 100 000
samples. Inside omni, <kbd>+</kbd> and <kbd>-</kbd> step through 100 ms, 250 ms, 500 ms, 1 s, 2 s,
3 s, 5 s and 10 s.

```sh
omni --interval 250 --history 2400      # ten minutes at 4 Hz
```

**4. Record a session while you watch it.**

```sh
omni -r today.omni
```

**5. Replay it later, faster.** The cadence is the recorded one, divided by `--speed`; gaps are
clamped to 10 ms–10 s, so a long pause in the recording doesn't stall the replay.

```sh
omni --replay today.omni --speed 4
```

**6. Summarise a recording without a terminal.**

```sh
omni --inspect today.omni
```

**7. Start where you want to look.**

```sh
omni --tree --sort mem --theme paper
omni --color 256                         # force the xterm-256 palette
```

**8. Render a frame to SVG, for docs or bug reports.** Exports use the synthetic machine unless
`--replay` is given, so they are deterministic.

```sh
omni --demo --export-svg storm.svg --frames 192 --tree
omni --replay today.omni --export-svg then.svg --frames 600 --rewind 120 --size 200x60
```

<details>
<summary>Make your own synthetic recording (no terminal, no host access)</summary>

```sh
cargo run --release -p omni-collect --example synth -- hour.omni 3600 1
omni --inspect hour.omni
```

```text
hour.omni: 3600 frames, 1279255 bytes (355 B/frame)
```

</details>

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Gallery

Every screen, theme and mode, each produced by the command under it.

<table>
<tr>
<td width="50%"><img src="docs/media/screens/theme-nebula.svg" alt="The nebula theme during a compile storm: CPU near 93 percent with an anomaly marker, a per-core heatmap, memory, network, storage and sensors, the process table sorted by CPU with rustc processes on top, the inspector and the event journal."></td>
<td width="50%"><img src="docs/media/screens/theme-aurora.svg" alt="The same moment in the aurora theme, with green and teal gradients."></td>
</tr>
<tr>
<td>

<sub>**nebula** (default) · `omni --demo --frames 192`</sub>

</td>
<td>

<sub>**aurora** · `--theme aurora`</sub>

</td>
</tr>
<tr>
<td><img src="docs/media/screens/theme-ember.svg" alt="The same moment in the ember theme, with warm orange and red gradients."></td>
<td><img src="docs/media/screens/theme-paper.svg" alt="The same moment in the paper theme: dark text on a warm off-white background."></td>
</tr>
<tr>
<td>

<sub>**ember** · `--theme ember`</sub>

</td>
<td>

<sub>**paper**, a light theme · `--theme paper`</sub>

</td>
</tr>
<tr>
<td><img src="docs/media/screens/tree.svg" alt="Process tree view: processes nested under their parents with box-drawing guides, rustc processes under cargo."></td>
<td><img src="docs/media/screens/time-travel.svg" alt="Time travel in the aurora theme: paused 25 samples in the past, with a cursor line through every chart and later events dimmed and marked with a plus sign."></td>
</tr>
<tr>
<td>

<sub>**process tree** · `--tree`</sub>

</td>
<td>

<sub>**time travel**, 25 samples back · `--frames 220 --rewind 25 --theme aurora --tree`</sub>

</td>
</tr>
<tr>
<td><img src="docs/media/screens/search.svg" alt="Fuzzy search for rust: the table shows only matching processes, ranked by match, with the matched letters highlighted."></td>
<td><img src="docs/media/screens/help.svg" alt="The help overlay listing every key binding, at 120 by 36."></td>
</tr>
<tr>
<td>

<sub>**fuzzy search**, <kbd>/</kbd> `rust` · <a href="docs/media/tools/capture/src/main.rs">capture</a> `shot … search`</sub>

</td>
<td>

<sub>**help**, <kbd>?</kbd> · capture `shot … help nebula 120x36`</sub>

</td>
</tr>
<tr>
<td><img src="docs/media/screens/compact.svg" alt="The compact layout at 100 by 32: CPU, memory and network, and the process table; the heatmap, storage, inspector and events are dropped."></td>
<td><img src="docs/media/screens/ansi256.svg" alt="The nebula theme quantised to the xterm 256-colour palette, as Apple Terminal would show it."></td>
</tr>
<tr>
<td>

<sub>**compact layout**, below 120×34 · `--size 100x32`</sub>

</td>
<td>

<sub>**256 colours**, `--color 256` · capture `shot … ansi256`</sub>

</td>
</tr>
</table>

> [!NOTE]
> The search, help and 256-colour shots need key presses or a colour depth that `--export-svg` cannot
> express, so a small tool in [`docs/media/tools/capture`](docs/media/tools/capture/src/main.rs) drives
> the real `Model` and `view`. Its plain shot is byte-identical to `omni --demo --frames 192
> --export-svg`, which is how it is checked.

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Architecture

Three crates with one direction of dependency, three threads with bounded channels between them,
and one pure reducer at the centre.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart TB
    subgraph tui["omni-tui · the binary"]
        direction LR
        cli["cli<br/>clap flags"] --> rt["runtime<br/>select! loop"]
        rt --> app["app<br/>Model · Msg · Effect"]
        app --> ui["ui<br/>view · widgets · themes"]
        hl["headless<br/>SVG export · inspect"] --> app
    end
    subgraph collect["omni-collect · the world as snapshots"]
        direction LR
        src["Source trait<br/>live · synthetic · replay"] --> smp["Sampler<br/>own thread"]
        smp --> rec["recording<br/>.omni codec"]
        sig["signal<br/>PID-safe kill"]
    end
    subgraph core["omni-core · no_std, zero dependencies"]
        direction LR
        alg["ring · window · stats · quantile<br/>anomaly · fuzzy · braille"]
        low["codec · math · rng · fmt"]
    end
    tui --> collect --> core
    tui --> core
    rat["ratatui · crossterm"]:::ext
    sys["sysinfo"]:::ext
    cb["crossbeam-channel"]:::ext
    tui -.-> rat
    collect -.-> sys
    tui -.-> cb
    collect -.-> cb
    class cli,rt,app,ui,hl tui
    class src,smp,rec,sig collect
    class alg,low core
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

- **[`omni-core`](crates/omni-core/src/lib.rs)** holds the algorithms: `#![no_std]`,
  `forbid(unsafe_code)`, no dependencies. Every type is a streaming algorithm with bounded memory, so
  each can be property-tested alone, benchmarked, and built for a microcontroller (CI does, for
  `thumbv7em-none-eabihf`).
- **[`omni-collect`](crates/omni-collect/src/lib.rs)** turns the machine into `Snapshot`s. Three
  sources implement one trait; the `Sampler` runs one on its own thread, paces it against absolute
  deadlines, tees snapshots into an optional recorder, and hands them over a bounded channel.
  Values are quantised *at the source*, which is what makes recordings exactly lossless.
- **[`omni-tui`](crates/omni-tui/src/lib.rs)** is The Elm Architecture: `Model::update(Msg) ->
  Option<Effect>` is the only place state changes, and `view(&Model)` only reads. The same view draws
  to the terminal, to a test buffer and to the SVGs on this page.

### Threads and channels

Every arrow that crosses a thread is a channel with a stated capacity, so nothing can queue without
bound.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart LR
    kb(["keyboard · mouse · resize"]):::io --> inp
    subgraph t1["thread omni-input"]
        inp["crossterm<br/>event::read"]
    end
    subgraph t0["main thread"]
        loop["runtime::run<br/>select!"]
        model["Model::update"]
        draw["terminal.draw"]
        loop --> model --> draw
    end
    subgraph t2["thread omni-sampler"]
        samp["Sampler loop"]
        source["Source<br/>live · synthetic · replay"]
        writer["RecordingWriter"]
        source --> samp --> writer
    end
    inp -->|"bounded 128"| loop
    samp -->|"events · bounded 2"| loop
    loop -->|"control · SetInterval, Shutdown"| samp
    tick(["ticker · 500 ms"]):::io --> loop
    writer --> file[("file.omni")]:::io
    draw --> tty(["terminal"]):::io
    os(["operating system"]):::io --> source
    class inp,loop,model,draw tui
    class samp,source,writer collect
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

### The life of one sample

From the operating system to a pixel, one snapshot crosses two threads and is folded into every
statistic exactly once.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","actorBkg":"#141829","actorBorder":"#5EE7FF","actorTextColor":"#E4E9F5","actorLineColor":"#8B93B0","signalColor":"#8B93B0","signalTextColor":"#737B96","labelBoxBkgColor":"#262E52","labelBoxBorderColor":"#8B93B0","labelTextColor":"#E4E9F5","loopTextColor":"#737B96","noteBkgColor":"#3B2F6B","noteTextColor":"#F5EEFF","noteBorderColor":"#8B5CF6","activationBkgColor":"#0E3A4A","activationBorderColor":"#5EE7FF","sequenceNumberColor":"#0B0D17"}}}%%
sequenceDiagram
    autonumber
    participant S as Sampler thread
    participant Src as Source
    participant W as RecordingWriter
    participant R as Runtime (main thread)
    participant M as Model
    participant V as view
    S->>S: wait until the deadline (select! on control)
    S->>Src: sample()
    Src-->>S: Snapshot, already quantised
    opt recording with -r
        S->>W: write(snapshot)
        W-->>S: delta frame + CRC-32, one write_all and flush
    end
    S->>R: SamplerEvent::Snapshot (blocks if 2 are waiting)
    R->>M: update(Msg::Sample)
    Note over M: History.push → sequence number<br/>EventLog.observe → detectors<br/>ProcessView.rebuild (when live)
    R->>R: drain up to 256 waiting messages
    R->>V: draw once
    V-->>R: ratatui diffs the buffer, writes only changed cells
    R->>M: update(Msg::Rendered(frame time)) → P² p50 and p99
```

### Sources are interchangeable

The UI cannot tell a live machine from a synthetic one or from a recording: all three implement
[`Source`](crates/omni-collect/src/source.rs).

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","classText":"#E4E9F5"}}}%%
classDiagram
    direction LR
    class Source {
        <<trait>>
        +host() HostInfo
        +sample() Option~Snapshot~
        +next_delay(requested) Duration
        +warmup() Duration
        +kind() SourceKind
    }
    class LiveSource {
        sysinfo System, Networks, Disks, Components
        processes, disks, sensors every 900 ms
        warmup = MINIMUM_CPU_UPDATE_INTERVAL
    }
    class SyntheticSource {
        PCG32 stream 0x0DD5EED5
        12 cores, 32 GiB, 32 processes
        compile storm every 75 s
    }
    class ReplaySource {
        RecordingReader over a .omni file
        next_delay = recorded gap / speed
        clamped to 10 ms .. 10 s
    }
    Source <|.. LiveSource
    Source <|.. SyntheticSource
    Source <|.. ReplaySource
```

### What the model is made of

The reducer's state is a handful of `omni-core` structures composed together; nothing in it
grows with uptime.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","classText":"#E4E9F5"}}}%%
classDiagram
    direction TB
    class Model {
        mode: Normal, Search, Confirm, Help
        cursor: Option~u64~
        interval, theme, flash, finished
        +update(Msg) Option~Effect~
    }
    class History {
        snapshots: Ring~Arc Snapshot~
        cpu, mem, swap, rx, tx, temp, collect: Series
        cores: Ring per core
        traces: 90 samples per process
    }
    class Series {
        values: Ring~f32~
        window_peak: SlidingMax
        lifetime: Welford
        p95: P2Quantile
        smooth: Ewma span 8
    }
    class ProcessView {
        sort, descending, tree
        matcher: FuzzyMatcher
        rows: 24-byte Row indices
        selected: ProcessKey
    }
    class EventLog {
        events: Ring~Event~ of 256
        cpu, rx, temp: SpikeDetector
        cores: one SpikeDetector each
        mem_alarm: 90 / 85 % hysteresis
        cpu_marks: Ring~u64~ of 64
    }
    class Perf {
        last frame time
        p50, p99: P2Quantile
    }
    Model *-- History
    Model *-- ProcessView
    Model *-- EventLog
    Model *-- Perf
    History *-- Series
```

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Deep dives

Fourteen parts of the system, each told the same way: why it exists, the principle (with the formula
the code implements), its structure, what it costs, how it is tested, and where it lives.

<table>
<tr>
<td align="center" width="25%">

<img src="docs/media/icons/loop.svg" width="44" alt=""><br><a href="#the-event-loop">**The event loop**</a><br><sub>one select!, one draw per burst</sub>

</td>
<td align="center" width="25%">

<img src="docs/media/icons/thread.svg" width="44" alt=""><br><a href="#the-sampler-thread">**The sampler thread**</a><br><sub>deadlines, backpressure, shutdown</sub>

</td>
<td align="center" width="25%">

<img src="docs/media/icons/clock.svg" width="44" alt=""><br><a href="#time-travel">**Time travel**</a><br><sub>a cursor that survives eviction</sub>

</td>
<td align="center" width="25%">

<img src="docs/media/icons/ring.svg" width="44" alt=""><br><a href="#rings-and-sliding-windows">**Rings and windows**</a><br><sub>sequence numbers, monotonic deque</sub>

</td>
</tr>
<tr>
<td align="center">

<img src="docs/media/icons/sigma.svg" width="44" alt=""><br><a href="#moments-without-storage">**Moments without storage**</a><br><sub>Welford, Chan, West, EWMA</sub>

</td>
<td align="center">

<img src="docs/media/icons/quantile.svg" width="44" alt=""><br><a href="#quantiles-without-samples">**Quantiles without samples**</a><br><sub>P² with five markers</sub>

</td>
<td align="center">

<img src="docs/media/icons/spike.svg" width="44" alt=""><br><a href="#anomaly-detection">**Anomaly detection**</a><br><sub>z-scores that cannot mask themselves</sub>

</td>
<td align="center">

<img src="docs/media/icons/search.svg" width="44" alt=""><br><a href="#fuzzy-search">**Fuzzy search**</a><br><sub>fzy's optimal alignment</sub>

</td>
</tr>
<tr>
<td align="center">

<img src="docs/media/icons/braille.svg" width="44" alt=""><br><a href="#braille-charts">**Braille charts**</a><br><sub>4× the vertical resolution</sub>

</td>
<td align="center">

<img src="docs/media/icons/palette.svg" width="44" alt=""><br><a href="#colour-oklab-gradients-and-256-colour-fallback">**Colour**</a><br><sub>OKLab gradients, redmean fallback</sub>

</td>
<td align="center">

<img src="docs/media/icons/terminal.svg" width="44" alt=""><br><a href="#rendering-and-svg-export">**Rendering and SVG**</a><br><sub>one buffer, three destinations</sub>

</td>
<td align="center">

<img src="docs/media/icons/shield.svg" width="44" alt=""><br><a href="#signals-that-cannot-hit-the-wrong-process">**Safe signals**</a><br><sub>identity is (pid, start time)</sub>

</td>
</tr>
<tr>
<td align="center">

<img src="docs/media/icons/tree.svg" width="44" alt=""><br><a href="#the-process-table-and-tree">**The process table**</a><br><sub>24-byte rows, packed tree guides</sub>

</td>
<td align="center">

<img src="docs/media/icons/dice.svg" width="44" alt=""><br><a href="#the-synthetic-workstation">**The synthetic workstation**</a><br><sub>PCG32, fbm, compile storms</sub>

</td>
<td align="center">

<img src="docs/media/icons/root.svg" width="44" alt=""><br><a href="#a-correctly-rounded-square-root-without-std">**sqrt without std**</a><br><sub>Newton plus an exact u128 test</sub>

</td>
<td align="center">

<img src="docs/media/icons/binary.svg" width="44" alt=""><br><a href="#-the-omni-session-format">**The .omni format**</a><br><sub>its own section, below</sub>

</td>
</tr>
</table>

### The event loop

**Why.** A monitor must react to a keystroke instantly, never spin, and survive a 1000× replay or a
flood of mouse events without falling behind.

**Principle.** The main thread blocks in a single `crossbeam::select!` over three receivers. When one
fires it drains everything already waiting (up to `MAX_BATCH` = 256 messages), applies each to the
reducer, executes the returned effects, and then draws **once**. A tick that changes nothing does not
redraw: only a visible footer message makes the 500 ms ticker dirty the frame.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart LR
    wait{{"select!<br/>input · sampler · tick"}} --> msg["map to Msg<br/>mouse → hit_test"]
    msg --> upd["Model::update"]
    upd --> eff{"Effect?"}
    eff -->|"Quit"| exit(["restore terminal, exit"]):::io
    eff -->|"SetInterval"| ctl["control channel"]:::collect
    eff -->|"Signal"| kill["signal::terminate<br/>→ Msg::Signalled"]:::collect
    eff -->|"none"| more
    ctl --> more
    kill --> more
    more{"another message<br/>already waiting?<br/>(≤ 256)"} -->|"yes, try_recv"| msg
    more -->|"no"| dirty{"dirty?"}
    dirty -->|"yes"| draw["draw once<br/>time it → Msg::Rendered"]:::tui
    dirty -->|"no"| wait
    draw --> wait
    class wait,msg,upd tui
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

**Cost.** Idle, the thread sleeps in `select!`. A burst of *k* messages costs *k* reducer calls and one
frame; a full 200×60 frame took 0.80–0.94 ms in the [benchmarks](#-performance).

**Terminal state is RAII.** [`TerminalGuard`](crates/omni-tui/src/terminal.rs) enters raw mode, the
alternate screen and mouse capture, and restores all three on drop *and* from a chained panic hook,
so a panic prints a readable message on a sane terminal.

**Tests.** The random-session [state machine](crates/omni-tui/tests/state_machine.rs) drives
`Model::update` and the hit map exactly as the loop does. **Source:**
[`runtime.rs`](crates/omni-tui/src/runtime.rs).

### The sampler thread

**Why.** Collecting ~800 processes through `sysinfo` takes about 96 ms on a laptop. That work must
never block a keystroke, drift, queue without bound, or ignore a request to stop.

**Principle.** Every place the sampler can block (the warm-up, the wait for the next deadline, a full
events channel) is a `select!` that also listens to the control channel, so `Shutdown` is honoured from
any of them. The next sample is due at `started + next_delay(interval)`, measured from when the
previous sample *started*, so collection time never accumulates as drift.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","stateBkg":"#141829","stateLabelColor":"#E4E9F5","labelColor":"#E4E9F5","transitionColor":"#8B93B0","transitionLabelColor":"#E4E9F5","compositeBackground":"#8B93B01F","compositeTitleBackground":"#262E52","compositeBorder":"#8B93B0","altBackground":"#8B93B01F","specialStateColor":"#8B93B0","innerEndBackground":"#8B93B0","labelBackgroundColor":"#141829"}}}%%
stateDiagram-v2
    [*] --> WarmingUp: spawn
    WarmingUp --> Sampling: warmup() elapsed
    Sampling --> Recording: snapshot, with -r
    Sampling --> Sending: snapshot
    Recording --> Sending: frame written
    Recording --> Sending: I/O error → RecorderFailed, recorder dropped
    Sending --> Waiting: delivered (bounded 2)
    Waiting --> Waiting: SetInterval → deadline moved now
    Waiting --> Sampling: deadline reached
    Sampling --> Finished: source exhausted → Finished
    Finished --> Stopped: Shutdown
    WarmingUp --> Stopped: Shutdown
    Sending --> Stopped: Shutdown
    Waiting --> Stopped: Shutdown
    Stopped --> [*]: Drop joins the thread
```

> [!IMPORTANT]
> The events channel holds two snapshots. If the UI stalls, the sampler blocks rather than buffering:
> memory stays bounded, and the UI always sees fresh data when it catches up.

**Tests.** [`sampler.rs`](crates/omni-collect/src/sampler.rs) checks that interval changes apply
immediately, that dropping the sampler never deadlocks even when the UI stops reading, and that the
recorder writes exactly what was emitted.

### Time travel

**Why.** The moment worth looking at is usually a few seconds old.

**Principle.** The cursor is a **lifetime sequence number**, not an index into the ring. It stays
valid while new samples arrive and old ones are evicted, and when the sample it points at falls off
the end it is clamped to the oldest one still held. Pausing freezes only the *view*: the sampler, the
recorder and the detectors keep running, and every panel (charts, heatmap, process table, inspector,
events) renders the snapshot at the cursor. Events after the cursor are dimmed and labelled `+`.

Input modes and the time cursor are independent, which is why they are two parallel regions here:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","stateBkg":"#141829","stateLabelColor":"#E4E9F5","labelColor":"#E4E9F5","transitionColor":"#8B93B0","transitionLabelColor":"#E4E9F5","compositeBackground":"#8B93B01F","compositeTitleBackground":"#262E52","compositeBorder":"#8B93B0","altBackground":"#8B93B01F","specialStateColor":"#8B93B0","innerEndBackground":"#8B93B0","labelBackgroundColor":"#141829"}}}%%
stateDiagram-v2
    state "Model" as model {
        state "Input mode" as input {
            [*] --> Normal
            Normal --> Search: /
            Search --> Normal: Enter keeps, Esc clears
            Normal --> Help: ? or F1
            Help --> Normal: any key
            Normal --> Confirm: x, live and not paused
            Confirm --> Normal: y TERM, K KILL, Esc cancels
        }
        --
        state "Time cursor" as cursor {
            [*] --> Live
            Live --> Paused: space, ←, Home, click a chart
            Paused --> Paused: ← → H L, samples keep arriving
            Paused --> Live: space, End, Esc, or reaching the newest sample
        }
    }
```

> [!CAUTION]
> Signals are refused while time travelling, in `--demo` and in `--replay`: the process on screen
> might no longer exist, or might never have existed on this machine.

**Tests.** `time_travel_pins_a_moment_while_data_keeps_flowing` and `evicted_cursor_is_clamped` in
[`app/mod.rs`](crates/omni-tui/src/app/mod.rs); the state machine asserts after every random step
that the cursor never dangles.

### Rings and sliding windows

**Why.** History must be fixed-size, cheap to push, and addressable by a cursor that outlives
eviction; the chart peaks must not cost O(window) per sample.

**Principle.** [`Ring<T>`](crates/omni-core/src/ring.rs) counts every push. With capacity $C$ and
$P$ pushes it holds $\min(P, C)$ items, and the oldest has sequence number
$\text{first\_seq} = P - \text{len}$. Sequence $s$ is present iff $\text{first\_seq} \le s < P$, at offset
$s - \text{first\_seq}$ from the head. [`SlidingMax`](crates/omni-core/src/window.rs) keeps a
*monotonic deque* of `(seq, value)`: a new value pops every older value it dominates, and the front
expires when it leaves the window. Each sample is pushed and popped at most once, so the cost is O(1)
amortised. Minimum and maximum share one type, `SlidingExtremum<const MAX: bool>`, with no runtime
branch on the direction.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart LR
    subgraph ring["Ring, capacity 6, after 9 pushes · first_seq = 3"]
        direction LR
        s0["slot 0<br/>seq 6"] --- s1["slot 1<br/>seq 7"] --- s2["slot 2<br/>seq 8 · newest"] --- s3["slot 3 · head<br/>seq 3 · oldest"] --- s4["slot 4<br/>seq 4"] --- s5["slot 5<br/>seq 5"]
    end
    cur(["cursor = seq 4"]):::tui --> s4
    gone(["seq 0, 1, 2<br/>evicted"]):::bad -.-> s3
    class s0,s1,s2,s3,s4,s5 core
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

**Cost.** `ring_push` 5.5–6.1 ns and `sliding_max_600` 6.6–9.3 ns per sample
([benchmarks](#-performance)). **Tests.** Property tests compare the ring with a bounded `VecDeque`
and the window with a brute-force scan; NaN occupies a slot but never becomes the extremum.

### Moments without storage

**Why.** Mean, σ and a smoothed value for every metric, over an unbounded session, in constant memory
and without the catastrophic cancellation of the textbook formula $\sum x^2 - n\bar{x}^2$.

**Principle.** [`Welford`](crates/omni-core/src/stats.rs) updates the mean and the sum of squared
deviations $M_2$ in one pass:

$$\delta = x - \mu_{n-1}, \qquad \mu_n = \mu_{n-1} + \frac{\delta}{n}, \qquad M_{2,n} = M_{2,n-1} + \delta\,(x - \mu_n), \qquad \sigma^2 = \frac{M_2}{n-1}$$

Two partial results merge exactly (Chan, Golub and LeVeque[^chan]), which the tests check against
concatenation:

$$\delta = \mu_b - \mu_a, \qquad \mu = \mu_a + \delta\,\frac{n_b}{n}, \qquad M_2 = M_{2,a} + M_{2,b} + \delta^2\,\frac{n_a n_b}{n}$$

Baselines that must *adapt* use exponential weighting with $\alpha = 2/(N+1)$ for a span of $N$
samples. `Ewma` is $v \leftarrow v + \alpha(x - v)$; `EwmStats` adds West's[^west] incremental
variance:

$$d = x - \mu, \qquad i = \alpha d, \qquad \mu \leftarrow \mu + i, \qquad \sigma^2 \leftarrow (1-\alpha)\,(\sigma^2 + d\,i)$$

The weight a sample of age $k$ keeps is $\alpha(1-\alpha)^k$. The chart shows it for the CPU detector
(span 45, half-life 15.6 samples) and for the chart smoothing (span 8, half-life 2.8):

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","xyChart":{"backgroundColor":"transparent","titleColor":"#737B96","xAxisLabelColor":"#737B96","xAxisTitleColor":"#737B96","xAxisTickColor":"#8B93B0","xAxisLineColor":"#8B93B0","yAxisLabelColor":"#737B96","yAxisTitleColor":"#737B96","yAxisTickColor":"#8B93B0","yAxisLineColor":"#8B93B0","plotColorPalette":"#3B82F6, #8B5CF6, #EA580C, #16A34A, #0891B2, #D97706, #DC2626, #A855F7"}}}}%%
xychart-beta
    title "Weight of a sample by age, % (α = 2 / (span + 1))"
    x-axis "age in samples" [0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60]
    y-axis "weight %" 0 --> 23
    line [4.35, 3.48, 2.79, 2.23, 1.79, 1.43, 1.15, 0.92, 0.73, 0.59, 0.47, 0.38, 0.30]
    line [22.22, 6.33, 1.80, 0.51, 0.15, 0.04, 0.01, 0, 0, 0, 0, 0, 0]
```

<details>
<summary>Static image of this chart (blue: span 45, violet: span 8), if your viewer cannot render xychart-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/ewma-weights-dark.svg">
  <img src="docs/media/diagrams/ewma-weights-light.svg" alt="Line chart: a span-45 EWMA gives the newest sample 4.35 percent weight, decaying slowly to 0.3 percent at age 60; a span-8 EWMA gives 22 percent, falling below 1 percent by age 15.">
</picture>

</details>

**Cost.** `welford` 7.6–13.0 ns per sample. **Tests.** Welford matches a two-pass computation, merging
matches concatenation, a huge constant offset (10⁹) stays stable, and an EWMA never leaves the range it
has observed.

### Quantiles without samples

**Why.** p95 and p99 of an unbounded stream normally need every sample; omni needs them in five
numbers per metric.

**Principle.** [`P2Quantile`](crates/omni-core/src/quantile.rs) implements Jain and Chlamtac's P²
algorithm[^p2]. Five markers track the minimum, $p/2$, $p$, $(1+p)/2$ and the maximum. Their desired
positions start at $n' = [1,\ 1+2p,\ 1+4p,\ 3+2p,\ 5]$ and advance by $[0,\ p/2,\ p,\ (1+p)/2,\ 1]$
per sample. When marker $i$ is at least one position away from where it should be and has room to
move, it moves by $d = \pm 1$ and its height is corrected with the piecewise-parabolic formula

$$q_i' = q_i + \frac{d}{n_{i+1} - n_{i-1}} \left[ (n_i - n_{i-1} + d)\,\frac{q_{i+1} - q_i}{n_{i+1} - n_i} + (n_{i+1} - n_i - d)\,\frac{q_i - q_{i-1}}{n_i - n_{i-1}} \right]$$

falling back to linear interpolation toward the neighbour if the parabola would break the ordering.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart TB
    x(["new sample x"]) --> few{"fewer than 5 seen?"}
    few -->|"yes"| ins["insertion-sort into q₀…q₄<br/>exact for small counts"]
    few -->|"no"| cell["find cell k with qₖ ≤ x < qₖ₊₁<br/>extend q₀ or q₄ if x is a new extreme"]
    cell --> shift["nᵢ += 1 for markers above k<br/>n′ᵢ += dnᵢ for all"]
    shift --> each["for markers 1, 2, 3:<br/>d = n′ᵢ − nᵢ"]
    each --> need{"|d| ≥ 1 and room to move?"}
    need -->|"no"| done(["estimate = q₂"])
    need -->|"yes"| para["parabolic prediction"]
    para --> ok{"still between<br/>its neighbours?"}
    ok -->|"yes"| done
    ok -->|"no"| lin["linear prediction"] --> done
    class x,ins,cell,shift,each,para,lin core
    class done tui
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

**Cost.** `p2_quantile_p99` 10.0–18.1 ns per sample. **Tests.** Small counts are exact; on skewed
test data p90 and p99 are within 2 % of the exact quantiles; property tests check that markers stay
sorted and the estimate stays within the observed extremes.

### Anomaly detection

**Why.** A fixed threshold is either noisy or blind, and a statistic that learns from a spike before
judging it will call the spike normal.

**Principle.** [`SpikeDetector`](crates/omni-core/src/anomaly.rs) scores each value against an
EWMA baseline ($\mu$, $\sigma$ from `EwmStats`) **before** learning from it:

$$z = \frac{x - \mu}{\max(\sigma,\ \sigma_{\text{floor}})}, \qquad \text{alert} \iff z > \tau \ \wedge\ n \ge \max(\text{span}, 2) \ \wedge\ \text{not refractory}$$

The σ floor stops an idle machine (σ ≈ 0) from calling a 0.3 % blip a "40σ event"; the warm-up keeps
it silent until the baseline means something; the refractory period turns one sustained burst into
one event. It learns from every value, flagged or not, and ignores NaN. Detection is upward-only by
default: for load metrics a sudden drop is rarely actionable.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart LR
    x(["sample x"]) --> nan{"NaN?"}
    nan -->|"yes"| skip(["ignored"])
    nan -->|"no"| warm{"n ≥ warm-up?"}
    warm -->|"no"| learn
    warm -->|"yes"| z["z = (x − μ) / max(σ, floor)"]
    z --> over{"z > τ ?"}
    over -->|"no"| learn
    over -->|"yes"| quiet{"refractory?"}
    quiet -->|"yes"| learn
    quiet -->|"no"| ev["Anomaly { value, baseline, z }<br/>start refractory"]:::bad
    ev --> learn["learn: EwmStats.push(x)"]
    learn --> out(["verdict"])
    class z,learn core
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

Each metric gets its own shape ([`events.rs`](crates/omni-tui/src/app/events.rs)):

| Detector | Signal | Span | τ | σ floor | Refractory | Why it is shaped this way |
|---|---|---:|---:|---:|---:|---|
| CPU surge | total % | 45 | 3.5 | 4.0 | 20 | critical above 90 %, warning otherwise; names the top-CPU process and the baseline |
| Runaway core | each core % | 30 | 4.5 | 9.0 | 25 | reported only while the total is under 60 %: one pegged core behind a calm average is a runaway thread |
| Download burst | $\ln(1 + \text{rx B/s})$ | 45 | 4.0 | 0.9 | 15 | network spans orders of magnitude, so it is scored in log space and reported as a multiple of $e^{\mu} - 1$ |
| Thermal rise | hottest sensor °C | 60 | 4.0 | 1.5 | 30 | slow-moving: a long baseline and a long silence |
| Memory pressure | used % | | | | | not a z-score: a hysteresis band raises at 90 % and clears at 85 %, one alarm per episode |

What the detectors reported in the first six minutes of a synthetic hour
(`synth -- hour.omni 3600 1`, then `omni --inspect hour.omni`):

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","cScale0":"#1E3A8A","cScaleLabel0":"#E0FBFF","cScalePeer0":"#8B93B0","cScale1":"#3B0F6B","cScaleLabel1":"#F5EEFF","cScalePeer1":"#8B93B0","cScale2":"#064E3B","cScaleLabel2":"#ECFDF5","cScalePeer2":"#8B93B0","cScale3":"#7C2D12","cScaleLabel3":"#FFF1E6","cScalePeer3":"#8B93B0","cScale4":"#4A0F1D","cScaleLabel4":"#FFE4EA","cScalePeer4":"#8B93B0","cScale5":"#0E3A4A","cScaleLabel5":"#E0FBFF","cScalePeer5":"#8B93B0","cScale6":"#262E52","cScaleLabel6":"#E4E9F5","cScalePeer6":"#8B93B0","cScale7":"#3B2F6B","cScaleLabel7":"#E4E9F5","cScalePeer7":"#8B93B0","cScale8":"#1E3A8A","cScaleLabel8":"#E0FBFF","cScalePeer8":"#8B93B0","cScale9":"#3B0F6B","cScaleLabel9":"#F5EEFF","cScalePeer9":"#8B93B0","cScale10":"#064E3B","cScaleLabel10":"#ECFDF5","cScalePeer10":"#8B93B0","cScale11":"#7C2D12","cScaleLabel11":"#FFF1E6","cScalePeer11":"#8B93B0"}}}%%
timeline
    title Anomalies in a synthetic hour, minutes 0 to 6
    0m57s : • Download burst 11.8 MiB/s : 628× baseline of 19.2 KiB/s
    1m46s : ◆ CPU surge 92% (+4.0σ) : top rust-analyzer (158%)
    2m34s : • Download burst 12.6 MiB/s : 675× baseline
    3m01s : ◆ CPU surge 92% (+3.9σ) : top rust-analyzer (122%)
    4m11s : • Download burst 13.2 MiB/s : 747× baseline
    4m16s : ◆ CPU surge 92% (+3.9σ) : top rust-analyzer (120%)
    5m29s : ▲ Core 8 pinned at 100% : likely rustc (pid 20321)
    5m31s : ◆ CPU surge 97% (+4.0σ) : top rust-analyzer (90%)
    5m48s : • Download burst 12.8 MiB/s : 731× baseline
```

> [!NOTE]
> The demo's first compile storm (around sample 30 with seed 42) is never flagged: the CPU detector
> is still inside its 45-sample warm-up. The next two (samples 106 and 181) are. This is the
> warm-up doing its job, and you can see it in the banner at the top of this page, which plots the
> real detector's marks.

**Cost.** `spike_detector` 28–59 ns per sample. **Tests.** Silent during warm-up, a sustained burst
reports once, drops need bidirectional mode, noise does not trigger; the replay test checks that a
replayed session produces the same event titles.

### Fuzzy search

**Why.** Typing `gchrnd` should find `Google Chrome Helper (Renderer)`, and the best-looking match
should win, not the first one found.

**Principle.** [`FuzzyMatcher`](crates/omni-core/src/fuzzy.rs) implements fzy's[^fzy] optimal dynamic
programme. For needle position $i$ and haystack position $j$, $D_{ij}$ is the best score of an
alignment that *ends with a match* at $j$, and $M_{ij}$ the best score so far:

$$D_{ij} = \begin{cases} j\,g_{\text{lead}} + B_j & i = 0 \\ \max\left(M_{i-1,j-1} + B_j,\ D_{i-1,j-1} + 1.0\right) & i > 0 \end{cases} \qquad M_{ij} = \max\left(D_{ij},\ M_{i,j-1} + g\right)$$

where $g$ is the trailing-gap penalty (−0.005) on the last needle row and the inner-gap penalty
(−0.01) elsewhere, $g_{\text{lead}} = -0.005$, and the bonus $B_j$ depends on the character before
$j$: 0.9 after `/`, 0.8 after `-` `_` space `:` or another non-alphanumeric, 0.7 for a lower-to-upper
case change, 0.6 after `.`. A needle equal to the haystack scores $+\infty$. Backtracking recovers the
matched positions for highlighting; PIDs match by prefix instead.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
block-beta
    columns 12
    h0["W"]:1 h1["i"]:1 h2["n"]:1 h3["d"]:1 h4["o"]:1 h5["w"]:1 h6["S"]:1 h7["e"]:1 h8["r"]:1 h9["v"]:1 h10["e"]:1 h11["r"]:1
    b0["0.9"]:1 b1[" "]:1 b2[" "]:1 b3[" "]:1 b4[" "]:1 b5[" "]:1 b6["0.7"]:1 b7[" "]:1 b8[" "]:1 b9[" "]:1 b10[" "]:1 b11[" "]:1
    classDef hit fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef bonus fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    class h0,h6,h8 hit
    class b0,b6 bonus
```

<details>
<summary>Static image of this diagram, if your viewer cannot render block-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/fuzzy-wsr-dark.svg">
  <img src="docs/media/diagrams/fuzzy-wsr-light.svg" alt="The letters of WindowServer in a row, with W, S and the first r highlighted as the match for the needle wsr; W has a 0.9 start bonus and S a 0.7 capital bonus.">
</picture>

</details>

<sub>The doctest's example: `wsr` in `WindowServer` matches positions 0, 6 and 8, collecting the start
bonus (the string is treated as if it followed `/`) and the capital bonus on `S`, so it outscores a
scattered match in `browsertools`.</sub>

**Cost.** Scoring 1 000 process names takes 59–87 µs, depending on the needle
([benchmarks](#-performance)). Haystacks are capped at `MAX_LEN` = 256 characters, and the matrices are
reused, so filtering allocates nothing after warm-up. **Tests.** Property tests check that matched
positions spell the needle and that non-subsequences never match; the `fuzzy_match` fuzz target
compares the matcher with a naive oracle.

### Braille charts

**Why.** A character cell is one sample wide and one row tall; a chart drawn with block characters
looks like a staircase.

**Principle.** [`BrailleCanvas`](crates/omni-core/src/braille.rs) treats each cell as a 2 × 4 grid of
dots. Unicode encodes the dots as bits above U+2800, so a cell's character is
`U+2800 + (OR of its dot bits)`. Lines are rasterised with Bresenham's algorithm and areas with column
fills. omni's area charts combine a solid body, shaded bottom-up through a gradient, with a Braille
crest that has 4× the vertical resolution of the cell grid.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
block-beta
    columns 3
    r0["row 0"]:1 d00["0x01"]:1 d01["0x08"]:1
    r1["row 1"]:1 d10["0x02"]:1 d11["0x10"]:1
    r2["row 2"]:1 d20["0x04"]:1 d21["0x20"]:1
    r3["row 3"]:1 d30["0x40"]:1 d31["0x80"]:1
    classDef dot fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef label fill:#141829,stroke:#4A526E,color:#C4CADB
    class d00,d01,d10,d11,d20,d21,d30,d31 dot
    class r0,r1,r2,r3 label
```

<details>
<summary>Static image of this diagram, if your viewer cannot render block-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/braille-bits-dark.svg">
  <img src="docs/media/diagrams/braille-bits-light.svg" alt="A two by four grid of Braille dot bits: left column 0x01, 0x02, 0x04, 0x40 from top to bottom; right column 0x08, 0x10, 0x20, 0x80.">
</picture>

</details>

**Cost.** A 200 × 20-cell area chart takes 16–34 ns per cell. **Tests.** A property test checks that
every Bresenham line lights both endpoints and is connected.

### Colour: OKLab gradients and 256-colour fallback

**Why.** Interpolating sRGB values makes the middle of a gradient dull: halfway from blue to yellow,
sRGB gives pure grey.

**Principle.** Gradients are interpolated in OKLab[^oklab], a perceptual space in which lightness $L$
is a coordinate, so it changes linearly between stops. Each gradient is baked once into a 256-entry
lookup table, so a lookup per cell is an index. The chart plots $L$ along blue → yellow, the case
the test `oklab_midpoint_is_not_muddy` checks (at the midpoint OKLab keeps chroma 0.077; sRGB has
0.000):

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","xyChart":{"backgroundColor":"transparent","titleColor":"#737B96","xAxisLabelColor":"#737B96","xAxisTitleColor":"#737B96","xAxisTickColor":"#8B93B0","xAxisLineColor":"#8B93B0","yAxisLabelColor":"#737B96","yAxisTitleColor":"#737B96","yAxisTickColor":"#8B93B0","yAxisLineColor":"#8B93B0","plotColorPalette":"#3B82F6, #8B5CF6, #EA580C, #16A34A, #0891B2, #D97706, #DC2626, #A855F7"}}}}%%
xychart-beta
    title "OKLab lightness along blue → yellow (blue: sRGB mix, violet: OKLab mix)"
    x-axis "position along the gradient" [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]
    y-axis "L" 0.4 --> 1.0
    line [0.452, 0.436, 0.442, 0.475, 0.532, 0.600, 0.670, 0.743, 0.820, 0.896, 0.968]
    line [0.452, 0.504, 0.555, 0.607, 0.658, 0.710, 0.762, 0.813, 0.865, 0.916, 0.968]
```

<details>
<summary>Static image of this chart, if your viewer cannot render xychart-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/oklab-lightness-dark.svg">
  <img src="docs/media/diagrams/oklab-lightness-light.svg" alt="Line chart of OKLab lightness from blue to yellow: the sRGB mix first dips from 0.45 to 0.44 and reaches only 0.60 at the midpoint; the OKLab mix rises linearly from 0.45 to 0.97, reaching 0.71 at the midpoint.">
</picture>

</details>

When the terminal can't show 24-bit colour, a single post-pass ([`ColorDepth::apply`](crates/omni-tui/src/ui/theme.rs))
maps every RGB value in the finished buffer to the nearest xterm-256 entry, comparing the 6 × 6 × 6
cube against the 24-step grey ramp under the redmean distance, with $\bar{r} = (r_1 + r_2)/2$:

$$\Delta^2 = \frac{(512 + \bar{r})\,\Delta R^2}{256} + 4\,\Delta G^2 + \frac{(767 - \bar{r})\,\Delta B^2}{256}$$

Widgets never know which depth they are drawing for.

**Tests.** Sample colours (black, white, grey and three theme colours) round-trip through OKLab
exactly; gradients hit their stops; black, white, red and mid-grey map to the expected xterm entries
(16, 231, 196, 244).

### Rendering and SVG export

**Why.** The screenshots in a README usually drift from the product. Here they cannot, because they
come from the same function.

**Principle.** No chart widgets come from a library: every panel is drawn cell by cell into ratatui's
`Buffer` by hand-written widgets in [`widgets.rs`](crates/omni-tui/src/ui/widgets.rs). The finished
buffer then goes to one of three places.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart LR
    model["&Model"] --> view["ui::view<br/>layout · widgets · theme"]
    view --> buf["ratatui Buffer<br/>cells of glyph + fg + bg"]
    buf --> depth{"ColorDepth"}
    depth -->|"TrueColor"| out
    depth -->|"Ansi256 post-pass"| out
    out(( )) --> term["terminal<br/>diffed, only changed cells"]:::io
    out --> test["TestBackend<br/>unit tests, benches"]:::tui
    out --> svg["svg::to_svg<br/>runs merged into text spans<br/>block glyphs → exact rects"]:::io
    class model,view,buf tui
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

- The **per-core heatmap** packs two cores per character row with `▀` and independent foreground and
  background colours. With more cores than pixel rows, neighbours merge by their *maximum*, so one
  pegged core is never averaged away.
- **Layouts degrade by whole words.** Below 60 × 16 a message asks for a larger terminal; below
  120 × 34 the compact layout keeps CPU, memory, network and processes. A panel's right-hand title is
  dropped rather than allowed to collide with the left one.
- **SVG export** places every run with an explicit `textLength` on an 8.4 × 18 px cell grid and draws
  full, half, quadrant and eighth blocks as `<rect>`s, so fills tile without seams at any zoom.

**Tests.** `exports_a_deterministic_svg` in [`tests/cli.rs`](crates/omni-tui/tests/cli.rs) renders the
same SVG twice and compares bytes; widget tests read cells back out of a `TestBackend`.

### Signals that cannot hit the wrong process

**Why.** PIDs are reused. Between choosing a process and confirming the kill, the original can exit
and an unrelated process can receive its number.

**Principle.** A process's identity is `ProcessKey { pid, start_time }`. The confirmation prompt
captures that key when it opens, so neither a re-sort nor a new process can redirect it, and
[`signal::terminate`](crates/omni-collect/src/signal.rs) re-reads the start time immediately before
signalling.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","actorBkg":"#141829","actorBorder":"#5EE7FF","actorTextColor":"#E4E9F5","actorLineColor":"#8B93B0","signalColor":"#8B93B0","signalTextColor":"#737B96","labelBoxBkgColor":"#262E52","labelBoxBorderColor":"#8B93B0","labelTextColor":"#E4E9F5","loopTextColor":"#737B96","noteBkgColor":"#3B2F6B","noteTextColor":"#F5EEFF","noteBorderColor":"#8B5CF6","activationBkgColor":"#0E3A4A","activationBorderColor":"#5EE7FF","sequenceNumberColor":"#0B0D17"}}}%%
sequenceDiagram
    actor U as You
    participant M as Model
    participant R as Runtime
    participant K as signal::terminate
    participant OS as Operating system
    U->>M: x on the selected row
    M->>M: Mode::Confirm(target = pid 4242, start 1734567)
    Note over M: refused in demo, replay and time travel
    U->>M: y (or K)
    M-->>R: Effect::Signal(target, Graceful or Forceful)
    R->>K: terminate(key, how)
    K->>OS: refresh pid 4242, read its start time
    alt start time still 1734567
        K->>OS: SIGTERM (SIGKILL for K)
        K-->>R: Delivered, or Denied
    else gone or reused
        K-->>R: Gone, nothing sent
    end
    R->>M: Msg::Signalled(outcome) → footer message
```

**Tests.** `only_signals_the_original_process` (Unix) spawns a child and checks that an impostor key
with the same PID but another start time gets `Gone`; `kill_flow_targets_the_process_chosen_before_the_resort`
and `signals_are_refused_outside_live_mode` cover the reducer, and the state machine asserts that a
synthetic machine can never be signalled.

### The process table and tree

**Why.** Re-sorting ~800 processes every second must not move the selection to a different process,
and a tree must stay legible when a search hides most of it.

**Principle.** [`ProcessView`](crates/omni-tui/src/app/procs.rs) never copies processes. Each `Row` is
a 24-byte record: an index into the snapshot, a depth, and the tree guides packed into a `u64` (bit
$d$ set means the ancestor at depth $d+1$ has a later sibling, so up to 63 levels are drawn with
`│ ├─ └─`). The selection is a `ProcessKey`, not a row number, so it follows the process through
re-sorts. In tree view, ancestors of matching rows stay visible, marked as context.

**Tests.** Selection survives re-sorting by identity; the state machine checks after every step that
the selected row *is* the selected process.

### The synthetic workstation

**Why.** Screenshots, tests and newcomers need a machine that is busy, varied and identical every
time.

**Principle.** [`SyntheticSource`](crates/omni-collect/src/synthetic.rs) is a 12-core, 32 GiB
"workstation" running 32 resident processes, driven by a PCG-XSH-RR generator (stream `0x0DD5EED5`)
and fractal value noise. A compile storm starts every 75 s and lasts 22 s, fanning out `rustc`
children under `cargo`; load averages decay with the kernel's constants $e^{-1/60}$, $e^{-1/300}$ and
$e^{-1/900}$ per second. Its clock starts at 2026-01-05 09:00 UTC and advances one second per sample,
so a seed fully determines a session. This is seed 42's total CPU, every second sample:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","xyChart":{"backgroundColor":"transparent","titleColor":"#737B96","xAxisLabelColor":"#737B96","xAxisTitleColor":"#737B96","xAxisTickColor":"#8B93B0","xAxisLineColor":"#8B93B0","yAxisLabelColor":"#737B96","yAxisTitleColor":"#737B96","yAxisTickColor":"#8B93B0","yAxisLineColor":"#8B93B0","plotColorPalette":"#3B82F6, #8B5CF6, #EA580C, #16A34A, #0891B2, #D97706, #DC2626, #A855F7"}}}}%%
xychart-beta
    title "Demo machine, seed 42: total CPU % over 240 samples"
    x-axis "sample" 0 --> 240
    y-axis "CPU %" 0 --> 100
    line [10,10,11,11,11,11,10,11,11,11,11,11,11,10,11,65,92,93,91,92,92,92,93,67,39,11,11,11,11,10,10,17,17,17,9,9,10,16,16,17,9,11,11,10,10,11,18,18,18,10,10,10,37,92,93,93,94,92,91,91,78,52,23,10,10,10,10,10,10,11,10,10,10,10,9,9,17,16,10,10,10,10,10,10,10,10,10,10,10,9,63,93,92,93,93,92,93,93,65,38,11,11,12,12,13,11,11,10,10,10,10,10,10,9,9,9,9,9,9,9]
```

<details>
<summary>Static image of this chart, if your viewer cannot render xychart-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/demo-cpu-dark.svg">
  <img src="docs/media/diagrams/demo-cpu-light.svg" alt="Line chart of the demo machine's total CPU: about 10 percent idle with small bumps, and three plateaus near 92 to 94 percent around samples 30, 105 and 180, the compile storms.">
</picture>

</details>

**Tests.** `Pcg32::new(42, 54)` reproduces the reference generator's first output, `0xa15c02b7`;
bounded integers from Lemire's method stay in range and are roughly uniform; noise is continuous and
bounded; the CLI test checks that two exports with the same seed are byte-identical.

### A correctly rounded square root without std

**Why.** `core` has no `sqrt` (it would be a libm call), and a σ that differs from `std` in the last
bit would make a `no_std` build disagree with a desktop build.

**Principle.** [`math::sqrt`](crates/omni-core/src/math.rs) halves the biased exponent in the IEEE-754
bit pattern for a first guess within a factor of two, then iterates Newton's method
$y \leftarrow \tfrac{1}{2}(y + x/y)$ until it stops decreasing. "Within an ulp" is not correctly
rounded, so a final step settles it exactly: $\sqrt{x}$ lies below the midpoint $m$ of two neighbouring
floats iff $x < m^2$, and $m^2$ is an integer of at most 110 bits, so the comparison is exact in
`u128`. Subnormals are first scaled by $2^{108}$ (an even power, so the root scales by exactly $2^{54}$).

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart LR
    x(["x"]) --> sp{"NaN, negative,<br/>±0, +∞?"}
    sp -->|"yes"| ret(["NaN or x"])
    sp -->|"no"| sub{"subnormal?"}
    sub -->|"yes"| sc["× 2¹⁰⁸"] --> g
    sub -->|"no"| g["guess from the<br/>exponent bits"]
    g --> nw["Newton until it<br/>stops decreasing"]
    nw --> fix["compare x with m²<br/>exactly in u128<br/>step to the neighbour"]
    fix --> un["undo the scale"] --> y(["√x, correctly rounded"]):::tui
    class g,nw,fix,sc,un core
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

**Tests.** A property test compares `sqrt` with `std` **bit for bit** on random bit patterns drawn from
the whole finite non-negative range, and a committed proptest regression
([`math.txt`](crates/omni-core/proptest-regressions/math.txt)) replays an input it once found
(≈ 1.99 × 10⁻²⁶⁵) on every run.

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ The `.omni` session format

A recording is a signature, a version byte, a checksummed header frame and a stream of checksummed
delta frames. It is small because each frame stores *changes* against the previous one, and lossless
because the values were quantised before they were encoded.

### What a snapshot is

Every frame encodes one `Snapshot` ([`model.rs`](crates/omni-collect/src/model.rs)); the header
encodes the `HostInfo` once.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","attributeBackgroundColorOdd":"#1B2036","attributeBackgroundColorEven":"#141829","rowOdd":"#1B2036","rowEven":"#141829"}}}%%
erDiagram
    HostInfo ||--o{ Snapshot : "header of"
    Snapshot ||--|| CpuSample : cpu
    Snapshot ||--|| MemorySample : memory
    Snapshot ||--|| NetworkSample : network
    Snapshot ||--o{ DiskSample : disks
    Snapshot ||--o{ SensorSample : sensors
    Snapshot ||--o{ ProcessSample : processes
    ProcessSample }o--o| ProcessSample : "parent pid"
    HostInfo {
        string hostname
        string os
        string kernel
        string cpu_brand
        u32 logical_cores
        u32_opt physical_cores
        u64 total_memory
        u32_opt observer_pid
    }
    Snapshot {
        u64 timestamp_ms
        u64 uptime
        u32 collect_us
    }
    CpuSample {
        f32_vec per_core "0.01 % steps"
        f32 total "0.01 % steps"
        f32_x3 load "0.01 steps"
    }
    MemorySample {
        u64 used
        u64 total
        u64 swap_used
        u64 swap_total
    }
    NetworkSample {
        u64 rx_rate "B/s"
        u64 tx_rate "B/s"
        u64 rx_total
        u64 tx_total
    }
    DiskSample {
        string name
        string mount
        u64 used
        u64 total
    }
    SensorSample {
        string label
        f32 celsius "0.1 °C steps"
    }
    ProcessSample {
        u32 pid PK
        u64 start_time PK
        u32_opt parent
        string name
        f32 cpu "0.01 % steps"
        u64 memory
        enum state
    }
```

### The header, byte by byte

This is the real start of a two-frame demo recording (`synth -- two.omni 2 42`); one cell is one
byte, and the numbers are byte offsets.

```mermaid
%%{init: {"theme":"dark","themeVariables":{"fontSize":"15px","primaryTextColor":"#737B96","background":"#141829"}}}%%
packet-beta
title "two.omni: signature and header frame (bytes 0 to 108)"
0-7: "magic OMNI 0x89 REC"
8: "v1"
9: "95"
10: "9"
11-19: "hostname: omni-demo"
20: "22"
21-42: "os: Linux 6.12 (synthetic)"
43: "11"
44-54: "kernel: 6.12.0-omni"
55: "39"
56-94: "cpu_brand, 39 bytes"
95: "12"
96: "7"
97-102: "total_memory: 2^35"
103-104: "pid+1"
105-108: "CRC-32 LE"
```

<details>
<summary>Static image of this diagram, if your viewer cannot render packet-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/omni-header-dark.svg">
  <img src="docs/media/diagrams/omni-header-light.svg" alt="Byte layout of the header: 8 bytes of magic, a version byte, a one-byte length of 95, then length-prefixed hostname, OS, kernel and CPU brand strings, the logical core count, physical cores plus one, total memory as a 6-byte varint, the observer PID plus one as a 2-byte varint, and a 4-byte little-endian CRC-32.">
</picture>

</details>

```text
00000000: 4f4d 4e49 8952 4543 015f 096f 6d6e 692d  OMNI.REC._.omni-
00000010: 6465 6d6f 164c 696e 7578 2036 2e31 3220  demo.Linux 6.12
00000020: 2873 796e 7468 6574 6963 290b 362e 3132  (synthetic).6.12
00000030: 2e30 2d6f 6d6e 6927 5379 6e74 6865 7469  .0-omni'Syntheti
00000040: 6320 576f 726b 7374 6174 696f 6e20 3132  c Workstation 12
00000050: 2d43 6f72 6520 4020 342e 3620 4748 7a0c  -Core @ 4.6 GHz.
00000060: 0780 8080 8080 0186 0caf 3b65 c793 0880  ..........;e....
```

`0x0c` is 12 logical cores; `0x07` is 6 physical cores plus one (zero would mean "unknown");
`80 80 80 80 80 01` is the LEB128 encoding of 2³⁵ bytes (32 GiB); `86 0c` is 1541 + 1. The CRC
`af 3b 65 c7` is `0xC7653BAF` little-endian, the IEEE CRC-32 of the 95 payload bytes. The first data
frame follows with length `93 08` (1 043 bytes, self-contained because it has no predecessor), and the
second is only 272 bytes.

### Inside a frame

A data frame has the same envelope, `len ‖ payload ‖ crc32(payload)`. Its payload is a fixed
sequence of fields; `Δ` marks a zig-zag varint of the change since the previous frame.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
block-beta
    columns 3
    time["time<br/>Δ timestamp_ms · Δ uptime · collect_us"]:1
    cpu["CPU<br/>ncores · Δ per core · total · load × 3"]:1
    mem["memory<br/>Δ used · total · Δ swap · swap_total"]:1
    net["network<br/>rx_rate · tx_rate · Δ rx_total · Δ tx_total"]:1
    disk["disks<br/>n · (name, mount, used, total) × n"]:1
    sens["sensors<br/>n · (label, tenths of °C) × n"]:1
    procs["processes, sorted by PID<br/>n · (Δ pid, tag, known: Δ cpu, Δ memory · new: parent+1, name, start_time, cpu, memory) × n"]:3
    classDef scalar fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef list fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef hot fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    class time,cpu,mem,net scalar
    class disk,sens list
    class procs hot
```

<details>
<summary>Static image of this diagram, if your viewer cannot render block-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/omni-frame-dark.svg">
  <img src="docs/media/diagrams/omni-frame-light.svg" alt="The frame payload in order: time fields, CPU fields, memory fields, network fields, the disk list, the sensor list, and the PID-sorted process list, which takes most of the bytes.">
</picture>

</details>

Processes are where the bytes are, so they get the most care. A process counts as *known* when the
previous frame had the same PID with the same start time, parent and name:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart LR
    p(["next process,<br/>PID-sorted"]) --> gap["ivarint PID gap<br/>usually 1 byte"]
    gap --> known{"same pid, start_time,<br/>parent and name<br/>as last frame?"}
    known -->|"yes"| k["tag 0b1000 | state<br/>ivarint Δ cpu · ivarint Δ memory<br/>≈ 4 bytes"]:::tui
    known -->|"no"| n["tag state<br/>uvarint parent+1 · string name<br/>uvarint start_time · cpu · memory"]:::io
    n --> str{"name in the<br/>string table?"}
    str -->|"yes"| id["uvarint id"]
    str -->|"no"| def["uvarint id = table length<br/>then the UTF-8 bytes, once"]
    class p,gap collect
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

<details>
<summary>The complete field reference</summary>

All integers are LEB128 varints: `uvarint` is unsigned; `ivarint` is zig-zag signed,
$z = (v \ll 1) \oplus (v \gg 63)$. A `string` written with `put_str` is `uvarint length ‖ UTF-8`.
An interned `string` is `uvarint id`, followed by a `put_str` only when the id equals the table's
current length. Percentages are stored as integers in hundredths ($q = \text{round}(100\,x)$),
temperatures in tenths, load averages in hundredths.

#### File

| Offset | Size | Field | Value |
|---|---|---|---|
| 0 | 8 | magic | `4F 4D 4E 49 89 52 45 43` ("OMNI\x89REC") |
| 8 | 1 | version | `01` |
| 9 | varint | header length *L* | |
| … | *L* | header payload | see below |
| … | 4 | CRC-32 of the header payload | little-endian |
| … | | frames | `uvarint len ‖ payload ‖ crc32` until end of file |

#### Header payload

| Field | Encoding |
|---|---|
| hostname, os, kernel, cpu_brand | `put_str` each |
| logical_cores | uvarint |
| physical_cores | uvarint, value + 1 (0 = unknown) |
| total_memory | uvarint, bytes |
| observer_pid | uvarint, value + 1 (0 = none) |

#### Frame payload

| # | Field | Encoding |
|---:|---|---|
| 1 | timestamp_ms | ivarint Δ |
| 2 | uptime | ivarint Δ |
| 3 | collect_us | uvarint |
| 4 | ncores | uvarint |
| 5 | per-core CPU | ivarint per core: $q_i - q_i^{\text{prev}}$ if the core count is unchanged, else $q_i - 0$ |
| 6 | total CPU | uvarint $q$ |
| 7 | load averages | 3 × uvarint, hundredths |
| 8 | memory used | ivarint Δ |
| 9 | memory total | uvarint |
| 10 | swap used | ivarint Δ |
| 11 | swap total | uvarint |
| 12 | rx_rate, tx_rate | uvarint each, B/s |
| 13 | rx_total, tx_total | ivarint Δ each |
| 14 | disks | uvarint *n*, then per disk: interned name, interned mount, uvarint used, uvarint total |
| 15 | sensors | uvarint *n*, then per sensor: interned label, ivarint tenths of °C |
| 16 | processes | uvarint *n*, then per process (ascending PID): ivarint PID gap, tag byte, then the known or new record below |

#### Process record

| Tag | Then |
|---|---|
| `0b1000 \| state` (known) | ivarint $q_{\text{cpu}} - q^{\text{prev}}_{\text{cpu}}$, ivarint Δ memory |
| `state` (new) | uvarint parent + 1, interned name, uvarint start_time, uvarint $q_{\text{cpu}}$, uvarint memory |

`state` is 0 Running, 1 Sleeping, 2 Idle, 3 Stopped, 4 Zombie, 5 Unknown. A walk-through of a real
file, byte by byte, is in [`docs/omni-format.md`](docs/omni-format.md), and
[`omni_decode.py`](docs/media/tools/omni_decode.py), a decoder written only from this table and sharing
no code with omni, decodes the demo hour and a real macOS recording to their last byte with every CRC
matching.

</details>

### Reading a damaged file

A damaged recording is never all-or-nothing: whatever the tail, every frame before it has already been
yielded, and the reader reports exactly how the file ended.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart TB
    open(["RecordingReader::new(bytes)"]) --> magic{"magic and<br/>version?"}
    magic -->|"no magic"| e1["OpenError::NotARecording"]:::bad
    magic -->|"other version"| e2["OpenError::UnsupportedVersion"]:::bad
    magic -->|"ok"| hdr{"header frame<br/>CRC and decode?"}
    hdr -->|"fails"| e3["OpenError::Header"]:::bad
    hdr -->|"ok"| next{"bytes left?"}
    next -->|"none"| clean["Tail::Clean"]:::tui
    next -->|"yes"| frame["len ‖ payload ‖ crc"]
    frame -->|"ran out of bytes"| trunc["Tail::Truncated<br/>a crash mid-write"]:::io
    frame -->|"CRC mismatch"| crc["Tail::Corrupt(Checksum)"]:::bad
    frame -->|"invalid value or<br/>trailing bytes"| dec["Tail::Corrupt(Decode)"]:::bad
    frame -->|"ok"| yield["yield Snapshot"]:::collect
    yield --> next
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

> [!IMPORTANT]
> The decoder trusts nothing. Every count is checked against the bytes that remain before anything
> is allocated (`Reader::len` requires a minimum size per element), every decoded delta is added with
> `checked_` arithmetic, a varint may not exceed 64 bits, strings must be UTF-8, a string id may not
> skip ahead of the table, and a frame with bytes left over after its last field is rejected.

**Why `0x89`?** Borrowed from PNG: a transport that strips the eighth bit turns the signature into
something else, so the damage is caught at the first byte rather than deep inside a frame. Frames are
written with one `write_all` and a flush, so a crash leaves at most one partial frame at the end.

### Where the bytes go

Measured on two recordings: the 33–46-process demo hour, and a 31-second `omni -r` capture of a real
Mac with 783–801 processes (mean 790) and 10 cores. "Context-free" encodes each frame with a fresh
encoder: no previous frame to diff against and no string table.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"},"themeCSS":".link{mix-blend-mode:normal !important;stroke-opacity:.5}","sankey":{"showValues":true,"linkColor":"source","nodeAlignment":"justify","width":800,"height":360}}}%%
sankey-beta
context-free frame,removed by delta coding,17424
context-free frame,omni frame,3421
omni frame,processes,3231
omni frame,disks and sensors,128
omni frame,scalars and timestamps,38
omni frame,per-core CPU,18
omni frame,framing,6
```

<details>
<summary>Static image of this diagram, if your viewer cannot render sankey-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/frame-bytes-dark.svg">
  <img src="docs/media/diagrams/frame-bytes-light.svg" alt="Sankey diagram of a real Mac frame: of 20 845 bytes context-free, delta coding removes 17 424 and leaves 3 421, of which processes take 3 231, disks and sensors 128, scalars 38, per-core CPU 18 and framing 6.">
</picture>

</details>

| Steady-state frame, framed (mean, frame 0 excluded) | Demo machine | Real Mac |
|---|---:|---:|
| Context-free encoding | 1 110.8 B | 20 844.8 B |
| **`.omni` delta frame** | **355.1 B (3.1× smaller)** | **3 420.9 B (6.1× smaller)** |
| ↳ processes | 231.9 B | 3 230.9 B (4.1 B per process) |
| ↳ disks and sensors | 51.0 B | 128.0 B |
| ↳ scalars and timestamps | 45.3 B | 38.4 B |
| ↳ per-core CPU | 20.9 B | 17.5 B |
| ↳ framing (2-byte length varint, CRC-32) | 6.0 B | 6.0 B |

At 1 Hz, the Mac's frames come to about 11.7 MiB an hour; the demo hour is 1.2 MiB. Each section's
cost is measured by re-encoding the stream without that section, using
[`measure`](docs/media/tools/capture/src/main.rs) in the capture tool:

```sh
cd docs/media/tools/capture && cargo run --release -- measure /path/to/recording.omni
```

> [!NOTE]
> The Mac numbers come from one 31-frame recording of one laptop (Apple M4, macOS 26.6.2). They will
> differ on another machine: the ratio depends mostly on how many processes change identity between
> samples.

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Reference

Every flag, environment variable, key and mouse action, as implemented in
[`cli.rs`](crates/omni-tui/src/cli.rs) and [`app/mod.rs`](crates/omni-tui/src/app/mod.rs).

### Command line

| Flag | Default | Accepts | What it does |
|---|---|---|---|
| `-i`, `--interval <ms>` | `1000` | 100 – 60 000 | sampling interval |
| `--demo` | off | | observe the deterministic synthetic workstation; conflicts with `--replay` |
| `--seed <n>` | `42` | u64 | seed for `--demo` |
| `-r`, `--record <file>` | | path | tee every sample into a `.omni` recording; conflicts with `--replay` |
| `--replay <file>` | | path | play a recording back at its recorded cadence |
| `--speed <x>` | `1` | number | playback multiplier; zero, negative or NaN means 1 |
| `--history <n>` | `600` | 16 – 100 000 | samples kept for charts and time travel |
| `-t`, `--theme <name>` | `nebula` | `nebula` `aurora` `ember` `paper` | colour theme |
| `--tree` | off | | start in process-tree view |
| `--sort <key>` | `cpu` | `cpu` `mem` `pid` `name` | initial sort column |
| `--color <depth>` | `auto` | `auto` `truecolor` `256` | colour depth |
| `--export-svg <file>` | | path | render one frame headlessly and exit (synthetic source unless `--replay`) |
| `--frames <n>` | `150` | | samples to collect before `--export-svg` renders |
| `--rewind <n>` | `0` | | samples to travel back before rendering |
| `--size <COLSxROWS>` | `164x50` | ≥ `20x8`; `x`, `X` or `×` | terminal size for `--export-svg` |
| `--inspect <file>` | | path | print a statistical summary of a recording and exit; conflicts with `--replay`, `--record`, `--export-svg` |
| `-h`, `--help` · `-V`, `--version` | | | |

### Environment

| Variable | Effect |
|---|---|
| `COLORTERM` | containing `truecolor` or `24bit` selects truecolor under `--color auto` |
| `TERM_PROGRAM=Apple_Terminal` | selects the 256-colour palette under `--color auto` (Terminal.app mangles 24-bit escapes) |
| `OMNI_MONKEY_CASES` | number of random sessions in the state-machine test (default 24; CI uses 2 000) |

### Keyboard and mouse

<table>
<tr>
<td valign="top">

#### Processes

| Key | Action |
|---|---|
| <kbd>↑</kbd> <kbd>↓</kbd> · <kbd>k</kbd> <kbd>j</kbd> | select |
| <kbd>PgUp</kbd> <kbd>PgDn</kbd> | ± 10 rows |
| <kbd>g</kbd> <kbd>G</kbd> | top / bottom |
| <kbd>/</kbd> | fuzzy search |
| <kbd>s</kbd> | cycle sort |
| <kbd>c</kbd> <kbd>m</kbd> <kbd>p</kbd> <kbd>n</kbd> | sort by cpu / mem / pid / name |
| <kbd>t</kbd> | process tree |
| <kbd>x</kbd> <kbd>X</kbd> <kbd>K</kbd> <kbd>Delete</kbd> | signal prompt |

</td>
<td valign="top">

#### Time travel

| Key | Action |
|---|---|
| <kbd>space</kbd> | pause / resume |
| <kbd>←</kbd> <kbd>→</kbd> · <kbd>h</kbd> <kbd>l</kbd> | step one sample |
| <kbd>Shift</kbd>+<kbd>←</kbd> <kbd>→</kbd> · <kbd>H</kbd> <kbd>L</kbd> | step ten |
| <kbd>Home</kbd> | oldest sample |
| <kbd>End</kbd> | back to live |
| <kbd>Esc</kbd> | back to live, or clear the filter |

</td>
<td valign="top">

#### View

| Key | Action |
|---|---|
| <kbd>+</kbd> <kbd>=</kbd> · <kbd>-</kbd> <kbd>_</kbd> | interval up / down |
| <kbd>T</kbd> | next theme |
| <kbd>?</kbd> <kbd>F1</kbd> | help |
| <kbd>q</kbd> | quit |
| <kbd>Ctrl</kbd>+<kbd>C</kbd> | quit, from any mode |

</td>
</tr>
</table>

| In the search box | | In the signal prompt | |
|---|---|---|---|
| <kbd>Enter</kbd> | keep the filter | <kbd>y</kbd> <kbd>Y</kbd> <kbd>Enter</kbd> | SIGTERM |
| <kbd>Esc</kbd> | clear it | <kbd>K</kbd> | SIGKILL |
| <kbd>Backspace</kbd> · <kbd>Ctrl</kbd>+<kbd>W</kbd> · <kbd>Ctrl</kbd>+<kbd>U</kbd> | delete a character, word, line | <kbd>Esc</kbd> <kbd>n</kbd> <kbd>N</kbd> <kbd>q</kbd> | cancel |
| <kbd>↑</kbd> <kbd>↓</kbd> | move the selection | | |

**Mouse.** Click a process row to select it; click a chart to seek there; scroll over the table to
move three rows; scroll over a chart to step one sample.

> [!WARNING]
> Interval keys are refused during `--replay`, which always plays at its recorded cadence (use
> `--speed`).

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Performance

What each part costs, on what machine, and how to measure it yourself.

**Environment.** Apple M4 MacBook Air (`Mac16,12`, 10 cores), macOS 26.6.2, rustc 1.87.0, Criterion
0.5.1, `bench` profile (release with debug info), measured 2026-12-21.

```sh
cargo bench --locked -p omni-core --bench core -p omni-collect --bench codec -p omni-tui --bench frame
```

> [!WARNING]
> Both runs below shared the machine with an unrelated process using up to six cores (load average
> 27–73), and the two runs differ by up to 2×. Read them as an order of magnitude, and re-run on an
> idle machine before comparing.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","xyChart":{"backgroundColor":"transparent","titleColor":"#737B96","xAxisLabelColor":"#737B96","xAxisTitleColor":"#737B96","xAxisTickColor":"#8B93B0","xAxisLineColor":"#8B93B0","yAxisLabelColor":"#737B96","yAxisTitleColor":"#737B96","yAxisTickColor":"#8B93B0","yAxisLineColor":"#8B93B0","plotColorPalette":"#3B82F6, #8B5CF6, #EA580C, #16A34A, #0891B2, #D97706, #DC2626, #A855F7"}}}}%%
xychart-beta horizontal
    title "Nanoseconds per item, run 1 and run 2 (lower is better)"
    x-axis ["Ring push · 1", "Ring push · 2", "SlidingMax 600 · 1", "SlidingMax 600 · 2", "Welford · 1", "Welford · 2", "P² p99 · 1", "P² p99 · 2", "Braille cell · 1", "Braille cell · 2", "SpikeDetector · 1", "SpikeDetector · 2", "fuzzy gchrnd · 1", "fuzzy gchrnd · 2", "fuzzy c · 1", "fuzzy c · 2"]
    y-axis "ns" 0 --> 90
    bar [6.05, 5.45, 6.64, 9.34, 7.58, 13.04, 9.98, 18.06, 15.65, 34.43, 28.25, 58.96, 58.95, 72.21, 63.8, 86.83]
```

<details>
<summary>Static image of this chart, if your viewer cannot render xychart-beta</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/bench-ns-dark.svg">
  <img src="docs/media/diagrams/bench-ns-light.svg" alt="Horizontal bar chart of nanoseconds per item for two runs: ring push 6.1 and 5.5, SlidingMax 6.6 and 9.3, Welford 7.6 and 13.0, P-squared 10.0 and 18.1, Braille cell 15.7 and 34.4, SpikeDetector 28.3 and 59.0, fuzzy gchrnd 59.0 and 72.2, fuzzy c 63.8 and 86.8.">
</picture>

</details>

| Benchmark | Work | Run 1 median | Run 2 median | Per item |
|---|---|---:|---:|---:|
| `Ring::push`, capacity 600 | 10 000 samples | 60.6 µs | 54.5 µs | 5.5–6.1 ns |
| `SlidingMax`, window 600 | 10 000 samples | 66.4 µs | 93.4 µs | 6.6–9.3 ns |
| `Welford::push` | 10 000 samples | 75.8 µs | 130.4 µs | 7.6–13.0 ns |
| `P2Quantile`, p99 | 10 000 samples | 99.8 µs | 180.6 µs | 10.0–18.1 ns |
| `SpikeDetector::observe` | 10 000 samples | 282.5 µs | 589.6 µs | 28–59 ns |
| `FuzzyMatcher::score`, `c` / `chr` / `gchrnd` | 1 000 names | 63.8 / 79.9 / 59.0 µs | 86.8 / 66.8 / 72.2 µs | 59–87 ns |
| `BrailleCanvas` area chart | 200 × 20 cells | 62.6 µs | 137.7 µs | 16–34 ns per cell |
| `.omni` encode | 600 frames | 1.75 ms | 1.50 ms | 2.5–2.9 µs per frame |
| `.omni` decode + CRC check | 600 frames | 2.33 ms | 3.24 ms | 3.9–5.4 µs per frame |
| `Model::update(Sample)` | 1 snapshot into a 600-sample history | 5.2 µs | 7.0 µs | |
| full `view` + buffer diff, 120 × 36 | 1 frame | 0.23 ms | 0.33 ms | |
| full `view` + buffer diff, 200 × 60 | 1 frame | 0.94 ms | 0.80 ms | |

**The budget.** At the default 1 Hz, the UI thread spends about 1 ms per second: one reducer call
(5–7 µs) and one full 200 × 60 frame (0.80–0.94 ms). The expensive part of a live sample is the
operating system: refreshing ~790 processes through `sysinfo` took 96 ms of wall time on average on
the laptop above (p50 96.5 ms, max 155 ms). That cost lands on the sampler's own thread, which is the
reason it has one; the storage panel shows it as `collect`, and the header shows omni's own CPU,
memory and frame-time p99 while it runs. Headless SVG renders have no terminal to time, so they leave
the frame time out rather than invent one.

The release binary is 1 554 048 bytes (1.5 MB) after fat LTO, one codegen unit and stripping.

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Quality and correctness

128 tests, 18 of them property-based, 3 fuzz targets and a seven-job CI, arranged so that each layer
catches what the one below cannot.

```sh
cargo test --workspace --all-targets --locked     # 117 unit, property and integration tests
cargo test --workspace --doc --locked             # 11 doctests
OMNI_MONKEY_CASES=2000 cargo test --profile deep -p omni-tui --test state_machine
```

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","quadrant1Fill":"#064E3B","quadrant2Fill":"#3B0F6B","quadrant3Fill":"#141829","quadrant4Fill":"#0E3A4A","quadrant1TextFill":"#ECFDF5","quadrant2TextFill":"#F5EEFF","quadrant3TextFill":"#E4E9F5","quadrant4TextFill":"#E0FBFF","quadrantPointFill":"#FBBF24","quadrantPointTextFill":"#E4E9F5","quadrantXAxisTextFill":"#737B96","quadrantYAxisTextFill":"#737B96","quadrantTitleFill":"#737B96","quadrantInternalBorderStrokeFill":"#4A526E","quadrantExternalBorderStrokeFill":"#8B93B0"}}}%%
quadrantChart
    title Seven kinds of tests by scope and input
    x-axis One function --> Whole program
    y-axis Hand-picked inputs --> Generated inputs
    quadrant-1 Generated, end to end
    quadrant-2 Generated, in isolation
    quadrant-3 Examples, in isolation
    quadrant-4 Examples, end to end
    Doctests: [0.08, 0.1]
    Unit tests: [0.22, 0.24]
    Property tests: [0.2, 0.78]
    Fuzz targets: [0.4, 0.93]
    State machine: [0.72, 0.86]
    Replay equivalence: [0.76, 0.38]
    CLI tests: [0.84, 0.14]
```

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","pie1":"#3B82F6","pie2":"#8B5CF6","pie3":"#EA580C","pie4":"#16A34A","pie5":"#0891B2","pie6":"#D97706","pie7":"#DC2626","pie8":"#A855F7","pieTitleTextColor":"#737B96","pieSectionTextColor":"#FFFFFF","pieLegendTextColor":"#737B96","pieStrokeColor":"#0D1117","pieStrokeWidth":"1px","pieOuterStrokeColor":"#8B93B0","pieOuterStrokeWidth":"1px","pieOpacity":"1"}}}%%
pie showData
    title 128 tests, by suite
    "omni-core unit and property" : 48
    "omni-tui unit" : 42
    "omni-collect unit and property" : 21
    "doctests" : 11
    "integration: CLI 4, replay 1, state machine 1" : 6
```

### Property tests and their oracles

Each property pits an algorithm against a naive oracle or an invariant; proptest shrinks any failure
to a minimal case and commits its seed.

| Module | Property | Oracle or invariant |
|---|---|---|
| [`ring`](crates/omni-core/src/ring.rs) | `behaves_like_bounded_deque` | a `VecDeque` trimmed to capacity |
| [`window`](crates/omni-core/src/window.rs) | `matches_brute_force` | a scan of the last *w* values |
| [`stats`](crates/omni-core/src/stats.rs) | `welford_matches_two_pass` · `merge_is_equivalent_to_concatenation` · `ewma_stays_within_observed_range` | two-pass variance; one Welford over the concatenation; min and max |
| [`quantile`](crates/omni-core/src/quantile.rs) | `estimate_is_bounded_by_extremes` · `markers_stay_sorted` | observed min and max; marker order |
| [`fuzzy`](crates/omni-core/src/fuzzy.rs) | `positions_spell_the_needle` · `non_subsequences_never_match` | the needle itself; a disjoint alphabet |
| [`braille`](crates/omni-core/src/braille.rs) | `line_lights_both_endpoints_and_is_connected` | geometry |
| [`math`](crates/omni-core/src/math.rs) | `sqrt_is_correctly_rounded` · `abs_matches_std` | `f64::sqrt` and `f64::abs`, bit for bit |
| [`codec`](crates/omni-core/src/codec.rs) | `uvarint_roundtrip` · `mixed_stream_roundtrip` · `decoder_never_panics` | identity; no panic |
| [`recording`](crates/omni-collect/src/recording.rs) | `arbitrary_sessions_roundtrip` · `garbage_never_panics` (128 cases each) | `decode(encode(s)) == s` over whole sessions; no panic |
| [`state_machine`](crates/omni-tui/tests/state_machine.rs) | `random_sessions_preserve_every_invariant` | the invariants below |

**The reducer under random abuse.** The state-machine test drives the model with long random
interleavings of keystrokes, clicks and scrolls (routed through the real hit map of the last rendered
frame), samples, ticks, source exhaustion and terminal resizes, renders after every step, and checks:
the cursor never dangles; the selected row *is* the selected process; the theme index stays in range;
history never exceeds its capacity; a synthetic machine is never signalled and its confirm prompt
never opens; nothing but <kbd>q</kbd> quits. On its first run it found a real bug
([`ca268a8`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/ca268a8)): `bool::then_some`
evaluates its argument eagerly, so `rows.len() - 1` underflowed whenever the table was empty, which
meant a search with no matches crashed debug builds. It is now a committed regression seed, and the
`deep` profile exists so that long randomised runs are fast *and* still trap on overflow.

### Fuzzing

| Target | Input | Must hold |
|---|---|---|
| [`decode_recording`](fuzz/fuzz_targets/decode_recording.rs) | arbitrary bytes; half of the inputs get a valid signature so the fuzzer reaches frame decoding | never panic, hang or over-allocate |
| [`fuzzy_match`](fuzz/fuzz_targets/fuzzy_match.rs) | a needle (≤ 16 chars) and a haystack (≤ 256) | match iff a naive folded subsequence test matches; positions strictly increase and spell the needle |
| [`varint`](fuzz/fuzz_targets/varint.rs) | arbitrary bytes | every decoded varint re-encodes to the same length and value, signed and unsigned; string decoding never panics |

```sh
rustup toolchain install nightly && cargo install cargo-fuzz
cd fuzz && cargo +nightly fuzz run decode_recording -- -max_total_time=60 -max_len=8192
```

### End-to-end equivalence

[`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs) records a demo session through
the real sampler thread, replays the file through a second sampler, and requires the two sessions to be
indistinguishable.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart LR
    syn["SyntheticSource"] --> s1["Sampler + recorder"]
    s1 --> m1["Model A"]
    s1 --> f[("session.omni")]:::io
    f --> rp["ReplaySource"] --> s2["Sampler"] --> m2["Model B"]
    m1 --> cmp{{"compare"}}
    m2 --> cmp
    cmp --> c1["host header"]:::tui
    cmp --> c2["every snapshot, bit for bit"]:::tui
    cmp --> c3["mean, p95, peak of<br/>CPU, memory, download"]:::tui
    cmp --> c4["anomaly titles, non-empty"]:::tui
    cmp --> c5["rendered process panel"]:::tui
    cmp --> c6["under 400 B per frame"]:::tui
    class syn,s1,rp,s2 collect
    class m1,m2 tui
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

### Continuous integration

Seven jobs run on every push to `main` and every pull request ([`ci.yml`](.github/workflows/ci.yml)),
with `RUSTFLAGS=-D warnings` and `RUSTDOCFLAGS=-D warnings`.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829"}}}%%
flowchart TB
    push(["push to main · pull request"]) --> lint & test & monkey & msrv & nostd & fuzz & bench
    lint["<b>fmt · clippy · doc</b><br/>pedantic, all targets"]
    subgraph test["test · all targets + doctests"]
        direction LR
        lin["ubuntu"] ~~~ mac["macOS"] ~~~ win["windows"]
    end
    monkey["<b>state machine</b><br/>2 000 random sessions<br/>--profile deep"]
    msrv["<b>MSRV</b><br/>cargo check on 1.87"]
    nostd["<b>no_std</b><br/>omni-core for<br/>thumbv7em-none-eabihf"]
    subgraph fuzz["fuzz · nightly · 60 s each"]
        direction LR
        fz1["decode_recording"] ~~~ fz2["fuzzy_match"] ~~~ fz3["varint"]
    end
    bench["<b>bench</b><br/>every suite compiles"]
    class lint,monkey,msrv,nostd,bench,lin,mac,win,fz1,fz2,fz3 tui
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef collect fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef core fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef io fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef ext fill:#141829,stroke:#4A526E,color:#C4CADB,stroke-dasharray:4 3
```

This is the latest run on `main` at the time of writing (run
[50771616667](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/runs/50771616667), UTC),
laid out in time:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","sectionBkgColor":"#8B93B01F","altSectionBkgColor":"#8B93B00A","sectionBkgColor2":"#8B93B01F","taskBkgColor":"#0E3A4A","taskBorderColor":"#5EE7FF","taskTextColor":"#E4E9F5","taskTextLightColor":"#E4E9F5","taskTextDarkColor":"#E4E9F5","taskTextOutsideColor":"#737B96","taskTextClickableColor":"#E4E9F5","activeTaskBkgColor":"#0E3A4A","activeTaskBorderColor":"#5EE7FF","doneTaskBkgColor":"#064E3B","doneTaskBorderColor":"#4ADE80","critBkgColor":"#4A0F1D","critBorderColor":"#FF4D6D","gridColor":"#4A526E","todayLineColor":"transparent"}}}%%
gantt
    title CI run 50771616667 on 5add7fa (minutes after 09:36)
    dateFormat HH:mm:ss
    axisFormat %M:%S
    section quick
    no_std            :done, 09:36:58, 09:37:08
    MSRV              :done, 09:36:59, 09:37:16
    ubuntu            :done, 09:36:58, 09:37:26
    lint (failed)     :crit, 09:36:59, 09:37:27
    section heavier
    state machine     :done, 09:37:09, 09:38:13
    bench             :done, 09:36:58, 09:38:25
    windows           :done, 09:36:54, 09:38:32
    macOS             :done, 09:41:55, 09:42:55
    section fuzz
    decode_recording  :done, 09:36:57, 09:38:44
    fuzzy_match       :done, 09:37:10, 09:39:18
    varint            :done, 09:36:58, 09:39:16
```

> [!WARNING]
> In that run every job passed except **lint**: a newer stable Clippy reports
> `clippy::needless_range_loop` at
> [`recording.rs:256`](crates/omni-collect/src/recording.rs#L256), and `-D warnings` turns it into a
> failure. The CI badge at the top shows the live status.

There is no Miri job: every crate forbids `unsafe`, so the code under test has no undefined behaviour
for it to find ([`282db5d`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/282db5d)).
Overflow is caught by debug-mode tests and by the `deep` profile.

### Decisions and the tests that hold them

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","requirementBackground":"#141829","requirementBorderColor":"#8B5CF6","requirementBorderSize":"1.5","requirementTextColor":"#E4E9F5","relationColor":"#8B93B0","relationLabelBackground":"#141829","relationLabelColor":"#E4E9F5"}}}%%
requirementDiagram
    requirement lossless {
        id: R1
        text: "a recording decodes to exactly what was sampled"
        risk: high
        verifymethod: test
    }
    requirement safe_signal {
        id: R2
        text: "a signal never reaches a reused PID"
        risk: high
        verifymethod: test
    }
    requirement cursor {
        id: R3
        text: "the time cursor never dangles"
        risk: medium
        verifymethod: test
    }
    requirement untrusted {
        id: R4
        text: "no input file can crash the decoder"
        risk: high
        verifymethod: test
    }
    requirement portable_math {
        id: R5
        text: "no_std sqrt equals std sqrt"
        risk: medium
        verifymethod: test
    }
    element roundtrip {
        type: "property test"
        docref: "recording.rs arbitrary_sessions_roundtrip"
    }
    element replay {
        type: "integration test"
        docref: "replay_equivalence.rs"
    }
    element impostor {
        type: "unit test"
        docref: "signal.rs only_signals_the_original_process"
    }
    element monkey {
        type: "property test"
        docref: "state_machine.rs"
    }
    element fuzzer {
        type: "libFuzzer"
        docref: "decode_recording"
    }
    element sqrt_prop {
        type: "property test"
        docref: "math.rs sqrt_is_correctly_rounded"
    }
    roundtrip - verifies -> lossless
    replay - verifies -> lossless
    impostor - verifies -> safe_signal
    monkey - verifies -> cursor
    monkey - verifies -> safe_signal
    fuzzer - verifies -> untrusted
    sqrt_prop - verifies -> portable_math
```

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Accessibility

What omni does for people who can't rely on colour, a mouse or a large screen, and what it does not
do yet.

| Need | What omni does |
|---|---|
| Colour-independent meaning | Event severity has a glyph as well as a colour (`•` info, `▲` warning, `◆` critical); anomalies are `▾` marks; the selected row has a bar in the left margin; sort direction is an arrow (`↓CPU%`). |
| Light backgrounds | The `paper` theme is designed for light terminals; `T` switches theme live. |
| Limited colour | `--color 256`, auto-selected for Apple Terminal; every RGB value is quantised in one post-pass. |
| No mouse | Every action has a key; the mouse is optional. <kbd>?</kbd> lists every binding. |
| Small terminals | A compact layout below 120 × 34 and a clear message below 60 × 16 (`omni needs 60×16 — this terminal is …`). |
| Motion | The terminal UI moves only when data does. The README banner's animation stops under `prefers-reduced-motion`, and every frame of the animated demo also appears as a still in the [Gallery](#-gallery). |
| This page | Every image has alt text; images come in light and dark variants; diagram text meets 4.2:1 contrast on both GitHub backgrounds. |

> [!NOTE]
> Not supported yet: the `NO_COLOR` convention, and screen readers (a full-screen terminal UI redraws
> cells rather than emitting text a screen reader can follow). `omni --inspect` prints plain text and
> is the accessible way to read a recording.

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Design decisions

The choices that shaped the code, what they cost, and what keeps them true.

| Decision | Why | Cost accepted | Held by |
|---|---|---|---|
| Algorithms in a `no_std`, dependency-free crate | testable in isolation, portable, no supply chain | `sqrt` and `abs` written by hand | CI `no-std` job; `sqrt` property test |
| Sampling on its own thread, bounded(2) | a 96 ms `sysinfo` refresh never blocks a key | the UI sees at most two queued samples | `drop_never_deadlocks_even_when_the_ui_stops_reading` |
| Quantise at the source | recordings are exactly lossless; replay equals live | values stored to 0.01 % and 0.1 °C | `arbitrary_sessions_roundtrip`, replay equivalence |
| The cursor is a sequence number | survives eviction and new samples | a clamp on every eviction | `evicted_cursor_is_clamped`, state machine |
| Score before learning | a spike can't hide in its own baseline | one extra comparison | `sustained_burst_reports_once` |
| Delta frames instead of a general compressor | no dependency, frame-by-frame streaming, crash-safe tail | no random access: a reader decodes from the start | `delta_frames_are_small`, `truncated_recording_recovers_intact_frames` |
| One `write_all` and flush per frame | a crash leaves at most one partial frame | a syscall per sample | `truncated_recording_recovers_intact_frames` |
| Hand-written widgets | Braille crests, merged heatmaps, word-wise degradation | more code than a widget library | widget unit tests, SVG determinism |
| Identity is `(pid, start_time)` | PID reuse can't redirect a signal or the selection | a start-time lookup before signalling | `only_signals_the_original_process` |
| `deep` profile instead of Miri | no `unsafe` to check; overflow still trapped at speed | a third build profile | CI state-machine job |

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Lineage

omni stands on published work; each algorithm's module documentation names its source, and so does
this list.

| Used in | Idea | Source |
|---|---|---|
| `stats::Welford` | one-pass mean and variance | Welford, 1962[^welford] |
| `stats::Welford::merge` | parallel combination of moments | Chan, Golub and LeVeque, 1979[^chan] |
| `stats::EwmStats` | incremental weighted variance | West, 1979[^west] |
| `quantile::P2Quantile` | quantiles without storing observations | Jain and Chlamtac, 1985[^p2] |
| `fuzzy::FuzzyMatcher` | optimal fuzzy alignment and its bonuses | fzy, John Hawthorn[^fzy] |
| `ui::theme` gradients | a perceptual colour space | Ottosson, 2020[^oklab] |
| `rng::Pcg32` | permuted congruential generator | O'Neill, 2014[^pcg] |
| `rng` bounded integers | multiply-shift with rejection | Lemire, 2019[^lemire] |
| `rng::mix64` | SplitMix64 finaliser | Steele, Lea and Flood, 2014[^splitmix] |
| `braille` lines | integer line rasterisation | Bresenham, 1965[^bresenham] |
| `ui::theme::to_ansi256` | low-cost weighted colour distance ("redmean") | Riemersma, CompuPhase[^redmean] |
| `codec` | LEB128 varints; zig-zag signed coding; reflected CRC-32 (0xEDB88320) | DWARF; Protocol Buffers; IEEE 802.3 |
| `recording::MAGIC` | the `0x89` high-bit signature byte | the PNG specification[^png] |
| `app` | Model · update · view | The Elm Architecture[^elm] |
| `synthetic` load averages | 1-, 5- and 15-minute exponential decay | the Linux scheduler's load average |

[^welford]: B. P. Welford, "Note on a Method for Calculating Corrected Sums of Squares and Products", *Technometrics* 4(3), 1962.
[^chan]: T. F. Chan, G. H. Golub and R. J. LeVeque, "Updating Formulae and a Pairwise Algorithm for Computing Sample Variances", Stanford University report STAN-CS-79-773, 1979.
[^west]: D. H. D. West, "Updating Mean and Variance Estimates: An Improved Method", *Communications of the ACM* 22(9), 1979.
[^p2]: R. Jain and I. Chlamtac, "The P² Algorithm for Dynamic Calculation of Quantiles and Histograms Without Storing Observations", *Communications of the ACM* 28(10), 1985.
[^fzy]: John Hawthorn, fzy, <https://github.com/jhawthorn/fzy>.
[^oklab]: Björn Ottosson, "A perceptual color space for image processing", 2020, <https://bottosson.github.io/posts/oklab/>.
[^pcg]: M. E. O'Neill, "PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms for Random Number Generation", Harvey Mudd College report HMC-CS-2014-0905, 2014.
[^lemire]: D. Lemire, "Fast Random Integer Generation in an Interval", *ACM Transactions on Modeling and Computer Simulation* 29(1), 2019.
[^splitmix]: G. L. Steele Jr., D. Lea and C. H. Flood, "Fast Splittable Pseudorandom Number Generators", OOPSLA 2014.
[^bresenham]: J. E. Bresenham, "Algorithm for computer control of a digital plotter", *IBM Systems Journal* 4(1), 1965.
[^redmean]: Thiadmer Riemersma, "Colour metric", CompuPhase, <https://www.compuphase.com/cmetric.htm>.
[^png]: W3C, *Portable Network Graphics (PNG) Specification*, section "PNG signature".
[^elm]: Evan Czaplicki, The Elm Architecture, <https://guide.elm-lang.org/architecture/>.

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Codebase

9 909 lines in 45 Rust files, of which 7 687 are code; a quarter of the code is tests.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","pie1":"#3B82F6","pie2":"#8B5CF6","pie3":"#EA580C","pie4":"#16A34A","pie5":"#0891B2","pie6":"#D97706","pie7":"#DC2626","pie8":"#A855F7","pieTitleTextColor":"#737B96","pieSectionTextColor":"#FFFFFF","pieLegendTextColor":"#737B96","pieStrokeColor":"#0D1117","pieStrokeWidth":"1px","pieOuterStrokeColor":"#8B93B0","pieOuterStrokeWidth":"1px","pieOpacity":"1"}}}%%
pie showData
    title Lines of Rust by crate, tests and benches included
    "omni-tui" : 4796
    "omni-core" : 2661
    "omni-collect" : 2379
    "fuzz targets" : 73
```

| Part | Files | Code | Comments | Blank | Total |
|---|---:|---:|---:|---:|---:|
| `omni-core` source | 12 | 1 243 | 501 | 209 | 1 953 |
| `omni-core` tests (inline) | | 552 | 7 | 52 | 611 |
| `omni-collect` source | 9 | 1 411 | 336 | 179 | 1 926 |
| `omni-collect` tests (inline) | | 342 | 6 | 33 | 381 |
| `omni-tui` source | 14 | 2 961 | 456 | 275 | 3 692 |
| `omni-tui` tests (3 files + inline) | 3 | 937 | 39 | 88 | 1 064 |
| benches (3) and the `synth` example | 4 | 181 | 11 | 17 | 209 |
| fuzz targets | 3 | 60 | 5 | 8 | 73 |
| **total** | **45** | **7 687** | **1 361** | **861** | **9 909** |

<sub>Counted by a small script: a line is test code if it is in `tests/` or at or after a top-level
`#[cfg(test)]` in a source file (every test module here is the last item of its file); a line whose
trimmed text starts with `//` is a comment.</sub>

<details>
<summary>Annotated tree (lines per file)</summary>

```text
crates/
├── omni-core/                  #![no_std] streaming algorithms, no dependencies
│   ├── src/lib.rs          53  crate docs, re-exports
│   ├── src/ring.rs        290  Ring<T> with lifetime sequence numbers
│   ├── src/window.rs      153  SlidingMax / SlidingMin (monotonic deque)
│   ├── src/stats.rs       328  Welford, Chan merge, Ewma, EwmStats (West)
│   ├── src/quantile.rs    242  P2Quantile (Jain & Chlamtac)
│   ├── src/anomaly.rs     171  SpikeDetector
│   ├── src/fuzzy.rs       298  FuzzyMatcher (fzy)
│   ├── src/braille.rs     225  BrailleCanvas, Bresenham
│   ├── src/codec.rs       275  LEB128, zig-zag, CRC-32, Reader
│   ├── src/math.rs        165  correctly rounded sqrt, abs, floor, clamp
│   ├── src/rng.rs         166  Pcg32, Lemire bounded, SplitMix64, value noise, fbm
│   ├── src/fmt.rs         198  allocation-free Display for bytes, rates, durations
│   ├── proptest-regressions/math.txt
│   └── benches/core.rs     97
├── omni-collect/               sources, sampler thread, .omni codec, signals
│   ├── src/model.rs       292  Snapshot, HostInfo, ProcessKey
│   ├── src/source.rs      126  Source trait, string interner
│   ├── src/live.rs        238  LiveSource (sysinfo)
│   ├── src/synthetic.rs   406  SyntheticSource
│   ├── src/replay.rs      111  ReplaySource
│   ├── src/recording.rs   756  Encoder, Decoder, RecordingWriter, RecordingReader
│   ├── src/sampler.rs     272  Sampler thread
│   ├── src/signal.rs       75  PID-reuse-safe terminate
│   ├── examples/synth.rs   32  write a synthetic session without a terminal
│   └── benches/codec.rs    40
└── omni-tui/                   the `omni` binary
    ├── src/main.rs         75  wiring
    ├── src/cli.rs         132  clap flags
    ├── src/runtime.rs     123  select! event loop
    ├── src/terminal.rs     44  TerminalGuard (RAII, panic hook)
    ├── src/headless.rs    201  --export-svg, --inspect
    ├── src/app/mod.rs     685  Model, Msg, Effect, reducer
    ├── src/app/history.rs 347  History, Series, process traces
    ├── src/app/procs.rs   478  ProcessView, rows, tree guides
    ├── src/app/events.rs  228  EventLog and the detectors
    ├── src/ui/mod.rs     1009  view, layout, panels, hit map
    ├── src/ui/widgets.rs  411  area chart, heatmap, bars, sparklines
    ├── src/ui/theme.rs    441  OKLab, gradients, themes, ColorDepth
    ├── src/ui/svg.rs      240  Buffer → SVG
    ├── tests/cli.rs        84  the built binary
    ├── tests/replay_equivalence.rs 100
    ├── tests/state_machine.rs      139
    └── benches/frame.rs    40
fuzz/fuzz_targets/              decode_recording · fuzzy_match · varint
docs/media/                     README images and the tools that make them
```

</details>

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Development

The commands CI runs, so a change can be checked locally before it is pushed.

```sh
cargo fmt --all --check
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo test --workspace --all-targets --locked && cargo test --workspace --doc --locked
OMNI_MONKEY_CASES=2000 cargo test --profile deep -p omni-tui --test state_machine
cargo +1.87 check --workspace --all-targets --locked                  # MSRV
rustup target add thumbv7em-none-eabihf
cargo build -p omni-core --target thumbv7em-none-eabihf --release     # no_std
cargo bench --workspace --no-run --locked
```

| Profile | Settings | Used for |
|---|---|---|
| `release` | fat LTO, 1 codegen unit, stripped | the binary |
| `bench` | release + debug info | Criterion, profilers |
| `deep` | release without LTO, 16 codegen units, overflow checks and debug assertions on | long randomised test runs |

The workspace forbids `unsafe_code`, warns on `missing_docs`, `unreachable_pub` and
`rust_2018_idioms`, and enables Clippy's `pedantic` group ([`Cargo.toml`](Cargo.toml)).

### Regenerating the images

Every image on this page can be rebuilt from the repository. The SVG screenshots need only omni:

```sh
cargo build --release --locked
O=./target/release/omni S=docs/media/screens
for t in nebula aurora ember paper; do $O --demo --frames 192 --theme $t --export-svg $S/theme-$t.svg; done
$O --demo --frames 192 --tree --export-svg $S/tree.svg
$O --demo --frames 220 --rewind 25 --theme aurora --tree --export-svg $S/time-travel.svg
$O --demo --frames 192 --size 100x32 --export-svg $S/compact.svg
```

The search, help and 256-colour shots, the demo frames, the byte measurements and the banner's data
come from the capture tool, which sits outside the workspace:

```sh
cd docs/media/tools/capture
cargo run --release -- shot ../../screens/search.svg search
cargo run --release -- shot ../../screens/help.svg help nebula 120x36
cargo run --release -- shot ../../screens/ansi256.svg ansi256
cargo run --release -- frames /tmp/omni-frames          # 63 SVG frames + frames.txt
cargo run --release -- series /tmp/series.json 240      # CPU history and detector marks
```

The banner, stat cards, divider, icons and social preview are drawn by
[`gen_assets.py`](docs/media/tools/gen_assets.py) with glyph outlines from JetBrains Mono (OFL), so no
font is needed to view them. The demo frames are rasterised by headless Chrome
([`raster.mjs`](docs/media/tools/raster.mjs)) and assembled with Pillow
([`make_demo.py`](docs/media/tools/make_demo.py)).

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ History

From a single-crate prototype to three crates in 65 commits, as `git log` tells it.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#141829","primaryTextColor":"#E4E9F5","primaryBorderColor":"#4A526E","secondaryColor":"#262E52","secondaryTextColor":"#E4E9F5","secondaryBorderColor":"#4A526E","tertiaryColor":"#0F121F","tertiaryTextColor":"#E4E9F5","tertiaryBorderColor":"#4A526E","mainBkg":"#141829","nodeBorder":"#4A526E","nodeTextColor":"#E4E9F5","lineColor":"#8B93B0","textColor":"#737B96","titleColor":"#737B96","clusterBkg":"#8B93B01F","clusterBorder":"#8B93B0","edgeLabelBackground":"#141829","cScale0":"#1E3A8A","cScaleLabel0":"#E0FBFF","cScalePeer0":"#8B93B0","cScale1":"#3B0F6B","cScaleLabel1":"#F5EEFF","cScalePeer1":"#8B93B0","cScale2":"#064E3B","cScaleLabel2":"#ECFDF5","cScalePeer2":"#8B93B0","cScale3":"#7C2D12","cScaleLabel3":"#FFF1E6","cScalePeer3":"#8B93B0","cScale4":"#4A0F1D","cScaleLabel4":"#FFE4EA","cScalePeer4":"#8B93B0","cScale5":"#0E3A4A","cScaleLabel5":"#E0FBFF","cScalePeer5":"#8B93B0","cScale6":"#262E52","cScaleLabel6":"#E4E9F5","cScalePeer6":"#8B93B0","cScale7":"#3B2F6B","cScaleLabel7":"#E4E9F5","cScalePeer7":"#8B93B0","cScale8":"#1E3A8A","cScaleLabel8":"#E0FBFF","cScalePeer8":"#8B93B0","cScale9":"#3B0F6B","cScaleLabel9":"#F5EEFF","cScalePeer9":"#8B93B0","cScale10":"#064E3B","cScaleLabel10":"#ECFDF5","cScalePeer10":"#8B93B0","cScale11":"#7C2D12","cScaleLabel11":"#FFF1E6","cScalePeer11":"#8B93B0"}}}%%
timeline
    title omni in git history
    2025-12-19 : Initial commit, LICENSE only : 33 commits of a single-crate prototype, system_monitor_core
    2026-01-05 : 5 commits on the prototype
    2026-12-16 : 2 commits
    2026-12-18 : the three-crate rewrite, 20 commits : omni-core, omni-collect, omni-tui : CI, fuzz targets, replay equivalence : state-machine test finds the then_some underflow : prototype removed, deep profile, Miri dropped
    2026-12-21 : lints from a newer Clippy fixed : README with Mermaid diagrams
```

| Commit | Date | What changed |
|---|---|---|
| [`03169ca`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/03169ca) | 2026-12-18 | `feat(core)`: the `no_std` streaming algorithm crate |
| [`9f79241`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/9f79241) | 2026-12-18 | `feat(collect)`: sources, sampler thread and the `.omni` codec |
| [`17f4f38`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/17f4f38) | 2026-12-18 | `feat(tui)`: the Elm-architecture terminal observatory |
| [`82c78fc`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/82c78fc) | 2026-12-18 | replay equivalence, CLI tests and libFuzzer targets |
| [`7a839f6`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/7a839f6) | 2026-12-18 | the single-crate prototype removed |
| [`ca268a8`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/ca268a8) | 2026-12-18 | state-machine property test; the eager-evaluation underflow fixed |
| [`cace3ad`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/cace3ad) | 2026-12-18 | the `deep` profile and its CI job |
| [`d8bb3be`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d8bb3be) | 2026-12-18 | recording size measured on a real machine |
| [`7879622`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/7879622) | 2026-12-21 | lints from a newer Clippy |

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Known limitations and roadmap

What omni does not do today. Every roadmap item below is unimplemented; each comes from a limitation
found in the code, not from a promise.

| Limitation | Where |
|---|---|
| `--inspect` and `--replay` read the whole recording into memory (the statistics themselves are streaming) | [`headless.rs`](crates/omni-tui/src/headless.rs), [`replay.rs`](crates/omni-collect/src/replay.rs) |
| `--inspect` counts anomalies through a 256-event journal, so a recording with more events under-reports the total | [`headless.rs`](crates/omni-tui/src/headless.rs) |
| A `.omni` file has no index: reading starts from the first frame | [`recording.rs`](crates/omni-collect/src/recording.rs) |
| Time travel reaches back `--history` samples (default 600); per-process traces keep 90 | [`history.rs`](crates/omni-tui/src/app/history.rs) |
| Windows has no SIGTERM, so "terminate" is a hard kill there | [`signal.rs`](crates/omni-collect/src/signal.rs) |
| No prebuilt binaries; installing needs a Rust toolchain | |
| `NO_COLOR` is not honoured | [`theme.rs`](crates/omni-tui/src/ui/theme.rs) |

**Roadmap** (not implemented):

- [ ] Fix `clippy::needless_range_loop` at `recording.rs:256` so the `lint` job passes again.
- [ ] Stream `--inspect` and `--replay` from a `Read` instead of a byte buffer.
- [ ] Count every anomaly in `--inspect`, not only the retained ones, and print the busiest minute it
      already computes.
- [ ] Report a CRC-valid frame that fails a length check as `Corrupt`, not `Truncated`.
- [ ] Honour `NO_COLOR`.

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ FAQ and troubleshooting

Short answers to the questions the code raises most often.

<details>
<summary>Why is nothing flagged during the first minute?</summary>

Each detector stays silent until it has seen as many samples as its span (45 for CPU), so that its
baseline means something. In the demo with seed 42, the first compile storm (around sample 30) falls
inside that warm-up; the later ones are flagged.

</details>

<details>
<summary>Why can't I kill a process in the demo, in a replay, or while paused?</summary>

In the demo and in a replay the processes are not on this machine, and while time travelling the row
you see may describe a process that has since exited or whose PID was reused. omni refuses rather
than guess. Return to live with <kbd>End</kbd>.

</details>

<details>
<summary>The signal prompt said "denied".</summary>

The process exists and has the same start time, but the operating system refused the signal, usually
because it belongs to another user. omni does not escalate privileges.

</details>

<details>
<summary>Colours look wrong or flicker.</summary>

Your terminal probably can't show 24-bit colour. Run with `--color 256`. Apple Terminal is detected
automatically; others are assumed to support truecolor unless `--color` says otherwise.

</details>

<details>
<summary>The screen says "omni needs 60×16".</summary>

The terminal is smaller than the minimum layout. Enlarge the window; omni redraws on resize. Between
60 × 16 and 120 × 34 it uses the compact layout.

</details>

<details>
<summary>My recording was cut short by a crash. Is it lost?</summary>

No. Every intact frame is recovered, and `omni --inspect` says how the file ends:

```text
  integrity  truncated final frame (recovered every intact frame)
```

`--replay` plays everything up to the damaged frame.

</details>

<details>
<summary>"not an omni recording (bad magic)" or "unsupported recording version".</summary>

The file doesn't start with the `.omni` signature, or was written by a different format version than
this build reads (version 1). Both exit with status 1 and never decode further.

</details>

<details>
<summary>Can I replay a recording on another operating system?</summary>

Yes. The format is made of varints, UTF-8 strings and little-endian CRCs, with no platform-dependent
layout, so a recording made on macOS replays on Linux or Windows.

</details>

<details>
<summary>How big does a recording get?</summary>

About 4 bytes per process per sample, plus a few dozen bytes per frame: on a laptop with ~790
processes, 3.4 KB a second or about 11.7 MiB an hour at 1 Hz; for the 33-process demo, 355 bytes a
second.

</details>

<details>
<summary>The terminal is garbled after omni was killed.</summary>

omni restores the terminal when it exits normally and when it panics, but nothing can run after
`kill -9`. Type `reset` and press <kbd>Enter</kbd>.

</details>

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ Glossary

The terms this page uses, in the sense the code uses them.

| Term | Meaning here |
|---|---|
| **Snapshot** | everything sampled at one instant: CPU, memory, network, disks, sensors, processes |
| **Sequence number** | a sample's lifetime index (0, 1, 2, …), never reused; the time-travel cursor is one |
| **Ring** | a fixed-capacity buffer that evicts its oldest item on push |
| **EWMA** | exponentially weighted moving average, $v \leftarrow v + \alpha(x - v)$ with $\alpha = 2/(\text{span}+1)$ |
| **Span** | the number of samples an EWMA roughly averages over |
| **z-score** | distance from the baseline in standard deviations |
| **Noise floor** | the smallest σ a detector will divide by |
| **Refractory period** | samples a detector stays silent after an alert |
| **Warm-up** | samples a detector must see before it may alert |
| **P²** | the five-marker streaming quantile estimator |
| **Delta frame** | a frame that stores changes against the previous frame |
| **Context-free** | encoded with no previous frame and no string table |
| **LEB128 varint** | 7 bits per byte, high bit set on every byte but the last |
| **Zig-zag** | maps signed to unsigned so small negatives stay small: 0, −1, 1, −2 → 0, 1, 2, 3 |
| **Tail** | how a recording ends: clean, truncated or corrupt |
| **ProcessKey** | `(pid, start_time)`, a process identity that survives PID reuse |
| **OKLab** | a perceptual colour space; gradients are interpolated in it |
| **Redmean** | a weighted RGB distance used for the 256-colour fallback |
| **TEA** | The Elm Architecture: model, update, view |

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ The Mk series

omni is the third of three projects, each built to show one kind of engineering end to end.

<table>
<tr>
<td valign="top" width="33%">

**Mk.01**<br>
[SvelteKit WebStudio](https://github.com/667700996/Mk.01-SvelteKit-WebStudio)

<sub>"A design engineering portfolio in which every interactive piece runs on an engine written for it."</sub>

</td>
<td valign="top" width="33%">

**Mk.02**<br>
[React WebStudio](https://github.com/667700996/Mk.02-React-WebStudio)

<sub>"A design-engineering portfolio that proves every claim it makes — in code the site typesets itself."</sub>

</td>
<td valign="top" width="33%">

**Mk.03**<br>
[Rust SystemMonitor](https://github.com/667700996/Mk.03-Rust-SystemMonitor)

<sub>"A real-time system observatory for the terminal, with a memory."</sub>

◆ **you are here**

</td>
</tr>
</table>

<p align="right"><sub><a href="#omni">↑ Back to top</a></sub></p>

## ◆ License and credits

omni is released under the [MIT License](LICENSE), © Hwan.

It is built on [ratatui](https://github.com/ratatui/ratatui) and
[crossterm](https://github.com/crossterm-rs/crossterm) for the terminal,
[sysinfo](https://github.com/GuillaumeGomez/sysinfo) for the operating system,
[crossbeam-channel](https://github.com/crossbeam-rs/crossbeam) for the threads,
[clap](https://github.com/clap-rs/clap) and [anyhow](https://github.com/dtolnay/anyhow) for the command
line, and tested with [proptest](https://github.com/proptest-rs/proptest),
[Criterion](https://github.com/bheisler/criterion.rs) and
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz). The README artwork uses glyph outlines from
[JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) (SIL Open Font License 1.1).

<br>

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/divider-dark.svg">
  <img src="docs/media/divider-light.svg" width="100%" alt="">
</picture>

<sub>◆ omni · Mk.03 · <a href="#omni">↑ Back to top</a></sub>

</div>
