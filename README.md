<a id="top"></a>

<div align="center">

<h1>
<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/media/banner-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/media/banner-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/banner-dark.svg">
  <img src="docs/media/banner-light.svg" width="100%" alt="omni · Mk.03 Rust SystemMonitor. A real-time system observatory for the terminal, with a memory.">
</picture>
</h1>

**A real-time system observatory for the terminal, with a memory.**

<sub>By [Hwan](https://github.com/667700996) · Mk.03 of the three-part [Mk&nbsp;series](#-the-mk-series)</sub>

[![Rust 2024 edition](https://img.shields.io/badge/Rust-2024_edition-C2410C?logo=rust&logoColor=white)](Cargo.toml)
[![MSRV 1.87](https://img.shields.io/badge/MSRV-1.87-1D4ED8)](Cargo.toml)
[![Tested on macOS, Linux, Windows](https://img.shields.io/badge/tested_on-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-0E7490)](#continuous-integration)
[![Property tests: 18](https://img.shields.io/badge/property_tests-18-6D28D9)](#property-tests-and-their-oracles)
[![unsafe: forbidden](https://img.shields.io/badge/unsafe-forbidden-047857)](Cargo.toml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-4B5580)](LICENSE)

**[Contents](#-contents)**&nbsp;· **[Why](#-why)**&nbsp;· **[Gallery](#-gallery)**&nbsp;· **[Quick&nbsp;start](#-quick-start)**&nbsp;· **[Architecture](#-architecture)**&nbsp;· **[Deep&nbsp;dives](#-deep-dives)**&nbsp;· **[Performance](#-performance)**&nbsp;· **[Quality](#-quality-and-correctness)**&nbsp;· **[Mk&nbsp;series](#-the-mk-series)**

<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/media/stats-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/media/stats-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/stats-dark.svg">
  <img src="docs/media/stats-light.svg" width="100%" alt="Eight numbers: recorded frames 6.1 times smaller with delta coding; about 4 per cent of one core; under 1 ms to draw a frame; a 1.5 MiB binary; 128 tests; 3 fuzz targets; 0 lines of unsafe Rust; 0 dependencies in the algorithm crate.">
</picture>

</div>

<details>
<summary><b>Where each number comes from</b></summary>

<br>

- **6.1× smaller.** Recorded frames against the same frames encoded alone, over 31 steady-state frames on a Mac
  with about 790 processes, frame 0 excluded ([Where the bytes go](#where-the-bytes-go)).
- **About 4% of one core.** omni itself, running live at 1&nbsp;Hz with its UI on an Apple M4 with about 850
  processes for 11.5 minutes: 4.0% on average, 3.5% over the first five minutes and 4.7% over the last
  ([omni's own cost](#omnis-own-cost)).
- **Under 1&nbsp;ms.** The time to lay out and diff a full 200&nbsp;×&nbsp;60 frame of the synthetic workstation, a Criterion median on
  an Apple M4 ([Performance](#-performance)).
- **1.5&nbsp;MiB.** The stripped release binary on macOS arm64 ([Development](#-development)).
- **128 tests and 3 fuzz targets.** The targets run under libFuzzer ([Quality and correctness](#-quality-and-correctness)).
- **0 lines of unsafe Rust and 0 dependencies.** The first counts omni's own crates, the second the `no_std` algorithm
  crate ([Codebase](#-codebase)).

</details>

**omni** is a terminal system monitor you can rewind. Pause, and you can step the whole view, not just its charts, back through the last ten minutes while sampling carries on ([Why](#-why)). It is for people who watch
builds and servers from a terminal and want to see what _just_ happened, not only what is happening.

It keeps 600 samples of every system metric at the default 1&nbsp;Hz, flags unusual moments and names the busiest
process when it flags a CPU surge. A session can be recorded to a compact file that replays through the same code;
the replayed numbers are exact, with [rare exceptions](#replay-exceptions). It runs on macOS, Linux and Windows.

```sh
git clone https://github.com/667700996/Mk.03-Rust-SystemMonitor.git
cd Mk.03-Rust-SystemMonitor
cargo run -r --locked -- --demo
```

<sub>Needs Rust 1.87 or newer from [rustup.rs](https://rustup.rs), your platform's C linker and
a terminal of at least 120&nbsp;×&nbsp;34 for the full layout; [Quick start](#-quick-start) says which linker
to install and how long the first build takes.</sub>

## ◆ Demo

_A 33-second tour of `omni --demo`: live, pause, step back, search, themes, tree._

<div align="center">

<picture>
  <source media="(max-width: 600px) and (prefers-reduced-motion: reduce)" srcset="docs/media/screens/compact.svg">
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/screens/theme-nebula.svg">
  <source media="(max-width: 600px)" srcset="docs/media/demo-compact.webp">
  <img src="docs/media/demo.webp" width="100%" alt="An animated tour of omni --demo in a terminal: live charts scroll, the view pauses and steps back through a compile storm, a search for rust narrows the process table, four themes cycle and the process tree opens.">
</picture>

<sub>The keys are in the [Quick start](#-quick-start) tour; every key is under [Keyboard and mouse](#keyboard-and-mouse).</sub>

</div>

<details>
<summary><b>What the demo shows, step by step</b></summary>

<br>

The tour starts two minutes into `--demo`: live, then pause, step back 16 samples and then 30 more, search for
`rust` (the table narrows to `rust-analyzer`) and return to live. It then clears the search, cycles through the aurora, ember and paper themes and back to nebula, and opens the process tree. The moment under the cursor is marked by a faint
tinted column on the CPU, memory and network charts and, in the full layout, by a faint line through the core
heatmap. Narrow screens get the compact layout, which has no heatmap, and where motion is reduced a still is
shown instead.
[`regenerating-images.md`](docs/regenerating-images.md) says how it was made.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/divider-dark.svg">
  <img src="docs/media/divider-light.svg" width="100%" alt="">
</picture>

## ◆ Contents

_Every section, grouped by what you came for._

◆&nbsp;**See it**<br>
[Demo](#-demo)&nbsp;· [At&nbsp;a&nbsp;glance](#-at-a-glance)&nbsp;· [Why](#-why)&nbsp;· [Gallery](#-gallery)

◆&nbsp;**Use it**<br>
[Quick&nbsp;start](#-quick-start)&nbsp;· [Installation](#-installation)&nbsp;· [Usage](#-usage)&nbsp;· [Reference](#-reference)&nbsp;· [FAQ](#-faq-and-troubleshooting)&nbsp;· [Glossary](#-glossary)

◆&nbsp;**Understand it**<br>
[Architecture](#-architecture)&nbsp;· [Deep&nbsp;dives](#-deep-dives)&nbsp;· [The&nbsp;`.omni`&nbsp;session&nbsp;format](#-the-omni-session-format)<br>
<sub>[The&nbsp;event&nbsp;loop](#the-event-loop)&nbsp;· [The&nbsp;sampler&nbsp;thread](#the-sampler-thread)&nbsp;· [Quantised&nbsp;at&nbsp;the&nbsp;source](#quantised-at-the-source)&nbsp;· [Time&nbsp;travel](#time-travel)&nbsp;· [Rings&nbsp;and&nbsp;windows](#rings-and-sliding-windows)&nbsp;· [Moments](#moments-without-storage)&nbsp;· [Quantiles](#quantiles-without-samples)&nbsp;· [Anomaly&nbsp;detection](#anomaly-detection)&nbsp;· [Fuzzy&nbsp;search](#fuzzy-search)&nbsp;· [Braille&nbsp;charts](#braille-charts)&nbsp;· [Colour](#colour-oklab-gradients-and-256-colour-fallback)&nbsp;· [Rendering&nbsp;and&nbsp;SVG](#rendering-and-svg-export)&nbsp;· [Signals](#signals-that-guard-against-pid-reuse)&nbsp;· [Process&nbsp;table&nbsp;and&nbsp;tree](#the-process-table-and-tree)&nbsp;· [`--inspect`](#--inspect-a-recording-in-one-pass)&nbsp;· [Synthetic&nbsp;workstation](#the-synthetic-workstation)&nbsp;· [Square&nbsp;root&nbsp;without&nbsp;std](#a-correctly-rounded-square-root-without-std)</sub>

◆&nbsp;**Check it**<br>
[Performance](#-performance)&nbsp;· [Quality&nbsp;and&nbsp;correctness](#-quality-and-correctness)&nbsp;· [Accessibility](#-accessibility)

◆&nbsp;**Behind it**<br>
[Design&nbsp;decisions](#-design-decisions)&nbsp;· [Lineage](#-lineage)&nbsp;· [Codebase](#-codebase)&nbsp;· [Development](#-development)&nbsp;· [History](#-history)&nbsp;· [Roadmap](#-roadmap)&nbsp;· [The&nbsp;Mk&nbsp;series](#-the-mk-series)&nbsp;· [Licence](#-licence-and-credits)

## ◆ At a glance

_Seven capabilities, each with the file that holds it, its tests and a way to try it._

The commands assume `omni` is [installed](#-installation); [Usage](#-usage) says how to run them from a clone.

| Part | What it does |
|---|---|
| **Observes** | Samples CPU, memory, network, disks, sensors and every process ([The sampler thread](#the-sampler-thread)), with processes fuzzy-searchable ([Fuzzy search](#fuzzy-search)).<br><sub>Try: `omni`, then <kbd>/</kbd> to search · Source: [`live.rs`](crates/omni-collect/src/live.rs), [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs) · Tests: [`live.rs`](crates/omni-collect/src/live.rs), [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs)</sub> |
| **Remembers** | Keeps a ring per metric ([Rings and sliding windows](#rings-and-sliding-windows)) with its mean, σ, p95, peak and EWMA ([Moments without storage](#moments-without-storage), [Quantiles without samples](#quantiles-without-samples)).<br><sub>Try: `omni --history 3600` · Source: [`history.rs`](crates/omni-tui/src/app/history.rs) · Tests: [`history.rs`](crates/omni-tui/src/app/history.rs)</sub> |
| **Notices** | Runs EWMA z-score detectors and a memory-pressure alarm ([Anomaly detection](#anomaly-detection)).<br><sub>Try: watch the event journal (full layout: 120&nbsp;×&nbsp;34 or larger) · Source: [`events.rs`](crates/omni-tui/src/app/events.rs) · Tests: [`anomaly.rs`](crates/omni-core/src/anomaly.rs), [`events.rs`](crates/omni-tui/src/app/events.rs)</sub> |
| **Explains** | Marks a CPU surge with ▾ on the CPU chart and names the busiest process in its event ([Anomaly detection](#anomaly-detection)).<br><sub>Try: find a ▾ marker on the CPU chart · Source: [`events.rs`](crates/omni-tui/src/app/events.rs) (naming), [`widgets.rs`](crates/omni-tui/src/ui/widgets.rs) (the ▾) · Tests: [`events.rs`](crates/omni-tui/src/app/events.rs) (the marker, not the name)</sub> |
| **Travels in time** | Pauses the view, not the sampler, and shows any retained moment ([Time travel](#time-travel)).<br><sub>Try: <kbd>Space</kbd>, <kbd>←</kbd> · Source: [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) · Tests: [`app/mod.rs`](crates/omni-tui/src/app/mod.rs), [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)</sub> |
| **Records and replays** | Writes delta-coded, CRC-checked files and replays them exactly, faster or slower, with [rare exceptions](#replay-exceptions) ([The `.omni` session format](#-the-omni-session-format)).<br><sub>Try: `omni --record s.omni`, `omni --replay s.omni` · Source: [`recording.rs`](crates/omni-collect/src/recording.rs) · Tests: [`recording.rs`](crates/omni-collect/src/recording.rs), [`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs)</sub> |
| **Acts safely** | Sends signals that guard against PID reuse, from the live view only ([Signals that guard against PID reuse](#signals-that-guard-against-pid-reuse)).<br><sub>Try: <kbd>x</kbd> · Source: [`signal.rs`](crates/omni-collect/src/signal.rs) · Tests: [`signal.rs`](crates/omni-collect/src/signal.rs), [`app/mod.rs`](crates/omni-tui/src/app/mod.rs)</sub> |

<details>
<summary><b>The same capabilities as a mind map</b></summary>

<br>

The mind map groups the seven capabilities around omni:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","cScale0":"#4B5580","cScaleLabel0":"#FFFFFF","cScalePeer0":"#8088A6","cScale1":"#4B5580","cScaleLabel1":"#FFFFFF","cScalePeer1":"#8088A6","cScale2":"#4B5580","cScaleLabel2":"#FFFFFF","cScalePeer2":"#8088A6","cScale3":"#4B5580","cScaleLabel3":"#FFFFFF","cScalePeer3":"#8088A6","cScale4":"#4B5580","cScaleLabel4":"#FFFFFF","cScalePeer4":"#8088A6","cScale5":"#4B5580","cScaleLabel5":"#FFFFFF","cScalePeer5":"#8088A6","cScale6":"#4B5580","cScaleLabel6":"#FFFFFF","cScalePeer6":"#8088A6","cScale7":"#4B5580","cScaleLabel7":"#FFFFFF","cScalePeer7":"#8088A6","cScale8":"#4B5580","cScaleLabel8":"#FFFFFF","cScalePeer8":"#8088A6","cScale9":"#4B5580","cScaleLabel9":"#FFFFFF","cScalePeer9":"#8088A6","cScale10":"#4B5580","cScaleLabel10":"#FFFFFF","cScalePeer10":"#8088A6","cScale11":"#4B5580","cScaleLabel11":"#FFFFFF","cScalePeer11":"#8088A6","cScale12":"#4B5580","cScaleLabel12":"#FFFFFF","cScalePeer12":"#8088A6","cScale13":"#4B5580","cScaleLabel13":"#FFFFFF","cScalePeer13":"#8088A6"},"themeCSS":"[class*=node-line]{display:none !important}.section-root circle,.section-root rect,.section-root path,.node-bkg.section--1{fill:#2E3550 !important}.section-root circle{stroke:#8B93B0 !important;stroke-width:2px !important}[class*=section-edge]{stroke:#8088A6 !important}.section-root text,.section--1 text{fill:#FFFFFF !important}"}}%%
mindmap
  root((omni))
    Observes
      CPU, memory, network,<br/>disks, sensors
      every process,<br/>fuzzy-searchable
    Remembers
      a ring<br/>per metric
      mean, σ, p95,<br/>peak, EWMA
    Notices
      EWMA z-score<br/>detectors
      a memory-pressure<br/>alarm
    Explains
      names the busiest<br/>process on CPU events
      ▾ markers on<br/>the CPU chart
    Acts safely
      signals that guard<br/>against PID reuse
      live view only
    Travels in time
      pause the view,<br/>not the sampler
      panels show the moment,<br/>charts mark it
    Records and replays
      delta-coded, CRC-checked<br/>.omni files
      exact replay, faster<br/>or slower, rare exceptions
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/feature-map-dark.svg">
  <img src="docs/media/diagrams/feature-map-light.svg" alt="Mind map of omni's seven branches: it observes the machine and every process, remembers each metric in a ring, notices anomalies, explains them, travels in time, records and replays sessions and signals processes safely.">
</picture>

</details>

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Why

_omni steps the whole view back without being tied to Linux._

[`top`](https://gitlab.com/procps-ng/procps) shows the present moment and keeps nothing of it.
[`htop`](https://htop.dev) (in its graph meters), `btop`, [`bottom`](https://clementtsang.github.io/bottom/)
and `zenith` draw recent history (zenith keeps it between runs), but only their charts look back.
[`sar`](https://sysstat.github.io) logs samples to read back later as a table.
[`atop`](https://www.atoptool.nl) logs them too, and since version 2.11 its twin mode (`atop -t`)
lets you review an earlier sample while the live measurement continues; `below` records and replays
the whole view. `sar`, `atop` and `below` run only on Linux.

omni builds and passes its tests on macOS, Linux and Windows, though
the live terminal UI has been run by hand only on macOS. It is built around three principles:

- **The past is a first-class view.** A spike that lasted four seconds is usually gone by the time
  you look. omni keeps every sample in a ring addressed by lifetime sequence numbers, so the view
  can show any retained moment without stopping collection. A [time-travel test](crates/omni-tui/src/app/mod.rs#L601) checks
  this, but nothing yet checks that a paused cursor stays put as old samples are evicted ([Untested decisions](#untested-decisions)).
- **Unusual is relative.** A fixed alarm needs its own number for every metric on every machine. omni learns an
  exponentially weighted baseline for CPU (the machine and each core), download rate and temperature.
  It reports how many standard deviations a reading sits above that baseline, with three guards:
  warm-up, a noise floor and a refractory period. Memory, which is meant to be used, gets a hysteresis
  alarm instead. A [CPU-surge test](crates/omni-tui/src/app/events.rs#L204) checks that a jump off a
  learned baseline is reported once, on its first sample. No test yet shows a reading that a fixed
  threshold would get wrong, and on the synthetic workstation every sample the CPU-surge detector flags is one
  a fixed 90% alarm would flag too ([Anomaly detection](#anomaly-detection)).
- **What you saw can be shown again, exactly.** Values are quantised where they are collected, so
  live and replayed sessions feed identical numbers to the same reducer and the same view, bit
  for bit but for [rare exceptions](#replay-exceptions). The [replay-equivalence test](crates/omni-tui/tests/replay_equivalence.rs)
  checks this end to end on the synthetic source.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Gallery

_The four themes, the main screens and the input modes._

[`regenerating-images.md`](docs/regenerating-images.md) has the command that reproduces each still.

<table>
<tr>
<td width="50%" valign="top">

<img src="docs/media/screens/theme-nebula.svg" alt="The nebula theme during a compile storm: CPU near 93 per cent with two anomaly markers; a per-core heatmap; memory, network, storage and sensors; the process table sorted by CPU with rustc processes on top, the inspector and the event journal.">

<sub><b>Nebula.</b> The default theme, during a compile storm.</sub>

</td>
<td width="50%" valign="top">

<img src="docs/media/screens/time-travel.svg" alt="Time travel in the aurora theme, in tree view: paused 25 samples in the past, the moment marked by a faint line through the core heatmap and a tinted column on the charts; every panel shows that moment.">

<sub><b>Time travel.</b> The view is paused 25 samples back.</sub>

</td>
</tr>
<tr>
<td valign="top">

<img src="docs/media/screens/tree.svg" alt="Process tree view: processes nested under their parents with box-drawing guides, a rustc job under cargo.">

<sub><b>Process tree.</b> Processes are nested under their parents.</sub>

</td>
<td valign="top">

<img src="docs/media/screens/search.svg" alt="Fuzzy search for rust: the table shows only matching processes, ranked by match, with the matched letters highlighted.">

<sub><b>Fuzzy search.</b> <kbd>/</kbd> and `rust` keep only the matching processes.</sub>

</td>
</tr>
<tr>
<td valign="top">

<img src="docs/media/screens/theme-paper.svg" alt="The same moment in the paper theme: dark text on a warm off-white background.">

<sub><b>Paper.</b> The light theme, with dark text on off-white.</sub>

</td>
<td valign="top">

<a name="compact-layout"></a><img src="docs/media/screens/compact.svg" width="93%" alt="The compact layout at 100 by 32: CPU, memory, network and the process table; the heatmap, the storage and sensors panel, the inspector and the event journal are dropped.">

<sub><b>Compact layout.</b> Terminals under 120 columns or 34 rows get this one.</sub>

</td>
</tr>
</table>

<details>
<summary><b>More screens: two dark themes, the help overlay and 256 colours</b></summary>

<br>

<table>
<tr>
<td width="50%" valign="top">

<img src="docs/media/screens/theme-aurora.svg" alt="The same moment in the aurora theme, with green and teal gradients.">

<sub><b>Aurora.</b> The same moment as Nebula, with green and teal gradients.</sub>

</td>
<td width="50%" valign="top">

<img src="docs/media/screens/theme-ember.svg" alt="The same moment in the ember theme, with warm orange and red gradients.">

<sub><b>Ember.</b> The same moment as Nebula, with warm orange and red gradients.</sub>

</td>
</tr>
<tr>
<td valign="top">

<img src="docs/media/screens/help.svg" alt="The help overlay at 120 by 36: the main keys in two columns, Processes and Time travel, then View.">

<sub><b>Help.</b> <kbd>?</kbd> shows the main keys.</sub>

</td>
<td valign="top">

<img src="docs/media/screens/ansi256.svg" alt="The nebula theme quantised to the xterm 256-colour palette, as omni draws it for Apple Terminal under --color auto.">

<sub><b>256 colours.</b> Nebula as omni draws it for Apple Terminal.</sub>

</td>
</tr>
</table>

</details>

> [!NOTE]
> In every still and in the demo, the header's `self` CPU and memory belong to a scripted process,
> not to omni; omni's real cost is under [omni's own cost](#omnis-own-cost). The search, help and 256-colour
> shots need key presses or a colour depth that the SVG export cannot express, so a small tool in
> [`docs/media/tools/capture`](docs/media/tools/capture/src/main.rs) drives the real `Model` and
> `view` ([`regenerating-images.md`](docs/regenerating-images.md)); the signal prompt has no screenshot.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Quick start

_One clone and one Cargo command start the demo._

You need `git` and Rust 1.87 or newer ([rustup.rs](https://rustup.rs) installs it). Linux needs a C linker such as `cc` (`build-essential` on Debian or Ubuntu); macOS needs the Xcode
Command Line Tools (the block's first lines say how); on Windows, rustup offers to install the MSVC build tools. Then clone, build and start the demo:

```sh
# macOS, if the tools are missing:
#   xcode-select --install
git clone https://github.com/667700996/Mk.03-Rust-SystemMonitor.git
cd Mk.03-Rust-SystemMonitor
cargo run -r --locked -- --demo
```

On an Apple M4, a first build (fat LTO, one codegen unit) from a fresh clone took 21 seconds,
including the download of 69 crates.

The demo is a simulated 12-core workstation with bursts of `rustc` jobs (compile storms). Try this short tour in a terminal of at least 120&nbsp;×&nbsp;34. A smaller one, such as
the 80&nbsp;×&nbsp;24 that Apple Terminal opens with, gets the [compact layout](#compact-layout),
which drops the core heatmap, the storage and sensors panel, the inspector and the event journal. The tour:

1. Press <kbd>Space</kbd> to pause, then <kbd>←</kbd> a few times and <kbd>Shift</kbd>+<kbd>←</kbd> to jump ten samples: a cursor steps back across the
      charts, and the panels show the moment under it. In Apple Terminal, which keeps <kbd>Home</kbd> and
      <kbd>End</kbd> for itself, hold <kbd>Shift</kbd>+<kbd>←</kbd> to reach the oldest sample
      (see [Keyboard and mouse](#keyboard-and-mouse)).
2. Press <kbd>Space</kbd> again to return to live, then <kbd>/</kbd> and type `rust`: two kinds of process stay, `rust-analyzer` and, during a compile
      storm, the `rustc` jobs. <kbd>Enter</kbd> keeps the
      filter and leaves the search box; <kbd>Esc</kbd> then clears it.
3. Press <kbd>Shift</kbd>+<kbd>T</kbd> to cycle the four themes and <kbd>t</kbd> for the process tree.
4. Watch the event journal. The first compile storm, at about half a minute, raises no event: the
      detectors are still learning (see [Anomaly detection](#anomaly-detection)). A download burst appears about a minute
      after launch and a pinned core at about 1½ minutes. At about 1¾ minutes (sample 106), the first
      CPU surge puts a ▾ on the CPU chart, and its event names the busiest process (press <kbd>t</kbd>
      again for the flat table and <kbd>g</kbd> for its top row). The journal has room for these three events in a
      terminal at least 37 rows tall; below 202 columns their lines are cut at the panel's edge, but the process name
      stays whole from 142 columns.
5. Press <kbd>?</kbd> for the main keys, and <kbd>q</kbd> to quit.
6. Drop `--demo` to observe your own machine: `cargo run -r --locked`.

> [!TIP]
> Before the `--`, `-r` is cargo's short form of `--release`; after it, omni's own `-r` means
> `--record`. `cargo run -r` works from the repository root because `omni-tui` is the workspace's
> default member. To put `omni` on your `PATH`, see [Installation](#-installation).

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Installation

_omni is distributed as source, so every route builds it with Cargo._

There are no prebuilt binaries or crates.io releases.

<details>
<summary><b>macOS and Linux</b></summary>

<br>

```sh
# 1. Rust, if it is missing
#    (https://rustup.rs)
curl --proto '=https' --tlsv1.2 \
  -sSf https://sh.rustup.rs | sh

# 2. Build and install omni
#    into ~/.cargo/bin
cargo install --locked omni-tui \
  --git https://github.com/667700996/Mk.03-Rust-SystemMonitor
omni --version
```

omni gives Apple Terminal 256 colours unless `COLORTERM` says otherwise; [Environment](#environment)
explains why.
On Linux machines that expose no temperature sensors, the sensor rows of the storage and sensors panel stay empty.

</details>

<details>
<summary><b>Windows</b></summary>

<br>

```powershell
# Install Rust from
# https://rustup.rs (it also
# offers the MSVC build
# tools), then:
cargo install --locked omni-tui `
  --git https://github.com/667700996/Mk.03-Rust-SystemMonitor
omni --version
```

On Windows every signal is a hard kill ([Known limits](#limit-windows-signals)).

</details>

<details>
<summary><b>From a local clone (any platform)</b></summary>

<br>

In the clone from [Quick start](#-quick-start):

```sh
# installs the `omni` binary
cargo install --locked \
  --path crates/omni-tui
# or, without installing:
cargo build --release --locked
./target/release/omni --demo
```

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Usage

_The scenarios run from looking around to analysing a recording without a terminal._

They assume
`omni` is [installed](#-installation); from a clone, `cargo run -r --locked --` works in its place.

**Watch this machine.**

```sh
omni
```

**Explore without touching the host.** The [synthetic workstation](#the-synthetic-workstation)
is deterministic: the same seed always gives the same session.

```sh
omni --demo --seed 7
```

**Sample faster, keep more history.** The interval is 100&nbsp;ms–60&nbsp;s; history is 16–100,000
samples. Inside omni, <kbd>+</kbd> and <kbd>-</kbd> step through 100&nbsp;ms, 250&nbsp;ms, 500&nbsp;ms, 1&nbsp;s, 2&nbsp;s,
3&nbsp;s, 5&nbsp;s and 10&nbsp;s. Process, disk and sensor lists refresh at most every 900&nbsp;ms, so at shorter intervals some samples
repeat them ([Known limits](#limit-refresh-gate)).

```sh
# ten minutes at 4 Hz
omni --interval 250 --history 2400
```

**Record a session while you watch it.**

```sh
omni -r today.omni
```

**Replay it later, faster.** The cadence is the recorded one, divided by `--speed`; gaps are
clamped to 10&nbsp;ms–10&nbsp;s, so a long pause in the recording does not stall the replay.

```sh
omni --replay today.omni --speed 4
```

<a name="make-your-own-synthetic-recording"></a>

<details>
<summary><b>Make your own synthetic recording (no terminal, no host access)</b></summary>

<br>

```sh
# arguments: file, frames, seed
cargo run -r -p omni-collect \
  --example synth -- \
  hour.omni 3600 1
# hour.omni: 3600 frames,
# 1279255 bytes (355 B/frame)
omni --inspect hour.omni
```

</details>

**Summarise a recording without a terminal.** One pass over the file gives streaming quantiles, the event journal and the file's integrity. This is the summary of the synthetic hour that [Make your own synthetic recording](#make-your-own-synthetic-recording) creates (⋮ marks
nine event lines left out):

```sh
omni --inspect hour.omni
```

```text
hour.omni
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
    +2m 34s   Download burst 12.6 MiB/s              675× baseline of 19.1 KiB/s
    ⋮
    … and 89 more
```

<sub>The "constant memory" on the `quantiles:` line refers to the statistics; for the file, see [Known limits](#limit-whole-file).</sub>

**Start where you want to look.**

```sh
omni --tree --sort mem \
  --theme paper
# xterm 256-colour palette
omni --color 256
```

**Render a frame to SVG, for docs or bug reports.** Exports use the synthetic workstation unless
`--replay` is given, so they are deterministic.

```sh
omni --demo --frames 192 --tree \
  --export-svg storm.svg
omni --replay today.omni \
  --frames 600 --rewind 120 \
  --size 200x60 \
  --export-svg then.svg
```

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Architecture

_Three crates with one direction of dependency, three threads joined by channels and one pure reducer at the centre._

In the architecture flowcharts, colour names the crate:

- green is `omni-tui`, teal `omni-collect` and purple `omni-core`;
- orange is input and output, red an error;
- a dark node with a dashed grey outline is something an outside crate provides, such as a
  crossbeam channel;
- plain slate is a step, decision or value the diagram does not colour by crate;
- between crate boxes a solid arrow means _depends on_; inside a box it means _hands work or data to_;
- a dotted arrow is a dependency on an outside crate (in class and sequence diagrams, dotted keeps its
  UML meaning: _implements_, or a reply).

Class, state, sequence and ER diagrams draw every type in slate; a line under each diagram without crate subgraphs names its crates.
Diagrams that reuse these hues, plus blue, for their own categories say so there.

The three crates, what each holds and what it depends on:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: Crates and their dependencies
    accDescr: omni-tui (cli, runtime, terminal, app, ui, headless) depends on omni-collect and omni-core. omni-collect (Source trait, Sampler, recording, signal) depends on omni-core. omni-core (codec, math, rng, fmt, ring, window, stats, quantile, anomaly, fuzzy, braille) has no dependencies. External crates: omni-tui uses ratatui (and crossterm through it), clap and anyhow. omni-collect uses sysinfo. Both use crossbeam-channel.
    subgraph tui["omni-tui · the binary"]
        direction LR
        cli["cli<br/>clap flags"] --> rt["runtime<br/>select! loop"]
        rt --> app["app<br/>Model · Msg · Effect"]
        rt --> term["terminal<br/>raw mode · RAII guard"]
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
    cl["clap · anyhow"]:::ext
    sys["sysinfo"]:::ext
    cb["crossbeam-channel"]:::ext
    tui -.-> rat
    tui -.-> cl
    collect -.-> sys
    tui -.-> cb
    collect -.-> cb
    class cli,rt,term,app,ui,hl tui
    class src,smp,rec,sig collect
    class alg,low core
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

- **[`omni-core`](crates/omni-core/src/lib.rs).** It holds the algorithms in a `no_std` crate with
  `alloc` and no dependencies. Its statistics are streaming algorithms with bounded memory. The rest (rings,
  windows, codec, fuzzy matching, Braille, random numbers, formatting, maths) are pure functions
  or caller-sized buffers: a ring's capacity is fixed once, and a canvas is resized for each chart
  on every draw, reusing its allocation. Each can be property-tested
  alone and benchmarked, and the crate builds for a microcontroller (CI compiles it for
  `thumbv7em-none-eabihf`; running it there would need a global allocator).
- **[`omni-collect`](crates/omni-collect/src/lib.rs).** It turns the machine into `Snapshot`s. Three
  sources implement one trait; the `Sampler` runs one on its own thread, paces it from each sample's
  start, tees snapshots into an optional recorder and hands them to the main thread.
- **[`omni-tui`](crates/omni-tui/src/lib.rs).** It follows The Elm Architecture: `Model::update(Msg) ->
  Option<Effect>` is the only place state changes, and `view(frame, model, theme, depth, state)` only reads the
  model, writing nothing but presentation state (hit map, scroll offset, scratch). The same view draws
  to the terminal, to a test buffer and to the SVGs on this page.

### Threads and channels

The input and events channels are bounded (the capacity is in each box), so input and snapshots cannot queue
without bound. Only `SetInterval` and the `Shutdown` sent when the sampler is dropped use the
unbounded control channel. The three threads and the channels between them:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: Threads and channels
    accDescr: Three threads. omni-input reads crossterm events into the input channel, bounded at 128. The main thread selects on that channel, a 500 ms ticker and the sampler, calls Model::update and draws to the terminal. omni-sampler runs the sampler loop over a Source and a RecordingWriter that writes file.omni. Snapshots reach the main thread on the events channel, bounded at 2, and control messages (SetInterval, Shutdown) go back on the control channel.
    os(["operating system"]):::io --> source
    source["omni-sampler thread<br/>Source: live · synthetic · replay"] --> samp["omni-sampler thread<br/>Sampler loop"]
    samp --> writer["omni-sampler thread<br/>RecordingWriter"] --> file[("file.omni")]:::io
    kb(["keyboard · mouse · resize"]):::io --> inp["omni-input thread<br/>crossterm event::read"]
    samp --> c2[["events channel<br/>bounded, 2"]]:::ext
    inp --> c1[["input channel<br/>bounded, 128"]]:::ext
    c2 --> loop["main thread<br/>runtime::run, select!"]
    c1 --> loop
    tick[["ticker channel<br/>crossbeam tick · 500 ms"]]:::ext --> loop
    loop --> model["main thread<br/>Model::update"] --> draw["main thread<br/>terminal.draw"]
    draw --> tty(["terminal"]):::io
    loop --> c3[["control channel<br/>unbounded · SetInterval · Shutdown"]]:::ext
    c3 --> samp
    class inp,loop,model,draw tui
    class samp,source,writer collect
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Teal is `omni-collect` (the sampler loop, the source and the recording writer); green is `omni-tui` (the input thread, the select loop, the model and drawing).</sub>

### The life of one sample

From the operating system to a pixel, one snapshot crosses two threads and is folded into every
statistic once (unless the event loop drops it, a [rare exception](#replay-exceptions)). The path of that snapshot, step by step:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","actorBkg":"#3A4260","actorBorder":"#8088A6","actorTextColor":"#FFFFFF","actorLineColor":"#8088A6","signalColor":"#8088A6","signalTextColor":"#FFFFFF","labelBoxBkgColor":"#4B5580","labelBoxBorderColor":"#8088A6","labelTextColor":"#FFFFFF","loopTextColor":"#FFFFFF","noteBkgColor":"#3A4260","noteTextColor":"#FFFFFF","noteBorderColor":"#8088A6","activationBkgColor":"#0E7490","activationBorderColor":"#5EE7FF","sequenceNumberColor":"#0B0D17"},"sequence":{"wrap":true,"width":128,"actorMargin":40,"messageMargin":40},"themeCSS":".messageText,.loopText,.loopText tspan{stroke:#1C212A !important;stroke-width:9px !important;paint-order:stroke !important;stroke-linejoin:round !important}"}}%%
sequenceDiagram
    accTitle: The life of one sample
    accDescr: The sampler waits for its deadline, takes an already quantised Snapshot from the Source, writes a delta frame with a CRC when recording and sends the snapshot to the main thread. The runtime calls update, which pushes the history, runs the detectors and, when the view is live, rebuilds the process rows. The runtime then handles whatever is already waiting, draws once and feeds the frame time back to the P² estimators.
    participant Src as Source
    participant S as Sampler thread
    participant R as Runtime, main thread
    participant M as Model
    participant V as view
    rect rgb(28, 33, 42)
        S->>S: select! on control until the deadline
        S->>Src: sample()
        Src-->>S: quantised Snapshot
        opt with -r
            Note over S: the recorder writes a delta frame + CRC-32
        end
        S->>R: SamplerEvent::Snapshot
        R->>M: update(Msg::Sample)
        Note over M: push history,<br/>run detectors,<br/>rebuild rows<br/>if live
        R->>R: handle what is already waiting
        R->>V: draw once
        V-->>R: ratatui writes only changed cells
        R->>M: Msg::Rendered(frame time) → P² estimators
    end
```

<sub>`Source` and the sampler thread are `omni-collect`'s; the runtime, `Model` and `view` are `omni-tui`'s.</sub>

### Sources are interchangeable

A live machine, a synthetic one and a recording all implement
[`Source`](crates/omni-collect/src/source.rs) and produce the same `Snapshot`. Besides the snapshots, only `SourceKind`,
the `HostInfo` header, the recording's statistics with each snapshot and the `Finished` and
`RecorderFailed` events reach the UI. It uses the kind to label the source and to refuse signals and interval changes where they
make no sense. The trait and its three implementations:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","classText":"#FFFFFF"},"class":{"hideEmptyMembersBox":true}}}%%
classDiagram
    accTitle: The Source trait and its implementations
    accDescr: LiveSource, SyntheticSource and ReplaySource implement the Source trait, whose methods are host, sample, next_delay, warmup and kind.
    direction LR
    class Source {
        <<trait>>
        requires Send
        +host() HostInfo
        +sample() Option~Snapshot~
        +next_delay(requested) Duration
        +warmup() Duration
        +kind() SourceKind
    }
    class LiveSource {
        sysinfo System, Networks, Disks, Components
        processes, disks, sensors at most every 900 ms
        warmup = MINIMUM_CPU_UPDATE_INTERVAL
        +new() LiveSource
    }
    class SyntheticSource {
        PCG32 stream 0x0DD5EED5
        one seed, one session
        +new(seed) SyntheticSource
    }
    class ReplaySource {
        RecordingReader over a .omni file
        next_delay = recorded gap / speed,
        clamped to 10 ms–10 s
        +open(path, speed)
    }
    Source <|.. LiveSource
    Source <|.. SyntheticSource
    Source <|.. ReplaySource
```

<sub>`Source` and its three implementations are all `omni-collect`'s.</sub>

### What the model is made of

The reducer's state is a handful of `omni-core` structures composed together. Nothing in it grows
with uptime; what it costs is set by `--history` and the number of processes. The types the model owns:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","classText":"#FFFFFF"},"class":{"hideEmptyMembersBox":true}}}%%
classDiagram
    accTitle: What the model owns
    accDescr: Model owns History, ProcessView, EventLog and Perf. History owns a Series per metric, each with a ring of values, a sliding-window peak, lifetime Welford statistics, a P² p95 and an EWMA. EventLog holds a ring of 256 events, spike detectors for CPU, download, temperature and each core, the memory alarm and a ring of the last 64 CPU-surge marks for the chart.
    direction LR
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
        +push(snapshot)
    }
    class Series {
        values: Ring~f32~
        window_peak: SlidingMax
        lifetime: Welford
        p95: P2Quantile
        smooth: Ewma span 8
        +push(value)
    }
    class ProcessView {
        sort, descending, tree
        matcher: FuzzyMatcher
        rows: 24-byte Row indices
        selected: ProcessKey
        +rebuild(snapshot)
    }
    class EventLog {
        events: Ring~Event~ of 256
        cpu, rx, temp: SpikeDetector
        cores: one SpikeDetector each
        mem_alarm: 90 / 85% hysteresis
        cpu_marks: Ring~u64~ of 64
        +observe(seq, snapshot)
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

<sub>All these types are `omni-tui`'s; the rings, windows and estimators inside them come from
`omni-core`. `Model` owns `History`, `ProcessView`, `EventLog` and `Perf`; `History` owns a `Series` per metric,
each with a ring of values, a sliding-window peak, lifetime Welford statistics, a P² p95 and an
EWMA.</sub>

Each retained snapshot keeps its whole process list. A `ProcessSample` is 56&nbsp;bytes on a 64-bit
target, and its name is an interned `Arc<str>` that every snapshot shares. The process lists
therefore take about history × processes × 56&nbsp;B: 25&nbsp;MiB at the default 600 samples on a Mac with
about 790 processes (the [Mac recording](#where-the-bytes-go)), and 152&nbsp;MiB with
`--history 3600`.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Deep dives

_Seventeen mechanisms behind omni, each opening with its key idea, its source, its tests and one figure._

- [**The event loop**](#the-event-loop): one select!, one draw per batch
- [**The sampler thread**](#the-sampler-thread): deadlines, backpressure, shutdown
- [**Quantised at the source**](#quantised-at-the-source): why replay equals live
- [**Time travel**](#time-travel): a cursor that survives eviction
- [**Rings and sliding windows**](#rings-and-sliding-windows): sequence numbers, monotonic deque
- [**Moments without storage**](#moments-without-storage): Welford, Chan, West, EWMA
- [**Quantiles without samples**](#quantiles-without-samples): P² with five markers
- [**Anomaly detection**](#anomaly-detection): scored before learning, so a spike cannot hide
- [**Fuzzy search**](#fuzzy-search): fzy's optimal alignment
- [**Braille charts**](#braille-charts): 4× the vertical resolution
- [**Colour: OKLab gradients and 256-colour fallback**](#colour-oklab-gradients-and-256-colour-fallback): mixed in a perceptual space, matched by redmean
- [**Rendering and SVG export**](#rendering-and-svg-export): one buffer, three destinations
- [**Signals that guard against PID reuse**](#signals-that-guard-against-pid-reuse): identity is (PID, start time)
- [**The process table and tree**](#the-process-table-and-tree): 24-byte rows, packed tree guides
- [**`--inspect`: a recording in one pass**](#--inspect-a-recording-in-one-pass): the replay reader, printing plain text
- [**The synthetic workstation**](#the-synthetic-workstation): PCG32, fractal noise, compile storms
- [**A correctly rounded square root without std**](#a-correctly-rounded-square-root-without-std): Newton plus an exact u128 test

The fold under each gives the reason, the principle (with the formula, where there is one), the cost and the tests. Measured costs are in [Performance](#-performance), and the recording format has its own section, [The `.omni` session format](#-the-omni-session-format).

### The event loop

_The main thread blocks in one `select!` over three channels, drains everything already waiting and draws once per batch._

**Source.** [`runtime.rs`](crates/omni-tui/src/runtime.rs)<br>
**Tests.** [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)

One wake-up of the loop, from the wait to the draw:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: One wake-up of the event loop
    accDescr: The loop waits in select on input, the sampler and the tick, maps the event to a Msg and calls Model::update. An Effect may quit, change the interval through the control channel or send a signal. While another message is already waiting it keeps updating, at most 256 messages per draw, then draws once if any non-tick message arrived, the terminal was resized or a tick has a footer message to expire.
    wait{{"select! on input · sampler · tick<br/>→ Msg (mouse via hit_test)"}} --> upd["Model::update"]
    upd -->|"Effect::Quit"| exit(["restore terminal, exit"]):::io
    upd -->|"any other effect runs:<br/>SetInterval → control&nbsp;channel,<br/>Signal → signal::terminate"| more
    more{"another message<br/>waiting? ≤ 256"} -->|"yes, try_recv"| upd
    more -->|"queue empty,<br/>or 256 handled"| dirty{"redraw?"}
    dirty -->|"yes: a non-tick message,<br/>a resize or a tick<br/>with a footer message"| draw["draw once<br/>time it → Msg::Rendered"]:::tui
    dirty -->|"only plain ticks, or input<br/>that maps to no message"| wait
    draw --> wait
    class wait,upd tui
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Green is `omni-tui`: the wait, `Model::update` and the draw.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** A monitor must keep up with a fast replay (up to one sample per 10&nbsp;ms) or a flood of mouse
events, and react to a keystroke within one frame without ever spinning.

**Principle.** The main thread ([`runtime.rs`](crates/omni-tui/src/runtime.rs)) blocks in a single
`crossbeam_channel::select!` over three receivers. When one
fires it drains everything already waiting (up to `MAX_BATCH` = 256 messages), applies each to the
reducer, executes the returned effects and then draws **once**. A tick that changes nothing does not
redraw: only a visible footer message makes the 500&nbsp;ms ticker dirty the frame.

**Structure.** Terminal state is RAII: [`TerminalGuard`](crates/omni-tui/src/terminal.rs) enters raw mode, the
alternate screen and mouse capture, and restores all three on drop _and_ from a chained panic hook,
so a panic prints a readable message on a restored terminal.

**Cost.** Between samples, the thread sleeps in `select!` except for the ticker's two wake-ups a
second; each sample wakes it for one reducer call and one full redraw. A batch of _k_ ≤ 256 messages costs _k_ reducer calls and one frame.

**Tests.** [`runtime.rs`](crates/omni-tui/src/runtime.rs) itself has none. The
[state-machine test](crates/omni-tui/tests/state_machine.rs) drives the same `Model::update`, hit map and
`view` the loop calls, one message per render.

**Limits.** The 257th message of a batch is currently dropped. The input thread can refill its channel that fast while the mouse moves, and a dropped sample is a [replay exception](#replay-exceptions).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The sampler thread

_One thread paces each sample from the start of the last one, and every place it waits also listens for `Shutdown`._

**Source.** [`sampler.rs`](crates/omni-collect/src/sampler.rs) · [`live.rs`](crates/omni-collect/src/live.rs)<br>
**Tests.** [`sampler.rs`](crates/omni-collect/src/sampler.rs)

The sampler's states, from spawn to stop:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","stateBkg":"#3A4260","stateLabelColor":"#FFFFFF","labelColor":"#FFFFFF","transitionColor":"#8088A6","transitionLabelColor":"#FFFFFF","compositeBackground":"#8B93B01F","compositeTitleBackground":"#4B5580","compositeBorder":"#8088A6","altBackground":"#8B93B01F","specialStateColor":"#8088A6","innerEndBackground":"#8088A6","labelBackgroundColor":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}"}}%%
stateDiagram-v2
    accTitle: Sampler states
    accDescr: After spawning, the sampler warms up, then samples. A snapshot passes through Recording when -r is given, where a write failure drops the recorder, then Sending, then Waiting for the deadline. SetInterval re-paces the deadline. An exhausted source moves to Finished. Shutdown, from warming up, recording (while reporting a write failure), sending, waiting or finished, leads to Stopped, and dropping the sampler joins the thread.
    [*] --> WarmingUp: spawn
    WarmingUp --> Sampling: warm-up elapsed
    Sampling --> Recording: with -r
    Sampling --> Sending: snapshot
    Recording --> Sending: frame written, or recorder dropped
    Recording --> Stopped: Shutdown, while reporting a write failure
    Sending --> Waiting: delivered
    Waiting --> Waiting: SetInterval
    Waiting --> Sampling: deadline
    Sampling --> Finished: source exhausted
    WarmingUp --> Stopped: Shutdown
    Sending --> Stopped: Shutdown
    Waiting --> Stopped: Shutdown
    Finished --> Stopped: Shutdown
    Stopped --> [*]: Drop joins the thread
```

<sub>Every state is the `omni-collect` sampler thread's.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** The `sysinfo` refresh of every process, disk and sensor is the slowest thing omni does
([Performance](#-performance)). That work must
never block a keystroke, queue without bound or ignore a request to stop.

**Principle.** Every place the sampler waits (the first CPU refresh, the next deadline, a full events channel)
is a `select!` that also listens to the control channel, so `Shutdown` is honoured from any of them. A sample or a frame write already in progress finishes first. The next sample is due at `started + next_delay(interval)`, so collection time never accumulates as drift. The wake-up latency of each sleep still does: in the
Mac recording, samples at the default interval came 1.010&nbsp;s apart on average. `SetInterval` re-paces
that deadline from the same start. If writing a frame fails, the sampler reports `RecorderFailed`,
drops the recorder and keeps sampling.

**Structure.** A live sample comes from [`LiveSource`](crates/omni-collect/src/live.rs), which refreshes CPU,
memory and network on every sample, and processes, disks and sensors at most every 900&nbsp;ms. It skips
Linux threads (listed as tasks, they would be counted twice), which also hides kernel threads such
as `kworker`. It also skips the sealed macOS system volumes under `/System/Volumes`.

**Cost.** One operating-system thread, asleep between samples; it shares no lock with the UI, only the
channels.

**Tests.** [`sampler.rs`](crates/omni-collect/src/sampler.rs) checks that interval changes apply
immediately, that dropping the sampler never deadlocks even when the UI stops reading and that the recorder writes exactly what was emitted.

**Limits.** If the UI stalls, the sampler blocks rather than buffers: memory stays bounded, but sampling and
recording pause with the UI. When the UI catches up, the first three snapshots it receives are from
the start of the stall (two in the channel, one waiting to be sent). It folds in what has
arrived and draws once per batch, one frame or two depending on how the two threads interleave. The
history then has a gap that the charts, indexed by sample rather than by time, do not show.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Quantised at the source

_Every source rounds its readings to a fixed resolution before it builds the snapshot, so live mode, the recording and the replay work from the same numbers._

**Source.** [`model.rs`](crates/omni-collect/src/model.rs)<br>
**Tests.** [`model.rs`](crates/omni-collect/src/model.rs) · [`recording.rs`](crates/omni-collect/src/recording.rs) · [`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs)

Where the rounding happens and where the rounded values go:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: Quantised at the source
    accDescr: A sysinfo reading in f32 or f64 is rounded by quantize_pct, quantize_celsius or quantize_load to 0.01 per cent, 0.1 degree Celsius or 0.01, then built into a Snapshot. The Snapshot goes to Model::update live, and to the encoder, which stores the integer round of s times q, where s is 100, or 10 for temperatures. The reader divides that integer by s as f32, and replay feeds Model::update the same values.
    raw["sysinfo reading<br/>f32 · f64"]:::io --> q["quantize_pct · celsius · load<br/>0.01% · 0.1 °C · 0.01"]
    q --> snap["Snapshot"]
    snap --> live["Model::update<br/>live"]
    snap --> enc["encoder<br/>integer round(s q)<br/>s = 100, or 10 for °C"]
    enc --> dec["reader<br/>n / s as f32"]
    dec --> rep["Model::update<br/>replay, same values"]
    class q,snap,enc,dec collect
    class live,rep tui
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Teal is `omni-collect` (quantisation, `Snapshot`, the encoder and the reader); green is `omni-tui` (`Model::update`, live and replayed).</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** A replay must be indistinguishable from the session it came from, down to every chart and
every anomaly. Raw `f32` readings from `sysinfo` carry arbitrary low bits, and a format that rounded
them only on disk would hand replay slightly different numbers from the ones live mode saw.

**Principle.** Every source rounds its readings to a fixed resolution before it builds the
`Snapshot` ([`model.rs`](crates/omni-collect/src/model.rs)): CPU percentages and load averages to
0.01 and temperatures to 0.1&nbsp;°C. CPU and load are also clamped to 0–10⁷% and 0–10⁶, so the stored
integer fits a `u32`; a non-finite reading is stored as 0. Memory, swap and
network values are byte counts and rates, integers already. With a scale $`s`$ (100 for CPU and load, 10 for temperatures), the recorder stores the integer $`n = \mathrm{round}(s\,q)`$ and
the reader rebuilds $`n / s`$ in `f32`:

```math
\begin{aligned}
q &= \frac{\mathrm{round}(s\,v)}{s} \\
\mathrm{decode}(\mathrm{encode}(q)) &= q \quad (0 \le q < 2^{16})
\end{aligned}
```

Load averages arrive as `f64` and are rounded in `f32`, so both sides do the same arithmetic. Integer
fields round-trip at any size, and every decoded percentage, load average or temperature below 65,536 is therefore bit for bit the one live mode saw. There is one exception: a value that rounds to −0.0 comes back as +0.0, which compares equal but has the other sign bit.

**Cost.** One multiply, round and divide per value at collection time; detail finer than that
resolution is lost for good.

**Tests.** `quantisation_is_idempotent` rounds each value twice; `roundtrip_is_bit_exact` and the
`arbitrary_sessions_roundtrip` property check that the decoded snapshots compare equal
(`==`, which counts −0.0 and +0.0 as the same); the
replay-equivalence test checks it end to end ([Quality and correctness](#-quality-and-correctness)).

**Limits.** From 65,536.02 to 83,886.02 (just above 2¹⁶ to just below 2²³/100), the two `f32` roundings, one when
the value is quantised and one when it is encoded, can together land $`100\,q`$ exactly on half an
integer. `round` breaks that tie away from zero, so the decoded value comes back one 0.01 step high
(65,536.02 becomes 65,536.03). The property test stays below 4,000%. A separate check of every whole
number of hundredths that an `f32` holds exactly, up to the 10⁷% clamp (65,956,649 values, outside the
test suite), found 293,601 mismatches. All are such ties, and all fall in that band. Only a CPU% on a
host with more than 655 logical cores, or a load average above 65,536, gets that large.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Time travel

_The time cursor is a lifetime sequence number, not an index into the ring, so it stays valid while new samples arrive and old ones are evicted._

**Source.** [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) · [`ring.rs`](crates/omni-core/src/ring.rs)<br>
**Tests.** [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)

The states of the time cursor:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart LR
    accTitle: The time cursor
    accDescr: Live goes to Paused with space, a step back, Home, a chart click or the wheel scrolled back. Paused moves with the step keys, clicks and the wheel while samples keep arriving, and returns to Live with space, End or Esc, or by stepping to the newest sample, unless the source has finished.
    L(["Live"]) -->|"space, step back, Home,<br/>chart click, wheel back"| P(["Paused"])
    P -->|"step keys, click, wheel"| P
    P -->|"space, End or Esc,<br/>or stepping to the newest<br/>(not once the source<br/>has finished)"| L
    class L,P tui
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Green is `omni-tui`: the cursor is part of the model.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** The moment worth looking at is usually a few seconds old.

**Principle.** When the sample the cursor points at falls off
the end of the ring, the cursor is clamped to the oldest one still held. Pausing pins the cursor, not the screen: the
sampler, the recorder and the detectors keep running, and the charts and the heatmap keep scrolling
with the cursor drawn as a highlighted column. Panel headings, gauges, the process table, the
inspector and the events show the snapshot at the cursor; events after it are drawn in a faded colour
(darker, in the light `paper` theme) and labelled `+`.

The avg · σ · p95 · peak · ewma row under the CPU chart does not follow the cursor. Avg, σ and p95
cover everything since launch, evicted samples included: a P² p95 needs a fixed state and constant
time per sample, where an exact p95 of the retained window would sort it on every frame. Peak covers
the retained history; ewma is the newest smoothed value.

**Structure.** Input modes and the time cursor are independent: pausing does not change the mode, and searching
does not move the cursor ([Keyboard and mouse](#keyboard-and-mouse)). The input modes:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart LR
    accTitle: Input modes
    accDescr: From Normal: slash opens Search, which Enter leaves keeping the filter and Esc leaves clearing it. Question mark or F1 opens Help, which any key closes (q also quits). x, Shift+X, Shift+K or Delete opens Confirm, only on a live source that is not paused, which confirming or cancelling closes.
    N(["Normal"]) <-->|"/ opens<br/>Enter keeps, Esc clears"| S(["Search"])
    N <-->|"? or F1 opens<br/>any key closes, q quits"| H(["Help"])
    N <-->|"x, Shift+X, Shift+K or Delete opens (live, not paused)<br/>y confirms, Esc cancels"| C(["Confirm"])
    class N,S,H,C tui
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Green is `omni-tui`: every mode lives in the model.</sub>

**Cost.** Finding the moment is O(1): [`Ring::get_seq`](crates/omni-core/src/ring.rs) turns a
sequence number into an offset with one subtraction, and the snapshot at the cursor is an `Arc` the
history already holds. What a seek really costs is one rebuild of the process rows for that snapshot
(score, sort and emit, as in [The process table and tree](#the-process-table-and-tree)).

**Tests.** `time_travel_pins_a_moment_while_data_keeps_flowing` and `evicted_cursor_is_clamped` in
[`app/mod.rs`](crates/omni-tui/src/app/mod.rs); the state machine asserts after every random step
that the cursor never dangles, including while paused mid-history as samples are evicted. It does not
check that a paused cursor stays put, so one that slid with each eviction would still pass. No test
checks that the detectors keep running while paused (skipping them passes). A seek that keeps the old
process rows passes the local suite and fails only in CI's 2,000 sessions, because short sessions seldom
reach sample 28, where the synthetic process list first changes.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Rings and sliding windows

_`Ring<T>` counts every push, so any retained sample is found in O(1) by its sequence number._

**Source.** [`ring.rs`](crates/omni-core/src/ring.rs) · [`window.rs`](crates/omni-core/src/window.rs)<br>
**Tests.** [`ring.rs`](crates/omni-core/src/ring.rs) · [`window.rs`](crates/omni-core/src/window.rs)

A ring of capacity 6 after 9 pushes, with a cursor at sequence 4:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart LR
    accTitle: A ring addressed by sequence numbers
    accDescr: A ring of capacity 6 after 9 pushes, so first_seq is 3 and sequences 0 to 2 are evicted. Slots 0 to 5 hold sequences 6, 7, 8, 3, 4 and 5. The head, slot 3, holds the oldest. A cursor at sequence 4 resolves to slot 4, highlighted.
    subgraph ring["Ring, capacity 6, after 9 pushes:<br/>first_seq = 3, seq 0–2 evicted"]
        direction LR
        s0["slot 0<br/>seq 6"] --- s1["slot 1<br/>seq 7"] --- s2["slot 2<br/>seq 8<br/>newest"] --- s3["slot 3<br/>head<br/>seq 3<br/>oldest"] --- s4["slot 4<br/>seq 4<br/>cursor"] --- s5["slot 5<br/>seq 5"]
    end
    class s0,s1,s2,s3,s5 core
    class s4 tui
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>A ring of capacity 6 after 9 pushes: `first_seq` is 3 and sequences 0–2 are evicted; slots 0–5
hold sequences 6, 7, 8, 3, 4 and 5, and the head, slot 3, holds the oldest. A cursor at sequence 4
resolves to slot 4. Purple is `omni-core` (the ring); green is `omni-tui` (the cursor that reads it).</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** History must be fixed-size, cheap to push and addressable by a cursor that outlives
eviction; the peak over the retained history must not cost O(history) per sample.

**Principle.** [`Ring<T>`](crates/omni-core/src/ring.rs) counts every push. With capacity $`C`$ and
$`P`$ pushes it holds $`\min(P, C)`$ items, and the oldest has sequence number
$`\text{first\_seq} = P - \text{len}`$. Sequence $`s`$ is present iff $`\text{first\_seq} \le s < P`$, at offset
$`s - \text{first\_seq}`$ from the head. [`SlidingMax`](crates/omni-core/src/window.rs) keeps a
_monotonic deque_ of `(seq, value)`: a new value pops every older value it dominates, and the front
expires when it leaves the window. Each sample is pushed and popped at most once, so the cost is O(1)
amortised. Minimum and maximum share one type, `SlidingExtremum<const MAX: bool>`, with no runtime
branch on the direction.

**Cost.** O(1) per push, and amortised O(1) per sliding-window update with O(w) memory, both a few
nanoseconds.

**Tests.** Property tests compare the ring with a bounded `VecDeque`
and the window with a brute-force scan; NaN occupies a slot but never becomes the extremum.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Moments without storage

_Welford's method updates the mean and the variance in one pass, in constant memory, and exponential weights give the smoothed value._

**Source.** [`stats.rs`](crates/omni-core/src/stats.rs)<br>
**Tests.** [`stats.rs`](crates/omni-core/src/stats.rs)

The weight an EWMA gives a sample of each age, for the CPU
detector (span 45, half-life 15.6 samples; bars) and for the `ewma` readout under the CPU chart (span 8, half-life 2.8 samples; line):

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#1C212A","titleColor":"#FFFFFF","xAxisLabelColor":"#FFFFFF","xAxisTitleColor":"#FFFFFF","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#FFFFFF","yAxisTitleColor":"#FFFFFF","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#BFDBFE, #FB923C, #C2410C, #4ADE80, #22D3EE, #FBBF24, #F87171, #C084FC"}},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}"}}%%
xychart-beta
    accTitle: EWMA weight by age
    accDescr: With span 45 the newest sample has 4.35 per cent of the weight, falling slowly to 0.30 per cent at age 60. With span 8 it has 22.2 per cent, below 1 per cent by age 15.
    title "Weight by age, % (bars: span 45, line: span 8)"
    x-axis "age in samples" [0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60]
    y-axis "weight %" 0 --> 23
    bar [4.35, 3.48, 2.79, 2.23, 1.79, 1.43, 1.15, 0.92, 0.73, 0.59, 0.47, 0.38, 0.30]
    line [22.22, 6.33, 1.80, 0.51, 0.15, 0.04, 0.01, 0, 0, 0, 0, 0, 0]
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/ewma-weights-dark.svg">
  <img src="docs/media/diagrams/ewma-weights-light.svg" alt="Bars and a line: a span-45 EWMA (bars) gives the newest sample 4.35 per cent weight, decaying slowly to 0.30 per cent at age 60; a span-8 EWMA (line) gives 22.2 per cent, falling below 1 per cent by age 15.">
</picture>

</details>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** Every metric needs a mean, σ and a smoothed value over an unbounded session, in constant
memory and without the catastrophic cancellation of the textbook formula $`\sum x^2 - n\bar{x}^2`$.

**Principle.** [`Welford`](crates/omni-core/src/stats.rs)[^welford] updates the mean and the sum of squared
deviations $`M_2`$ in one pass:

```math
\begin{aligned}
\delta &= x - \mu_{n-1} \\
\mu_n &= \mu_{n-1} + \frac{\delta}{n} \\
M_{2,n} &= M_{2,n-1} + \delta\,(x - \mu_n) \\
\sigma^2 &= \frac{M_2}{n-1}
\end{aligned}
```

Two partial results merge exactly (Chan, Golub and LeVeque[^chan]), which the tests check against
concatenation:

```math
\begin{aligned}
\delta &= \mu_b - \mu_a \\
\mu &= \mu_a + \delta\,\frac{n_b}{n} \\
M_2 &= M_{2,a} + M_{2,b} + \delta^2\,\frac{n_a n_b}{n}
\end{aligned}
```

Baselines that must _adapt_ use exponential weighting with $`\alpha = 2/(N+1)`$ for a span of $`N`$
samples, so a sample of age $`k`$ keeps the weight $`\alpha(1-\alpha)^k`$. `Ewma` is $`v \leftarrow v + \alpha(x - v)`$; `EwmStats` adds a weighted variance, using West's[^west] incremental update in
the exponentially weighted form Finch[^finch] derives:

```math
\begin{aligned}
d &= x - \mu \\
i &= \alpha d \\
\mu &\leftarrow \mu + i \\
\sigma^2 &\leftarrow (1-\alpha)\,(\sigma^2 + d\,i)
\end{aligned}
```

**Cost.** O(1) time per sample and five numbers of state (count, mean, $`M_2`$, min, max).

**Tests.** Welford matches a two-pass computation, merging
matches concatenation, a huge constant offset (10⁹) stays stable and an EWMA never leaves the range it
has observed. The weighted variance of `EwmStats`, which every detector divides by, is tested only
on constant input.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Quantiles without samples

_The P² algorithm estimates p95 and p99 of an unbounded stream from five markers each, keeping no samples._

**Source.** [`quantile.rs`](crates/omni-core/src/quantile.rs)<br>
**Tests.** [`quantile.rs`](crates/omni-core/src/quantile.rs)

The estimated p95 (bars) against the exact one (line) as the first compile storm arrives in the synthetic
workstation's CPU history (seed 42):

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#1C212A","titleColor":"#FFFFFF","xAxisLabelColor":"#FFFFFF","xAxisTitleColor":"#FFFFFF","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#FFFFFF","yAxisTitleColor":"#FFFFFF","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#BFDBFE, #FB923C, #C2410C, #4ADE80, #22D3EE, #FBBF24, #F87171, #C084FC"}},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}"}}%%
xychart-beta
    accTitle: P² lag after a sudden jump
    accDescr: Over samples 25 to 49 of the demo CPU history, the exact p95 jumps from 11 to 92 per cent between samples 29 and 32, while the P² estimate climbs from 11 to 91 per cent over samples 30 to 39. From then on both sit near 93 per cent.
    title "p95 of total CPU %, samples 25–49 (bars: P², line: exact)"
    x-axis "sample" [25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49]
    y-axis "p95 %" 0 --> 100
    bar [11.2, 11.2, 11.2, 11.2, 11.2, 15.4, 25.4, 41.1, 57.5, 71.8, 80.8, 84.5, 87.1, 89.6, 91.4, 92.4, 93.0, 93.0, 93.0, 93.5, 93.5, 93.5, 93.5, 93.5, 93.5]
    line [11.4, 11.4, 11.4, 11.4, 11.5, 37.9, 64.8, 91.8, 91.9, 92.3, 92.6, 92.6, 92.6, 92.6, 92.6, 92.6, 93.2, 93.2, 93.4, 93.4, 93.4, 93.4, 93.4, 93.4, 93.4]
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/p2-lag-dark.svg">
  <img src="docs/media/diagrams/p2-lag-light.svg" alt="Bar and line chart of p95 of total CPU over samples 25 to 49. The exact p95 line jumps from 11 to 92 per cent between samples 29 and 32; the P² estimate bars climb from 11 to 91 per cent over samples 30 to 39, then both sit near 93 per cent.">
</picture>

</details>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** An exact p95 or p99 of an unbounded stream needs every sample kept; omni must estimate
both in a fixed state per metric.

**Principle.** [`P2Quantile`](crates/omni-core/src/quantile.rs) implements Jain and Chlamtac's P²
algorithm[^p2]. Five markers track the minimum, $`p/2`$, $`p`$, $`(1+p)/2`$ and the maximum. Their desired
positions start at $`n' = [1,\ 1+2p,\ 1+4p,\ 3+2p,\ 5]`$ and advance by $`[0,\ p/2,\ p,\ (1+p)/2,\ 1]`$
per sample. When marker $`i`$ is at least one position away from where it should be and has room to
move, it moves by $`d = \pm 1`$ and its height is corrected with the piecewise-parabolic formula

```math
\begin{aligned}
q_i' &= q_i + \frac{d\,(a + b)}{n_{i+1} - n_{i-1}} \\
a &= (n_i - n_{i-1} + d)\,\frac{q_{i+1} - q_i}{n_{i+1} - n_i} \\
b &= (n_{i+1} - n_i - d)\,\frac{q_i - q_{i-1}}{n_i - n_{i-1}}
\end{aligned}
```

falling back to linear interpolation towards the neighbour if the parabola would break the ordering.

**Cost.** O(1) time per sample and fixed state (five markers with their positions), whatever the
stream's length.

**Tests.** With fewer than five samples the estimate is the sample at sorted position $`\mathrm{round}(p\,(n-1))`$,
counting from 0. That is close to nearest-rank but not the same: the median of four samples is the
third. Only the median of one and of three samples is tested. On skewed test data, p90 and p99 come
within 2% of the exact quantiles. Property tests check that the markers stay sorted and that the
estimate stays within the observed extremes.

**Limits.** Because a marker moves at most one position per sample, the estimate lags a sudden jump. On the
synthetic workstation's 240-sample CPU history (seed 42), fed through the real `P2Quantile::new(0.95)`, the first
compile storm lifts the exact (nearest-rank) p95 to 92% within three samples; the estimate takes 11.
Over the remaining 200 samples its error peaks at 0.81 percentage points (mean 0.16).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Anomaly detection

_Each value is scored against an EWMA baseline before the baseline learns from it, so a spike cannot hide in its own statistics._

**Source.** [`anomaly.rs`](crates/omni-core/src/anomaly.rs) · [`events.rs`](crates/omni-tui/src/app/events.rs)<br>
**Tests.** [`anomaly.rs`](crates/omni-core/src/anomaly.rs) · [`events.rs`](crates/omni-tui/src/app/events.rs)

One step of a detector:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: One step of a spike detector
    accDescr: NaN is ignored. Otherwise z is the distance from the mean in units of the larger of sigma and the sigma floor. An anomaly is reported only when the detector is warmed up, z exceeds tau and it is not in its refractory period. The sample is then learned whether or not it was flagged, but NaN is never learned.
    x(["sample x"]) --> nan{"NaN?"}
    nan -->|"yes"| skip(["ignored"])
    nan -->|"no"| z["z = (x − μ) / max(σ, floor)"]
    z --> fire{"warmed up, z > τ<br/>and not refractory?"}
    fire -->|"yes"| ev["Anomaly { value, baseline, z }<br/>start refractory"]:::bad
    fire -->|"no"| learn
    ev --> learn["then learn:<br/>EwmStats.push(x)"]
    class z,learn core
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Purple is `omni-core` (the detector); red is the event it raises.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** A statistic that learns from a spike before judging it will call the spike normal.

**Principle.** [`SpikeDetector`](crates/omni-core/src/anomaly.rs) scores each value against an
EWMA baseline ($`\mu`$, $`\sigma`$ from `EwmStats`) **before** learning from it:

```math
\begin{aligned}
z &= \frac{x - \mu}{\max(\sigma,\ \sigma_{\text{floor}})} \\
\text{alert} &\iff z > \tau \\
&\quad\ \wedge\ n \ge \max(\text{span}, 2) \\
&\quad\ \wedge\ \text{not refractory}
\end{aligned}
```

The σ floor stops the detector from calling a 0.3% blip on an idle machine (σ ≈ 0) a "40σ event";
the warm-up keeps it silent until the baseline has settled; the refractory period turns one sustained
burst into one event. Every value except NaN is learned, whether it was flagged or not. Detection is upward-only by
default: for load metrics a sudden drop is rarely actionable.

**Structure.** Each metric gets its own shape ([`events.rs`](crates/omni-tui/src/app/events.rs)); spans and refractory
periods count samples:

| Detector | Signal and parameters · why it is shaped this way |
|---|---|
| **CPU surge** | total % · span&nbsp;45 · τ&nbsp;3.5 · σ&nbsp;floor&nbsp;4.0 · refractory&nbsp;20<br>Critical above 90%, warning otherwise; the event names the busiest process at that moment and gives the baseline |
| **Runaway core** | each core % · span&nbsp;30 · τ&nbsp;4.5 · σ&nbsp;floor&nbsp;9.0 · refractory&nbsp;25<br>Reported only while the total is under 60%: one pegged core behind a calm average is a runaway thread. It names the busiest process machine-wide, which is only a guess: omni does not see core affinity |
| **Download burst** | $`\ln(1 + \text{rx B/s})`$ · span&nbsp;45 · τ&nbsp;4.0 · σ&nbsp;floor&nbsp;0.9 · refractory&nbsp;15<br>Network spans orders of magnitude, so it is scored in log space and reported as a multiple of $`e^{\mu} - 1`$ |
| **Thermal rise** | hottest sensor °C · span&nbsp;60 · τ&nbsp;4.0 · σ&nbsp;floor&nbsp;1.5 · refractory&nbsp;30<br>Slow-moving: a long baseline and a long silence |
| **Memory pressure** | used %<br>Not a z-score: a hysteresis band raises the alarm at 90% and clears it at 85%, one alarm per episode |

**The first six minutes of a synthetic hour.** The inspect
summary of the `synth` recording under [Usage](#-usage) lists the anomalies of seed 1; the severity marks (•&nbsp;info, ▲&nbsp;warning, ◆&nbsp;critical) come from the live
journal, since that summary leaves them out. The anomalies in two-minute bands:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","cScale0":"#4B5580","cScaleLabel0":"#FFFFFF","cScalePeer0":"#8088A6","cScale1":"#4B5580","cScaleLabel1":"#FFFFFF","cScalePeer1":"#8088A6","cScale2":"#4B5580","cScaleLabel2":"#FFFFFF","cScalePeer2":"#8088A6","cScale3":"#4B5580","cScaleLabel3":"#FFFFFF","cScalePeer3":"#8088A6","cScale4":"#4B5580","cScaleLabel4":"#FFFFFF","cScalePeer4":"#8088A6","cScale5":"#4B5580","cScaleLabel5":"#FFFFFF","cScalePeer5":"#8088A6","cScale6":"#4B5580","cScaleLabel6":"#FFFFFF","cScalePeer6":"#8088A6","cScale7":"#4B5580","cScaleLabel7":"#FFFFFF","cScalePeer7":"#8088A6","cScale8":"#4B5580","cScaleLabel8":"#FFFFFF","cScalePeer8":"#8088A6","cScale9":"#4B5580","cScaleLabel9":"#FFFFFF","cScalePeer9":"#8088A6","cScale10":"#4B5580","cScaleLabel10":"#FFFFFF","cScalePeer10":"#8088A6","cScale11":"#4B5580","cScaleLabel11":"#FFFFFF","cScalePeer11":"#8088A6","cScale12":"#4B5580","cScaleLabel12":"#FFFFFF","cScalePeer12":"#8088A6","cScale13":"#4B5580","cScaleLabel13":"#FFFFFF","cScalePeer13":"#8088A6"},"themeCSS":"[class*=node-line]{display:none !important}.eventWrapper{filter:none !important}.eventWrapper text{font-size:16px !important}text[font-size=\"4ex\"]{fill:#707893 !important;stroke:none !important;font-size:20px !important;font-weight:700 !important}text[font-size=\"4ex\"]{text-anchor:middle !important}.lineWrapper line{stroke:#8088A6 !important}line[stroke-dasharray]{stroke:#8088A6 !important}marker path{fill:#8088A6 !important;stroke:#8088A6 !important}"}}%%
timeline
    accTitle: Anomalies in a synthetic hour
    accDescr: Minutes 0 to 1, a download burst at +57s and a CPU surge at +1m 46s. Minutes 2 to 3, a download burst and a CPU surge. Minutes 4 to 5, a download burst, a CPU surge, core 8 pinned at 100 per cent, another CPU surge and another download burst. Every CPU surge in these six minutes names rust-analyzer as the busiest single process, though the storm itself is the rustc jobs together.
    minutes 0–1 : +57s • Download burst 11.8 MiB/s, 628× baseline : +1m 46s ◆ CPU surge 92% (+4.0σ), top rust-analyzer
    minutes 2–3 : +2m 34s • Download burst 12.6 MiB/s, 675× baseline : +3m 01s ◆ CPU surge 92% (+3.9σ), top rust-analyzer
    minutes 4–5 : +4m 11s • Download burst 13.2 MiB/s, 747× baseline : +4m 16s ◆ CPU surge 92% (+3.9σ), top rust-analyzer : +5m 29s ▲ Core 8 pinned at 100%, likely rustc : +5m 31s ◆ CPU surge 97% (+4.0σ), top rust-analyzer : +5m 48s • Download burst 12.8 MiB/s, 731× baseline
```

<details>
<summary><b>The anomaly timeline as text</b></summary>

<br>

Every CPU surge in these six minutes names `rust-analyzer` as the busiest single
process, though the storm itself is the `rustc` jobs together.

- +57s • Download burst 11.8&nbsp;MiB/s, 628× baseline
- +1m 46s ◆ CPU surge 92% (+4.0σ), top rust-analyzer
- +2m 34s • Download burst 12.6&nbsp;MiB/s, 675× baseline
- +3m 01s ◆ CPU surge 92% (+3.9σ), top rust-analyzer
- +4m 11s • Download burst 13.2&nbsp;MiB/s, 747× baseline
- +4m 16s ◆ CPU surge 92% (+3.9σ), top rust-analyzer
- +5m 29s ▲ Core 8 pinned at 100%, likely rustc
- +5m 31s ◆ CPU surge 97% (+4.0σ), top rust-analyzer
- +5m 48s • Download burst 12.8&nbsp;MiB/s, 731× baseline

</details>

> [!NOTE]
> The demo's first compile storm (around sample 30 with seed 42) is never flagged: the CPU detector
> is still inside its 45-sample warm-up. The next two are flagged at samples 106 and 181, the first samples of
> their plateaus; the climb begins two samples earlier, at 104 and 179.

**Cost.** One update of the weighted mean and variance (`EwmStats`), one square root and one
comparison per sample.

**Tests.** Four unit tests check that the detector is silent on the first two samples of a 20-sample warm-up, reports a sustained burst once, flags drops
only in bidirectional mode and ignores noise. (Without a warm-up the second sample could already fire; the first never can.) The `SpikeDetector` doctest flags a 50-point jump that learning it first would hide. In `events.rs` only the CPU surge and memory pressure have
tests of their own, but no test checks which process the CPU surge names, memory pressure's exact 90% threshold or its critical severity. Runaway core, download burst and thermal rise have none. The replay test's
180-sample session raises only two download bursts and one CPU surge, and the test checks that a
replayed session produces the same event titles, not that they are right. No test raises a runaway
core or a thermal rise, and the synthetic hours on this page never raise a thermal rise. Nothing holds
either the warm-up's length or the σ floor alone: cutting every warm-up to 2 samples, or removing the
floor, still passes the suite; doing both fails three tests. With `--no-fail-fast` Cargo shows all three; otherwise it stops at the first failing test binary.
Shortening every refractory period, even to a quarter, also passes; only removing them fails two tests,
`detects_cpu_surge_once_and_marks_chart` and `sustained_burst_reports_once`.

**Limits.** Every constant in the detector table was set by hand, and every detector result on this page
comes from the synthetic source; none has been checked against real telemetry
([Known limits](#limit-detector-constants)).

**Against a fixed alarm.** On this source the CPU-surge detector does no better than an alarm that
fires each time total CPU rises through 90%. Feeding the seed-1 hour through omni's own event journal
(`events` in the capture tool, under [`regenerating-images.md`](docs/regenerating-images.md)) gives 47
surges, each on the first sample above 90% (z 3.75–4.03, also printed by `events`, just over the 3.5
threshold). The alarm would fire 51 times: on every sample the detector flags and on four more. The
hour has 48 storms: the first falls inside the warm-up and every later one is reported, never before
its climb begins. (The 47 surges and the 17 runaway-core warnings are the "64 warnings or worse" in the
inspect summary of `hour.omni`.)

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Fuzzy search

_`FuzzyMatcher` scores the best alignment of the query in each name by dynamic programming, so the best-looking match wins, not the first one found._

**Source.** [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs)<br>
**Tests.** [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs) · [`fuzzy_match.rs`](fuzz/fuzz_targets/fuzzy_match.rs)

The query `wsr` matched against `WindowServer`, with the bonus each matched letter collects:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"}}}%%
block-beta
    columns 12
    h0["W ✓"]:1 h1["i"]:1 h2["n"]:1 h3["d"]:1 h4["o"]:1 h5["w"]:1 h6["S ✓"]:1 h7["e"]:1 h8["r ✓"]:1 h9["v"]:1 h10["e"]:1 h11["r"]:1
    b0["0.9"]:1 b1[" "]:1 b2[" "]:1 b3[" "]:1 b4[" "]:1 b5[" "]:1 b6["0.7"]:1 b7[" "]:1 b8[" "]:1 b9[" "]:1 b10[" "]:1 b11[" "]:1
    classDef hit fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef bonus fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    class h0,h6,h8 hit
    class b0,b6 bonus
```

<sub>Here the hues are cell kinds, not crates. Green cells are the matched letters (also marked ✓); purple cells under them are the bonuses they
collect.</sub>

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/fuzzy-wsr-dark.svg">
  <img src="docs/media/diagrams/fuzzy-wsr-light.svg" alt="The letters of WindowServer in a row, with W, S and the first r highlighted as the match for the needle wsr; W has a 0.9 start bonus and S a 0.7 capital bonus.">
</picture>

</details>

<sub>The doctest's example: `wsr` in `WindowServer` matches positions 0, 6 and 8, collecting the start
bonus (the string is treated as if it followed `/`) and the capital bonus on `S`, so it outscores a
scattered match in `browsertools`.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** Typing `gchrnd` should find `Google Chrome Helper (Renderer)`, and the best-looking match
should win, not the first one found.

**Principle.** [`FuzzyMatcher`](crates/omni-core/src/fuzzy.rs) implements fzy's[^fzy] optimal
dynamic-programming match. For needle position $`i`$ and haystack position $`j`$, $`D_{ij}`$ is the best score of an
alignment that _ends with a match_ at $`j`$ (it is $`-\infty`$ where the two characters differ, ignoring
case), and $`M_{ij}`$ the best score so far:

```math
\begin{aligned}
D_{0j} &= j\,g_{\text{lead}} + B_j \\
D_{ij} &= \max\big(M_{i-1,j-1} + B_j, \\
&\qquad\quad D_{i-1,j-1} + 1.0\big) \quad (i > 0) \\
M_{ij} &= \max\left(D_{ij},\ M_{i,j-1} + g\right)
\end{aligned}
```

where $`g`$ is the trailing-gap penalty (−0.005) on the last needle row and the inner-gap penalty
(−0.01) elsewhere, and $`g_{\text{lead}} = -0.005`$. The bonus $`B_j`$ is 0 unless the matched character
is a letter or digit. Then it depends on the character before it:
0.9 after `/` or `\`; 0.6 after `.`; 0.8 after `-`, `_`, a space, `:` or any other non-alphanumeric; 0.7 on a lower-to-upper case change. A needle equal to the haystack, ignoring case, scores $`+\infty`$ (the needle drops whitespace, so never for a name with a space in it). Backtracking recovers the
matched positions for highlighting. A row whose name does not match can still match by PID
prefix, with a fixed score of 0.5.

**Cost.** A linear subsequence check first rejects names that cannot match; the rest cost O(n·m)
for an n-character needle and an m-character name; scoring 1,000 names
takes 59.0–86.8&nbsp;µs across the three benchmarked needles ([Performance](#-performance)). Haystacks are capped at `MAX_LEN` = 256
characters, and the matcher reuses its matrices, so once they have grown, scoring allocates nothing.

**Tests.** Unit tests and the doctest check that an exact match wins and that consecutive letters
and word starts score higher. Property tests check that matched
positions spell the needle and that non-subsequences never match. The `fuzzy_match` fuzz target
compares the matcher with a naive oracle. Setting the leading or trailing gap penalty or the bonus after a
`.` to 0 passes the suite; only the doctest holds the inner gap penalty.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Braille charts

_Each terminal cell is a 2&nbsp;×&nbsp;4 grid of Braille dots, so a chart gets two samples per cell across and a drawn line along the crest._

**Source.** [`braille.rs`](crates/omni-core/src/braille.rs)<br>
**Tests.** [`braille.rs`](crates/omni-core/src/braille.rs)

The eight dots of one cell:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"}}}%%
block-beta
    columns 3
    r0["row 0"]:1 d00["0x01"]:1 d01["0x08"]:1
    r1["row 1"]:1 d10["0x02"]:1 d11["0x10"]:1
    r2["row 2"]:1 d20["0x04"]:1 d21["0x20"]:1
    r3["row 3"]:1 d30["0x40"]:1 d31["0x80"]:1
    classDef dot fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef label fill:#3A4260,stroke:#5B6482,color:#FFFFFF
    class d00,d01,d10,d11,d20,d21,d30,d31 dot
    class r0,r1,r2,r3 label
```

<sub>Here the hues are cell kinds, not crates: purple cells are the eight dots of one cell, each with its
bit; the slate column names the dot rows.</sub>

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/braille-bits-dark.svg">
  <img src="docs/media/diagrams/braille-bits-light.svg" alt="A two by four grid of Braille dot bits: left column 0x01, 0x02, 0x04, 0x40 from top to bottom; right column 0x08, 0x10, 0x20, 0x80.">
</picture>

</details>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** Drawn with block characters, a chart gets one sample per cell across and can only fill bars
up from the bottom. Braille gives two samples per cell across and a drawn line along the crest.

**Principle.** [`BrailleCanvas`](crates/omni-core/src/braille.rs) treats each cell as a 2&nbsp;×&nbsp;4 grid of
dots. Unicode encodes the dots as bits above U+2800, so a cell's character is
`U+2800 + (OR of its dot bits)`. The canvas rasterises lines with Bresenham's
algorithm[^bresenham] and fills areas column by column. omni's
[`area_chart`](crates/omni-tui/src/ui/widgets.rs) shows 200 samples on a 100-column chart and combines a solid body, shaded bottom-up through a gradient,
with a Braille crest that has 4× the vertical resolution of the cell grid.

**Cost.** One pass over the cells: rasterising a canvas of lines and encoding its rows takes 15.7–34.4&nbsp;ns per cell on an
Apple M4 (two runs, [Performance](#-performance)).

**Tests.** A property test checks that every Bresenham line lights both endpoints and exactly
$`\max(\lvert dx\rvert, \lvert dy\rvert) + 1`$ dots; unit tests and the `BrailleCanvas` doctest check the dot-bit layout in the diagram, and one unit test checks
a full-height column.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Colour: OKLab gradients and 256-colour fallback

_Gradients are interpolated in OKLab, where lightness changes evenly between stops, and each is baked once into a 256-entry table._

**Source.** [`theme.rs`](crates/omni-tui/src/ui/theme.rs)<br>
**Tests.** [`theme.rs`](crates/omni-tui/src/ui/theme.rs)

Blue to yellow, mixed in sRGB (top) and in OKLab (bottom), drawn by [`gradient_strip.py`](docs/media/tools/gradient_strip.py):

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/oklab-strip-dark.svg">
  <img src="docs/media/diagrams/oklab-strip-light.svg" width="520" height="140" alt="Two gradient strips from pure blue to pure yellow. Mixed in sRGB, the middle is a flat grey. Mixed in OKLab, the middle is a light sky blue (#6CABC7) and the strip brightens evenly.">
</picture>
</p>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** Interpolating sRGB values makes the middle of a gradient dull: halfway from blue to yellow,
sRGB gives neutral grey.

**Principle.** Gradients are interpolated in OKLab[^oklab], a perceptual space in which lightness $`L`$
is a coordinate, so it changes linearly between stops. Each gradient is baked once into a 256-entry
lookup table.

The lightness $`L`$ along the gradient of the two strips, with the sRGB mix as bars and the OKLab mix as the line:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#1C212A","titleColor":"#FFFFFF","xAxisLabelColor":"#FFFFFF","xAxisTitleColor":"#FFFFFF","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#FFFFFF","yAxisTitleColor":"#FFFFFF","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#BFDBFE, #FB923C, #C2410C, #4ADE80, #22D3EE, #FBBF24, #F87171, #C084FC"}},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}"}}%%
xychart-beta
    accTitle: Lightness of a blue-to-yellow gradient
    accDescr: Mixed in sRGB, lightness dips from 0.45 to 0.44 and reaches only 0.60 at the midpoint. Mixed in OKLab it rises in a straight line from 0.45 to 0.97, 0.71 at the midpoint.
    title "OKLab lightness, blue → yellow (bars: sRGB mix, line: OKLab mix)"
    x-axis "position along the gradient" [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]
    y-axis "L" 0 --> 1.0
    bar [0.452, 0.436, 0.442, 0.475, 0.532, 0.600, 0.670, 0.743, 0.820, 0.896, 0.968]
    line [0.452, 0.504, 0.555, 0.607, 0.658, 0.710, 0.762, 0.813, 0.865, 0.916, 0.968]
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/oklab-lightness-dark.svg">
  <img src="docs/media/diagrams/oklab-lightness-light.svg" alt="Bars and a line of OKLab lightness from blue to yellow: the sRGB mix (bars) first dips from 0.45 to 0.44 and reaches only 0.60 at the midpoint; the OKLab mix (line) rises linearly from 0.45 to 0.97, reaching 0.71 at the midpoint.">
</picture>

</details>

When the terminal cannot show 24-bit colour, a single post-pass ([`ColorDepth::apply`](crates/omni-tui/src/ui/theme.rs))
maps every RGB value in the finished buffer to an entry of the xterm 256-colour palette. It compares two candidates, the
nearest colour of the 6&nbsp;×&nbsp;6&nbsp;×&nbsp;6 cube and a step of the 24-step grey ramp, under the redmean distance[^redmean], with $`\bar{r} = (r_1 + r_2)/2`$:

```math
\begin{aligned}
\Delta^2 = {} &\frac{(512 + \bar{r})\,\Delta R^2}{256} + 4\,\Delta G^2 \\
{}+{} &\frac{(767 - \bar{r})\,\Delta B^2}{256}
\end{aligned}
```

Widgets never know which depth they are drawing for.

**Cost.** Looking up a gradient colour is one index into its 256-entry table. The 256-colour pass rounds each channel to
the nearest cube level, picks the grey step at or below the channel mean (the darkest, 8, for a lower mean) and compares only those two candidates: a few integer
operations per colour.

**Tests.** Sample colours (black, white, mid-grey, two theme colours and one arbitrary colour) round-trip through OKLab
exactly, which shows only that the two conversions undo each other. With the cube root removed from
both they still do: the blue–yellow midpoint turns neutral grey, and every test passes. `oklab_midpoint_is_not_muddy` requires the OKLab midpoint of blue and yellow from `Rgb::mix`
to be lighter than grey (127, 127, 127), a low threshold that the rounded sRGB midpoint (128, 128, 128)
also clears. Gradients hit their stops, but nothing tests how the theme gradients interpolate between
them ([Untested decisions](#untested-decisions)). Black, white, red and mid-grey map to the expected xterm entries
(16, 231, 196, 244). These pin the cube's corners and one grey step, nothing more. Evenly spaced cube
levels, a grey step rounded to the nearest instead of down or a grey ramp without its clamp at the
last step all pass (without that clamp, paper's surface colour #FBFAF7 maps to entry 0, black).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Rendering and SVG export

_The inside of every panel is drawn cell by cell by omni's own widgets into one buffer, and that buffer goes to the terminal, to the tests or to an SVG file._

**Source.** [`widgets.rs`](crates/omni-tui/src/ui/widgets.rs) · [`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs) · [`svg.rs`](crates/omni-tui/src/ui/svg.rs)<br>
**Tests.** [`tests/cli.rs`](crates/omni-tui/tests/cli.rs) · [`svg.rs`](crates/omni-tui/src/ui/svg.rs) · [`widgets.rs`](crates/omni-tui/src/ui/widgets.rs) · [`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs)

The pipeline from the model to the three outputs:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: The rendering pipeline
    accDescr: The model goes through ui::view into a ratatui buffer of cells. ColorDepth either passes 24-bit colour through or quantises to 256 colours. The buffer then goes to the terminal (which receives only changed cells), to a TestBackend for tests and benchmarks or to the SVG exporter.
    model["&Model"] --> view["ui::view<br/>layout · widgets · theme"]
    view --> buf["ratatui Buffer<br/>cells of glyph + fg + bg"]
    buf --> depth{"ColorDepth?"}
    depth -->|"Ansi256"| post["post-pass<br/>every cell → one of 256"]
    depth -->|"TrueColor"| done["finished Buffer"]
    post --> done
    done --> term["terminal<br/>diffed, only changed cells"]:::io
    done --> test["TestBackend<br/>unit tests, benches"]:::ext
    done -->|"24-bit only"| svg["svg::to_svg<br/>runs merged into text spans<br/>block glyphs → exact rects"]:::io
    class model,view,post tui
    class buf,done ext
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Green is `omni-tui` (the model, the view and the post-pass); a dashed grey outline is ratatui (its `Buffer`
and `TestBackend`); orange is output.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** The panels need things chart libraries do not draw: ratatui's own `Chart` and `Canvas` draw
Braille lines and its `Sparkline` block bars, but not a crest over a shaded body or a heatmap that never
averages away a pegged core. And the screenshots on this page should
come from the drawing code itself.

**Principle.** No chart widget comes from a library. ratatui's `Layout` splits the screen and its
`Block` frames each panel; everything inside a panel is drawn cell by cell into the `Buffer`
by omni's own code ([`widgets.rs`](crates/omni-tui/src/ui/widgets.rs) and the `draw_*` functions in
[`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs)). The finished
buffer then goes to the terminal, a test buffer or the SVG exporter, as the pipeline diagram shows.

**Structure.** Three parts of that code shape what the screen shows:

- **Per-core heatmap.** Each core gets a labelled row while there are enough rows. With more
  cores than rows, it packs two cores into each character row with `▀` (independent foreground and
  background colours). With more cores than half-rows, neighbours merge by their _maximum_, so one
  pegged core is never averaged away.
- **Layouts that degrade in whole pieces.** The header drops whole fields (the CPU model goes first)
  rather than cut one mid-word. Below 60&nbsp;×&nbsp;16 a message asks for a larger terminal; in a terminal
  narrower than 120 columns or shorter than 34 rows, the compact layout keeps CPU, memory, network and
  processes. A panel drops its right-hand title rather than let it overlap the left one.
- **SVG export.** It places every run with an explicit `textLength` on an 8.4&nbsp;×&nbsp;18&nbsp;px cell grid and draws
  full, half and eighth blocks, and the `▖` quadrant, as `<rect>`s, so fills tile without seams at any zoom.

**Cost.** Hand-drawn panels to maintain instead of a library's charts: about 235 lines of widget code
([`widgets.rs`](crates/omni-tui/src/ui/widgets.rs) without its tests, comments and blank lines) and about 720 lines of panel drawing and layout (`view` and the `draw_*` functions) in
[`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs).

**Tests.** `exports_a_deterministic_svg` in [`tests/cli.rs`](crates/omni-tui/tests/cli.rs) renders the
same SVG twice and compares bytes. Two tests in [`svg.rs`](crates/omni-tui/src/ui/svg.rs) check escaping, `textLength` and the
rectangles of the full and eighth blocks. They do not check the half blocks or `▖`: an export that put `▀`, the heatmap's glyph for two packed cores,
in the lower half of its cell would still pass. Widget tests read cells back out of a `Buffer` and layout tests out of a `TestBackend`.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Signals that guard against PID reuse

_A process is identified by its PID and its start time together, and the start time is read again immediately before a signal is sent._

**Source.** [`signal.rs`](crates/omni-collect/src/signal.rs)<br>
**Tests.** [`signal.rs`](crates/omni-collect/src/signal.rs) · [`app/mod.rs`](crates/omni-tui/src/app/mod.rs)

The path of a signal, from the key press to its outcome:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","actorBkg":"#3A4260","actorBorder":"#8088A6","actorTextColor":"#FFFFFF","actorLineColor":"#8088A6","signalColor":"#8088A6","signalTextColor":"#FFFFFF","labelBoxBkgColor":"#4B5580","labelBoxBorderColor":"#8088A6","labelTextColor":"#FFFFFF","loopTextColor":"#FFFFFF","noteBkgColor":"#3A4260","noteTextColor":"#FFFFFF","noteBorderColor":"#8088A6","activationBkgColor":"#0E7490","activationBorderColor":"#5EE7FF","sequenceNumberColor":"#0B0D17"},"sequence":{"wrap":true,"width":128,"actorMargin":40,"messageMargin":40},"themeCSS":".messageText,.loopText,.loopText tspan{stroke:#1C212A !important;stroke-width:9px !important;paint-order:stroke !important;stroke-linejoin:round !important}"}}%%
sequenceDiagram
    accTitle: Signalling the process you chose
    accDescr: You press x on a row. The model captures its PID and start time in a signal prompt, only in live mode. Pressing y or Shift+K sends an effect to the runtime, which calls signal::terminate. signal::terminate refreshes that PID and compares the start time. If it still matches, SIGTERM or SIGKILL is sent and the outcome is Delivered or Denied. Otherwise the outcome is Gone and nothing is sent. The outcome is shown in the footer, and a delivered signal is also written to the event journal.
    participant U as You
    participant M as Model
    participant R as Runtime
    participant K as signal
    participant OS as Operating system
    rect rgb(28, 33, 42)
        U->>M: key x (selected row)
        M->>M: Mode::Confirm<br/>target = pid 4242,<br/>start 1766390400
        U->>M: y, or Shift+K for SIGKILL
        M-->>R: Effect::Signal(target, Graceful or Forceful)
        R->>K: terminate(key, how)
        K->>OS: refresh pid 4242,<br/>read its start time
        alt same start time
            K->>OS: SIGTERM (SIGKILL for Shift+K)
            K-->>R: Delivered or Denied
        else gone or reused
            K-->>R: Gone, nothing sent
        end
        R->>M: Msg::Signalled(outcome) to the footer, also to the journal if Delivered
    end
```

<sub>`Model` and the runtime are `omni-tui`'s; `signal` is `omni-collect`'s.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** PIDs are reused. Between choosing a process and confirming the kill, the original can exit
and an unrelated process can receive its number.

**Principle.** A process's identity is `ProcessKey { pid, start_time }`. The signal prompt
captures that key when it opens, so neither a re-sort nor a new process can redirect the signal, and
[`signal::terminate`](crates/omni-collect/src/signal.rs) re-reads the start time immediately before
signalling. The prompt opens only on a live view, never while time travelling, in `--demo` or in
`--replay`, because the
row on screen might no longer exist, or might never have existed on this machine.

**Cost.** One single-PID refresh by `sysinfo` just before the signal; nothing on the sampling path.

**Tests.** `only_signals_the_original_process` (Unix) spawns a child and checks that an impostor key
with the same PID but another start time gets `Gone`; `kill_flow_targets_the_process_chosen_before_the_resort`
and `signals_are_refused_outside_live_mode`, which tries only replay mode, cover the reducer. No test opens the prompt
while time travelling: removing that refusal passes the suite.

**Limits.** The check narrows the race rather than closing it: start times have one-second
resolution, and the comparison and the signal are two system calls apart.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The process table and tree

_`ProcessView` keeps a 24-byte row per process and holds the selection as an identity, not a row number, so the selection follows its process through every re-sort._

**Source.** [`procs.rs`](crates/omni-tui/src/app/procs.rs)<br>
**Tests.** [`procs.rs`](crates/omni-tui/src/app/procs.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)

An illustrative six-process tree, with each row's depth, guide bits and drawn prefix:

```text
depth guide last drawn
  0   –     –    zsh
  1   0b0   no   ├─cargo
  2   0b1   no   │ ├─rustc
  2   0b1   yes  │ └─rustc
  1   0b0   yes  └─nvim
  2   0b0   yes    └─rust-analyzer
```

Bit 0 is set under `cargo`, because it has a later sibling (`nvim`), and clear under `nvim`, the
last child.

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** Re-sorting about 790 processes every second must not move the selection to a different process,
and a tree must stay legible when a search hides most of it.

**Principle.** [`ProcessView`](crates/omni-tui/src/app/procs.rs) keeps no copy of a process.
The selection is a `ProcessKey`, not a row number, so it follows the process through re-sorts. In tree view, ancestors of matching rows stay visible as context, their names dimmed.

**Structure.** Each `Row` is a 24-byte record:

- an index into the snapshot and a depth;
- the tree guides, packed into a `u64` (bit $`d`$ set means the ancestor at depth $`d+1`$ has a later
  sibling, so up to 63 levels are drawn with `│ ├─ └─`);
- whether it is its parent's last child;
- its search score and match flag.

To draw a row at depth $`k`$: for each $`d < k - 1`$, print a bar and a space if bit $`d`$ is set, else two
spaces; then print `└─` for a last child and `├─` otherwise. A child inherits its parent's bits, plus
bit $`d - 1`$ when the parent (at depth $`d > 0`$) has a later sibling.

**Cost.** A rebuild scores every name, sorts `u32` indices and emits the rows. The [benchmarked](#-performance)
`Model::update(Sample)` includes the history, the detectors and this rebuild.

**Tests.** `tree_layout_and_guides` checks the order (by PID) and the exact drawn prefixes of its own seven-process tree;
selection survives re-sorting by identity; the state machine checks after every step that the
selected row _is_ the selected process. No test checks the tree's order under a key other than PID.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### `--inspect`: a recording in one pass

_`--inspect` reads a recording in one pass with the reader the replay uses and prints a plain-text summary._

**Source.** [`headless.rs`](crates/omni-tui/src/headless.rs)<br>
**Tests.** [`headless.rs`](crates/omni-tui/src/headless.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

What the one pass feeds:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: How --inspect reads a recording
    accDescr: The RecordingReader, the same reader the replay source uses, reads s.omni. Each frame feeds five Summary accumulators (each a Welford plus P² estimators for p50, p95 and p99) and EventLog::observe, the detectors the live UI runs. At the end the reader's Tail says whether the file is clean, truncated or corrupt. All three feed the plain-text report.
    file(["s.omni"]):::io --> rr["RecordingReader<br/>the replay source's reader"]
    rr -->|"each frame"| sum["5 × Summary<br/>Welford + P² p50, p95, p99"]
    rr -->|"each frame"| ev["EventLog::observe<br/>the live detectors"]
    rr -->|"at the end"| tail["Tail<br/>clean · truncated · corrupt"]
    sum & ev & tail --> out(["plain-text report"]):::io
    class rr,tail collect
    class sum,ev tui
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Teal is `omni-collect` (`RecordingReader` and `Tail`); green is `omni-tui` (the summaries and `EventLog::observe`).</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** A recording should be readable without a terminal UI: in a CI log, over SSH or by a screen
reader.

**Principle.** [`inspect`](crates/omni-tui/src/headless.rs) opens the file with the same
`RecordingReader` the replay source uses and makes one pass over its frames. Each metric (CPU,
memory, download, upload, the hottest sensor) feeds a `Summary`: a `Welford` accumulator for the
mean and the maximum, and three `P2Quantile`s for p50, p95 and p99 ([Moments without storage](#moments-without-storage), [Quantiles without samples](#quantiles-without-samples)). Each frame also goes through
`EventLog::observe`, the same detectors the live UI runs, so the anomalies it prints are the ones the
journal would show. `inspect` then prints the host, the frame count and duration, the size per frame, how
the file ends (clean, truncated or corrupt, from the reader's `Tail`) and the statistics table. The
events come last: the oldest 12 that its 256-event journal still holds, which are the first 12 of the
recording unless it raised more than 256 events. In that case the list starts later and both counts on the summary's anomalies line stop at
256 ([Known limits](#limit-inspect-events)).

**Cost.** Time is linear in the frames; the statistics are a fixed-size state per metric, whatever
the length of the recording. The file itself is read into memory whole ([Known limits](#limit-whole-file)).

**Tests.** `inspect_summarises_a_session` (headless.rs) checks the frame count and a clean ending on
240 synthetic frames. The CLI test `inspects_recordings_and_reports_damage` cuts three bytes off a
200-frame file and expects 199 frames and "truncated", and `rejects_bad_input_with_a_message` expects
"bad magic" for a file that is not a recording.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The synthetic workstation

_`--demo` runs a seeded 12-core, 32&nbsp;GiB synthetic workstation, so screenshots, tests and a first run all see the same busy machine._

**Source.** [`synthetic.rs`](crates/omni-collect/src/synthetic.rs)<br>
**Tests.** [`synthetic.rs`](crates/omni-collect/src/synthetic.rs) · [`rng.rs`](crates/omni-core/src/rng.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

This is seed 42's total CPU, plotted at every other sample:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#1C212A","titleColor":"#FFFFFF","xAxisLabelColor":"#FFFFFF","xAxisTitleColor":"#FFFFFF","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#FFFFFF","yAxisTitleColor":"#FFFFFF","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#FB923C, #C2410C, #4ADE80, #22D3EE, #FBBF24, #F87171, #C084FC, #BFDBFE"}},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}"}}%%
xychart-beta
    accTitle: Total CPU of the synthetic workstation
    accDescr: 240 samples with seed 42: about 10 per cent idle with small bumps and three plateaus near 92 to 94 per cent around samples 30, 105 and 180, the compile storms.
    title "Synthetic workstation, seed 42: total CPU % over 240 samples"
    x-axis "sample" 0 --> 238
    y-axis "CPU %" 0 --> 100
    line [10,10,11,11,11,11,10,11,11,11,11,11,11,10,11,65,92,93,91,92,92,92,93,67,39,11,11,11,11,10,10,17,17,17,9,9,10,16,16,17,9,11,11,10,10,11,18,18,18,10,10,10,37,92,93,93,94,92,91,91,78,52,23,10,10,10,10,10,10,11,10,10,10,10,9,9,17,16,10,10,10,10,10,10,10,10,10,10,10,9,63,93,92,93,93,92,93,93,65,38,11,11,12,12,13,11,11,10,10,10,10,10,10,9,9,9,9,9,9,9]
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/demo-cpu-dark.svg">
  <img src="docs/media/diagrams/demo-cpu-light.svg" alt="Line chart of the synthetic workstation's total CPU: about 10 per cent idle with small bumps and three plateaus near 92 to 94 per cent around samples 30, 105 and 180, the compile storms.">
</picture>

</details>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** Screenshots, tests and newcomers need a machine that is busy, varied and identical every
time.

**Principle.** [`SyntheticSource`](crates/omni-collect/src/synthetic.rs) is a 12-core, 32&nbsp;GiB
"workstation" running 32 resident processes (33 with its scripted omni process), driven by a PCG32 (PCG-XSH-RR) generator[^pcg] on stream `0x0DD5EED5`
and fractal value noise. A compile storm starts every 75&nbsp;s and lasts 22&nbsp;s, fanning out `rustc`
children under `cargo`. From sample 41 on it also plants a rare single-core runaway (a
chance of 1 in 53 per sample; one random core pinned for 3–6 samples) for the per-core detector to
find.

The detector reports 17 of the 63 planted in the seed-1 hour and 17 of 64 for seed 42, about a
quarter. It reports only while the total is under 60%, and 12 of the seed-1 runaways (8 for seed 42) never
see such a sample. Of the remaining 51 and 56 it reports 17 each, about a third. Timed at their first
sample under 60%, 71 of the 73 misses fall 19–56&nbsp;s into the 75&nbsp;s storm cycle, when every core's learned spread is still wide from the storm. The 17 reported for each seed can be counted with
the capture tool's `events`. The planted counts, the 60% split and the miss timings come from a copy
of the synthetic source that exposes its planted runaways, run through the real event journal, and
that harness is not in the repository.

Load averages decay with the kernel's constants $`e^{-1/60}`$, $`e^{-1/300}`$ and
$`e^{-1/900}`$ per second. The workstation's clock starts at 2026-01-05 09:00 UTC and advances one second per sample,
so a seed fully determines a session.

**Cost.** Generating and encoding an hour of samples (3,600 frames, the `synth` example), file write included, takes 20–80&nbsp;ms
warm on an Apple M4 under ordinary load. It takes 0.15–0.19&nbsp;s at a load average of 115 and 0.36&nbsp;s on a cold
first run. The source never sleeps, so tests and exports never wait for a clock.

**Tests.** `Pcg32::new(42, 54)` reproduces the reference generator's first six outputs, starting `0xA15C02B7`. Bounded integers from Lemire's method[^lemire] stay in range and are roughly uniform (the method's rejection step,
which removes a small bias, can be skipped without a test failing). Noise is continuous and
bounded; the CLI test checks that two exports with the same seed are byte-identical.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### A correctly rounded square root without std

_`math::sqrt` returns exactly what `f64::sqrt` would, without calling libm, so σ is the same in every build._

**Source.** [`math.rs`](crates/omni-core/src/math.rs)<br>
**Tests.** [`math.rs`](crates/omni-core/src/math.rs)

Its three steps:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: A correctly rounded square root
    accDescr: A finite, non-negative f64 gets a first guess by halving its exponent. Newton steps run until the guess stops decreasing. An exact comparison in u128, whether x lies below the square of the midpoint between two neighbouring floats, picks the correctly rounded root.
    x["x: a finite,<br/>non-negative f64"] --> g["first guess:<br/>halve the exponent"] --> n["Newton steps until<br/>y stops decreasing"] --> c["exact check in u128:<br/>x against the squared midpoint<br/>of neighbouring floats"] --> r["the correctly<br/>rounded root"]
    class x,g,n,c,r core
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Purple is `omni-core`.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** `core` has no `sqrt` (it would be a libm call), and `omni-core` is `no_std` in every build,
the desktop one included. A correctly rounded square root gives exactly what `f64::sqrt` would, so σ
is the same everywhere.

**Principle.** [`math::sqrt`](crates/omni-core/src/math.rs) halves the biased exponent in the IEEE 754
bit pattern for a first guess within a factor of two, then iterates Newton's method
$`y \leftarrow \tfrac{1}{2}(y + x/y)`$ until it stops decreasing. "Within an ulp" is not correctly
rounded, so a final step settles it exactly. The root $`\sqrt{x}`$ lies below the midpoint $`m`$ of two neighbouring
floats iff $`x < m^2`$, and $`m^2`$ is an integer of at most 110 bits, so the comparison is exact in
`u128`. Subnormals are first scaled by $`2^{108}`$ (an even power, so the root scales by exactly $`2^{54}`$).

**Cost.** A few Newton steps and one exact comparison, slower than the single instruction behind
`std`'s `sqrt`. It runs when a standard deviation is read: once per detector per sample, and once per drawn frame
for the σ in the stats row under the CPU chart.

**Tests.** A property test compares `sqrt` with `std` **exactly** on random bit patterns drawn from
the whole finite non-negative range, and a committed proptest regression
([`math.txt`](crates/omni-core/proptest-regressions/math.txt)) replays an input it once found
(≈ 1.99&nbsp;×&nbsp;10⁻²⁶⁵) on every run.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ The `.omni` session format

_A recording is a signature, a version byte, a checksummed header frame and a stream of checksummed delta frames._

**Source.** [`recording.rs`](crates/omni-collect/src/recording.rs)<br>
**Tests.** [`recording.rs`](crates/omni-collect/src/recording.rs) (`roundtrip_is_bit_exact`, `arbitrary_sessions_roundtrip`) · [`decode_recording.rs`](fuzz/fuzz_targets/decode_recording.rs) · an [independent decoder](docs/omni-format.md#checking-the-specification)

It is small because each frame stores _changes_ against the previous one: on a Mac with about 790 processes, a
delta frame is 6.1× smaller than the same frame encoded alone ([Where the bytes go](#where-the-bytes-go)).
The format is an interface that other programs can read, so [`omni-format.md`](docs/omni-format.md) specifies it:
the complete field reference, a real file walked through byte by byte and the decoder's checks in order.

Version 1 is the only version so far, and no compatibility policy is written down: this build reads version 1
and rejects any other (`UnsupportedVersion`).

### The header, byte by byte

The diagram shows the real start of a two-frame demo recording (`synth -- two.omni 2 42`). Each field is as wide as its
bytes, and strings include their length byte; `1·95` is the version and header length, `12 7` the
core counts.
[`omni-format.md`](docs/omni-format.md) walks through the same file offset by offset, with a hexdump. The first 109 bytes, field by field:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"13px"},"packet":{"bitsPerRow":55,"bitWidth":14,"rowHeight":36,"showBits":false,"paddingX":6},"themeCSS":".packetBlock{fill:#3A4260 !important;stroke:#5B6482 !important}.packetLabel{fill:#FFFFFF !important}.packetByte{fill:#707893 !important}.packetByte,.packetTitle{fill:#707893 !important;stroke:none !important;font-size:20px !important;font-weight:700 !important}"}}%%
packet-beta
    accTitle: The first 109 bytes of a recording
    accDescr: Bytes 0 to 7 are the signature OMNI 0x89 REC, byte 8 the version 1, byte 9 the header length 95. Then hostname, os, kernel and cpu_brand, each a length byte and UTF-8 text. Then 12 logical cores, physical cores plus one (7), total memory 2 to the 35 as a 6-byte varint, the observer PID plus one and a 4-byte little-endian CRC-32 in bytes 105 to 108.
title two.omni: signature and header frame, bytes 0–108
0-7: "OMNI 0x89 REC"
8-9: "1·95"
10-19: "hostname omni-demo"
20-42: "os Linux 6.12 (synthetic)"
43-54: "kernel 6.12.0-omni"
55-94: "cpu_brand Synthetic Workstation 12-Core @ 4.6 GHz"
95-96: "12 7"
97-102: "memory 2³⁵"
103-104: "pid"
105-108: "CRC"
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/omni-header-dark.svg">
  <img src="docs/media/diagrams/omni-header-light.svg" alt="Byte layout of the header: an 8-byte signature, a version byte, a length byte, four length-prefixed strings (hostname, OS, kernel, CPU brand), the core counts, total memory, the observer PID and a 4-byte CRC-32.">
</picture>

</details>

The first data frame, which has no predecessor, follows with a 1,043-byte payload; the second, a delta, needs only 272&nbsp;bytes.

### Where the bytes go

Delta coding makes a steady-state frame 6.1× smaller on a busy Mac and 3.1× smaller on the synthetic workstation.
The flow is the Mac recording's mean steady-state frame (frame 0 excluded); _context-free_ is the same frame encoded alone:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".link{mix-blend-mode:normal !important;stroke-opacity:.25 !important}.node rect{fill:#5B6482 !important}text{fill:#707893 !important;font-size:21px !important;font-weight:700 !important}","sankey":{"showValues":false,"linkColor":"#5B6CC9","nodeAlignment":"justify","width":800,"height":360}}}%%
sankey-beta
"context-free (20,845 B)","removed (17,424 B)",17424
"context-free (20,845 B)","kept (3,421 B)",3421
"kept (3,421 B)","processes (3,231 B)",3231
"kept (3,421 B)",other (190 B),190
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/frame-bytes-dark.svg">
  <img src="docs/media/diagrams/frame-bytes-light.svg" alt="Sankey diagram of a frame of the Mac recording: of 20,845 bytes context-free, delta coding and string interning remove 17,424 and leave 3,421, of which processes take 3,231 and everything else 190.">
</picture>

</details>

Mean bytes per steady-state frame, length and CRC included, frame 0 excluded:

| Measure | Synthetic hour | Mac recording |
|---|---:|---:|
| Context-free encoding | 1,110.8&nbsp;B | 20,844.8&nbsp;B |
| **`.omni` delta frame** | **355.1&nbsp;B**<br><sub>3.1× smaller</sub> | **3,420.9&nbsp;B**<br><sub>6.1× smaller</sub> |
| Bytes per process (processes section) | 6.4&nbsp;B<br><sub>231.9&nbsp;B, 36.1 processes</sub> | 4.1&nbsp;B<br><sub>3,230.9&nbsp;B, 790 processes</sub> |
| Disks and sensors | 51.0&nbsp;B | 128.0&nbsp;B |
| Scalars and timestamps | 45.3&nbsp;B | 38.4&nbsp;B |
| Per-core CPU | 20.9&nbsp;B | 17.5&nbsp;B |
| Framing (length varint + CRC-32) | 6.0&nbsp;B | 6.0&nbsp;B |

<details>
<summary><b>How this was measured</b></summary>

<br>

The measurements come from two recordings: the synthetic hour (33–46 processes) and the Mac recording, an
`omni -r` capture of 31 steady-state frames on a Mac with 783–801 processes (mean 790) and 10 cores. "Context-free" encodes each frame with a fresh
encoder: no previous frame to diff against and no strings carried over from earlier frames (a name
repeated within the frame is still interned).

At 1&nbsp;Hz, the Mac's 31 frames extrapolate to about 11.7&nbsp;MiB an hour. Each section's
cost is measured by re-encoding the stream without that section, using
[`measure`](docs/media/tools/capture/src/main.rs) in the capture tool:

```sh
cd docs/media/tools/capture
cargo run -r -- measure \
  /path/to/recording.omni
```

> [!NOTE]
> On another machine the ratio will differ: it depends mostly on how many processes change identity
> between samples. The Mac recording is not in the repository, because it lists the author's own
> processes; the synthetic hour is regenerated by the [`synth` example](#make-your-own-synthetic-recording).
> "Context-free" is the baseline against which delta coding is measured, not a general compressor:
> `gzip -9` still halves the synthetic hour's file ([Design decisions](#-design-decisions)).

</details>

### What a snapshot is

Every frame encodes one `Snapshot` ([`model.rs`](crates/omni-collect/src/model.rs)); the header
encodes the `HostInfo` once. The types and their fields:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","attributeBackgroundColorOdd":"#434B6A","attributeBackgroundColorEven":"#3A4260","rowOdd":"#434B6A","rowEven":"#3A4260"},"themeCSS":".edgeLabel p{font-size:14px !important;color:#FFFFFF !important;margin:0 3px;border-radius:10px;padding:0 6px;background:#5B6482}.edgeLabel rect,.relationshipLabelBox,.labelBkg{fill:#5B6482 !important;background:#5B6482 !important;opacity:1 !important}"}}%%
erDiagram
    accTitle: The data model
    accDescr: HostInfo heads a recording of many Snapshots. Each Snapshot has one CPU, memory and network sample and lists of disks, sensors and processes. A process is identified by PID and start time and refers to its parent by PID. Counters, byte counts and timestamps are 64-bit integers. Percentages, temperatures and load averages are 32-bit floats. Names are strings. PIDs, core counts and collect_us are 32-bit integers. The parent, the physical core count and the observer PID are optional.
    direction LR
    HostInfo ||--o{ Snapshot : "header of"
    Snapshot ||--|| CpuSample : cpu
    Snapshot ||--|| MemorySample : memory
    Snapshot ||--|| NetworkSample : network
    Snapshot ||--o{ DiskSample : disks
    Snapshot ||--o{ SensorSample : sensors
    Snapshot ||--o{ ProcessSample : processes
    ProcessSample }o--o| ProcessSample : "parent"
    HostInfo {
        string hostname
        string os
        string kernel
        string cpu_brand
        u32 logical_cores
        u32_or_none physical_cores
        u64 total_memory
        u32_or_none observer_pid
    }
    Snapshot {
        u64 timestamp_ms
        u64 uptime
        u32 collect_us
    }
    CpuSample {
        f32_list per_core
        f32 total
        f32_triple load
    }
    MemorySample {
        u64 used
        u64 total
        u64 swap_used
        u64 swap_total
    }
    NetworkSample {
        u64 rx_rate
        u64 tx_rate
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
        f32 celsius
    }
    ProcessSample {
        u32 pid PK
        u64 start_time PK
        u32_or_none parent
        string name
        f32 cpu
        u64 memory
        enum state
    }
```

<sub>Every type here is `omni-collect`'s (`model.rs`). The diagram spells Rust types as identifiers, because Mermaid allows no brackets in a type: `u32_or_none` is `Option<u32>`, `f32_list` is `Vec<f32>` and `f32_triple` is `[f32; 3]`.</sub>

### Inside a frame

A data frame has the same envelope as the header frame, `len ‖ payload ‖ crc32(payload)`. Its payload is a fixed
sequence of fields; `Δ` marks a zig-zag varint of the change since the previous frame.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"}}}%%
block-beta
    columns 2
    time["time<br/>Δ timestamp_ms · Δ uptime · collect_us"]:1
    cpu["CPU<br/>ncores · Δ per core · total · load × 3"]:1
    mem["memory<br/>Δ used · total · Δ swap · swap_total"]:1
    net["network<br/>rx_rate · tx_rate · Δ rx_total · Δ tx_total"]:1
    disk["disks<br/>n · (name, mount, used, total) × n"]:1
    sens["sensors<br/>n · (label, tenths of °C) × n"]:1
    procs["processes, sorted by PID<br/>n · (PID gap, tag, known or new record) × n"]:2
    classDef scalar fill:#3A4260,stroke:#8B93B0,color:#FFFFFF
    classDef list fill:#5B6482,stroke:#8B93B0,stroke-width:3px,color:#FFFFFF
    classDef hot fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    class time,mem,net scalar
    class cpu,disk,sens list
    class procs hot
```

<sub>Here the hues are field kinds, not crates: dark slate the fixed fields, lighter slate with a thick outline the counted lists (CPU's per-core
values included), purple the process records.</sub>

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/omni-frame-dark.svg">
  <img src="docs/media/diagrams/omni-frame-light.svg" alt="The frame payload in order: the time fields; CPU, a counted list of per-core values with the total and load averages; the memory and network fields; the disk and sensor lists; then the PID-sorted process list, which takes most of the bytes.">
</picture>

</details>

<details>
<summary><b>How one process is encoded: known or new</b></summary>

<br>

Processes are where the bytes are, so they get the most care. A process counts as _known_ when the
previous frame had the same PID with the same start time, parent and name:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: Encoding one process
    accDescr: Each process, in PID order, starts with a PID gap and a tag byte. If PID, start time, parent and name match the previous frame, the tag has bit 3 set and only CPU and memory deltas follow, about 4 bytes in all. Otherwise come parent plus one, the name, start time, CPU and memory. A known name is a string id. A new name is an id equal to the table length, followed once by its byte length and its UTF-8 bytes.
    p(["next process,<br/>PID-sorted"]) --> gap["ivarint PID gap<br/>usually 1 byte"]
    gap --> known{"same PID, start_time,<br/>parent and name<br/>as last frame?"}
    known -->|"yes"| k["tag 0b1000 | state<br/>ivarint Δ cpu · ivarint Δ memory<br/>about 4 bytes: the Mac recording<br/>averages 4.1 per process, PID gap,<br/>new processes and tags included"]:::outcome
    known -->|"no"| n["tag state<br/>uvarint parent+1 · string name<br/>uvarint start_time · cpu · memory"]:::hot
    n --> str{"name in the<br/>string table?"}
    str -->|"yes"| id["uvarint id"]
    str -->|"no"| def["uvarint id = table length<br/>then uvarint length and the UTF-8 bytes, once"]
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
    classDef outcome fill:#1D4ED8,stroke:#60A5FA,color:#FFFFFF
    classDef hot fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
```

<sub>Every step is the `omni-collect` encoder. Blue marks a known process (the first decision's _yes_ branch, deltas only) and purple
a full record (its _no_ branch: new, or with a changed start time, parent or name). The frame payload diagram uses the same
purple for the whole process list.</sub>

</details>

Every field, its order and its encoding are in the [field reference](docs/omni-format.md#field-reference).

### Reading a damaged file

Past the header, damage never costs the whole file. The reader yields every frame before the damaged
one (none after it, because each delta frame needs the one before it) and reports how the file ended. A damaged header frame makes the reader reject the whole file. The checks, from the signature to the end of the file:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: Reading a damaged file
    accDescr: Opening checks the signature and version, then the header frame, failing with NotARecording, UnsupportedVersion or Header. Each frame is then read as length, payload and CRC. Running out of bytes ends with Truncated, a CRC mismatch with Corrupt Checksum, an invalid value or trailing bytes with Corrupt Decode. A good frame yields a snapshot, and the loop ends Clean when no bytes are left.
    open(["RecordingReader::new(bytes)"]) --> magic{"signature and<br/>version?"}
    magic -->|"no signature"| e1["OpenError::<br/>NotARecording"]:::bad
    magic -->|"other version"| e2["OpenError::<br/>UnsupportedVersion"]:::bad
    magic -->|"ok"| hdr{"header frame<br/>CRC and decode?"}
    hdr -->|"fails"| e3["OpenError::Header"]:::bad
    hdr -->|"ok"| next{"bytes left?"}
    next -->|"none"| clean["Tail::Clean"]:::outcome
    next -->|"yes"| frame["len ‖ payload ‖ crc"]
    frame -->|"out of<br/>bytes ¹"| trunc["Tail::Truncated"]:::io
    frame -->|"CRC<br/>mismatch"| crc["Tail::Corrupt<br/>(Checksum)"]:::bad
    frame -->|"invalid value or<br/>trailing bytes"| dec["Tail::Corrupt<br/>(Decode)"]:::bad
    frame -->|"ok"| yield["yield Snapshot"]:::outcome
    yield --> next
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
    classDef outcome fill:#1D4ED8,stroke:#60A5FA,color:#FFFFFF
```

<sub>Every step is the `omni-collect` reader; blue marks a yielded frame and a clean end, orange a
truncated end and red an error. No signature gives `OpenError::NotARecording`, another version
`OpenError::UnsupportedVersion` and a bad header frame `OpenError::Header`; past the header, a CRC
mismatch gives `Tail::Corrupt(Checksum)`, an invalid value or trailing bytes `Tail::Corrupt(Decode)`
and running out of bytes `Tail::Truncated`.</sub>

<sub>¹ Two kinds of damage are reported as `Truncated` though they are really `Corrupt`. The CRC covers a frame's payload, not the length in front of it, so a damaged length that points past the end of the file lands in this branch. So does any payload
whose CRC matched but which ends before its fields do, such as a count too large for the bytes left
([Known limits](#limit-truncated)).</sub>

<details>
<summary><b>What the reader checks and why 0x89</b></summary>

<br>

> [!NOTE]
> The reader checks every count against the bytes that remain before it allocates anything
> (`Reader::len` requires a minimum size per element), and validates every varint, string, id and delta
> ([the checks, in order](docs/omni-format.md#the-decoders-checks-in-order)). Not all of
> this has a test. Each of these changes passes the suite: dropping the per-element minimum, or letting a narrow delta wrap. So does accepting a string id
> that skips ahead, a frame with bytes left over, a delta for an unknown PID or a value too
> large for its `u32` field ([Untested decisions](#untested-decisions)).

**Why `0x89`?** Borrowed from PNG: a transport that strips the eighth bit turns the signature into
something else, so the reader rejects the file at the signature check, before the first frame.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Reference

_This section lists every flag, environment variable, key and mouse action._

Flags are defined in [`src/cli.rs`](crates/omni-tui/src/cli.rs) and listed by the `--help` output; keys are defined in [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) and mouse actions in `hit_test` in [`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs); `COLORTERM` and `TERM_PROGRAM` are read in
[`theme.rs`](crates/omni-tui/src/ui/theme.rs).

### Command line

| Name | Default | What it does |
|---|---|---|
| `-i`, `--interval <ms>` | `1000` | Sampling interval, 100–60,000. |
| `--demo` | off | Observe the deterministic synthetic workstation. Conflicts with `--replay`. |
| `--seed <n>` | `42` | Seed for `--demo`; any u64. |
| `-r`, `--record <file>` | none | Tee every sample into a `.omni` recording, replacing any existing file of that name. Conflicts with `--replay`. |
| `--replay <file>` | none | Play a recording back at its recorded cadence. |
| `--speed <x>` | `1` | Playback multiplier; zero, negative or NaN means 1. |
| `--history <n>` | `600` | Samples kept for charts and time travel, 16–100,000. |
| `-t`, `--theme <name>` | `nebula` | Colour theme: `nebula`, `aurora`, `ember` or `paper`. |
| `--tree` | off | Start in process-tree view. |
| `--sort <key>` | `cpu` | Initial sort column: `cpu`, `mem`, `pid` or `name`. |
| `--color <depth>` | `auto` | Colour depth: `auto`, `truecolor` or `256`. SVG export always writes 24-bit colour. |
| `--export-svg <file>` | none | Render one frame headlessly and exit (synthetic source unless `--replay`). |
| `--frames <n>` | `150` | Samples to collect before `--export-svg` renders. |
| `--rewind <n>` | `0` | Samples to travel back before rendering. |
| `--size <COLSxROWS>` | `164x50` | Size of the exported frame, at least `20x8`; `x`, `X` or `×` between the numbers. |
| `--inspect <file>` | none | Print a statistical summary of a recording and exit. Conflicts with `--replay`, `--record` and `--export-svg`. |
| `-h`, `--help` | none | Print help and exit; `-h` gives one line per flag, `--help` the full text. |
| `-V`, `--version` | none | Print the version and exit. |

### Environment

None of these is required.

| Name | Default | What it does |
|---|---|---|
| `COLORTERM` | not set | A value containing `truecolor` or `24bit` forces 24-bit colour under `--color auto`, even in Apple Terminal; elsewhere 24-bit colour is already the default. |
| `TERM_PROGRAM` | not set | The value `Apple_Terminal` selects the 256-colour palette under `--color auto`, because, as the code's comment says, Apple Terminal mangles 24-bit escapes. The 24-bit support reported for Apple Terminal in macOS 26 is untested here. |
| `OMNI_MONKEY_CASES` | `24` | Number of random sessions in the state-machine test; CI uses 2,000. |

### Keyboard and mouse

Every action has a key. The help overlay (<kbd>?</kbd>) shows the main ones (15 rows: navigation,
search, sorting, the tree, signals, time travel, the interval and the theme); this table is complete. In the overlay any key closes it, and <kbd>q</kbd> also quits. Keys are
case-sensitive (<kbd>t</kbd> toggles the tree, <kbd>Shift</kbd>+<kbd>T</kbd> changes the theme), and omni reads the letter the
terminal sends, so Caps Lock changes what a key does: with it on, <kbd>q</kbd> no longer quits and <kbd>t</kbd>
changes the theme.

| Name | What it does |
|---|---|
| **Processes** | |
| <kbd>↑</kbd> <kbd>↓</kbd> · <kbd>k</kbd> <kbd>j</kbd> | select |
| <kbd>PgUp</kbd> <kbd>PgDn</kbd> | ± 10 rows |
| <kbd>g</kbd> <kbd>Shift</kbd>+<kbd>G</kbd> | top / bottom |
| <kbd>/</kbd> | fuzzy search |
| <kbd>s</kbd> | cycle sort |
| <kbd>c</kbd> <kbd>m</kbd> <kbd>p</kbd> <kbd>n</kbd> | sort by cpu / mem / pid / name; the active key again reverses the order |
| <kbd>t</kbd> | process tree |
| <kbd>x</kbd> <kbd>Shift</kbd>+<kbd>X</kbd> <kbd>Shift</kbd>+<kbd>K</kbd> <kbd>Delete</kbd> | signal prompt |
| **Time travel** | |
| <kbd>Space</kbd> | pause / resume |
| <kbd>←</kbd> <kbd>→</kbd> · <kbd>h</kbd> <kbd>l</kbd> | step one sample |
| <kbd>Shift</kbd>+<kbd>←</kbd> <kbd>Shift</kbd>+<kbd>→</kbd><br><kbd>Shift</kbd>+<kbd>H</kbd> <kbd>Shift</kbd>+<kbd>L</kbd> | step ten |
| <kbd>Home</kbd> | oldest sample |
| <kbd>End</kbd> | back to live |
| <kbd>Esc</kbd> | back to live, or clear the filter |
| **View** | |
| <kbd>+</kbd> <kbd>=</kbd> · <kbd>-</kbd> <kbd>_</kbd> | interval up / down |
| <kbd>Shift</kbd>+<kbd>T</kbd> | next theme |
| <kbd>?</kbd> <kbd>F1</kbd> | help |
| <kbd>q</kbd> | quit |
| <kbd>Ctrl</kbd>+<kbd>C</kbd> | quit, from any mode |
| **In the search box** | |
| <kbd>Enter</kbd> | keep the filter |
| <kbd>Esc</kbd> | clear it |
| <kbd>Backspace</kbd> · <kbd>Ctrl</kbd>+<kbd>W</kbd> · <kbd>Ctrl</kbd>+<kbd>U</kbd> | delete a character, a word or the line |
| <kbd>↑</kbd> <kbd>↓</kbd> | move the selection |
| **In the signal prompt** | |
| <kbd>y</kbd> <kbd>Shift</kbd>+<kbd>Y</kbd> <kbd>Enter</kbd> | SIGTERM |
| <kbd>Shift</kbd>+<kbd>K</kbd> | SIGKILL |
| <kbd>Esc</kbd> <kbd>n</kbd> <kbd>Shift</kbd>+<kbd>N</kbd> <kbd>q</kbd> | cancel |

> [!WARNING]
> <kbd>Shift</kbd>+<kbd>K</kbd> both opens the prompt and means SIGKILL inside it, so pressing it twice, or
> holding it until the key repeats, kills the selected process. With Caps Lock on, or Shift locked by
> Sticky Keys (Shift pressed twice), so does pressing <kbd>k</kbd> twice or holding it to move up, because omni cannot tell
> those letters from shifted ones. The prompt then no longer cancels on <kbd>q</kbd> (<kbd>n</kbd> and
> <kbd>Esc</kbd> still do). Open the prompt
> with <kbd>x</kbd> when you mean to stop a process gently (on Windows every signal is a hard kill).

> [!NOTE]
> Apple Terminal's default key table keeps <kbd>Home</kbd>, <kbd>End</kbd>, <kbd>PgUp</kbd> and
> <kbd>PgDn</kbd> for scrolling its own window (on a Mac laptop they are <kbd>Fn</kbd> with an arrow),
> so they do not reach omni there. The paused footer still offers <kbd>Home</kbd> and <kbd>End</kbd>.
>
> Use instead:
>
> - for <kbd>End</kbd>, <kbd>Space</kbd> or <kbd>Esc</kbd> (back to live);
> - for <kbd>Home</kbd>, <kbd>Shift</kbd>+<kbd>←</kbd> held until the cursor reaches the oldest sample;
> - for <kbd>PgUp</kbd> and <kbd>PgDn</kbd>, <kbd>↑</kbd> <kbd>↓</kbd> for single rows and <kbd>g</kbd> or
>   <kbd>Shift</kbd>+<kbd>G</kbd> for the top or bottom of the table.

**Mouse.** Click a process row to select it; click a chart to seek there; scroll over the table to
move three rows; scroll over a chart to step one sample.

> [!NOTE]
> `--replay` refuses the interval keys: a replay keeps its recorded cadence unless `--speed` changes it.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Performance

_This section measures omni's cost per sample and per drawn frame: Criterion benchmarks first, then live runs._

A recording's size on disk
is under [Where the bytes go](#where-the-bytes-go).

**Environment.** Apple M4 MacBook Air (`Mac16,12`, 10 cores), macOS 26.6.2, rustc 1.87.0, Criterion
0.5.1, `bench` profile (the release settings), measured 2026-12-21.

```sh
cargo bench --locked \
  -p omni-core --bench core \
  -p omni-collect --bench codec \
  -p omni-tui --bench frame
```

> [!NOTE]
> Both benchmark runs shared the machine with an unrelated process using up to six cores (load average
> 27–73), and the two runs differ by up to 2.2×. Read them as an order of magnitude, and re-run on an
> idle machine before comparing.

Time per item: each bar is orange up to the faster run, then pale blue on to the slower one.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#1C212A","titleColor":"#FFFFFF","xAxisLabelColor":"#FFFFFF","xAxisTitleColor":"#FFFFFF","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#FFFFFF","yAxisTitleColor":"#FFFFFF","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#BFDBFE, #FB923C, #C2410C, #4ADE80, #22D3EE, #FBBF24, #F87171, #C084FC"}},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}"}}%%
xychart-beta horizontal
    accTitle: Benchmark results
    accDescr: Nanoseconds per item, each bar orange to the faster run and pale blue on to the slower. Ring push 5.5 to 6.1. SlidingMax 600 6.6 to 9.3. Welford 7.6 to 13.0. P² p99 10.0 to 18.1. Braille cell 15.7 to 34.4. SpikeDetector 28.3 to 59.0. fuzzy gchrnd 59.0 to 72.2. fuzzy c 63.8 to 86.8.
    title "ns per item, lower is better"
    x-axis ["Ring push", "SlidingMax 600", "Welford", "P² p99", "Braille cell", "SpikeDetector", "fuzzy gchrnd", "fuzzy c"]
    y-axis "ns" 0 --> 95
    bar [6.05, 9.34, 13.04, 18.06, 34.43, 58.96, 72.21, 86.83]
    bar [5.45, 6.64, 7.58, 9.98, 15.65, 28.25, 58.95, 63.80]
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/bench-ns-dark.svg">
  <img src="docs/media/diagrams/bench-ns-light.svg" alt="Horizontal bar chart of nanoseconds per item over two runs, from Ring push (5.5 to 6.1) to a one-letter fuzzy search (63.8 to 86.8); the benchmark table gives every value.">
</picture>

</details>

Criterion medians; the first eight rows are the chart's:

| Benchmark | Run 1 · Run 2 | Per item |
|---|---:|---:|
| `Ring` push<br><sub>10,000 samples</sub> | 60.6&nbsp;µs<br>54.5&nbsp;µs | 6.1&nbsp;ns<br>5.5&nbsp;ns |
| `SlidingMax`, window 600<br><sub>10,000 samples</sub> | 66.4&nbsp;µs<br>93.4&nbsp;µs | 6.6&nbsp;ns<br>9.3&nbsp;ns |
| `Welford`<br><sub>10,000 samples</sub> | 75.8&nbsp;µs<br>130.4&nbsp;µs | 7.6&nbsp;ns<br>13.0&nbsp;ns |
| `P2Quantile`, p99<br><sub>10,000 samples</sub> | 99.8&nbsp;µs<br>180.6&nbsp;µs | 10.0&nbsp;ns<br>18.1&nbsp;ns |
| `BrailleCanvas` raster, 200&nbsp;×&nbsp;20<br><sub>4,000&nbsp;cells, the bare canvas · per cell</sub> | 62.6&nbsp;µs<br>137.7&nbsp;µs | 15.7&nbsp;ns<br>34.4&nbsp;ns |
| `SpikeDetector`<br><sub>10,000 samples</sub> | 282.5&nbsp;µs<br>589.6&nbsp;µs | 28.3&nbsp;ns<br>59.0&nbsp;ns |
| fuzzy score, needle `gchrnd`<br><sub>1,000 names · per name</sub> | 59.0&nbsp;µs<br>72.2&nbsp;µs | 59.0&nbsp;ns<br>72.2&nbsp;ns |
| fuzzy score, needle `c`<br><sub>1,000 names · per name</sub> | 63.8&nbsp;µs<br>86.8&nbsp;µs | 63.8&nbsp;ns<br>86.8&nbsp;ns |
| fuzzy score, needle `chr`<br><sub>1,000 names · per name</sub> | 79.9&nbsp;µs<br>66.8&nbsp;µs | 79.9&nbsp;ns<br>66.8&nbsp;ns |
| `.omni` encode<br><sub>600 frame payloads, no framing or CRC · per frame</sub> | 1.75&nbsp;ms<br>1.50&nbsp;ms | 2.9&nbsp;µs<br>2.5&nbsp;µs |
| `.omni` read<br><sub>600 frames: framing, CRC, decode, plus a copy of the input · per frame</sub> | 2.33&nbsp;ms<br>3.24&nbsp;ms | 3.9&nbsp;µs<br>5.4&nbsp;µs |
| `Model::update`<br><sub>one `Sample` into a 600-sample history</sub> | 5.2&nbsp;µs<br>7.0&nbsp;µs |  |
| full `view` + buffer diff, 120&nbsp;×&nbsp;36<br><sub>1 frame of an unchanged model</sub> | 0.23&nbsp;ms<br>0.33&nbsp;ms |  |
| full `view` + buffer diff, 200&nbsp;×&nbsp;60<br><sub>1 frame of an unchanged model</sub> | 0.94&nbsp;ms<br>0.80&nbsp;ms |  |

**The budget.** On the synthetic workstation at the default 1&nbsp;Hz, the benchmarks put the main thread's work at about 1&nbsp;ms per second, terminal write excluded. On a Mac with about 790 processes, a live sample that refreshed every process took 99.0&nbsp;ms on average, on the sampler's own thread.

<details>
<summary><b>What the budget counts, and how it was measured</b></summary>

<br>

On the synthetic workstation (33–46 processes) at the default 1&nbsp;Hz, the main thread spends
about 1&nbsp;ms per second: one reducer call and one full 200&nbsp;×&nbsp;60 frame from the benchmark table. That frame is drawn to a test buffer, so the terminal write is not included. The main thread's time was not recorded on the
Mac (the recording did not log the header's frame-time readout). With about 790 processes there, the recording's `collect` field gives the sampler's time
alone. A whole live sample (processes, CPU, memory, network, disks and sensors through `sysinfo`)
took 99.0&nbsp;ms on average (p50 96.6&nbsp;ms, max 155&nbsp;ms) over the 30 samples that refreshed every process. (They were captured on 2026-12-21, with no load-average reading; the file is not in the repository.)
The sample after the 155&nbsp;ms one reused the cached lists and took 0.9&nbsp;ms. That is wall time on
the sampler's own thread, which is why the sampler has one; what it costs in CPU is under [omni's own cost](#omnis-own-cost).

</details>

<a name="omnis-own-cost"></a>**omni's own cost, live.** On a Mac with about 850 processes, omni used a mean of 4.0% of one core in an 11.5-minute run at the default 1&nbsp;Hz, UI included. Its memory footprint levelled at 38&nbsp;MiB once the history was full.

<details>
<summary><b>How the two self-cost runs were measured, and what they cannot show</b></summary>

<br>

Several runs on the same Mac measured it; two are described here. The later of them, on about
850 processes, is the _Mac self-cost run_ that later sections cite. In it, the release binary ran live at the default 1&nbsp;Hz in a 200&nbsp;×&nbsp;60 pseudo-terminal for
11.5 minutes, past the 600 samples it keeps. A script that is not in the repository read its CPU time every 30&nbsp;s, as the `time` field of `ps`. Between the readings at 10&nbsp;s and 670&nbsp;s it grew by 26.7&nbsp;s: a mean of 4.0% of one core, about 40&nbsp;ms a second with the UI included. The rate
rose over the run: 3.5% over the first 300&nbsp;s and 4.7% over the last 300&nbsp;s; the last two 30&nbsp;s
readings gave 6.2% (610–640&nbsp;s) and 4.5% (640–670&nbsp;s). The load average was read only at the end
(11.3, 12.0 and 22.4 over 1, 5 and 15 minutes), so the run cannot separate load from history
growth, and it did not count how many samples refreshed the process list. Its memory footprint (macOS's
`phys_footprint`, read every 30&nbsp;s with `footprint -p`) grew from 6.9&nbsp;MiB after 10&nbsp;s to 38&nbsp;MiB once
the history was full; the last two readings, 30&nbsp;s apart, were both 38&nbsp;MiB. A straight line fitted to the
readings from 40&nbsp;s to 610&nbsp;s rises about 50&nbsp;KiB per sample, in line with the 56&nbsp;B per process per retained sample of
[What the model is made of](#what-the-model-is-made-of).

The earlier run lasted 12 minutes on about 830 processes (1-minute load average 3–8) and was read
every 10&nbsp;s from the `%cpu` and `rss` fields of `ps`. It averaged 3.4% of one core in those `%cpu` readings (median 1.2%, peak 35%), which macOS
computes as a decaying estimate. Its resident set size (RSS) is no measure of the footprint, because macOS compresses and pages out memory.
RSS moved both ways: it grew by about 50&nbsp;KiB per sample to 28&nbsp;MiB at 280&nbsp;s and fell to 15.5&nbsp;MiB 10&nbsp;s later. It stayed between 13.6 and 18.4&nbsp;MiB until 610&nbsp;s and was 25.5&nbsp;MiB at 720&nbsp;s.

</details>

The storage and sensors panel shows the source's time per sample as `collect` (scripted for the
synthetic source: 0.64–1.06&nbsp;ms). The header shows the frame time and p99 while omni runs in a
terminal; a headless render draws to no terminal, so it leaves that readout out rather than invent one.
The header's `self` CPU and memory belong to the process the source names as the observer. Live, that
is this omni. In demo mode and in every synthetic render, including the Gallery's stills, it is a
scripted process (0.6–1.0%, 9.4&nbsp;MiB). In a replay it is whichever process the recording's header
names: the omni that made a live recording, with the values it had then, or the scripted process for a
`synth` or demo recording.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Quality and correctness

_omni has 128 tests on three levels, with three fuzz targets above them and a seven-job CI._

The 128 are 117 unit, property and end-to-end tests plus 11 doctests; Windows runs 127, because the Unix-only signal test is compiled out there.

```sh
# 117 unit, property and
# end-to-end tests
cargo test --workspace \
  --all-targets --locked
# 11 doctests
cargo test --workspace --doc \
  --locked
# state machine, 2,000 sessions
OMNI_MONKEY_CASES=2000 \
  cargo test --profile deep \
  --locked -p omni-tui \
  --test state_machine
```

The tests form a pyramid: many small ones at the base, fewer and broader ones above and generated
inputs at the top.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"}}}%%
block-beta
    columns 9
    space:3 fz["fuzz · 3 targets<br/>60 s each in CI"]:3 space:3
    space:2 e2e["end-to-end · 6<br/>CLI 4 · replay 1 · state machine 1,<br/>itself the 18th property test"]:5 space:2
    space prop["property · 17 in-crate<br/>each against an oracle<br/>or an invariant"]:7 space
    unit["unit · 94, plus 11 doctests<br/>hand-picked examples, one function at a time"]:9
    class fz collect
    class e2e io
    class prop core
    class unit tui
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Here the hues are test levels, not crates: green unit tests, purple property tests, orange end-to-end
tests and teal fuzzing.</sub>

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/test-pyramid-dark.svg">
  <img src="docs/media/diagrams/test-pyramid-light.svg" alt="A test pyramid: 94 unit tests and 11 doctests at the base, 17 in-crate property tests above them, 6 end-to-end tests above those and 3 fuzz targets, run for 60 seconds each in CI, at the top.">
</picture>

</details>

### Property tests and their oracles

Every property pits an algorithm against a naive oracle or an invariant. A line gives the
module, its properties and, after the arrow, the oracle or the deep dive that explains it. When a property fails, `proptest` shrinks the input to a
minimal case and saves it in `proptest-regressions/`.

- [`ring`](crates/omni-core/src/ring.rs): `behaves_like_bounded_deque` → [Rings and sliding windows](#rings-and-sliding-windows)
- [`window`](crates/omni-core/src/window.rs): `matches_brute_force` → [Rings and sliding windows](#rings-and-sliding-windows)
- [`stats`](crates/omni-core/src/stats.rs): `welford_matches_two_pass` · `merge_is_equivalent_to_concatenation` · `ewma_stays_within_observed_range` → [Moments without storage](#moments-without-storage)
- [`quantile`](crates/omni-core/src/quantile.rs): `estimate_is_bounded_by_extremes` · `markers_stay_sorted` → [Quantiles without samples](#quantiles-without-samples)
- [`fuzzy`](crates/omni-core/src/fuzzy.rs): `positions_spell_the_needle`&nbsp;· `non_subsequences_never_match` → [Fuzzy search](#fuzzy-search)
- [`braille`](crates/omni-core/src/braille.rs): `line_lights_both_endpoints_and_is_connected` (despite its name, it checks the dot count, not connectivity) → [Braille charts](#braille-charts)
- [`math`](crates/omni-core/src/math.rs): `sqrt_is_correctly_rounded` · `abs_matches_std` → [A correctly rounded square root without std](#a-correctly-rounded-square-root-without-std); `f64::abs`
- [`codec`](crates/omni-core/src/codec.rs): `uvarint_roundtrip` · `mixed_stream_roundtrip` · `decoder_never_panics` → identity; no panic
- [`recording`](crates/omni-collect/src/recording.rs): `arbitrary_sessions_roundtrip` · `garbage_never_panics` (128 cases each) → `decode(encode(s)) == s` over whole sessions; no panic. The garbage test cuts a valid file inside its header, so the header is rejected, as truncated or failing its CRC, and no frame is decoded. Only the `decode_recording` fuzz target reaches damaged frames.
- [`state_machine`](crates/omni-tui/tests/state_machine.rs): `random_sessions_preserve_every_invariant` → the invariants under [The reducer under random abuse](#the-reducer-under-random-abuse)

<a name="the-reducer-under-random-abuse"></a>**The reducer under random abuse.** The state-machine test drives the model with random
sessions of keystrokes, clicks, scrolls, samples, ticks, source exhaustion and terminal resizes. Each
session has 1–119 actions on a history of 4–39 samples; a plain `cargo test` runs 24 sessions and one saved regression seed, and CI
runs 2,000, through `OMNI_MONKEY_CASES`.
Clicks and scrolls go through the real hit map of the last rendered frame. After every step the test checks that:

- the cursor never dangles;
- the selected row _is_ the selected process;
- the theme index stays in range;
- history never exceeds its capacity;
- the synthetic workstation is never signalled and its signal prompt never opens;
- only <kbd>q</kbd> quits (the generated actions never include <kbd>Ctrl</kbd>+<kbd>C</kbd>).

Then it draws the frame, so a panic while drawing fails the test too. It always runs on the
synthetic source and draws in 256 colours, checking only that drawing does not panic, so the live-only
signal prompt and kill flow, and the 24-bit colour path, get no random testing.

On its first run it found a real bug
([`ca268a8`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/ca268a8)): `bool::then_some`
evaluates its argument eagerly, so `rows.len() - 1` underflowed whenever the table was empty. A drawn frame with an empty table, such as a search with no
matches, panicked debug builds; release builds do not check for overflow, so they wrapped and then
discarded the value. The failing case is now a committed regression seed
(`state_machine.proptest-regressions`).

### Fuzzing

Fuzzing feeds arbitrary bytes to the parsers and the matcher through three libFuzzer targets. CI
starts each from an empty corpus (the corpus is git-ignored), so a passing job means 60 seconds
without a failure, not broad coverage.

- [`decode_recording`](fuzz/fuzz_targets/decode_recording.rs): _Input:_ arbitrary bytes; half of the inputs carry a valid signature, so the fuzzer gets past it to the header (frame
decoding also needs a header with a valid CRC; coverage was not measured). _Must hold:_ never panic, hang or over-allocate (CI sets no per-input `-timeout`, so a hang shorter than libFuzzer's default of 1,200&nbsp;s would pass).
- [`fuzzy_match`](fuzz/fuzz_targets/fuzzy_match.rs): _Input:_ a needle (≤ 16 characters) and a haystack (≤ 256). _Must hold:_ match iff a naive folded subsequence test matches; positions strictly increase and spell the needle.
- [`varint`](fuzz/fuzz_targets/varint.rs): _Input:_ arbitrary bytes. _Must hold:_ every unsigned varint decoded from the input re-encodes in the byte count `uvarint_len` predicts and decodes to the same value; that value survives a zig-zag round trip as a signed integer; string decoding never panics. Overlong encodings are accepted, not rejected.

```sh
rustup toolchain install nightly
cargo install cargo-fuzz
cd fuzz
cargo +nightly fuzz run \
  decode_recording -- \
  -max_total_time=60 \
  -max_len=8192
```

### End-to-end equivalence

[`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs) records a demo session through
the real sampler thread, replays the file through a second sampler and requires the two sessions to
agree. The test allows the replay to stop one frame short and compares the frames both have, but
that cannot happen, because every frame is written and flushed before it is sent. The opposite can.
The test samples every 1&nbsp;ms, so on a loaded machine up to three more frames (two waiting in the
events channel, one being sent) can reach the file before `Shutdown` does. The final frame-count
check then fails. On the Apple M4, under load averages
of 20–62, 2 of 86 runs of the test binary failed this way (2026-12-22); no CI run has failed on it. The two paths the test compares:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart TB
    accTitle: The replay equivalence test
    accDescr: A synthetic source feeds a sampler with a recorder into model A and session.omni. A replay source reads the file through a second sampler into model B. The test requires the same host header, equal snapshots, the same mean, p95 and peak of CPU, memory and download, the same anomaly titles, the same screen text below the header and a file under 400 bytes per frame.
    syn["SyntheticSource"] --> s1["Sampler + recorder"]
    s1 --> m1["Model A"]
    s1 --> f[("session.omni")]:::io
    f --> rp["ReplaySource"] --> s2["Sampler"] --> m2["Model B"]
    m1 --> cmp{{"compare"}}
    m2 --> cmp
    cmp --> eq["same host header<br/>same snapshots (==)<br/>same mean, p95, peak<br/>(CPU, memory, download)<br/>same anomaly titles<br/>same screen text below the header<br/>file < 400 B per frame"]:::tui
    class syn,s1,rp,s2 collect
    class m1,m2 tui
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Teal is `omni-collect` (the sources and samplers); green is `omni-tui` (both models and the checks).</sub>

### Continuous integration

Every push to `main` and every pull request starts seven jobs ([`ci.yml`](.github/workflows/ci.yml));
the OS and fuzz-target matrices expand them to 11 runs. They build with `RUSTFLAGS=-D warnings`
and `RUSTDOCFLAGS=-D warnings`; the nightly fuzz build clears `RUSTFLAGS`. The seven jobs:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482"},"themeCSS":".cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10}}}%%
flowchart LR
    accTitle: CI jobs
    accDescr: A push to main or a pull request starts seven jobs, 11 runs with the matrices. One is lint, which fails on every run so far. Tests on Ubuntu, macOS and Windows. The state machine with 2,000 sessions under the deep profile. An MSRV check on 1.87. A no_std build of omni-core for thumbv7em-none-eabihf. Benchmark compilation. Sixty seconds of fuzzing for each of three targets on nightly.
    push(["push to main<br/>pull request"]) --> lint & test & monkey & msrv & nostd & fuzz & bench
    lint["lint ✗ · fmt, Clippy pedantic, doc"]
    test["test · Ubuntu, macOS, Windows<br/>all targets + doctests"]
    monkey["state machine · 2,000 sessions, --profile deep"]
    msrv["MSRV · cargo check on 1.87"]
    nostd["no_std · omni-core for thumbv7em-none-eabihf"]
    fuzz["fuzz · nightly, 60 s each<br/>decode_recording, fuzzy_match, varint"]
    bench["bench · every suite compiles"]
    class lint bad
    classDef tui fill:#047857,stroke:#4ADE80,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#D8B4FE,color:#FFFFFF
    classDef io fill:#C2410C,stroke:#F97316,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Red, marked ✗, is the job that fails; the slate jobs pass.</sub>

Run [50771616667](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/runs/50771616667) on
commit [`5add7fa`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/5add7fa), laid out in minutes past 09:00 UTC, in the same colours:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","sectionBkgColor":"#8B93B01F","altSectionBkgColor":"#8B93B00A","sectionBkgColor2":"#8B93B01F","taskBkgColor":"#0E7490","taskBorderColor":"#5EE7FF","taskTextColor":"#FFFFFF","taskTextLightColor":"#FFFFFF","taskTextDarkColor":"#FFFFFF","taskTextOutsideColor":"#707893","taskTextClickableColor":"#FFFFFF","activeTaskBkgColor":"#0E7490","activeTaskBorderColor":"#5EE7FF","doneTaskBkgColor":"#3A4260","doneTaskBorderColor":"#8B93B0","critBkgColor":"#BE123C","critBorderColor":"#FF4D6D","gridColor":"#8B93B055","todayLineColor":"transparent"},"gantt":{"fontSize":15,"sectionFontSize":15,"barHeight":26,"barGap":6,"leftPadding":100},"themeCSS":".grid .tick{opacity:1 !important}.grid .tick line{stroke:#8B93B0 !important;stroke-opacity:.35 !important}.grid path{stroke-width:0 !important}.tick text,.titleText,.taskTextOutsideRight,.taskTextOutsideLeft,.sectionTitle{fill:#707893 !important;stroke:none !important;font-size:20px !important;font-weight:700 !important}"}}%%
gantt
    accTitle: Timing of one CI run
    accDescr: no_std, MSRV, Ubuntu and lint finish within half a minute, lint failing. The state machine, bench and Windows take one to two minutes. macOS starts five minutes late and takes one minute. The three fuzz targets run about two minutes each.
    dateFormat HH:mm:ss
    axisFormat %M
    tickInterval 2minute
    section quick
    no_std            :done, 09:36:58, 09:37:08
    MSRV              :done, 09:36:59, 09:37:16
    Ubuntu            :done, 09:36:58, 09:37:26
    lint ✗            :crit, 09:36:59, 09:37:27
    section heavier
    state machine     :done, 09:37:09, 09:38:13
    bench             :done, 09:36:58, 09:38:25
    Windows           :done, 09:36:54, 09:38:32
    macOS             :done, 09:41:55, 09:42:55
    section fuzz
    decode            :done, 09:36:57, 09:38:44
    fuzzy             :done, 09:37:10, 09:39:18
    varint            :done, 09:36:58, 09:39:16
```

> [!NOTE]
> No run on `main` had passed by [`c7227e1`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/c7227e1), the 17th: every one failed **lint**. The first four, from
> [`d8bb3be`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d8bb3be) to [`0639112`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/0639112), stopped on Clippy lints in `omni-core` that
> [`7879622`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/7879622) fixed, the next
> 11 on `needless_range_loop` and the last two on `unnecessary_lazy_evaluations`, which Clippy 1.100
> had not reported ([Known limits](#limit-ci-lint)).
>
> `test (macos-latest)` never started in six of the 17 ([`d8bb3be`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d8bb3be), [`d02bd26`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d02bd26), [`8c597c9`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/8c597c9), [`3386c00`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/3386c00), [`3600628`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/3600628) and [`c7227e1`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/c7227e1)): it waited 15 minutes for a runner and was cancelled
> with no step run. Every other job passed in every run. Live status:
> [![CI](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml)

There is no Miri job: the three omni crates forbid `unsafe`, so Miri would only exercise the
`unsafe` code inside their dependencies ([`282db5d`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/282db5d)).

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Accessibility

_This section says what omni does for people who cannot rely on colour, a mouse or a large screen, and what it does not do._

| Need | What omni, or this page, does |
|---|---|
| Colour-independent meaning | Event severity has a glyph as well as a colour (`•` info, `▲` warning, `◆` critical). CPU surges are marked on the CPU chart with `▾`; the selected row has a bar in the left margin; sort direction is an arrow (`↓CPU%`). |
| Colour-only cues | The per-core heatmap and the time cursor. The heatmap shows load by colour, and only in `ember` does a busier core always look lighter; its title's "hottest" readout names the busiest core and its load in text, in the low-contrast secondary grey, when the title has room. The time cursor is only faint: a background tint on the area charts and a line through the core heatmap. Figures are in the fold _Text below 4.5:1, the heatmap and the time cursor_. |
| Search in tree view | The ancestor rows kept for context differ from matching rows only by a dimmer name, and a row that matches by PID prefix has no highlighted letters. Each keystroke in the search box selects the top row, which in tree view is the topmost kept ancestor rather than a match (after `rust` in the demo, `systemd`, PID 1). The title still says "ranked by match" though the rows stay in tree order. |
| Light backgrounds | The `paper` theme is meant for light terminals, though its CPU% and temperature colours are low-contrast and its coloured state letters (R, T, Z) and search highlights reach only 3.9–4.4:1 on striped and selected rows; <kbd>Shift</kbd>+<kbd>T</kbd> switches theme live. omni sets its own background and colours, so no terminal colour scheme, not even a high-contrast one, changes them. |
| Limited colour | A [256-colour mode](#colour-oklab-gradients-and-256-colour-fallback); every RGB value is quantised in one post-pass. There is no 16-colour or monochrome mode. |
| No mouse | Every action has a key; the mouse is optional. <kbd>?</kbd> shows the main keys, and [Keyboard and mouse](#keyboard-and-mouse) lists all of them, with a warning: a repeated or held <kbd>Shift</kbd>+<kbd>K</kbd>, or <kbd>k</kbd> with Caps Lock or a locked Shift, can send SIGKILL. omni always captures the mouse, and no flag turns that off, so the terminal's own click-and-drag text selection needs its bypass key, or mouse reporting turned off (in Apple Terminal, View ▸ Allow Mouse Reporting). |
| Small terminals | A [compact layout](#compact-layout) below 120&nbsp;×&nbsp;34; below 60&nbsp;×&nbsp;16, a one-line message giving the minimum and the current size instead of a garbled screen. The line is centred and cut at the window's edge, so below about 41 columns its end is lost, and at 30 the current size is gone entirely. The compact layout drops the core heatmap, the storage and sensors panel, the inspector and the event journal, so a reader who enlarges the font also loses the journal's severity glyphs. |
| Narrow footer and header | Footer hints drop with width: live, "? help" below 115 columns and "q quit" below 123 (80&nbsp;×&nbsp;24 shows neither). Paused, "? help" below 92 and the "end/space live" hint below 72, with no "q quit" at any width. The search, prompt and help footers show neither. The header's right-hand readouts are not width-checked: at 80 columns while recording they cover the title and host name, and at 60 the REC indicator is gone. |
| Help overlay | It does not list the quit keys (<kbd>q</kbd>, <kbd>Ctrl</kbd>+<kbd>C</kbd>), and below 74 columns it cuts off its key descriptions (at 60 columns, "signal (TERM / KILL)" ends at "TERM /"). |
| Timing | Footer messages disappear after about 4&nbsp;s (8 ticks of the 500&nbsp;ms ticker). The footer's sample counter is drawn over the end of a long message (at 80 columns, for a process whose name and PID take about 31 characters, "permission denied" ends at "permission"). |
| Footer-only messages | The result of a refused or late signal ("permission denied", "had already exited") and a recording stopped by a write error ("recording stopped: …") appear only in the footer. Neither is written to the event journal, whose only entry about the recording stays "Recording session". In the compact layout, which has no journal, even a delivered signal is reported only in the footer. |
| Motion in omni | The terminal UI changes with each new sample and, while a footer message is shown, every 500&nbsp;ms (the header's frame-time readout). Pausing does not stop that: the charts and heatmap keep scrolling with each sample, so only a longer interval (<kbd>+</kbd> up to 10&nbsp;s, or `-i` up to 60,000&nbsp;ms) slows them. While recording, the header's REC dot alternates on every sample (it changes once a second at the default 1&nbsp;s interval and ten times a second at the fastest, 100&nbsp;ms) and cannot be turned off. |
| Motion on this page | `prefers-reduced-motion` stops the README banner and replaces the demo animation with a still of the same screen; the demo's key moments (pause, time travel, search, every theme, the tree) are also stills in the [Gallery](#-gallery). Without that setting, the demo animation and the banner's sweep repeat endlessly, with no pause control on GitHub. |
| Reading this page | Every informative image has alt text or a text description. Diagram text meets WCAG contrast on both GitHub themes at desktop width (4.5:1, or 3:1 for large text), though not on a phone; the fold _How this page is made accessible_ has the details. |

> [!NOTE]
> Not supported: the `NO_COLOR` convention (planned) and screen readers (not planned for the live
> view). A full-screen terminal UI redraws cells rather than emitting text a screen reader
> can follow. Some of omni's own text is below WCAG's
> 4.5:1: its grey secondary text everywhere, its CPU% and temperature colours in places and,
> after the time cursor, the faded events (their times as low as 1.1:1). The fold _Text below 4.5:1, the
> heatmap and the time cursor_ lists each
> case, 256-colour mode included.
>
> `omni --inspect` prints plain text and is the accessible way to read a recording. Its event list shows 12 events without their severity (12 of 101 for the synthetic hour); the
> summary gives severity only as a count of warnings or worse. The 12 are the first unless the
> recording raised more than 256 events; then they are the oldest 12 its 256-event journal still holds,
> and both the anomaly count and the count of warnings or worse stop at 256.

<details>
<summary><b>Text below 4.5:1, the heatmap and the time cursor</b></summary>

<br>

| Text | Contrast |
|---|---|
| Secondary text, in each theme's muted colour | 2.1–2.5:1 on the panels; 1.7–2.0:1 on the selected row |
| CPU% in `paper` | 1.7–4.1:1 on striped and selected rows at any value; 4.5:1 on plain rows only from about 98% |
| CPU% on the selected row, dark themes | below 4.5:1 from 94% (`nebula`) or 95% (`ember`), down to 4.1:1 at 100%, and just under 4.5:1 at 100% in `aurora`; the same red as a zombie's Z there |
| Temperatures (drawn only on the storage and sensors panel) | `paper` 2.1–4.6:1, passing from about 99&nbsp;°C; at or below 25&nbsp;°C, 2.8:1 in `nebula`, 3.4:1 in `aurora` and 3.8:1 in `ember`, passing from about 36, 32 or 44&nbsp;°C |
| State letters and the search's highlighted letters in `paper` | 3.9–4.4:1 on striped and selected rows |
| Events after the time cursor, dark themes | titles 3.3–3.4:1, details 1.9–2.0:1, times 1.1:1, the severity glyph 1.7–3.2:1 (`◆` 1.7–1.8:1) |
| The time cursor's line through the core heatmap (a `┃` in the text colour on a cell shaded towards it: a non-text mark; figures for 24-bit colour) | Below 3:1 against its cell (the minimum for a non-text mark) on any core above about a quarter load in the dark themes (23% in `nebula` and `aurora`, 29% in `ember`). In `paper` it is below 3:1 from 36% to about 53% and again from about 82%. In between, the cell passes through the gradient's bright amber stop and the line reaches 3.0–3.7:1. Above half load: 1.2–1.8:1 in `nebula`, 1.7:1 in `aurora`, 1.0–1.7:1 in `ember` and 2.1–3.7:1 in `paper`. With more cores than the panel has rows there is no line, only the shaded column: above half load 1.0–1.5:1 against its neighbours in the dark themes and 1.6–2.0:1 in `paper`, and up to about 2.7:1 on idle cores |
| `--color 256`, the 256-colour mode `auto` also picks in Apple Terminal | The colours snap to the xterm palette. Secondary text falls to 1.55:1 on the selected row, `paper` CPU% to 1.3:1 and its state letters to 3.25:1, `paper` PID and memory on the selected row to 4.37:1. `nebula`'s selected-row CPU% fails from 88%; the heatmap's cursor line falls below 3:1 from 16% load in `nebula`; `ember`'s row striping disappears. `paper`'s ● LIVE badge (4.56:1 in 24-bit colour) falls to 3.91:1 and its ⏸︎ paused badge (4.57:1) to 4.06:1, so they pass only in 24-bit colour. Text that already fails falls further: `ember`'s secondary text on the panels to 1.92:1, `aurora`'s on striped rows to 2.05:1 and `paper` temperatures to 1.82:1 |

The secondary text, by place:

- **Header.** omni's own CPU, memory and frame time.
- **Panels.** The storage and sensors panel's `collect` line, network and chart scales, the stat
  keys under the CPU chart, the window length, core numbers, the heatmap's legend and its "hottest"
  readout, the network p95.
- **Process table.** Unsorted column headers, tree guides, the state letter of sleeping and idle
  processes, process ages, idle CPU%, the truncation mark "…".
- **Elsewhere.** The help overlay's notes, inspector field names and its "peak" label, the search's
  match count, event times, the footer's sample counter, the empty-state messages.

**Heatmap and time cursor.** The "hottest" readout needs a terminal at least 131–136 columns wide in
the demo (the exact minimum depends on the core number and load). With more cores than heatmap rows, the rows carry no core
numbers to match the readout against. The time cursor's tint on the area charts is 1.2–1.6:1 against
the panel and is hidden under the charts' filled blocks; its line through the heatmap is in the contrast table.

**Heatmap lightness by theme.** In `nebula` a pegged core is darker than a half-loaded one, in `aurora`
lightness barely changes above half load and in `paper` a core darkens up to about 40% load, lightens
up to about 70% and darkens again.

</details>

<details>
<summary><b>How this page is made accessible</b></summary>

<br>

| Item | What this page does |
|---|---|
| Images | Every informative image has alt text; the decorative divider has an empty one. The banner, stat cards, divider and diagram fallbacks come in light and dark variants, and the banner, stat cards and demo also in a narrow one for phones; screenshots show the terminal as it is. |
| Diagrams | 29 of the 36 carry an accessible title and description that reaches screen readers. Mermaid has no syntax for them in mind maps, block diagrams and Sankey diagrams, and its timeline renderer drops them, so each of those seven has a text-description fold under it. The six with a static image use the description as their alt text. Matched letters in the fuzzy-search diagram carry a ✓, and the two-run benchmark chart has a table under it with both numbers. |
| Contrast: in diagrams | Text inside diagram nodes and on pie slices is white on fills of 5.0:1 or better. No one text colour reaches 4.5:1 on both white and GitHub's dark background (the best grey manages about 4.3:1). So charts and the messages of both sequence diagrams sit on a dark card of their own, with light text at 13:1 or better. |
| Contrast: on the page | All other text drawn straight on the page (pie legends, Sankey labels, Gantt labels and the packet title) is large text (20&nbsp;px bold, or 21&nbsp;px in the Sankey, at desktop width) in a mid grey. Its contrast is 4.3:1 on either page. It is 3.7:1 on the Gantt's section bands and at least 3.1:1 over the Sankey's translucent bands, where large text needs 3:1. |
| Contrast: labels and lifelines | Subgraph titles are white on a `#4B5580` label (7.2:1). Message labels in the sequence diagrams carry an outline in the card's own colour, so a lifeline drawn beneath a label stops short of it. The `alt` branch labels of the signal diagram are drawn beneath their lifelines, which still cross them. |
| Contrast: on a phone | On a phone the diagrams scale down with the column. The large-text labels named under _Contrast: on the page_ fall below large-text size, and at a width of 390&nbsp;px the node text of the widest diagrams falls below 5&nbsp;px. Screen readers still get each diagram's description. Sighted readers find much of that content elsewhere (the list _Where the diagrams' content appears in text_), and the static images in the folds shrink like the diagrams. Zoom in, or open a diagram full screen, to read them. |

**Where the diagrams' content appears in text.**

- the mind map: the table under [At a glance](#-at-a-glance);
- the crate diagram: the list under it and the tree under [Codebase](#-codebase); its outside crates: [Licence and credits](#-licence-and-credits);
- the ring, the model and the damaged-file flow: their captions;
- the timeline: the fold under it;
- the header: the hexdump in [`omni-format.md`](docs/omni-format.md#signature-and-header);
- the snapshot diagram: the [field reference](docs/omni-format.md#field-reference);
- the Sankey's numbers: the table under it;
- the two sequence diagrams, whose labels stay just above 5&nbsp;px: the prose around them.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Design decisions

_Each decision names why it was made, what it costs and what holds it, a test where there is one._

- **Algorithms in a `no_std`, dependency-free crate.** _Why:_ testable in isolation, portable, no supply chain. _Cost:_ `sqrt` and `floor` written by hand (`core` lacks them; omni's own `abs` and `clamp`, which maps NaN to the lower bound, are choices, not costs). _Held by:_ CI's no_std job and the `sqrt` property test; nothing automated checks that the crate has no dependencies.
- **No async runtime.** _Why:_ one sampler thread and one UI loop waiting in `select!` need no
executor. The prototype's manifest listed tokio, but its code never used it, and [`122ad36`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/122ad36) removed it
(see [History](#-history)). _Cost:_ each new input needs its
own thread or channel. _Held by:_ nothing automated; `Cargo.lock` lists no tokio.
- **`sysinfo` on every platform.** _Why:_ one crate reads processes, CPU, memory, network, disks and sensors on macOS, Linux and Windows. _Cost:_ to list every process, omni has to refresh every process. Its slow refresh (every process, disk and sensor behind one 900&nbsp;ms gate) is the longest step in a sample. With about 790 processes on the Mac, a refresh takes about 99&nbsp;ms of wall time on the sampler thread; the split between the three was not measured. In the Mac self-cost run, omni as a whole used about 40&nbsp;ms of CPU a second. The two figures come from different runs; together they suggest that most of a refresh's wall time is spent waiting, not computing, but this was not measured. omni already asks for only CPU and memory per process; disks and sensors could be refreshed less often, but they share the process gate. _Held by:_ `live_snapshot_is_plausible` (memory total, core count, PID order, omni seeing itself), which CI runs on Linux, macOS and Windows; nothing checks the network, disk or sensor readings.
- **One pure reducer.** _Why:_ every state change goes through `Model::update`, and `view` only reads the model, so the state-machine test, `--export-svg` and replay drive the same code as a live session. _Cost:_ side effects (signals, interval changes, quitting) come back from `update` as values the runtime carries out, and a signal's outcome returns as one more message (`Msg::Signalled`). _Held by:_ `kill_flow_targets_the_process_chosen_before_the_resort` and `interval_steps_through_presets_and_emits_effects`, which check the effects `update` returns; `random_sessions_preserve_every_invariant` checks the model's invariants.
- **Sampling on its own thread.** _Why:_ a slow `sysinfo` refresh never blocks a key. _Cost:_ a second thread and two channels; the events channel holds two snapshots, so a stalled UI
pauses sampling and recording ([The sampler thread](#the-sampler-thread)). _Held by:_ the structure of [`runtime.rs`](crates/omni-tui/src/runtime.rs) (the main loop only waits on channels, apart from one process's start-time check before a signal); `drop_never_deadlocks_even_when_the_ui_stops_reading` holds the shutdown side (a regression hangs it rather than failing it). No test times a slow refresh against a key.
- **Quantisation at the source.** _Why:_ recordings are lossless for every integer field and for every percentage, load average and temperature below 65,536 ([Quantised at the source](#quantised-at-the-source)); replay equals live, with rare exceptions ([Known limits](#replay-exceptions)). _Cost:_ values stored to 0.01% and 0.1&nbsp;°C. _Held by:_ replay equivalence, `roundtrip_is_bit_exact`, `records_what_it_emits` and `replays_frames_with_recorded_cadence`, which all fail if `quantize_pct` stops rounding. `arbitrary_sessions_roundtrip` holds the codec's losslessness on values that are already quantised, for full process records only (no test reuses a PID with a new start time, parent or name).
- **A sequence number as the cursor.** _Why:_ survives eviction and new samples. _Cost:_ a clamp on every read of the shown sample, and a re-seek when the cursor's own sample is evicted. _Held by:_ `evicted_cursor_is_clamped` and the state machine, for the clamp; nothing holds a paused cursor in place under eviction (see [Untested decisions](#untested-decisions)).
- **Whole snapshots in the history.** _Why:_ any retained moment is drawn straight from its own snapshot, with nothing to decode, so the past and the present go through the same view code. _Cost:_ about 56&nbsp;B per process per retained sample, against about 4&nbsp;B in a delta-coded frame. The Mac self-cost run's footprint grew by 31&nbsp;MiB, from 6.9 to 38&nbsp;MiB, while 600 samples of about 850 processes filled the history; this model accounts for about 27&nbsp;MiB of it. _Held by:_ the history's type (`Ring<Arc<Snapshot>>`, [`history.rs`](crates/omni-tui/src/app/history.rs#L109)); `time_travel_pins_a_moment_while_data_keeps_flowing` checks the behaviour, not the representation.
- **Scoring before learning.** _Why:_ a spike cannot hide in its own baseline. _Cost:_ every sample is learned, the flagged one included. A burst is flagged once and its remaining samples arrive in the refractory period, so a level that stays high becomes the new baseline, and a compile storm widens each core's spread for tens of samples. That is the main reason the runaway-core detector misses about two thirds of the 51 seed-1 runaways it is allowed to report. In experiments outside the repository, skipping just the flagged sample when learning changed nothing. Not learning any value above the threshold caught 44 of those 51, but a lasting change of level was then never learned and was reported again after every refractory period. _Held by:_ the `SpikeDetector` doctest (a 50-point jump after calm samples is flagged, which it would not be if the jump were learned first) and `drops_need_bidirectional_mode`; `detects_cpu_surge_once_and_marks_chart` passes in either order. Nothing holds learning every sample: the suite also passes when values above the threshold are not learned ([Untested decisions](#untested-decisions)).
- **Delta frames instead of a general compressor.** _Why:_ no dependency, frame-by-frame streaming, crash-safe tail. _Cost:_ no random access (a reader decodes from the start) and no resynchronisation: a damaged frame ends the readable stream. The file is still compressible: `gzip -9` halves the synthetic hour (1,279,255 to 646,101&nbsp;bytes) and `xz -9` takes it to 487,220 (the Mac recording was not compressed). _Held by:_ `delta_frames_are_small`, `truncated_recording_recovers_intact_frames`.
- **One `write_all` and flush per frame.** _Why:_ if omni crashes, at most one partial frame is left. _Cost:_ a syscall per sample. omni does
not `fsync`, so a power loss or kernel panic can lose what the OS had not yet written. _Held by:_ no test directly; `truncated_recording_recovers_intact_frames` checks only the reader side, on a file cut short in memory.
- **Hand-written widgets.** _Why:_ ratatui's `Chart`, `Canvas` and `Sparkline` cannot shade a body under a Braille crest or merge neighbouring cores' heatmap rows by maximum. _Cost:_ about 340 lines of code without tests, comments and blank lines (`widgets.rs` 235, `omni-core`'s `braille.rs` 104), plus about 720 lines of panel drawing and layout (`view` and the `draw_*` functions) in `ui/mod.rs`. _Held by:_ 7 widget and 5 view unit tests (none holds the merge by maximum: merging by minimum passes the suite). SVG export is checked for determinism and, in two `svg.rs` tests, for escaping, `textLength` and the full and
eighth blocks' rectangles, but not against a stored image, for the half blocks or for `▖`.
- **`(pid, start_time)` as identity.** _Why:_ a re-sort or a new process cannot redirect a signal or the selection, and PID reuse is caught
unless it happens within the same second ([the PID-reuse limit](#signals-that-guard-against-pid-reuse)). _Cost:_ a start-time lookup before signalling. _Held by:_ `only_signals_the_original_process` for signals and `selection_follows_identity_across_resorts` for a re-sorted selection; nothing holds the selection against a reused PID.
- **A `deep` profile, and no Miri.** _Why:_ release-speed runs that still trap on overflow and debug assertions; Miri checks for undefined behaviour, which forbidden `unsafe` rules out in omni's own code ([Continuous integration](#continuous-integration)). _Cost:_ a third build profile. _Held by:_ the CI [state-machine job](#the-reducer-under-random-abuse), which runs under it; nothing checks the profile's settings.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Lineage

_omni stands on published work._

The module documentation of most algorithms names its source; this table names all of them.

| Work | What this project takes from it |
|---|---|
| **1962** · Welford, corrected sums of squares[^welford] | One-pass mean and variance<br>`Welford` |
| **1965** · Bresenham, control of a digital plotter[^bresenham] | Integer line rasterisation<br>`braille` lines |
| **1979** · Chan, Golub and LeVeque, pairwise sample variances[^chan] | Parallel combination of moments<br>`Welford::merge` |
| **1979** · West, updating mean and variance estimates[^west] | Incremental weighted variance<br>`EwmStats` |
| **1985** · Jain and Chlamtac, the P² algorithm[^p2] | Quantiles without storing observations<br>`P2Quantile` |
| **2009** · Finch, incremental weighted mean and variance[^finch] | The exponentially weighted form of that variance<br>`EwmStats` |
| **2014** · O'Neill, PCG[^pcg] | Permuted congruential generator<br>`rng::Pcg32` |
| **2014** · Steele, Lea and Flood, splittable generators[^splitmix] | SplitMix64 finaliser<br>`rng::mix64` |
| **2019** · Lemire, random integers in an interval[^lemire] | Multiply-shift with rejection<br>`rng` bounded integers |
| **2020** · Ottosson, OKLab[^oklab] | A perceptual colour space<br>`ui::theme` gradients |
| DWARF, Protocol Buffers and IEEE 802.3 | LEB128 varints, zig-zag signed coding and reflected CRC-32 (0xEDB88320)<br>`codec` |
| Hawthorn, fzy[^fzy] | Optimal fuzzy alignment and its bonuses<br>`FuzzyMatcher` |
| Riemersma, CompuPhase, "Colour metric"[^redmean] | A low-cost weighted colour distance ("redmean")<br>`theme::to_ansi256` |
| The Elm Architecture[^elm] | Model · update · view<br>`app` |
| The Linux scheduler's load average | 1-, 5- and 15-minute exponential decay<br>`synthetic` load averages |
| The PNG specification[^png] | The `0x89` high-bit signature byte<br>`recording::MAGIC` |

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Codebase

_The three crates and the fuzz targets hold 45 Rust files, and about a quarter of their code lines are tests._

<details>
<summary><b>Annotated tree, with lines per file</b></summary>

<br>

```text
crates/
├── omni-core/                  #![no_std] streaming algorithms, no dependencies
│   ├── src/lib.rs          53  crate docs, re-exports
│   ├── src/ring.rs        290  Ring<T> with lifetime sequence numbers
│   ├── src/window.rs      153  SlidingMax / SlidingMin (monotonic deque)
│   ├── src/stats.rs       328  Welford, Chan merge, Ewma, EwmStats (West)
│   ├── src/quantile.rs    242  P2Quantile (Jain and Chlamtac)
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
│   ├── src/lib.rs          31  crate docs, re-exports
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
    ├── src/lib.rs          19  crate docs, module list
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
    ├── tests/state_machine.proptest-regressions
    └── benches/frame.rs    40
fuzz/fuzz_targets/              decode_recording · fuzzy_match · varint
docs/media/                     README images and the tools that make them
```

</details>

Tests are 1,831 of 7,687 code lines, blanks and comments aside; the capture tool under `docs/media/tools`
is not counted. No line is `unsafe`: each library crate declares `#![forbid(unsafe_code)]`, and the workspace's lint
table forbids it in every workspace crate, the binary included. The fuzz crate sits outside
the workspace and has no unsafe code. `omni-core` has no dependencies
outside its tests and benchmarks. Every line by kind, comments and blanks included:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"15px","primaryColor":"#3A4260","primaryTextColor":"#FFFFFF","primaryBorderColor":"#5B6482","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#3A4260","nodeBorder":"#5B6482","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","pie1":"#1D4ED8","pie2":"#C2410C","pie3":"#6D28D9","pie4":"#047857","pie5":"#0E7490","pieTitleTextColor":"#707893","pieSectionTextColor":"#FFFFFF","pieLegendTextColor":"#707893","pieStrokeColor":"#8B93B0","pieStrokeWidth":"1px","pieOuterStrokeColor":"#8088A6","pieOuterStrokeWidth":"1px","pieOpacity":"1"},"themeCSS":".legend text,.pieTitleText{font-size:20px !important;font-weight:700 !important}"}}%%
pie
    accTitle: Lines of Rust by kind
    accDescr: Of 9,909 lines, 5,615 are library and binary code, 1,831 test code, 1,361 comments and 861 blank lines. The benches, the synth example and the fuzz targets hold the other 241.
    title The 9,909 lines of Rust, by kind
    "library and binary code · 5,615" : 5615
    "test code · 1,831" : 1831
    "comments · 1,361" : 1361
    "blank · 861" : 861
    "benches, example, fuzz · 241" : 241
```

<sub>Here the hues are kinds of line, not crates.</sub>

| Part | Files | Code |
|---|---:|---:|
| `omni-core` source | 12 | 1,243 |
| `omni-core` tests (inline) |  | 552 |
| `omni-collect` source | 9 | 1,411 |
| `omni-collect` tests (inline) |  | 342 |
| `omni-tui` source | 14 | 2,961 |
| `omni-tui` tests (3 files + inline) | 3 | 937 |
| benches (3) and the `synth` example | 4 | 181 |
| fuzz targets | 3 | 60 |
| **total** | **45** | **7,687** |

<sub>Counted by a small script: a line is test code if it is in `tests/` or at or after a top-level
`#[cfg(test)]` or `#[cfg(all(test, …))]` in a source file. (Every test module here is the last item of its file.) A line whose
trimmed text starts with `//` is a comment.</sub>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Development

_These are the commands CI runs, so a change can be checked locally before it is pushed._

CI lints with the
latest stable toolchain (Clippy 1.101 at [`c7227e1`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/c7227e1)), which flags more than 1.87 does: run
`rustup update stable` and add `+stable` to the Clippy and rustdoc lines to see what CI will see. CI
sets `RUSTFLAGS` and `RUSTDOCFLAGS` to deny warnings for every job (the fuzz job clears `RUSTFLAGS`
only), and so does the block's first line.

```sh
export RUSTFLAGS="-D warnings" \
  RUSTDOCFLAGS="-D warnings"
cargo fmt --all --check
cargo clippy --workspace \
  --all-targets --locked
cargo doc --workspace \
  --no-deps --locked
# tests and doctests
cargo test --workspace \
  --all-targets --locked
cargo test --workspace --doc \
  --locked
# the state-machine test
OMNI_MONKEY_CASES=2000 \
  cargo test --profile deep \
  -p omni-tui \
  --test state_machine --locked
# MSRV
rustup toolchain install 1.87
cargo +1.87 check --workspace \
  --all-targets --locked
# no_std
rustup target add \
  thumbv7em-none-eabihf
cargo build -p omni-core \
  --release --locked \
  --target thumbv7em-none-eabihf
# benchmarks compile
cargo bench --workspace \
  --no-run --locked
```

| Profile | Settings | Used for |
|---|---|---|
| `release` | fat LTO, 1 codegen unit, stripped | the binary |
| `bench` | release with `debug = true` (stripped again: see [Known limits](#limit-bench-strip)) | Criterion |
| `deep` | release without LTO, 16 codegen units, overflow checks and debug assertions on | long randomised test runs |

The `release` binary is 1,554,048&nbsp;bytes (1.5&nbsp;MiB) on macOS arm64 with rustc 1.87, built with:

```sh
cargo build --release --locked
```

The workspace warns on `missing_docs`, `unreachable_pub` and
`rust_2018_idioms`, and enables Clippy's `pedantic` group ([`Cargo.toml`](Cargo.toml)).

### Regenerating the images

[`regenerating-images.md`](docs/regenerating-images.md) has the commands for the screenshots, the diagrams and the chart data.
It names the scripts that draw the artwork and the demo, and says how the data behind each chart is computed.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ History

_omni's git history runs from a single-crate prototype, `system_monitor_core`, to three crates._

| Date&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp; | Commit | What changed |
|---|---|---|
| 2026-12-18 | [`17cb99f`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/17cb99f)<br>[`5df2467`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/5df2467) | the `no_std` crate begins: rings, maths, moments, quantiles, windows and anomaly detection (both titled "-") |
| 2026-12-18 | [`24f0a30`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/24f0a30) | Braille, the varint codec, formatting, fuzzy search and the RNG; the `omni-collect` model and live source (titled "-") |
| 2026-12-18 | [`9f79241`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/9f79241) | `feat(collect)`: sources, sampler thread and the `.omni` codec |
| 2026-12-18 | [`f966645`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/f966645) | history, the process table and the themes in `omni-tui` (titled "-") |
| 2026-12-18 | [`17f4f38`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/17f4f38) | `feat(tui)`: the Elm-architecture terminal observatory |
| 2026-12-18 | [`82c78fc`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/82c78fc) | replay equivalence, CLI tests and libFuzzer targets |
| 2026-12-18 | [`7a839f6`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/7a839f6) | the single-crate prototype removed |
| 2026-12-18 | [`ca268a8`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/ca268a8) | the state-machine test; the eager-evaluation underflow fixed |
| 2026-12-18 | [`cace3ad`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/cace3ad) | the `deep` profile and its CI job |
| 2026-12-18 | [`d8bb3be`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d8bb3be) | recording size measured on a real machine |
| 2026-12-21 | [`7879622`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/7879622) | fixes for a newer Clippy and Cargo: `midpoint` and a range loop in `omni-core`; `is_multiple_of`, `checked_div` and a counter loop in `omni-tui`; test assertions; an unused manifest field |

After the initial commit (LICENSE only), the prototype took 32 commits on 2025-12-19, 5 on 2026-01-05
and 2 on 2026-12-16. It already sampled on a plain thread and sent over crossbeam-channel; its
manifest also listed tokio, parking_lot and chrono, which no source file ever used. The first of the
two commits on 2026-12-16, [`122ad36`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/122ad36),
dropped those three and the prototype's direct crossterm&nbsp;0.29, leaving the crossterm&nbsp;0.28 that
ratatui&nbsp;0.29 brings in (parking_lot is still in the lockfile, through that crossterm). The three-crate rewrite, with a first README and CI, took 20 commits on
2026-12-18. The present README and fixes for a newer Clippy and Cargo followed from 2026-12-21. Most commits are titled only "-", and [`03169ca`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/03169ca), titled as the `no_std` core crate, changes only `Cargo.lock`; the table therefore says what the main commits add.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Roadmap

_These are the limits omni has today, with a planned fix where one has been chosen._

### Known limits

Each limit names the file it lives in, where there is one. A limit without an entry under [Next](#next) has no planned fix.

- **Overwriting a recording.** Recording replaces an existing file of the same name without asking (`File::create`). Source: [`main.rs`](crates/omni-tui/src/main.rs).
- **Untested detectors.** Runaway core, download burst and thermal rise have no tests of their own. No test raises a runaway core or a thermal rise, and none shows the detector catching a reading a fixed threshold would miss. Source: [`events.rs`](crates/omni-tui/src/app/events.rs).
- <a name="limit-detector-constants"></a>**Hand-set detector constants.** The detectors' spans (which also set their warm-ups), z thresholds, noise floors, refractory periods and fixed lines (the 60% runaway gate, the 90% critical line, the 90/85% memory band) are hand-set constants. They are not configurable and were not tuned on real telemetry (see [Anomaly detection](#anomaly-detection)). The Mac recording (32 frames) is shorter than the CPU detector's 45-sample warm-up, and the Mac runs that measured omni's own cost recorded only omni's own CPU time and memory, not its event journal. Source: [`events.rs`](crates/omni-tui/src/app/events.rs).
- **Smaller anomalies after a storm.** After a compile storm the detectors' widened spread hides smaller anomalies. The runaway-core detector catches about a third of the planted runaways it is allowed to report (those with a sample whose total is under 60%, as [The synthetic workstation](#the-synthetic-workstation) explains). Source: [`events.rs`](crates/omni-tui/src/app/events.rs).
- <a name="limit-ci-lint"></a>**The failing lint job.** The `lint` CI job (named `fmt · clippy · doc` on the run page) fails: CI's unpinned `stable` Clippy reports a lint and `-D warnings` makes it an error. Clippy 1.100 stopped on `needless_range_loop` in `omni-collect`; Clippy 1.101 stops one crate earlier, in `omni-core`, on a `bool::then` closure it reports as unnecessary. The job stops there, so whether Clippy 1.101 accepts the other two crates and whether `cargo doc` passes in CI are not yet known (both pass locally on 1.87). Source: [`stats.rs:96`](crates/omni-core/src/stats.rs#L96) · [`recording.rs:256`](crates/omni-collect/src/recording.rs#L256).
- <a name="limit-bench-strip"></a>**Stripped bench binaries.** The bench profile asks for debug info but inherits `strip = true` from `release`, so a profiler sees no omni symbols in a bench binary. Source: [`Cargo.toml`](Cargo.toml).
- **Memory growth.** Memory grows with the history length × the number of processes (about 56&nbsp;B per process per retained sample). The allowed maximum of 100,000 samples would need about 4.1&nbsp;GiB at 790 processes by that model, and more at the Mac self-cost run's own rate of growth. Keep the history short on a busy machine. Source: [`history.rs`](crates/omni-tui/src/app/history.rs).
- **The untested event loop.** The event loop itself (batching, one draw per batch, effects) has no test of its own; the state machine drives the same reducer and view one message at a time. Source: [`runtime.rs`](crates/omni-tui/src/runtime.rs).
- **Late deadlines.** Each deadline is set from the moment the last sample started, so each sleep's wake-up latency carries over: samples came 1.010&nbsp;s apart at the default interval in the Mac recording. Source: [`sampler.rs`](crates/omni-collect/src/sampler.rs).
- <a name="limit-refresh-gate"></a>**The refresh gate.** Process, disk and sensor lists refresh at most every 900&nbsp;ms, counted from the end of the last refresh. At a shorter interval the samples in between repeat them. At 1&nbsp;Hz, so does the sample after any refresh slower than about 110&nbsp;ms (the Mac's samples were 1.010&nbsp;s apart, and its 155&nbsp;ms refresh was followed by one). Each retained sample keeps its own copy. Source: [`live.rs`](crates/omni-collect/src/live.rs).
- <a name="replay-exceptions"></a>**Replay exception 1 of 2, a dropped message.** When 257 or more messages arrive in one batch, the event loop drops the last one it took off a channel. That is a key, a mouse event or a resize; rarely, it is one of the sampler's messages: a sample, the end of a replay or a recorder failure. A dropped sample is still in the recording, so live and replay differ by one sample, and a replay can drop one too. Source: [`runtime.rs`](crates/omni-tui/src/runtime.rs#L79-L120).
- **Replay exception 2 of 2, very large values.** Recorded values from 65,536.02 to 83,886.02 (a CPU% on a host with more than 655 logical cores, or such a load average on any host) can come back one 0.01 step high, from a tie between the two `f32` roundings. A value that rounds to −0.0 comes back as +0.0. Source: [`recording.rs`](crates/omni-collect/src/recording.rs).
- <a name="limit-whole-file"></a>**Whole files in memory.** Inspecting and replaying a recording both read the whole file into memory (the statistics themselves are streaming). Source: [`headless.rs`](crates/omni-tui/src/headless.rs), [`replay.rs`](crates/omni-collect/src/replay.rs).
- <a name="limit-inspect-events"></a>**At most 256 events in a summary.** Inspecting keeps only the last 256 events, so for a longer recording the inspect summary's counts stop at 256 and its event list does not start at the beginning. Source: [`headless.rs`](crates/omni-tui/src/headless.rs).
- <a name="limit-truncated"></a>**Damage reported as truncation.** A damaged frame length (the CRC covers only the payload), or a CRC-valid frame that fails a length check, is reported as `Truncated`, not `Corrupt`. Source: [`recording.rs`](crates/omni-collect/src/recording.rs).
- **`NO_COLOR`.** The convention is not honoured. Source: [`theme.rs`](crates/omni-tui/src/ui/theme.rs).
- **No index in a recording.** A `.omni` file has no index: reading starts from the first frame. No fix is planned, because each delta frame needs the one before it. Source: [`recording.rs`](crates/omni-collect/src/recording.rs).
- **The reach of time travel.** Time travel reaches back only as far as the history length; per-process traces keep 90 samples. Source: [`history.rs`](crates/omni-tui/src/app/history.rs).
- <a name="limit-windows-signals"></a>**Signals on Windows.** Windows has no SIGTERM, so "terminate" is a hard kill there. Source: [`signal.rs`](crates/omni-collect/src/signal.rs).
- **No prebuilt binaries.** Installing needs a Rust toolchain.
- <a name="limit-raw-mode"></a>**Raw mode after a kill.** There is no handler for SIGTERM or SIGHUP: a killed omni, or a closed terminal window, leaves the terminal in raw mode ([FAQ and troubleshooting](#-faq-and-troubleshooting)). Source: [`terminal.rs`](crates/omni-tui/src/terminal.rs).
- **The process a surge names.** The CPU-surge event names the busiest single process, so a spike made by many small processes (the demo's `rustc` jobs) is blamed on whichever process is busiest, often `rust-analyzer`, rather than on the jobs. Source: [`events.rs`](crates/omni-tui/src/app/events.rs).
- **Remaining PID races.** PID reuse within the same second as the original start, or between the start-time check and the signal, is not caught; the guard's test runs on Unix only; on Linux, `pidfd_send_signal` would close the second race. Source: [`signal.rs`](crates/omni-collect/src/signal.rs).
- **The racing replay test.** The replay-equivalence test's exact frame count races the sampler's writer, so it can fail on a loaded machine (2 of 86 local runs). Source: [`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs).
- **Test gaps.** The `EwmStats` variance is tested only on constant input, so nothing checks that it forgets old samples. The view has no golden-image test, and no stored recording pins the file format's byte layout. The state-machine test never drives the signal flow or 24-bit colour. Several decisions are held by no test (see [Untested decisions](#untested-decisions)). Source: [`tests/`](crates/omni-tui/tests).
- **Tiny replay speeds.** A tiny positive replay speed (such as `1e-20`) overflows the `Duration` of the delay before the 10&nbsp;ms–10&nbsp;s clamp and panics the sampler thread. Source: [`replay.rs`](crates/omni-collect/src/replay.rs).
- **The `window` label in a replay.** The CPU chart's `window` label multiplies the sample count by the sampling interval omni was started with (1&nbsp;s by default), not by the recorded cadence, during replay. Source: [`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs).
- **The unmeasured refresh.** The slow `sysinfo` refresh, the longest step in a sample, has no benchmark: its 99&nbsp;ms rests on the 30 full refreshes in one 32-frame Mac recording. The reducer and view were timed only on the synthetic workstation (33–46 processes). Source: [`live.rs`](crates/omni-collect/src/live.rs).
- **Hand-run only on macOS.** The live terminal UI has been run by hand only on macOS. CI on Linux and Windows runs the test suite, which never enters raw mode or runs the event loop. [`tests/cli.rs`](crates/omni-tui/tests/cli.rs) runs the binary only to print its version and help, export an SVG, reject two kinds of bad input and print an inspect summary of a clean and of a torn recording. The bad input is a file that is not a recording, and demo mode combined with replay.
- **Keyboard and mouse hazards.** <kbd>Shift</kbd>+<kbd>K</kbd> twice or held, or <kbd>k</kbd> twice with Caps Lock or a locked Shift, can send SIGKILL. Mouse capture cannot be turned off. The help overlay does not list the quit keys and cuts off its key descriptions below 74 columns ([Accessibility](#-accessibility)). Source: [`app/mod.rs`](crates/omni-tui/src/app/mod.rs), [`terminal.rs`](crates/omni-tui/src/terminal.rs), [`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs).
- **A stalled UI.** A UI stall pauses sampling; the gap does not show on the sample-indexed charts ([The sampler thread](#the-sampler-thread)). Source: [`sampler.rs`](crates/omni-collect/src/sampler.rs).
- **Screen readers and contrast.** There is no screen-reader output. Secondary text and the CPU% and temperature colours fall as low as 1.7:1 in 24-bit colour and 1.3:1 in 256 colours, and faded future events down to 1.1:1 ([Accessibility](#-accessibility)); the inspect summary's plain text is the alternative. Nothing is planned for the live view. Source: [`theme.rs`](crates/omni-tui/src/ui/theme.rs).

<a name="untested-decisions"></a>**Untested decisions.** Each gap was found by hand: the code was changed in a copy and the whole
suite still passed. The state machine ran at its local 24 random sessions and one saved regression seed
(CI's 2,000 find more, such as a theme index that overruns). A failure of the replay test's frame count, a
known race, was ignored. The list is a sample, not a survey: changes were tried where a gap was suspected,
and every new search has found more. What decides the outcome is whether some test feeds the code the
exact case it handles. Removing a check that a test was written for fails: the frame CRC, the signature
and version, varint overflow, invalid UTF-8, a NaN in the sliding window, `Reader::len`'s bounds check,
the refractory periods. So does replacing an algorithm or zeroing a constant that a test compares
with an oracle or a fixed expectation: the P² parabolic step, `sqrt`'s exact rounding, the fuzzy
matcher's capital, word or slash bonus. In each listed gap no test feeds the code its case: some have
no test at all, others a test that stops short of it. They are in the algorithms as well as in
settings, policy and presentation.

<details>
<summary><b>The gaps found so far, by area</b></summary>

<br>

- **Detectors and events.**
  - A detector **not** learning values above its threshold, as no test holds one at a changed level past its refractory period.
  - Every detector's warm-up cut to 2 samples (on its own; with the σ floor also removed, three tests fail).
  - The σ floor removed (on its own).
  - The CPU-surge event naming the least busy process instead of the busiest.
  - Every CPU surge marked critical, as the one surge test peaks at 97%.
  - Every refractory period shortened, even to a quarter (only removing them fails two tests).
  - The detectors skipped while paused, so anomalies during a pause would be lost.
  - The per-core detectors not rebuilt when the core count changes.
- **Recording format.**
  - The version byte written and accepted as 2, or the header's host name and OS swapped in both the encoder and the decoder, as no stored recording pins the byte layout. The first change would make every existing file unreadable, and the second would swap each one's host name and OS.
  - `Reader::len` counting every element as one byte (ignoring its per-element minimum).
  - A string id that skips ahead of the table accepted.
  - A narrow delta wrapping instead of being rejected.
  - A frame with bytes left over after its last field accepted instead of rejected.
  - The header frame's CRC not checked.
  - A delta for an unknown PID accepted.
  - A value too large for its `u32` field accepted.
  - Process-state codes 6 and 7 accepted.
- **Recording and replay.**
  - The encoder treating a process as known (and writing only its changes) without comparing its start time, parent or name, so a reused PID would replay with the earlier process's details. (The property test draws fresh PIDs every frame, so it never reaches that case.)
  - The quantisation steps coarsened (CPU to 0.1%, temperatures to 1&nbsp;°C) or CPU clamped at 100% instead of 10⁷%, as the tests check only that live and replay agree.
  - The live source not quantising its readings.
  - Scrubbing to the newest sample resuming live after a replay has finished.
  - The interval keys working during a replay.
  - The replay delay's 10&nbsp;ms–10&nbsp;s clamp removed.
  - 0 or NaN for `--speed` not replaced by 1.
- **Sampling.** The sampler's next deadline set from after the snapshot is sent rather than from the sample's start, so collection time would drift.
- **Time travel and selection.**
  - A paused cursor sliding with each eviction, as the state machine checks only that it never dangles.
  - The selection compared by PID alone, so a reused PID would take it over.
  - The signal prompt opening while time travelling.
  - Searching moving the cursor back to live.
  - A step back on a one-sample history not pausing.
  - Process traces of 6 samples instead of 90.
- **Search.**
  - The results sorted by the sort key alone instead of by match.
  - A PID-prefix match scoring above every name match instead of its fixed 0.5.
  - The fuzzy matcher's bonus after a `.`, or its leading or trailing gap penalty, set to 0.
  - Tree-search context rows drawn as bright as matching rows.
- **Layout and messages.**
  - The compact layout ignoring the 34-row condition, or its 120-column threshold moved to 100.
  - The 63-level limit on tree guides removed.
  - The minimum size lowered from 60&nbsp;×&nbsp;16 to 41&nbsp;×&nbsp;11.
  - Footer messages lasting one tick instead of eight, though they are the only report of a refused signal.
- **Keys and input.**
  - <kbd>Ctrl</kbd>+<kbd>C</kbd> not quitting.
  - <kbd>Enter</kbd> clearing the filter.
  - <kbd>Ctrl</kbd>+<kbd>W</kbd> clearing the whole line.
  - <kbd>q</kbd> not quitting from the help overlay.
  - The wheel scrolling one row instead of three.
- **Statistics and randomness.**
  - The `ewma` readout's span of 8 cut to 4.
  - The stat row's σ computed with the population formula instead of the sample one, its avg covering only the retained samples or its peak every sample since launch.
  - An `EwmStats` variance that never forgets old samples.
  - `Ewma` or `EwmStats` mapping a span of $`N`$ to $`\alpha = 1/N`$ or $`1/(N+1)`$ instead of $`2/(N+1)`$ (in `EwmStats`, which feeds the detectors, that about doubles the CPU detector's baseline half-life).
  - P² rounding its small-count rank down (p95 of four samples then returns the third value, not the largest) or advancing its second marker's desired position by $`p/4`$ a sample instead of $`p/2`$.
  - Lemire's bounded integers without their rejection step.
- **Colour.**
  - Plain RGB distance in place of redmean, as no test colour tells them apart.
  - The theme gradients interpolated in sRGB instead of OKLab.
  - OKLab's cube root removed, or made a square root, in both directions.
  - The 256-colour pass doing nothing.
  - The colour cube's levels evenly spaced instead of xterm's.
  - The 256-colour grey step rounded to the nearest, or its clamp at the last step dropped (paper's surface would turn black).
  - `auto` picking 24-bit colour in Apple Terminal.
- **Heatmap and export.**
  - The heatmap merging neighbouring cores by minimum instead of maximum.
  - The SVG export drawing `▀` as the lower half, which would swap the two cores in each packed heatmap row of an export (rows pack two cores only when the cores outnumber the heatmap's rows).
  - The heatmap drawn without its cursor column.
  - The "hottest" readout naming the coolest core.
  - Events after the time cursor drawn unfaded and without their `+`.
- **Inspect and recorder.** `inspect` detecting no anomalies at all, as `inspect_summarises_a_session` checks the anomaly line only for the word "anomalies", which the summary always prints. Not found by a change but by reading: no test covers a recorder write that fails (sampling should go on without it).

</details>

### Next

These fixes are planned, not implemented; each carries the label of its limit.

- **Overwriting a recording.** Refuse an existing path unless told to overwrite.
- **Untested detectors.** A test per detector, including one below 90%.
- **Smaller anomalies after a storm.** A recall test against the synthetic source's planted events.
- **The failing lint job.** Fix `stats.rs:96` and `recording.rs:256`; pin the toolchain so a new Clippy cannot turn `main` red again.
- **Stripped bench binaries.** Set `strip = false` for the bench profile.
- **Late deadlines.** Pace from the previous deadline.
- **The refresh gate.** Time the 900&nbsp;ms from the start of the refresh.
- **Replay exception 1 of 2, a dropped message.** Carry the message into the next batch.
- **Replay exception 2 of 2, very large values.** Round through `f64`, and extend the property test past 65,536.
- **Whole files in memory.** Stream from a `Read` instead of a byte buffer.
- **At most 256 events in a summary.** Count every anomaly and print the busiest minute it already computes.
- **Damage reported as truncation.** Report both cases as `Corrupt`.
- **`NO_COLOR`.** Honour the convention.
- **Raw mode after a kill.** Restore the terminal on SIGTERM and SIGHUP.
- **The racing replay test.** Compare the frames the test received with the file's first frames instead of requiring an equal count.
- **Test gaps.** A variance test against a two-pass reference, snapshot tests of the main screens, a live-mode strategy; none yet for the other gaps.
- **Tiny replay speeds.** Clamp the speed before dividing.
- **The `window` label in a replay.** Take the span from the recorded timestamps.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ FAQ and troubleshooting

_Short answers about alerts, signals, colours, terminal size, recordings and a garbled terminal._

<details>
<summary><b>Why is no spike flagged at first?</b></summary>

<br>

Each spike detector must see 30–60 samples (half a minute to a minute at the default interval)
before it may raise an alert; memory pressure needs no warm-up. [Anomaly detection](#anomaly-detection)
explains it.

</details>

<details>
<summary><b>The footer said "permission denied" after a signal</b></summary>

<br>

The process exists and has the same start time, but the operating system refused the signal, usually
because the process belongs to another user. omni does not escalate privileges
([Signals that guard against PID reuse](#signals-that-guard-against-pid-reuse)).

</details>

<details>
<summary><b>Colours look wrong or flicker</b></summary>

<br>

Your terminal probably cannot show 24-bit colour. Run with `--color 256`
([Colour: OKLab gradients and 256-colour fallback](#colour-oklab-gradients-and-256-colour-fallback)).

</details>

<details>
<summary><b>The screen says "omni needs 60×16"</b></summary>

<br>

The terminal is smaller than the minimum layout. Enlarge the window; omni redraws on resize
([Rendering and SVG export](#rendering-and-svg-export)).

</details>

<details>
<summary><b>My recording was cut short by a crash. Is it lost?</b></summary>

<br>

No, if omni itself crashed: every intact frame is recovered, and `omni --inspect` says how the file
ends (after a power loss, only what the OS had written to disk is there):

```text
  integrity  truncated final frame (recovered every intact frame)
```

`--replay` plays everything up to the damaged frame ([Reading a damaged file](#reading-a-damaged-file)).

</details>

<details>
<summary><b>"not an omni recording (bad magic)" or "unsupported recording version"</b></summary>

<br>

The file does not start with the `.omni` signature, or it was written in a format version other than
the one this build reads (version 1). In both cases omni exits with status 1 without decoding further
([The header, byte by byte](#the-header-byte-by-byte)).

</details>

<details>
<summary><b>Can a recording be replayed on another operating system?</b></summary>

<br>

It should. The format is made of varints, UTF-8 strings and little-endian CRCs, with no
platform-dependent layout, so nothing in a recording depends on the OS that made it. CI round-trips
recordings on each OS but does not replay one made on another
([The `.omni` session format](#-the-omni-session-format)).

</details>

<details>
<summary><b>How big does a recording get?</b></summary>

<br>

It grows with the number of processes; [Where the bytes go](#where-the-bytes-go) has the measured
breakdown for the Mac recording and for the synthetic hour.

</details>

<details>
<summary><b>The terminal is garbled after omni was killed</b></summary>

<br>

omni restores the terminal when it exits normally and when it panics. It installs no handler for SIGTERM or SIGHUP, so `kill` or closing the terminal window ends it without that
step; `kill -9` cannot be caught by any program. Type `reset`
and press <kbd>Enter</kbd>. This is listed under [Known limits](#limit-raw-mode).

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Glossary

_The terms this page uses, in the sense the code uses them._

| Term | Meaning here |
|---|---|
| **Compile storm** | the synthetic workstation's burst of `rustc` jobs, every 75&nbsp;s |
| **Context-free** | encoded with no previous frame and no strings carried over from earlier ones |
| **Delta frame** | a frame that stores changes against the previous frame |
| **EWMA** | exponentially weighted moving average ([formula](#moments-without-storage)) |
| **Frame** | in a recording, one encoded snapshot; on screen, one drawn picture of the terminal |
| **Half-life** | the number of samples after which an EWMA's weight on a value has halved |
| **Hit map** | the screen areas the last frame drew, so a click becomes the message for what is under it |
| **Hysteresis** | raising an alarm at one level and clearing it at a lower one, so a value near the line does not flicker |
| **LEB128 varint** | 7 bits per byte, high bit set on every byte but the last |
| **MSRV** | minimum supported Rust version: 1.87, checked by a CI job |
| **Nearest-rank** | the percentile that is the ⌈p·n⌉-th smallest of n samples, with no interpolation |
| **no_std** | a crate built without the standard library: `omni-core` uses only `core` and `alloc`, so it compiles for a microcontroller that has no operating system |
| **Noise floor** (σ floor) | the smallest σ a detector will divide by |
| **OKLab** | a perceptual colour space; gradients are interpolated in it |
| **Oracle** | a slow, obviously correct implementation that a property test checks the real one against |
| **P²** | the five-marker streaming quantile estimator |
| **ProcessKey** | `(pid, start_time)`, a process identity that survives PID reuse |
| **Redmean** | a weighted RGB distance used for the 256-colour fallback |
| **Reducer** | `Model::update`, the one function that turns a message into the next state |
| **Refractory period** | samples a detector stays silent after an alert |
| **Ring** | a fixed-capacity buffer that evicts its oldest item on push |
| **Sequence number** | a sample's lifetime index (0, 1, 2, …), never reused; the time-travel cursor is one |
| **Signature** | the 8&nbsp;bytes `OMNI 0x89 REC` that open every recording (`recording::MAGIC`; the error message calls it "magic") |
| **Snapshot** | everything sampled at one instant: CPU, memory, network, disks, sensors, processes |
| **Span** | the number of samples an EWMA roughly averages over |
| **Tail** | how a recording ends: clean, truncated or corrupt |
| **The Elm Architecture** | model, update, view: state changes only in `update`, and `view` only reads it |
| **ulp** | unit in the last place: the gap between a float and the next one |
| **Warm-up** | samples a detector must see before it may alert |
| **z-score** | distance from the baseline in standard deviations |
| **Zig-zag** | maps signed to unsigned so small negatives stay small: 0, −1, 1, −2 → 0, 1, 2, 3 |

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ The Mk series

Three projects by [Hwan](https://github.com/667700996), each built in a different stack to show one kind of engineering end to end.

- **Mk.01** · [SvelteKit WebStudio](https://github.com/667700996/Mk.01-SvelteKit-WebStudio)<br>
  <sub>SvelteKit&nbsp;2 · Svelte&nbsp;5 · WebGL2</sub><br>
  A design-engineering portfolio whose every lab runs on an engine written from scratch.
- **Mk.02** · [React WebStudio](https://github.com/667700996/Mk.02-React-WebStudio)<br>
  <sub>Next.js&nbsp;15 · React&nbsp;19 · WebGPU&nbsp;/&nbsp;WebGL2</sub><br>
  A design-engineering portfolio with a GPU particle field, springs compiled to CSS and source code you can read as prose.
- **Mk.03** · [Rust SystemMonitor](https://github.com/667700996/Mk.03-Rust-SystemMonitor)<br>
  <sub>Rust&nbsp;2024 · ratatui</sub><br>
  A real-time system observatory for the terminal, with a memory.<br>
  ◆&nbsp;**you&nbsp;are&nbsp;here**

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Licence and credits

_omni is MIT-licensed and built on open-source crates._

Released under the [MIT License](LICENSE), © 2025 [Hwan](https://github.com/667700996).

- **Built with.** [ratatui](https://crates.io/crates/ratatui) and
  [crossterm](https://crates.io/crates/crossterm) for the terminal,
  [sysinfo](https://crates.io/crates/sysinfo) for the operating system,
  [crossbeam-channel](https://crates.io/crates/crossbeam-channel) for the threads,
  [clap](https://crates.io/crates/clap) for the command line and [anyhow](https://crates.io/crates/anyhow) for errors. Tested with [proptest](https://crates.io/crates/proptest),
  [Criterion](https://crates.io/crates/criterion) and
  [cargo-fuzz](https://crates.io/crates/cargo-fuzz).
- **Fonts.** The README artwork uses glyph outlines from
  [JetBrains Mono](https://www.jetbrains.com/lp/mono/) (SIL Open Font License 1.1).

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/divider-dark.svg">
  <img src="docs/media/divider-light.svg" width="100%" alt="">
</picture>

<div align="center">

<sub><b>omni</b> · Mk.03&nbsp;Rust&nbsp;SystemMonitor<br>Mk&nbsp;series&nbsp;№&nbsp;3&nbsp;of&nbsp;3 · MIT</sub><br>
<sub><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></sub>

</div>

[^welford]: B. P. Welford, "Note on a Method for Calculating Corrected Sums of Squares and Products", _Technometrics_ 4(3), 1962.
[^chan]: T. F. Chan, G. H. Golub and R. J. LeVeque, "Updating Formulae and a Pairwise Algorithm for Computing Sample Variances", Stanford University report STAN-CS-79-773, 1979.
[^west]: D. H. D. West, "Updating Mean and Variance Estimates: An Improved Method", _Communications of the ACM_ 22(9), 1979.
[^finch]: Tony Finch, "Incremental calculation of weighted mean and variance", University of Cambridge Computing Service, 2009.
[^p2]: R. Jain and I. Chlamtac, "The P² Algorithm for Dynamic Calculation of Quantiles and Histograms Without Storing Observations", _Communications of the ACM_ 28(10), 1985.
[^fzy]: John Hawthorn, fzy, a fuzzy finder for the terminal, written in C.
[^bresenham]: J. E. Bresenham, "Algorithm for computer control of a digital plotter", _IBM Systems Journal_ 4(1), 1965.
[^oklab]: Björn Ottosson, "A perceptual color space for image processing", 2020, <https://bottosson.github.io/posts/oklab/>.
[^redmean]: Thiadmer Riemersma, "Colour metric", CompuPhase, <https://www.compuphase.com/cmetric.htm>.
[^pcg]: M. E. O'Neill, "PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms for Random Number Generation", Harvey Mudd College report HMC-CS-2014-0905, 2014.
[^lemire]: D. Lemire, "Fast Random Integer Generation in an Interval", _ACM Transactions on Modeling and Computer Simulation_ 29(1), 2019.
[^splitmix]: G. L. Steele Jr., D. Lea and C. H. Flood, "Fast Splittable Pseudorandom Number Generators", OOPSLA 2014.
[^elm]: Evan Czaplicki, The Elm Architecture, <https://guide.elm-lang.org/architecture/>.
[^png]: W3C, _Portable Network Graphics (PNG) Specification_, section "PNG signature".
