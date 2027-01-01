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
[![Property tests: 99](https://img.shields.io/badge/property_tests-99-6D28D9)](#property-tests-and-their-oracles)
[![unsafe: forbidden](https://img.shields.io/badge/unsafe-forbidden-047857)](Cargo.toml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-4B5580)](LICENSE)

**[Contents](#-contents)**&nbsp;· **[Why](#-why)**&nbsp;· **[Gallery](#-gallery)**&nbsp;· **[Quick&nbsp;start](#-quick-start)**&nbsp;· **[Architecture](#-architecture)**&nbsp;· **[Deep&nbsp;dives](#-deep-dives)**&nbsp;· **[Performance](#-performance)**&nbsp;· **[Quality](#-quality-and-correctness)**&nbsp;· **[Mk&nbsp;series](#-the-mk-series)**

</div>

**omni** is a system monitor you can scrub in both directions. Step back as far as its first sample, and the processes, gauges and events of that moment return: every sample of the last ten minutes, and the busiest ones of the hours before. Press <kbd>→</kbd> at the live edge, and the cursor walks on into a forecast of the next 60 samples. It is for people who watch builds and servers from a terminal and ask what _just_ happened, and what comes next.

Each forecast is a band meant to hold nine outcomes in ten, and a proof limits its misses on any data at all. Rewind, and omni draws the forecast it made at that moment over what then happened. It keeps the last 600 samples one by one and all before them at ever coarser scales, names the program that rose the most when CPU use jumps, and replays recorded sessions through the code that drew them live. Give it an earlier recording of the same job, and it lines the two up and shows what is different at any moment. Give it a law, such as `cpu > 80 -> cpu < 50 within 1m`, and it judges every second of the past at once, says by how much each one kept it, and watches from then on.

```sh
git clone https://github.com/667700996/Mk.03-Rust-SystemMonitor.git
cd Mk.03-Rust-SystemMonitor
cargo run -r --locked -- --demo
```

<sub>Needs Rust 1.87 or newer, a C linker and, for the full layout, a terminal of at least 120&nbsp;×&nbsp;34 ([Quick start](#-quick-start)).</sub>

## ◆ Demo

_The past turns in the light. Then omni walks past now, names `rustc` as the coming load before it is running, and is proved right on screen._

<div align="center">

<picture>
  <source media="(max-width: 600px) and (prefers-reduced-motion: reduce)" srcset="docs/media/screens/compact.svg">
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/screens/theme-nebula.svg">
  <source media="(max-width: 600px)" srcset="docs/media/demo-compact.webp">
  <img src="docs/media/demo.webp" width="100%" alt="The last twenty minutes as land that turns in the light. Then five programs with a hidden clock as planets around a sun, which run on into the next minute and come to the front when they are due. In another theme the sea rises over the land of memory while a law is typed, and stops at its number. Then omni walks past now, first over land of glass, then 42 samples ahead on the panels, where a dithered band continues the CPU chart and rustc, not yet running, heads the likely programs. The surge arrives; omni rewinds and draws the forecast over it, then shows a search, two laws laid over the past and the process tree.">
</picture>

<sub>48 seconds of `--demo`: the past as land, the hidden clocks, a law that the sea follows as it is typed, forward into the forecast, live as the surge arrives, back to check the forecast against it, a search, two laws, the process tree.</sub>

</div>

<details>
<summary><b>What the demo shows and how it was made</b></summary>

<br>

The tour opens on [the past as land](#the-past-as-land), between two compile storms. [The hidden clocks](#the-hidden-clocks) follow, as they will stand in the next minute. Over memory, `mem < 47` is typed, and the sea stops at 47%. Then the tour steps 42 samples into the [forecast](#the-forecast), the first 25 of them on the land. The process panel there lists `rustc`, whose CPU use at that moment is zero. Back at the live edge the storm arrives. The view then rewinds to the moment of the forecast, whose band held 55 of the 60 outcomes. A search for `rust` follows, then two [laws](#laws-over-time), each tried on the past while it is typed; one was broken, and a key goes back to that moment. The tree ends the tour. The demo's storms come every 75&nbsp;s, which makes them easy to foresee; [real load is harder](#how-good-are-the-forecasts). Every frame is drawn by the real model and view, fed by the [synthetic workstation](#the-synthetic-workstation); [`regenerating-images.md`](docs/regenerating-images.md) says how it is assembled.

</details>

<div align="center">

<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/media/stats-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/media/stats-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/stats-dark.svg">
  <img src="docs/media/stats-light.svg" width="100%" alt="Eight numbers: recorded frames 6.1 times smaller with delta coding; about 4 per cent of one core; under 1 ms to draw a frame; a 3.9 MiB binary; 774 tests; 5 fuzz targets; 0 lines of unsafe Rust; 0 dependencies in the algorithm crate.">
</picture>

</div>

<details>
<summary><b>Where each number comes from</b></summary>

<br>

- **6.1× smaller.** Recorded frames of version 1 against the same frames encoded alone, over 31 steady-state frames on a Mac
  with about 790 processes, frame 0 excluded ([Version 1](#version-1-bytes)). Version 2 makes the version 1 files 41× smaller still ([Where the bytes go](#where-the-bytes-go)).
- **About 4% of one core.** omni itself, running live at 1&nbsp;Hz with its UI on an Apple M4 with about 850
  processes for 11.5 minutes: 4.0% on average, 3.5% over the first five minutes and 4.7% over the last. That run predates the forecast, which adds about 1.5&nbsp;ms of CPU per sample there
  ([omni's own cost](#omnis-own-cost)).
- **Under 1&nbsp;ms.** The time to lay out and diff a full 200&nbsp;×&nbsp;60 frame of the synthetic workstation, a Criterion median on
  an Apple M4 ([Performance](#-performance)).
- **3.9&nbsp;MiB.** The stripped release binary on macOS arm64 ([Development](#-development)).
- **774 tests and 5 fuzz targets.** The targets run under libFuzzer ([Quality and correctness](#-quality-and-correctness)).
- **0 lines of unsafe Rust and 0 dependencies.** The first counts omni's own crates, the second the `no_std` algorithm
  crate ([Codebase](#-codebase)).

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
<sub>[The&nbsp;event&nbsp;loop](#the-event-loop)&nbsp;· [The&nbsp;sampler&nbsp;thread](#the-sampler-thread)&nbsp;· [Quantised&nbsp;at&nbsp;the&nbsp;source](#quantised-at-the-source)&nbsp;· [Time&nbsp;travel](#time-travel)&nbsp;· [Deep&nbsp;time](#deep-time)&nbsp;· [The&nbsp;past&nbsp;as&nbsp;land](#the-past-as-land)&nbsp;· [The&nbsp;hidden&nbsp;clocks](#the-hidden-clocks)&nbsp;· [The&nbsp;forecast](#the-forecast)&nbsp;· [Two&nbsp;recordings](#two-recordings-lined-up)&nbsp;· [Laws](#laws-over-time)&nbsp;· [The&nbsp;smallest&nbsp;story](#the-smallest-story)&nbsp;· [Experiments](#experiments)&nbsp;· [Without&nbsp;a&nbsp;program](#without-a-program)&nbsp;· [Lulls](#lulls)&nbsp;· [Rings&nbsp;and&nbsp;windows](#rings-and-sliding-windows)&nbsp;· [Moments](#moments-without-storage)&nbsp;· [Quantiles](#quantiles-without-samples)&nbsp;· [Anomaly&nbsp;detection](#anomaly-detection)&nbsp;· [Surprise](#surprise)&nbsp;· [Chapters](#chapters)&nbsp;· [Unwritten&nbsp;laws](#unwritten-laws)&nbsp;· [The&nbsp;atlas](#the-atlas)&nbsp;· [Several&nbsp;machines](#several-machines)&nbsp;· [Fuzzy&nbsp;search](#fuzzy-search)&nbsp;· [Braille&nbsp;charts](#braille-charts)&nbsp;· [Colour](#colour-oklab-gradients-and-256-colour-fallback)&nbsp;· [Rendering&nbsp;and&nbsp;SVG](#rendering-and-svg-export)&nbsp;· [Signals](#signals-that-guard-against-pid-reuse)&nbsp;· [Process&nbsp;table&nbsp;and&nbsp;tree](#the-process-table-and-tree)&nbsp;· [`--inspect`](#--inspect-a-recording-in-one-pass)&nbsp;· [Synthetic&nbsp;workstation](#the-synthetic-workstation)&nbsp;· [Square&nbsp;root&nbsp;without&nbsp;std](#a-correctly-rounded-square-root-without-std)</sub><br>
<sub>In full: [Streams](docs/streams.md)&nbsp;· [Screen](docs/screen.md)&nbsp;· [Safety](docs/safety.md)&nbsp;· [Habits](docs/habits.md)&nbsp;· [Laws](docs/laws.md)&nbsp;· [Cause](docs/cause.md)&nbsp;· [Fleet](docs/fleet.md)&nbsp;· [Forecast](docs/forecast.md)&nbsp;· [Overlook](docs/overlook.md)&nbsp;· [Beats](docs/beats.md)&nbsp;· [Format](docs/omni-format.md)</sub>

◆&nbsp;**Check it**<br>
[Performance](#-performance)&nbsp;· [Quality&nbsp;and&nbsp;correctness](#-quality-and-correctness)&nbsp;· [Accessibility](#-accessibility)

◆&nbsp;**Behind it**<br>
[Design&nbsp;decisions](#-design-decisions)&nbsp;· [Lineage](#-lineage)&nbsp;· [Codebase](#-codebase)&nbsp;· [Development](#-development)&nbsp;· [History](#-history)&nbsp;· [Roadmap](#-roadmap)&nbsp;· [The&nbsp;Mk&nbsp;series](#-the-mk-series)&nbsp;· [Licence](#-licence-and-credits)

## ◆ At a glance

_Twenty parts turn a system monitor into something you can rewind, walk round, listen to, run ahead, record, read like a book, map, compare, judge and question, that shows its proof, works out by itself what the machine has always kept to, does your work while nobody else needs the machine, and watches several machines at once._

| Part | What it does |
|---|---|
| **Observes** | Samples CPU, memory, network, disks, sensors and every process ([The sampler thread](#the-sampler-thread)), with processes fuzzy-searchable ([Fuzzy search](#fuzzy-search)).<br><sub>Source: [`live.rs`](crates/omni-collect/src/live.rs), [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs) · Tests: [`live.rs`](crates/omni-collect/src/live.rs), [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs)</sub> |
| **Remembers** | Keeps a ring per metric ([Rings and sliding windows](#rings-and-sliding-windows)) with its mean, σ, p95, peak and EWMA ([Moments without storage](#moments-without-storage), [Quantiles without samples](#quantiles-without-samples)).<br><sub>Source: [`history.rs`](crates/omni-tui/src/app/history.rs) · Tests: [`history.rs`](crates/omni-tui/src/app/history.rs)</sub> |
| **Travels in time** | Pauses the view, not the sampler, and goes back as far as the first sample; charts zoom out from a minute to days ([Time travel](#time-travel), [Deep time](#deep-time)).<br><sub>Source: [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) · Tests: [`app/mod.rs`](crates/omni-tui/src/app/mod.rs), [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)</sub> |
| **Becomes land** | Folds the past at its own rhythm and shows it as a landscape under a computed sky, ray traced in the characters of the terminal: a habit is a mountain range, the sea stands as high as a law allows, the forecast lies in front as glass, and a click leads to the moment that lies there ([The past as land](#the-past-as-land)).<br><sub>Source: [`omni-lumen`](crates/omni-lumen/src/lib.rs), [`omni-maths`](crates/omni-maths/src/lib.rs), [`app/overlook.rs`](crates/omni-tui/src/app/overlook.rs), [`ui/overlook.rs`](crates/omni-tui/src/ui/overlook.rs) · Tests: the same files, [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs), [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Hears the clocks** | Finds what comes back at regular times, says by what kind of clock, with what chance of being wrong and when next, and shows all of them as planets that are in front when they are due ([The hidden clocks](#the-hidden-clocks)).<br><sub>Source: [`omni-oracle`](crates/omni-oracle/src/pulse.rs), [`app/beats.rs`](crates/omni-tui/src/app/beats.rs), [`ui/beats.rs`](crates/omni-tui/src/ui/beats.rs), [`orrery.rs`](crates/omni-lumen/src/orrery.rs) · Tests: the same files, [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs), [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Looks ahead** | Draws the next 60 samples of CPU and memory as bands whose misses are bounded by proof, and shows the similar past moments behind them ([The forecast](#the-forecast)).<br><sub>Source: [`forecast.rs`](crates/omni-core/src/forecast.rs), [`analog.rs`](crates/omni-core/src/analog.rs) · Tests: [`forecast.rs`](crates/omni-core/src/forecast.rs), [`outlook.rs`](crates/omni-tui/src/app/outlook.rs)</sub> |
| **Notices and explains** | Runs EWMA z-score detectors and a memory-pressure alarm, marks a CPU surge with ▾ and names the program that rose the most, with its share of the rise ([Anomaly detection](#anomaly-detection)).<br><sub>Source: [`events.rs`](crates/omni-tui/src/app/events.rs), [`cause.rs`](crates/omni-tui/src/app/cause.rs) · Tests: [`anomaly.rs`](crates/omni-core/src/anomaly.rs), the same two files</sub> |
| **Learns the machine** | Keeps a model of all it has seen and measures how surprising each moment is, in bits; the chart's bottom edge swells where nobody could have expected it ([Surprise](#surprise)).<br><sub>Source: [`surprise.rs`](crates/omni-tui/src/app/surprise.rs), [`learned.rs`](crates/omni-collect/src/learned.rs), [`entropy.rs`](crates/omni-core/src/entropy.rs) · Tests: the same three files</sub> |
| **Tells the story** | Divides the past into chapters in which the same programs were at work, names them, and recognises what comes back, with its usual length and what usually follows ([Chapters](#chapters)).<br><sub>Source: [`core/chapters.rs`](crates/omni-core/src/chapters.rs), [`app/chapters.rs`](crates/omni-tui/src/app/chapters.rs), [`ui/chapters.rs`](crates/omni-tui/src/ui/chapters.rs) · Tests: the first two files, [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs)</sub> |
| **Records and replays** | Writes a sample of 900 processes in some 98&nbsp;bytes, CRC-checked, with the same model, and replays it from any moment, exactly, faster or slower, with [rare exceptions](#replay-exceptions) ([The `.omni` session format](#-the-omni-session-format)).<br><sub>Source: [`recording.rs`](crates/omni-collect/src/recording.rs) · Tests: [`recording.rs`](crates/omni-collect/src/recording.rs), [`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs)</sub> |
| **Compares** | Lines a replay up with an earlier recording by what the CPU did, not by the clock, and lists the programs that differ at any moment ([Two recordings, lined up](#two-recordings-lined-up)).<br><sub>Source: [`align.rs`](crates/omni-core/src/align.rs), [`reference.rs`](crates/omni-tui/src/app/reference.rs) · Tests: the same two files, [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Judges** | Holds the machine to laws written in one line of temporal logic, live or in a recording, and names the reading that broke one ([Laws over time](#laws-over-time)).<br><sub>Source: [`law.rs`](crates/omni-core/src/law.rs), [`laws.rs`](crates/omni-tui/src/app/laws.rs) · Tests: the same two files, [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Shows the proof** | Cuts the shortest stretch that shows a law broken out of a recording, with nothing else in it, and makes up a small story that would break a law while you write it ([The smallest story](#the-smallest-story)).<br><sub>Source: [`law/story.rs`](crates/omni-core/src/law/story.rs), [`app/story.rs`](crates/omni-tui/src/app/story.rs), [`ui/story.rs`](crates/omni-tui/src/ui/story.rs) · Tests: the first two files, [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs), [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Finds the laws** | Works out which laws the machine has kept without being told, tries them on the other half of the past, and fills in the `?` of one you began ([Unwritten laws](#unwritten-laws)).<br><sub>Source: [`mine.rs`](crates/omni-core/src/mine.rs), [`blank.rs`](crates/omni-core/src/law/blank.rs), [`customs.rs`](crates/omni-tui/src/app/customs.rs) · Tests: the same three files, [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Draws the land** | Finds the programs whose work rises and falls together and lays them out as a map with contour lines, on which every program is a mountain as high as the CPU it uses ([The atlas](#the-atlas)).<br><sub>Source: [`accord.rs`](crates/omni-core/src/accord.rs), [`core/atlas.rs`](crates/omni-core/src/atlas.rs), [`app/atlas.rs`](crates/omni-tui/src/app/atlas.rs), [`ui/atlas.rs`](crates/omni-tui/src/ui/atlas.rs) · Tests: the first three files, [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs), [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Experiments** | Finds out what a program makes the others do: pauses it at moments that coins decide and counts what chance alone could have done ([Experiments](#experiments)).<br><sub>Source: [`trial.rs`](crates/omni-core/src/trial.rs), [`experiment.rs`](crates/omni-tui/src/app/experiment.rs), [`hold.rs`](crates/omni-collect/src/hold.rs) · Tests: the same three files, [`warden.rs`](crates/omni-tui/tests/warden.rs)</sub> |
| **Thinks away** | Shows the same past without one program, as a range wherever nobody can know, and judges every law again ([Without a program](#without-a-program)).<br><sub>Source: [`without.rs`](crates/omni-tui/src/app/without.rs), [`ui/without.rs`](crates/omni-tui/src/ui/without.rs) · Tests: [`without.rs`](crates/omni-tui/src/app/without.rs), [`law.rs`](crates/omni-core/src/law.rs), [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Finds the gaps** | Does a job that can wait while others need little, pauses it while they need much, and has it done by the deadline all the same ([Lulls](#lulls)).<br><sub>Source: [`core/lull.rs`](crates/omni-core/src/lull.rs), [`app/lull.rs`](crates/omni-tui/src/app/lull.rs), [`job.rs`](crates/omni-tui/src/job.rs) · Tests: the same three files, [`job.rs`](crates/omni-tui/tests/job.rs)</sub> |
| **Watches several** | Asks other machines over ssh in common rounds, says which event came first only where that is certain, and holds laws that span machines ([Several machines](#several-machines)).<br><sub>Source: [`fleet.rs`](crates/omni-collect/src/fleet.rs), [`constellation.rs`](crates/omni-tui/src/app/constellation.rs), [`clock.rs`](crates/omni-core/src/clock.rs) · Tests: the same three files, [`cli.rs`](crates/omni-tui/tests/cli.rs)</sub> |
| **Acts safely** | Sends signals that guard against PID reuse, from the live view only ([Signals that guard against PID reuse](#signals-that-guard-against-pid-reuse)).<br><sub>Source: [`signal.rs`](crates/omni-collect/src/signal.rs) · Tests: [`signal.rs`](crates/omni-collect/src/signal.rs), [`app/mod.rs`](crates/omni-tui/src/app/mod.rs)</sub> |

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Why

_Most monitors forget a spike once it scrolls past; omni keeps the whole screen it happened on, and uses it to look ahead._

[`top`](https://gitlab.com/procps-ng/procps) shows only the present. [`htop`](https://htop.dev), `btop`, [`bottom`](https://clementtsang.github.io/bottom/) and `zenith` draw recent history, but only in their charts.[^monitors] [`atop`](https://www.atoptool.nl) and `below` can bring back an earlier view, and [`sar`](https://sysstat.github.io) prints old samples as a table; all three run only on Linux. omni rewinds the whole view on macOS, Linux and Windows, and four ideas make that useful:

- **The past is a first-class view.** Every sample stays in a ring under a sequence number that never changes, so the view can return to any retained moment while new samples arrive. What leaves the ring is not lost but remembered in larger groups, with the busiest moment of each kept whole. A [time-travel test](crates/omni-tui/src/app/mod.rs) pins one moment and checks it while data keeps flowing.
- **A forecast should answer for itself.** omni finds earlier moments that look like this one and draws what may follow as a band, not a line. Each miss widens the band, so its error rate is bounded whatever the data do. A [property test](crates/omni-core/src/forecast.rs) checks that bound on arbitrary series, and a second test on an adversary that sees every band before it moves.
- **Unusual is relative.** omni scores each reading in standard deviations from a learned baseline. A spike is scored before it is learned, so it cannot hide in its own average. A [CPU-surge test](crates/omni-tui/src/app/events.rs#L294) checks that one jump raises one event, on its first sample.
- **What you saw can be shown again.** Readings are rounded where they are collected, so a recording stores the numbers the screen used. The [replay-equivalence test](crates/omni-tui/tests/replay_equivalence.rs) records a session, replays it and compares snapshots, statistics, anomaly titles and screen text.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Gallery

_The same machine in each theme, layout and mode; every still is drawn by the code that draws the terminal._

<table>
<tr>
<td colspan="2" valign="top">

<img src="docs/media/screens/overlook.svg" alt="Forty minutes of CPU as a landscape at dusk, drawn with characters: 32 rows of 75 seconds stand one behind the other, and the builds that come once in every row form one long flat-topped mountain, named rustc. The newest row glows in front, and all of it is mirrored in still water under a moon.">

<sub><b>The past as land.</b> Forty minutes of CPU, folded every 75&nbsp;seconds, the machine's own rhythm. Each character is chosen to come as close as it can to the light behind it.</sub>

</td>
</tr>
<tr>
<td colspan="2" valign="top">

<img src="docs/media/screens/beats.svg" alt="Six coloured rings around a bright sun, on each a planet with the name of a program and a shadow behind it. In front, where the rings are bright, systemd and NetworkManager shine because they have just begun to work. Beside it a list with the period of each and the time until its next beat, a strip of dots that shows how early or late systemd was, and a strip with the beats of all six before and after now.">

<sub><b>The hidden clocks.</b> Six programs of the demo that come back at regular times, found without being told. One turn of a planet is one period, and in front it is due.</sub>

</td>
</tr>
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

<img src="docs/media/screens/forecast.svg" alt="The view 42 samples past now: dithered bands continue the CPU and memory charts, a warning gives 93 per cent in 38 seconds, the process panel lists what is likely to run then with rustc first, and a twins panel lists the similar past moments.">

<sub><b>Past now.</b> The forecast 42 samples ahead, and the moments it is based on.</sub>

</td>
<td valign="top">

<img src="docs/media/screens/forecast-kept.svg" alt="The view paused 60 samples back: the forecast made at that moment is drawn over the CPU curve that followed, its three misses in red, under the verdict kept 57 of 60.">

<sub><b>The forecast's verdict.</b> What was promised then, over what happened.</sub>

</td>
</tr>
<tr>
<td colspan="2" valign="top">

<img src="docs/media/screens/versus.svg" alt="A replay compared with an earlier recording: a white line on the CPU and memory charts is the earlier run, its builds shorter than the filled curve of this one; the title gives the CPU then, and a Versus panel lists the programs that use more or less CPU than at the matching moment, and the CPU time used so far.">

<sub><b>Two recordings.</b> A replay, with an earlier run of the same job as a white line. The two are lined up by content: in this one the pauses are shorter and every build takes a third longer.</sub>

</td>
</tr>
<tr>
<td colspan="2" valign="top">

<img src="docs/media/screens/laws.svg" alt="Four laws under the CPU chart, each a lane on the same time axis: green where it held, red blocks where the temperature stayed above its limit. Two lanes run on past now as dots that end in a diamond, where their verdict is due. On the right are the laws, with how much each has to spare.">

<sub><b>Laws.</b> Four statements the machine has to keep, judged along the chart's own time axis. A diamond marks when an open verdict is due.</sub>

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
<td valign="top"><a name="compact-layout"></a>

<img src="docs/media/screens/compact.svg" alt="The compact layout at 100 by 30: CPU, memory, network and the process table; the heatmap, the storage and sensors panel, the inspector and the event journal are dropped.">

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
> In every still and in the demo, the header's `self` figures belong to a scripted process; the real ones are under [omni's own cost](#omnis-own-cost). The signal prompt has no screenshot. [`regenerating-images.md`](docs/regenerating-images.md) has the command behind each still.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Quick start

_One clone and one Cargo command start a busy synthetic machine to practise on._

You need `git`, Rust 1.87 or newer ([rustup.rs](https://rustup.rs) installs it) and a C linker. On Linux that is `cc` (`build-essential` on Debian or Ubuntu); on macOS, the Xcode Command Line Tools; on Windows, the MSVC build tools, which rustup offers to install.

```sh
# macOS, if the tools are missing:
#   xcode-select --install
git clone https://github.com/667700996/Mk.03-Rust-SystemMonitor.git
cd Mk.03-Rust-SystemMonitor
cargo run -r --locked -- --demo
```

On an Apple M4, a first build from a fresh clone took 21 seconds, including the download of 69 crates. The demo is a simulated 12-core workstation with bursts of `rustc` jobs, called compile storms. In a terminal of at least 120&nbsp;×&nbsp;34, try this tour:

1. Wait for the first CPU surge, at about 1¾ minutes. A ▾ marks it on the CPU chart, and its event names the program behind it: `rustc`.
2. Press <kbd>Space</kbd> to pause and <kbd>Shift</kbd>+<kbd>←</kbd> to jump ten samples back; <kbd>←</kbd> steps one. Every panel shows the moment under the cursor.
3. Press <kbd>g</kbd> to select the top process of that moment.
4. Press <kbd>Space</kbd> to return to live, then <kbd>/</kbd> and type `rust`. <kbd>Enter</kbd> keeps the filter; <kbd>Esc</kbd> clears it.
5. Press <kbd>Shift</kbd>+<kbd>T</kbd> to cycle the four themes and <kbd>t</kbd> for the process tree.
6. Press <kbd>?</kbd> for the main keys, and <kbd>q</kbd> to quit.
7. About five minutes in, press <kbd>Shift</kbd>+<kbd>→</kbd> four times at the live edge to look 40 samples ahead, and <kbd>d</kbd> to visit the most similar past moment. (`--demo -i 250` gets there four times sooner.)
8. Drop `--demo` to observe your own machine: `cargo run -r --locked`.

<details>
<summary><b>What to expect in smaller terminals and in the event journal</b></summary>

<br>

- **Smaller terminals.** Below 120&nbsp;×&nbsp;34, such as the 80&nbsp;×&nbsp;24 that Apple Terminal opens with, the [compact layout](#compact-layout) drops the core heatmap, the storage and sensors panel, the inspector and the event journal. What a key calls up, such as an experiment, lies over the process table there, or above it if there is room.
- **The oldest sample.** Apple Terminal keeps <kbd>Home</kbd> and <kbd>End</kbd> for itself. There, hold <kbd>Shift</kbd>+<kbd>←</kbd> to reach the oldest sample ([Keyboard and mouse](#keyboard-and-mouse)).
- **The first events.** The first compile storm, at about half a minute, raises no event, because the detectors are still learning ([Anomaly detection](docs/habits.md#anomaly-detection)). A download burst appears about a minute after launch, a pinned core at about 1½ minutes and the first CPU surge at sample 106.
- **Room for the journal.** It shows these three events in a terminal at least 37 rows tall. While you travel back it keeps to the moment on display: what came next stands dimmed on top, and what was before follows. Below 202 columns their lines are cut at the panel's edge, but the process name stays whole from 142 columns.
- **Search results.** Two kinds of process match `rust`: `rust-analyzer` and, during a compile storm, the `rustc` jobs.

</details>

> [!TIP]
> Before the `--`, `-r` is cargo's short form of `--release`; after it, omni's own `-r` means
> `--record`. `cargo run -r` works from the repository root because `omni-tui` is the workspace's
> default member. To put `omni` on your `PATH`, see [Installation](#-installation).

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Installation

_To watch a real machine, install the single binary; every route builds it from source with Cargo._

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

_From there, one binary watches live, records, replays, summarises and draws._

The commands assume `omni` is [installed](#-installation); from a clone, `cargo run -r --locked --` works in its place.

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

**See hours instead of minutes.** <kbd>z</kbd> doubles the time every chart covers and <kbd>Shift</kbd>+<kbd>Z</kbd> halves it; <kbd>0</kbd> is back to a dot per sample. It works at once, because every scale is kept all along ([Deep time](#deep-time)). To begin with 16 samples a dot:

```sh
omni --zoom 4
```

**Record a session while you watch it.** A recording of that name that is there already is kept as `today.omni~`.

```sh
omni -r today.omni
```

**Replay it later, faster.** The cadence is the recorded one, divided by `--speed`; gaps are
clamped to 10&nbsp;ms–10&nbsp;s, so a long pause in the recording does not stall the replay.

```sh
omni --replay today.omni --speed 4
```

**Go straight to a moment.** `--at` takes a time of day or a time from the beginning, and brings the past before it along ([Any moment at once](#any-moment-at-once)).

```sh
omni --replay today.omni --at 14:30
```

**Make an old recording small.** Recordings of earlier versions still play. Written anew they take a fraction of the space, sample for sample the same ([Where the bytes go](#where-the-bytes-go)):

```sh
omni --repack old.omni -r new.omni
```

<a name="table-of-contents"></a>**Read what went on.** `--contents` prints a recording's table of contents: when each [chapter](#chapters) began, how long it lasted and what the machine was doing, and then what came back and how long it usually takes. The letters are given anew each time. The synthetic hour begins like this:

```sh
omni --contents hour.omni
```

```text
  +0:00:00        29s  A  quiet
  +0:00:29        20s  B  rustc
  +0:00:49         8s  A  quiet
  +0:00:57         9s  C  network
  +0:01:06        38s  A  quiet
  +0:01:44        20s  B  rustc
```

**Compare two runs.** Record a job, change something, record it again. The earlier run becomes a line on the CPU and memory charts, and a panel lists the programs that differ at the moment under the cursor ([Two recordings, lined up](#two-recordings-lined-up)).

```sh
omni --replay after.omni \
  --against before.omni
```

**Hold a machine to a law.** A law is one line about values and time. Lay it down with `-l`, or press <kbd>:</kbd> inside omni and see, while you type, how the samples of the last minutes would have fared ([Laws over time](#laws-over-time)).

```sh
omni -l \
  "cpu > 80 -> cpu < 50 within 1m"
```

<a name="ask-for-the-laws"></a>**Let the machine write its own laws.** Nobody knows by heart how long their builds take. Put a `?` where the number belongs, and omni fills in the tightest that the past has kept; in the prompt it does so while you type:

```sh
omni --mine good.omni -l \
  "cpu > 80 -> cpu < 50 within ?"
```

```text
cpu > 80 -> cpu < 50 within 17s
```

Without a law to complete, `--mine` looks for all of them ([Unwritten laws](#unwritten-laws)). What it prints is a file for `--laws`, so a good run judges the next one:

```sh
omni --mine good.omni > good.laws
omni --check next.omni --laws good.laws
```

Inside omni, <kbd>u</kbd> lists them, and `:keep 1` lays one down.

**Look over the past.** <kbd>o</kbd> folds the past into rows as long as one turn of the machine's rhythm and shows it as land: what returns every time is a mountain range, what happened once is a hill of its own. Turn it with <kbd>&lt;</kbd> <kbd>&gt;</kbd> or the mouse, click on a summit to go to that moment, and press <kbd>o</kbd> again to see its processes ([The past as land](#the-past-as-land)). Write a law there with <kbd>:</kbd>, and the sea rises to its number with every key: what still stands out of the water are the times at which it was passed.

```sh
omni --demo --overlook
omni --demo --overlook -l 'mem < 47' --sea 1
```

**Ask who has a clock.** <kbd>b</kbd> shows what comes back at regular times: a cron job, a poller, a backup that rests for three minutes when it is done. The one that is asked about gets a sentence, with the time of its next beat and the range that this will lie in, and <kbd>Enter</kbd> writes a law that breaks when it stops ([The hidden clocks](#the-hidden-clocks)). `omni hear` says the same in words, for a whole recording:

```sh
omni beats --demo
omni hear today.omni
```

**See who belongs together.** <kbd>a</kbd> lays the programs out as a map: those whose work rises and falls together are one mountain range, the others lie apart, and the land rises and sinks with the moment on display ([The atlas](#the-atlas)). `--atlas` says the same in words, for a whole recording:

```sh
omni --atlas today.omni
```

**Ask what a program causes.** Its row says what it uses, not what it makes the others do. `--try`, or <kbd>e</kbd> on the selected process, pauses it ten times for three seconds, at moments that coins decide, and says a minute later what changed ([Experiments](#experiments)). It asks before it begins. The demo has a poller that keeps a server busy:

```sh
omni --demo --try python3
```

**See the past without it.** Press <kbd>w</kbd> on a process, or start with `--without`, and its part of the charts is hatched out: in amber what would surely be gone, in the chart's own colour what nobody can tell. A panel says what the machine would have looked like, and what would have become of every law ([Without a program](#without-a-program)).

```sh
omni --demo --without rustc \
  -l "cpu < 80"
```

**Do it while nobody needs the machine.** Say how long a job takes and by when it has to be done. omni runs it in the lulls and pauses it whenever others need the machine, and when there is no time to spare it runs to the end whatever they do ([Lulls](#lulls)). In a script or a timer only the job writes to standard output, and its exit status is omni's:

```sh
omni --lull 20m --within 3h \
  -- cargo test --workspace
```

Whether that is worth it on your machine, a recording can tell:

```sh
omni --rehearse hour.omni \
  --lull 5m --within 20m
```

```text
  5m 00s of work with 20m 00s for it, begun at 12 moments of 59m 59s

                        others then used  interrupted   done after
  at once                          30.1%         0.0×       5m 00s
  at the last moment               30.1%         0.0×      19m 59s
  whenever below 20%               11.7%         5.6×       6m 56s
  omni                             11.4%         5.1×       7m 20s
  the best there was               10.4%         5.0×      17m 43s
```

With `--demo` or `--replay` the job is only imagined, so this can be looked at without doing anything:

```sh
omni --demo --lull 20m --within 1h
```

**Judge a recording in a script.** `--check` exits with status 0 if every law was kept, 1 if one was broken and 2 if it could not tell, so a build can fail on it. `--laws` reads a file with one law per line. The synthetic hour again:

```sh
omni --check hour.omni \
  -l "cpu > 80 -> cpu < 50 within 25s" \
  -l "temp < 80 for 5s"
```

```text
hour.omni · 3600 samples over 59m 59s

  1  kept       cpu > 80 -> cpu < 50 within 25s
     at all 678 tested samples, with 74.7% to spare: cpu was 12.7, < 50
  2  BROKEN     temp < 80 for 5s
     held at 3287 of 3600 tested samples (91.3%), broken 45 times
       +54m 29s     7 samples  temp was 80.8, not < 80
       +10m 44s     7 samples  temp was 80.6, not < 80
       +34m 29s     7 samples  temp was 80.6, not < 80
       +6m 59s      7 samples  temp was 80.5, not < 80
       +23m 14s     7 samples  temp was 80.5, not < 80
       and 40 more, less severe

1 of 2 laws broken
```

**Send the proof, not the recording.** An hour of a machine says a lot about it, and a bug report needs seventeen seconds. `--excerpt` finds the shortest stretch that shows the law broken. With `-r` it writes that stretch alone, with nothing in it but what the law reads: no host name, no other program ([The smallest story](#the-smallest-story)).

```sh
omni --excerpt hour.omni \
  -l "cpu > 80 for 10s -> cpu < 50 within 5s" \
  -r proof.omni
```

```text
hour.omni · 3600 samples

  cpu > 80 for 10s -> cpu < 50 within 5s
  broken at 09:29:26Z: 17 samples show it, and no fewer do

  cpu  56.3% to 93.4%
  ▆▆▆▆▆▆▆▆▅▅▅▅▅▅▅▅▆▆▆▆▅▅▅▅▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▆▅▅▅▅▂▂▂▂╌╌╌╌╌╌╌╌ 80%
  ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌▆▆▆▆▂▂▂▂ 50%
  ████████████████████████████████████████████████████████████████████
  ████████████████████████████████████████████████████████████████████
  ╰──────────────── for 10s ────────────────┴──── within 5s ─────╯
                                            ▲ broken here              16s

proof.omni · 209 B · 17 samples
```

Whoever gets it can check it: `omni --check proof.omni` with the same law ends with status 1. Inside omni, <kbd>y</kbd> shows the same picture for the last law that was broken.

**See what a law forbids before you lay it down.** A law can say something else than you meant. Below the line you type, omni makes up a small story that would break it, or says that nothing can. `--imagine` does it without a screen:

```sh
omni --imagine \
  "cpu > 80 for 10s -> cpu < 50 within 1m"
```

```text
cpu > 80 for 10s -> cpu < 50 within 1m
  it would be broken by this, for example:

  cpu  90% for 1m 11s
  ▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅▅ 80%
  ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ 50%
  ████████████████████████████████████████████████████████████████████
  ████████████████████████████████████████████████████████████████████
  ╰────────┴────────────────────── within 1m ───────────────────────╯
           ▲ broken here                                            1m 11s
```

**Ask who is to blame for a broken law.** With `--without`, the same report ends with a second verdict: what would have become of the laws if that program had never run. The exit status is then 1 if a law would still have been broken for certain, 2 if nobody can tell and 0 otherwise.

```sh
omni --check hour.omni \
  -l "cpu < 80" \
  -l "temp < 80 for 5s" \
  -l "rust-analyzer < 50" \
  --without rustc
```

```text
⋮
without rustc and everything below it

  1  unclear    cpu < 80
     broken at 0 to 2 of 3600 samples instead of 678
  2  unclear    temp < 80 for 5s
     broken at 0 to 313 of 3600 samples instead of 313
  3  BROKEN     rust-analyzer < 50
     broken at 648 to 656 of 3600 samples instead of 656

1 of 3 laws broken without rustc, 2 unclear
```

The compiler is behind nearly every breach of the first law. At two samples the machine was full, so others might have taken its place. The editor's own indexer breaks the third law whether anything is built or not.

<a name="watch-several"></a>**Watch several machines at once.** Each `-m` is one more machine, by the name ssh knows it by; a dot is this one. omni has to be installed on the others, too, but nothing runs there before you look and nothing is left when you stop ([Several machines](#several-machines)).

```sh
omni -m web1 -m db=me@10.0.0.7 -m .
```

Without a second machine at hand, four fictional ones will do. The number is a seed, and what follows the plus is by how many seconds its story runs late. The law says that a busy web server is followed by a busy database:

```sh
omni -m web=demo:1 -m api=demo:4+3 \
  -m db=demo:2+7 -m ci=demo:9+40 \
  -l "cpu@web > 60 -> cpu@db > 60 within 15s"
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
# 286711 bytes (80 B/frame)
omni --inspect hour.omni
```

</details>

**Summarise a recording without a terminal.** One pass over the file gives streaming quantiles, the event journal and the file's integrity. This is the summary of the synthetic hour that [Make your own synthetic recording](#make-your-own-synthetic-recording) creates (⋮ marks
nine event lines left out, and what follows them: the most surprising moments and the chapters):

```sh
omni --inspect hour.omni
```

```text
hour.omni
  host       omni-demo · Linux 6.12 (synthetic) · Synthetic Workstation 12-Core @ 4.6 GHz ×12
  frames     3600 over 59m 59s (peak 46 processes)
  size       280.0 KiB (79 B per frame, format 2)
  integrity  clean

  metric             mean          p50          p95          p99          max
  cpu               30.1%        11.3%        93.2%        94.0%        96.6%
  memory            49.6%        46.5%        68.7%        70.7%        72.3%
  net ↓         3.2 MiB/s   20.1 KiB/s   30.1 MiB/s   54.4 MiB/s   67.9 MiB/s
  net ↑       262.2 KiB/s    7.2 KiB/s    1.6 MiB/s    2.1 MiB/s    2.2 MiB/s
  temp             52.6°C       45.1°C       79.0°C       80.3°C       80.8°C

  quantiles: P² streaming estimates · moments: Welford · constant memory

  busiest minute +54m 00s  cpu 36.9% on average

  101 anomalies (64 warnings or worse)
    +57s      Download burst 11.8 MiB/s              628× baseline of 19.2 KiB/s
    +1m 46s   CPU surge 92% (+4.0σ)                  rustc ×12 · 85% of the rise · baseline 18%
    +2m 34s   Download burst 12.6 MiB/s              675× baseline of 19.1 KiB/s
    ⋮
    … and 89 more
```

<sub>The "constant memory" on the `quantiles:` line refers to the statistics; for the file, see [Known limits](#limit-whole-file).</sub>

**Ask how good the forecasts would have been.** This replays every forecast omni would have made on a recording and scores it beside five simpler methods; a lower score is better. The rows for CPU on the same synthetic hour, all horizons together:

```sh
omni --backtest hour.omni
```

```text
                             held  score
  cpu
    omni                    91.2%   14.6
    usual range, guarded    90.3%   85.7
    usual change, guarded   90.5%   94.8
    usual range             88.5%   85.3
    usual change            89.3%   95.3
    smoothed ±1.645σ        82.4%  171.3
    missed 19271 bands in all; the proof allows 24060 on any data
```

<sub>The hour repeats a storm every 75&nbsp;s, which suits omni; [How good are the forecasts?](#how-good-are-the-forecasts) has the harder loads.</sub>

**Start where you want to look.**

```sh
# 42 samples past now
omni --demo --ahead 42 \
  --frames 442 \
  --export-svg ahead.svg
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

_Underneath, every thread feeds one pure reducer, so live, recorded and replayed sessions take the same path to the screen._

In these diagrams blue is `omni-tui`, teal `omni-collect` and purple `omni-core` with the three crates that stand on it, `omni-maths`, `omni-lumen` and `omni-oracle`. A cyan outline on black is input or output, red an error, and a dashed outline something an outside crate provides.

<details>
<summary><b>How to read the arrows and the slate boxes</b></summary>

<br>

- Plain slate is a step, decision or value the diagram does not colour by crate.
- Between crate boxes a solid arrow means _depends on_; inside a box it means _hands work or data to_.
- A dotted arrow is a dependency on an outside crate. In class and sequence diagrams, dotted keeps its UML meaning: _implements_, or a reply.
- Class, state, sequence and ER diagrams draw every type in slate; a line under each diagram without crate subgraphs names its crates.
- Diagrams that reuse these hues for their own categories say so there.

</details>

The six crates, what each holds and what it depends on:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: Crates and their dependencies
    accDescr: omni-tui (cli, runtime, terminal, signals, app, ui, headless) depends on all others. omni-collect (Source trait, Sampler, recording, signal) depends on omni-core, omni-lumen (land, sky, light, planets, character cells) and omni-oracle (hidden clocks) on omni-maths and omni-core, and omni-maths (elementary functions, distributions, vectors) on omni-core. omni-core (codec, math, rng, fmt, ring, window, stats, quantile, anomaly, analog, forecast, fuzzy, braille) has no dependencies. External crates: omni-tui uses ratatui (and crossterm through it), clap, anyhow and, on Unix, signal-hook. omni-collect uses sysinfo. Both use crossbeam-channel.
    subgraph tui["omni-tui · the binary"]
        direction LR
        cli["cli<br/>clap flags"] --> rt["runtime<br/>select! loop"]
        rt --> app["app<br/>Model · Msg · Effect"]
        rt --> term["terminal<br/>raw mode · RAII guard"]
        sgs["signals<br/>SIGTERM · SIGHUP"] --> rt
        app --> ui["ui<br/>view · widgets · themes"]
        hl["headless<br/>SVG export · inspect<br/>backtest"] --> app
    end
    subgraph collect["omni-collect · the world as snapshots"]
        direction LR
        src["Source trait<br/>live · synthetic · replay"] --> smp["Sampler<br/>own thread"]
        smp --> rec["recording<br/>.omni codec"]
        sig["signal<br/>PID-safe kill"]
    end
    subgraph core["omni-core · no_std, zero dependencies"]
        direction LR
        alg["ring · window · stats · quantile<br/>anomaly · analog · forecast<br/>fuzzy · braille"]
        low["codec · math · rng · fmt"]
    end
    subgraph lumen["omni-lumen · no_std, light for terminals"]
        direction LR
        land["land · sky · horizons<br/>rays · camera · orrery"] --> cel["cells<br/>pixels to characters"]
    end
    oracle["omni-oracle · no_std<br/>what comes back, and when next"]
    maths["omni-maths · no_std<br/>functions, distributions, vectors"]
    tui --> collect --> core
    tui --> lumen --> maths --> core
    tui --> oracle --> maths
    tui --> core
    rat["ratatui · crossterm"]:::ext
    cl["clap · anyhow<br/>signal-hook on Unix"]:::ext
    sys["sysinfo"]:::ext
    cb["crossbeam-channel"]:::ext
    tui -.-> rat
    tui -.-> cl
    collect -.-> sys
    tui -.-> cb
    collect -.-> cb
    class cli,rt,term,sgs,app,ui,hl tui
    class src,smp,rec,sig collect
    class alg,low,land,cel,maths,oracle core
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

- **[`omni-core`](crates/omni-core/src/lib.rs).** It holds the algorithms, in a `no_std` crate with `alloc` and no dependencies: streaming statistics with bounded memory, forecasts, rings, windows, the codec, fuzzy matching, Braille and random numbers. CI also compiles it for a microcontroller (`thumbv7em-none-eabihf`).
- **[`omni-maths`](crates/omni-maths/src/lib.rs), [`omni-lumen`](crates/omni-lumen/src/lib.rs) and [`omni-oracle`](crates/omni-oracle/src/lib.rs).** All three are `no_std` as well and depend on omni's own crates only. The first has sines, exponentials and vectors that give the same bits on every machine; the second turns land and sky into light, and light into characters ([The past as land](#the-past-as-land)); the third listens for clocks ([The hidden clocks](#the-hidden-clocks)).
- **[`omni-collect`](crates/omni-collect/src/lib.rs).** It turns the machine into `Snapshot`s. Three sources implement one trait; the `Sampler` runs one on its own thread, tees snapshots into an optional recorder and hands them to the main thread.
- **[`omni-tui`](crates/omni-tui/src/lib.rs).** It follows The Elm Architecture: `Model::update(Msg) -> Option<Effect>` is the only place state changes, and `view` only reads the model. The same view draws to the terminal, to a test buffer and to the SVGs on this page.

<details>
<summary><b>What else each crate guarantees</b></summary>

<br>

- **`omni-core`.** The rest of the crate (formatting and maths included) is pure functions or caller-sized buffers. A ring's capacity is fixed once, and a canvas is resized for each chart on every draw, reusing its allocation. Each part can be property-tested alone and benchmarked. Running it on a microcontroller would need a global allocator.
- **`omni-collect`.** The `Sampler` paces its source from each sample's start.
- **`omni-tui`.** The full signature is `view(frame, model, theme, depth, state)`. It writes nothing but presentation state: the hit map, the scroll offset and scratch space.

</details>

### Threads and channels

The input and events channels are bounded (the capacity is in each box), so input and snapshots cannot queue
without bound. Only `SetInterval` and the `Shutdown` sent when the sampler is dropped use the
unbounded control channel. The four threads (three on Windows, which has no such signals) and the channels between them; a job of [`--lull`](#lulls) brings one more, which looks after it:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: Threads and channels
    accDescr: Four threads. omni-input reads crossterm events into the input channel, bounded at 128. On Unix, omni-signals passes SIGTERM, SIGHUP and SIGINT on through a channel bounded at 1. The main thread selects on both channels, a 500 ms ticker and the sampler, calls Model::update and draws to the terminal. omni-sampler runs the sampler loop over a Source and a RecordingWriter that writes file.omni. Snapshots reach the main thread on the events channel, bounded at 2, and control messages (SetInterval, Shutdown) go back on the control channel.
    os(["operating system"]):::io --> source
    source["omni-sampler thread<br/>Source: live · synthetic · replay"] --> samp["omni-sampler thread<br/>Sampler loop"]
    samp --> writer["omni-sampler thread<br/>RecordingWriter"] --> file[("file.omni")]:::io
    kb(["keyboard · mouse · resize"]):::io --> inp["omni-input thread<br/>crossterm event::read"]
    kill(["SIGTERM · SIGHUP · SIGINT"]):::io --> sgt["omni-signals thread<br/>Unix only"] --> c4[["signals channel<br/>bounded, 1"]]:::ext
    samp --> c2[["events channel<br/>bounded, 2"]]:::ext
    inp --> c1[["input channel<br/>bounded, 128"]]:::ext
    c2 --> loop["main thread<br/>runtime::run, select!"]
    c1 --> loop
    c4 --> loop
    tick[["ticker channel<br/>crossbeam tick · 500 ms"]]:::ext --> loop
    loop --> model["main thread<br/>Model::update"] --> draw["main thread<br/>terminal.draw"]
    draw --> tty(["terminal"]):::io
    loop --> c3[["control channel<br/>unbounded · SetInterval · Shutdown"]]:::ext
    c3 --> samp
    class inp,sgt,loop,model,draw tui
    class samp,source,writer collect
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Teal is `omni-collect` (the sampler loop, the source and the recording writer); blue is `omni-tui` (the input and signal threads, the select loop, the model and drawing).</sub>

With [several machines](#several-machines) the sampler's place is taken by one thread that begins the rounds and, for each machine, one that waits for its answers; one over ssh has three more, which write questions, read answers and listen to what ssh complains about.

### The life of one sample

From the operating system to a pixel, one snapshot crosses two threads and is folded into every
statistic once. The path of that snapshot, step by step:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","actorBkg":"#252C4A","actorBorder":"#8088A6","actorTextColor":"#FFFFFF","actorLineColor":"#8088A6","signalColor":"#8088A6","signalTextColor":"#1C2333","labelBoxBkgColor":"#4B5580","labelBoxBorderColor":"#8088A6","labelTextColor":"#FFFFFF","loopTextColor":"#1C2333","noteBkgColor":"#252C4A","noteTextColor":"#FFFFFF","noteBorderColor":"#8088A6","activationBkgColor":"#0E7490","activationBorderColor":"#5EE7FF","sequenceNumberColor":"#0B0D17","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"sequence":{"wrap":true,"messageFontSize":14,"noteFontSize":14,"actorFontSize":14,"width":140,"actorMargin":40,"messageMargin":40},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.messageText,.loopText,.loopText tspan,.sectionTitle,.sectionTitle tspan{stroke:#FBFAF7 !important;stroke-width:9px !important;paint-order:stroke !important;stroke-linejoin:round !important}rect.rect{stroke:#D5D9E6;rx:12px}@media (prefers-color-scheme:dark){.messageText,.loopText,.loopText tspan,.sectionTitle,.sectionTitle tspan{fill:#FFFFFF !important;stroke:#0F121F !important}rect.rect{fill:#0F121F !important;stroke:#2E3550}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
sequenceDiagram
    accTitle: The life of one sample
    accDescr: The sampler waits for its deadline, takes an already quantised Snapshot from the Source, writes a delta frame with a CRC when recording and sends the snapshot to the main thread. The runtime calls update, which pushes the history, runs the detectors and, when the view is live, rebuilds the process rows. The runtime then handles whatever is already waiting, draws once and feeds the frame time back to the P² estimators.
    participant Src as Source
    participant S as Sampler thread
    participant R as Runtime, main thread
    participant M as Model
    participant V as view
    rect rgb(251, 250, 247)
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
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","classText":"#FFFFFF","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"class":{"hideEmptyMembersBox":true},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace","themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}"}}%%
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

The reducer's state is a handful of `omni-core` structures composed together. What it costs is set by
`--history` and the number of processes; with uptime it grows only as the logarithm does ([Deep time](#deep-time)). The types the model owns:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","classText":"#FFFFFF","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"class":{"hideEmptyMembersBox":true},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace","themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}"}}%%
classDiagram
    accTitle: What the model owns
    accDescr: Model owns History, Outlook, ProcessView, EventLog and Perf. Outlook holds a forecaster each for CPU and memory and a ring of the forecasts issued at each sample. History owns a ring of snapshots, a pyramid of the busiest ones and a Series per metric, each with a ring of values, a pyramid of their extremes and means, a sliding-window peak, lifetime Welford statistics, a P² p95 and an EWMA. EventLog holds a ring of 256 events, spike detectors for CPU, download, temperature and each core, the memory alarm, every program's usual CPU and a ring of the last 4,096 CPU-surge marks for the chart.
    direction LR
    class Model {
        mode: Normal, Search, Confirm, Help
        cursor: Option~u64~
        interval, theme, flash, finished
        +update(Msg) Option~Effect~
    }
    class History {
        snapshots: Ring~Arc Snapshot~
        moments: Pyramid of the busiest
        cpu, mem, swap, rx, tx, temp, collect: Series
        cores: Ring per core
        traces: 90 samples per process
        +push(snapshot)
    }
    class Series {
        values: Ring~f32~
        deep: Pyramid~Extent~
        window_peak: SlidingMax
        lifetime: Welford
        p95: P2Quantile
        smooth: Ewma span 8
        +push(value)
    }
    class Outlook {
        cpu, mem: Forecaster
        issued: Ring~Issued~
        +push(history)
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
        suspects: usual CPU per program
        cpu_marks: Ring~u64~ of 4096
        +observe(seq, snapshot)
    }
    class Perf {
        p50, p99: P2Quantile
    }
    Model *-- History
    Model *-- Outlook
    Model *-- ProcessView
    Model *-- EventLog
    Model *-- Perf
    History *-- Series
```

<sub>All these types are `omni-tui`'s; the rings, windows and estimators inside them come from
`omni-core`. `Model` owns `History`, `Outlook`, `ProcessView`, `EventLog` and `Perf`; `History` owns a `Series` per metric,
each with a ring of values, a pyramid of their extremes and means, a sliding-window peak, lifetime Welford
statistics, a P² p95 and an EWMA.</sub>

Each retained snapshot keeps its whole process list. A `ProcessSample` is 56&nbsp;bytes on a 64-bit
target, and its name is an interned `Arc<str>` that every snapshot shares. The process lists
therefore take about history × processes × 56&nbsp;B: 25&nbsp;MiB at the default 600 samples on a Mac with
about 790 processes (the [Mac recording](docs/omni-format.md#where-the-bytes-of-version-1-went)), and 152&nbsp;MiB with
`--history 3600`. Older moments add to that: an eighth of the history at every doubling of the time, of which
half are new, so at the default about 270 more snapshots after a day at 1&nbsp;Hz.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Deep dives

_Thirty-two mechanisms behind omni, each opening with its key idea, its source, its tests and one figure, here or in its document._

- [**The event loop**](#the-event-loop): one select!, one draw per batch
- [**The sampler thread**](#the-sampler-thread): deadlines, backpressure, shutdown
- [**Quantised at the source**](#quantised-at-the-source): why replay equals live
- [**Time travel**](#time-travel): a cursor that survives eviction
- [**Deep time**](#deep-time): the whole past, in logarithmic memory
- [**The past as land**](#the-past-as-land): ray tracing in character cells, folded at the rhythm of the machine
- [**The hidden clocks**](#the-hidden-clocks): what comes back, by what kind of clock, and when next
- [**The forecast**](#the-forecast): bands with a proved miss limit
- [**Two recordings, lined up**](#two-recordings-lined-up): dynamic time warping in linear memory
- [**Laws over time**](#laws-over-time): temporal logic, judged on a stream
- [**The smallest story**](#the-smallest-story): the shortest proof of a broken law, and a law worked backwards
- [**Experiments**](#experiments): cause, not coincidence, by coins and pauses
- [**Without a program**](#without-a-program): the same past minus one, with bounds instead of guesses
- [**Lulls**](#lulls): when to run what can wait, by dynamic programming, with a deadline that is kept
- [**Rings and sliding windows**](#rings-and-sliding-windows): sequence numbers, monotonic deque
- [**Moments without storage**](#moments-without-storage): Welford, Chan, West, EWMA
- [**Quantiles without samples**](#quantiles-without-samples): P² with five markers
- [**Anomaly detection**](#anomaly-detection): scored before learning, so a spike cannot hide
- [**Surprise**](#surprise): bits nobody expected, from the model that writes recordings
- [**Chapters**](#chapters): the best division of the past, and which cuts are certain
- [**Unwritten laws**](#unwritten-laws): what the machine keeps to, found, tested and written down
- [**The atlas**](#the-atlas): programs that move together, as a land with contour lines
- [**Several machines**](#several-machines): whose turn came first, and when nobody can know
- [**Fuzzy search**](#fuzzy-search): fzy's optimal alignment
- [**Braille charts**](#braille-charts): 4× the vertical resolution
- [**Colour: OKLab gradients and 256-colour fallback**](#colour-oklab-gradients-and-256-colour-fallback): mixed in a perceptual space, matched by redmean
- [**Rendering and SVG export**](#rendering-and-svg-export): one buffer, three destinations
- [**Signals that guard against PID reuse**](#signals-that-guard-against-pid-reuse): identity is (PID, start time)
- [**The process table and tree**](#the-process-table-and-tree): 24-byte rows, packed tree guides
- [**`--inspect`: a recording in one pass**](#--inspect-a-recording-in-one-pass): the replay reader, printing plain text
- [**The synthetic workstation**](#the-synthetic-workstation): PCG32, fractal noise, compile storms
- [**A correctly rounded square root without std**](#a-correctly-rounded-square-root-without-std): Newton plus an exact u128 test

The fold under each, or the document it names, gives the reason, the principle (with the formula, where there is one), the cost and the tests. These documents hold the long versions:

- [`streams.md`](docs/streams.md): the sampler, the synthetic workstation, rings, moments, quantiles and the square root
- [`screen.md`](docs/screen.md): the event loop, rendering, Braille, colour and fuzzy search
- [`safety.md`](docs/safety.md): signals and damaged files
- [`habits.md`](docs/habits.md): anomalies, chapters, the atlas and lulls
- [`laws.md`](docs/laws.md): laws over time and unwritten ones
- [`cause.md`](docs/cause.md): experiments, and the past without a program
- [`fleet.md`](docs/fleet.md): several machines
- [`forecast.md`](docs/forecast.md) and [`overlook.md`](docs/overlook.md): how the forecasts were tested, and how the past becomes land
- [`beats.md`](docs/beats.md): how a clock is heard, and how that was tested

Measured costs are in [Performance](#-performance), and the recording format has its own section, [The `.omni` session format](#-the-omni-session-format).

### The event loop

_The main thread blocks in one `select!` over four channels, drains everything already waiting and draws once per batch._

**Source.** [`runtime.rs`](crates/omni-tui/src/runtime.rs)<br>
**Tests.** [`runtime.rs`](crates/omni-tui/src/runtime.rs) · [`signals.rs`](crates/omni-tui/src/signals.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)

A monitor must keep up with a fast replay or a flood of mouse events, and react to a keystroke within one frame without ever spinning. So the main thread applies everything that already waits, up to 256 messages, to the reducer and then draws **once**; a tick that changes nothing does not redraw. The terminal is restored on the way out, after a panic and, on macOS and Linux, after SIGTERM, SIGHUP or SIGINT. The loop around the batch has no test of its own ([Known limits](#known-limits)).

[`screen.md`](docs/screen.md#the-event-loop) draws one wake-up, from the wait to the draw, and has the structure, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The sampler thread

_One thread paces each sample from the moment the last one was due, and every place it waits also listens for `Shutdown`._

**Source.** [`sampler.rs`](crates/omni-collect/src/sampler.rs) · [`live.rs`](crates/omni-collect/src/live.rs)<br>
**Tests.** [`sampler.rs`](crates/omni-collect/src/sampler.rs)

The refresh of every process, disk and sensor is the slowest thing omni does, and it must never block a keystroke, queue without bound or ignore a request to stop. The next sample is due one interval after this one was due, so neither collection time nor the wake-up latency of a sleep accumulates as drift; after a stall nobody hurries to catch up. If the UI stalls, the sampler blocks rather than buffers: memory stays bounded, but sampling and recording pause with the UI.

[`streams.md`](docs/streams.md#the-sampler-thread) draws the sampler's states and says what a live sample refreshes and how often, what the thread costs and what its tests hold.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Quantised at the source

_Every source rounds its readings to a fixed resolution before it builds the snapshot, so live mode, the recording and the replay work from the same numbers._

**Source.** [`model.rs`](crates/omni-collect/src/model.rs)<br>
**Tests.** [`model.rs`](crates/omni-collect/src/model.rs) · [`recording.rs`](crates/omni-collect/src/recording.rs) · [`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs)

Where the rounding happens and where the rounded values go:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Teal is `omni-collect` (quantisation, `Snapshot`, the encoder and the reader); blue is `omni-tui` (`Model::update`, live and replayed).</sub>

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
fields round-trip at any size, and every decoded percentage, load average or temperature is therefore bit for bit the one live mode saw. A reading that rounds to −0.0 becomes +0.0 at the source, so there is only one nothing. Where an `f32` has no room for hundredths any more, from 131,072 on, version&nbsp;2 gives back the nearest `f32` there is, which is the one that was written.

**Cost.** One multiply, round and divide per value at collection time; detail finer than that
resolution is lost for good.

**Tests.** `readings_are_kept_as_finely_as_promised` checks the resolutions and that nothing has no sign, `quantisation_is_idempotent` rounds each value twice; `roundtrip_is_bit_exact`, the
`arbitrary_sessions_roundtrip` property and, up to the 10⁷% clamp, `very_large_values_come_back_too` check that the decoded snapshots are equal; the
replay-equivalence test checks it end to end ([Quality and correctness](#-quality-and-correctness)).

**Limits.** Only in files of version&nbsp;1, which omni reads but no longer writes: from 65,536.02 to 83,886.02 (just above 2¹⁶ to just below 2²³/100), the two `f32` roundings, one when
the value is quantised and one when it is encoded, can together land $`100\,q`$ exactly on half an
integer. `round` breaks that tie away from zero, so the decoded value comes back one 0.01 step high
(65,536.02 becomes 65,536.03). A separate check of every whole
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
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: The time cursor
    accDescr: Live goes to Ahead, the forecast, with a step forward or a click past now, and Ahead goes back to Live by stepping back or with End, Esc or space. Live goes to Paused with space, a step back, Home, a chart click or the wheel scrolled back. Paused moves with the step keys, clicks and the wheel while samples keep arriving, and returns to Live with space, End or Esc, or by stepping to the newest sample, unless the source has finished.
    L(["Live"]) -->|"space, step back, Home,<br/>chart click, wheel back"| P(["Paused"])
    P -->|"step keys, click, wheel"| P
    L -->|"step forward,<br/>click past now"| A(["Ahead<br/>up to 60 samples"])
    A -->|"step back, space,<br/>End or Esc"| L
    P -->|"space, End or Esc,<br/>or stepping to the newest<br/>(not once the source<br/>has finished)"| L
    class L,P,A tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
```

<sub>Blue is `omni-tui`: the cursor is part of the model.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** The moment worth looking at is usually a few seconds old. By the time a spike catches your eye, a live-only monitor has already replaced the process list that explained it.

**Principle.** When the sample the cursor points at falls off
the end of the ring, the cursor moves to the moment that is kept in its place, the busiest one around it ([Deep time](#deep-time)). Pausing pins the cursor, not the screen: the
sampler, the recorder and the detectors keep running. The charts and the heatmap hold still, with the cursor
drawn as a highlighted column, and move only when a step would take the cursor off them. The forecast made at the newest sample they show fills in with what then
happens. Panel headings, gauges, the process table, the
inspector and the events show the snapshot at the cursor; events after it are drawn in a faded colour
(darker, in the light `paper` theme) and labelled `+`.

**Structure.** Input modes and the time cursor are independent: pausing does not change the mode, and searching
does not move the cursor ([Keyboard and mouse](#keyboard-and-mouse)). The input modes:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: Input modes
    accDescr: From Normal: slash opens Search, which Enter leaves keeping the filter and Esc leaves clearing it. Question mark or F1 opens Help, which any key closes (q also quits). x, Shift+X, Shift+K or Delete opens Confirm, only on a live source that is not paused, which confirming or cancelling closes.
    N(["Normal"]) <-->|"/ opens<br/>Enter keeps, Esc clears"| S(["Search"])
    N <-->|"? or F1 opens<br/>any key closes, q quits"| H(["Help"])
    N <-->|"x, Shift+X, Shift+K or Delete opens (live, not paused)<br/>y confirms, Esc cancels"| C(["Confirm"])
    class N,S,H,C tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
```

<sub>Blue is `omni-tui`: every mode lives in the model.</sub>

**Cost.** Finding the moment is O(1): [`Ring::get_seq`](crates/omni-core/src/ring.rs) turns a
sequence number into an offset with one subtraction, and the snapshot at the cursor is an `Arc` the
history already holds. What a seek really costs is one rebuild of the process rows for that snapshot
(score, sort and emit, as in [The process table and tree](#the-process-table-and-tree)).

**Tests.** `time_travel_pins_a_moment_while_data_keeps_flowing` and `evicted_cursor_is_clamped` in
[`app/mod.rs`](crates/omni-tui/src/app/mod.rs); the state machine asserts after every random step
that the cursor never dangles, including while paused mid-history as samples are evicted. It does not
check that a paused cursor stays put, so one that slid with each eviction would still pass. No test
checks that the detectors keep running while paused (skipping them passes). A seek that keeps the old
process rows passes the local suite and fails only in CI's 2,000 sessions, because short sessions seldom reach sample 28, where the synthetic process list first changes.

**Limits.** Every single sample can be visited only as far back as the ring reaches: 600 samples by default, ten minutes at 1&nbsp;Hz, and up to 100,000 with `--history`. Each process's trend line keeps its last 90 samples. Signals are refused while paused, because a process on a past screen may be gone.

The row of figures under the CPU chart does not follow the cursor, and says what each one covers. The peak is that of the last samples kept one by one ("last 600") or, zoomed out, of the chart ("here"). Avg, σ and p95 cover everything since omni started, evicted samples included: a P² p95 needs a fixed state and constant time per sample, where an exact p95 of the retained window would sort it on every frame. Ewma is the newest smoothed value.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Deep time

_omni never forgets a moment altogether: what leaves the ring is remembered in pairs, fours, eights and so on, each level reaching twice as far back as the one before._

**Source.** [`pyramid.rs`](crates/omni-core/src/pyramid.rs) · [`history.rs`](crates/omni-tui/src/app/history.rs)<br>
**Tests.** the same two files · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)

What is kept after 13 samples, if every level keeps two buckets:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: A pyramid after 13 samples
    accDescr: Four levels of buckets over samples 0 to 12. Pairs are kept for samples 8 to 11, and sample 12 waits for its partner. Fours are kept for samples 4 to 11, with sample 12 waiting. Of the eights, samples 0 to 7 are whole, and samples 8 to 11 are the first half of the next. The last level holds samples 0 to 7 as the first half of a sixteen. Sample 5 is asked for; pairs have forgotten it, so the four of samples 4 to 7 answers.
    subgraph l1["pairs"]
        direction LR
        a1["8–9"] --- a2["10–11"] --- a3["12 …"]
    end
    subgraph l2["fours"]
        direction LR
        b1["4–7"] --- b2["8–11"] --- b3["12 …"]
    end
    subgraph l3["eights"]
        direction LR
        c1["0–7"] --- c2["8–12 …"]
    end
    subgraph l4["sixteens"]
        direction LR
        d1["0–12 …"]
    end
    q(["sample 5?"]):::io --> l1
    l1 -->|"forgotten here,<br/>so one level up"| l2
    l2 ~~~ l3 ~~~ l4
    class a1,a2,a3,b2,b3,c1,c2,d1 core
    class b1 tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Purple boxes are buckets of `omni-core`'s pyramid; three dots mark one that is still filling. Blue is the bucket that answers the question in the dark box.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** Ten minutes are enough to ask what just happened, not what happened over lunch. Keeping every sample of a day would take gigabytes on a busy machine, and thinning them out would lose what one looks for: the spike that lasted a second.

**Principle.** A bucket is completed by its second half and then handed up as the first or second half of a larger one, like the carry of a binary counter. Half of all samples end there, a quarter go one level further, so a push costs two steps on average. A bucket keeps the smallest and the largest value and the mean; nothing in between can hide a spike. Buckets begin at multiples of their size, so a dot once drawn does not change as time moves on.

The same structure holds other things, since a bucket only has to know how to merge with its neighbour: of the cores the mean load, of a law its gravest verdict, and of the snapshots the busiest one, whole. That is why the past can still be entered. A click on a dot leads to its busiest moment, with every process of that time.

**Structure.** The chart draws a dot's peak as its line and fills the body up to the mean, with sparser dots between the two. All charts, the heatmap, the lanes of laws and the forecast share the scale, and <kbd>←</kbd> and <kbd>→</kbd> step from dot to dot. The row under the CPU chart says how many samples a dot stands for. Back where single samples are forgotten, the charts change to the finest scale that is still known, and say so.

**Cost.** A push takes 8&nbsp;ns and finding a bucket 15&nbsp;ns. A frame of 120&nbsp;×&nbsp;36 cells takes 0.33&nbsp;ms with four hours of history at 32 samples a dot, against 0.23&nbsp;ms for the last minutes. A year at 1&nbsp;Hz takes 25 levels. Each keeps 512 buckets, enough for a chart 256 columns wide, and a snapshot for every eighth sample of `--history`. The demo's peak footprint was 8.4&nbsp;MB after 600 samples and 10.6&nbsp;MB after 86,400, a day's worth.

**Tests.** Property tests check every bucket of every level against the samples it covers, and that whatever is asked for, the smallest kept bucket around it answers. In the model, another walks through the whole past at any scale: every kept moment is reached, none twice, and a dot's peak is the moment it leads to.

**Limits.** Of older times only the moments that were busiest for the CPU are kept whole. The charts know more dots than there are such moments, so a click far back can land a few dots away; the footer then says so ([Known limits](#limit-deep-time)).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The past as land

_Fold the past at its own rhythm and put it in the light, and a habit is no longer a pattern to be looked for: it is a mountain range._

**Source.** [`omni-lumen`](crates/omni-lumen/src/lib.rs) · [`omni-maths`](crates/omni-maths/src/lib.rs) · [`app/overlook.rs`](crates/omni-tui/src/app/overlook.rs) · [`ui/overlook.rs`](crates/omni-tui/src/ui/overlook.rs)<br>
**Tests.** the same files · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

The same forty minutes twice. On the left every row is 75&nbsp;seconds long, which is how often this machine builds, so that each build stands behind the one before. On the right a row is eight seconds longer, and the range falls apart:

<table>
<tr>
<td width="50%"><img src="docs/media/screens/overlook-rhythm.svg" alt="Land from rows of 75 seconds in the ember theme: the builds form one straight ridge from front to back, and the label says that neighbouring rows are 96 per cent alike."></td>
<td width="50%"><img src="docs/media/screens/overlook-aslant.svg" alt="The same past in rows of 83 seconds: every build stands eight seconds further left than the one before, so the ridge runs aslant in several pieces, and neighbouring rows are 47 per cent alike."></td>
</tr>
</table>

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: From samples to characters
    accDescr: The history is folded at the rhythm of a reading into heights, the heights become a smooth surface with a pyramid of maxima and horizons, the hour of the theme becomes a sky, and rays from the eye find the light of every pixel. Each cell takes the character and the two colours that come closest, and a click goes the same way back to a sample.
    his["history<br/>sums over powers of two"] --> fol["fold<br/>at the rhythm of the reading"]
    fol --> sur["surface<br/>and its pyramid of maxima"]
    sur --> hor["horizons<br/>what each place sees of the sky"]
    sky["sky<br/>air, haze, ozone, sun, moon"] --> hor
    hor --> ray["one ray for every pixel"]
    eye["eye<br/>a damped spring"] --> ray
    ray --> cel["cells<br/>the closest of 128 patterns"]
    cel --> scr(["the terminal"]):::io
    scr -.->|"a click"| fol
    class his,fol,eye tui
    class sur,hor,sky,ray,cel core
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Violet is `omni-lumen`, blue `omni-tui`; the outlined box is what you see.</sub>

Laws and the forecast are part of it. On the left the sea stands at the number of a law about memory, and what broke it glows. On the right somebody has stepped beyond the present, into what is only expected:

<table>
<tr>
<td width="50%"><img src="docs/media/screens/overlook-sea.svg" alt="Forty minutes of memory as land in the ember theme, with the sea at 47 per cent, the number of law 1. Two islands of glowing rock stand out of the water, most of them in three ridges from front to back; the drowned land shimmers through. The label says: broken 32 times, 41.9 per cent of the time, 2 islands."></td>
<td width="50%"><img src="docs/media/screens/overlook-ahead.svg" alt="CPU as land at dusk, with one more row in front of the newest one: dark glass with bright lines, low at first and as high as a build at its left end. A mark on it is labelled: in 25 seconds, 10 per cent expected, 8 to 13."></td>
</tr>
</table>

<kbd>o</kbd> opens and closes it, <kbd>&lt;</kbd> <kbd>&gt;</kbd> or a drag turn the land, <kbd>PgUp</kbd> <kbd>PgDn</kbd> raise and lower the eye, <kbd>.</kbd> and <kbd>,</kbd> make the rows longer and shorter, <kbd>0</kbd> goes back to one turn of the rhythm, and <kbd>c</kbd> <kbd>m</kbd> <kbd>n</kbd> choose CPU, memory or network. <kbd>s</kbd> raises the sea to the number of the next law and at last lets it fall again, <kbd>:</kbd> writes a law while the sea follows, and <kbd>→</kbd> walks past the present. A summit bears the name of the program that made it and its time. Click on it, press <kbd>o</kbd>, and the panels show that moment.

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** A chart of forty minutes is one line, and to see that something returns every 75&nbsp;seconds one has to measure it with a finger. Folded, it can be seen from across the room, and so can the one time it did not come.

**The fold.** The rhythm of CPU, memory and network is looked for separately, as the lag after which the latest samples (all that are kept, at most 1,200) come closest to repeating. The label says how alike neighbouring rows are, as a correlation.

**The land.** Between the samples lies a surface of bicubic patches whose slopes are limited,[^minmod] so that a peak is exactly where it was measured and exactly as high. Along a ray each patch is a polynomial of degree six, and Descartes' rule of signs finds its first zero; a pyramid of maxima[^maxmip] lets the ray pass over all that it cannot touch.

**The light.** Only the ground has a colour of its own. The sky is sunlight scattered by air and haze and thinned out by ozone,[^nishita] each theme is an hour of the day, each place is lit by as much of the sky as its horizons[^horizons] leave open, and the water mirrors by Fresnel's formula.

**The sea.** It stands where a law puts it, and is clear enough to see what it has drowned: light bends by Snell's law on its way in and loses its red first on its way through. The label counts the islands. How often a law was broken is one number; whether it was always at the same time of the rhythm, which makes one long island, or now and then, which makes many small ones, is a question to a map.

**What is to come.** Beyond the present the forecast lies as glass, and its lines are the brighter the narrower the range is that it promises. Beside it stands what happened at the same time of the last turn.

**The characters.** A cell shows two colours in one of 128 patterns. If `S` is the sum of the `k` subpixels of one group, less the mean of all `n`, that pattern saves

```math
\frac{n}{k\,(n-k)}\;\lVert S \rVert^2
```

of the squared error in OKLab, so all patterns are compared by their sums alone, and none is left out. With 256 colours the best pair of them is found, and without any colour the land becomes an engraving of lines, or is shaded with letters.

**Cost.** Nothing while it is closed. A cell is fitted 15 times quicker than by trying every pattern as defined, and a ray through 60 rows of 144 heights is 39 times quicker than a march in small steps. A picture that moves costs 78 to 167&nbsp;ms of processor time in truecolour, shared by all cores, and about a third more with the sea at a law.

**Tests.** The patterns are held against all 128 by definition, the rays against a dense march, the way into the water against the quickest one there is, the islands against another way to count them, what glows against the verdict on every sample, the horizons against every sample, the elementary functions against numbers of 320&nbsp;bits, and a click against the moment whose name is shown there.

[`overlook.md`](docs/overlook.md) has the whole of it: the surface, the sky, the search for colours, every measurement and how each claim was checked.

**Limits.** At most 48 rows of 144 heights ([Known limits](#limit-overlook)).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The hidden clocks

_A machine is full of clocks that nobody has written down, and omni hears them, says what kind they are, and when each will strike next._

**Source.** [`omni-oracle`](crates/omni-oracle/src/pulse.rs) · [`chance.rs`](crates/omni-maths/src/chance.rs) · [`app/beats.rs`](crates/omni-tui/src/app/beats.rs) · [`ui/beats.rs`](crates/omni-tui/src/ui/beats.rs) · [`orrery.rs`](crates/omni-lumen/src/orrery.rs)<br>
**Tests.** the same files · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

<kbd>b</kbd> shows them as planets. One turn is one period, and in front, where the ring is bright, the program is due. Whatever stands there side by side will strike together. A planet is as large as its work, and shines while it does it; the sun is the CPU as a whole.

Why does it come back at all? There are three answers, and they need different cures:

| Kind | What starts it | What a delay does |
|---|---|---|
| **a clock** | the time of day, as with cron | nothing |
| **a timer** | so long after it last began | is handed on: in a day the seconds add up |
| **a rest** | so long after it was done | is handed on, and so is a long run |

omni reads no crontab. It tells them apart by how their errors grow and by whether they begin on the minute, and this is a part of what `omni hear` says about an hour of the demo:

```text
  systemd  begins to work every 1m 00.0s by a clock
    58 beats, 54 of 56 as foretold; by chance less than 1 in 10^47
    a clock 99 %, a timer 1 %, a rest 0 %
    next 10:00:01, give or take 0.8s
```

<img src="docs/media/screens/beats-ahead.svg" alt="The same six rings in the ember theme, 45 seconds past now: the planets have moved on, nothing shines, and the list counts down to the next beats from there.">

<sub>The same machine 45&nbsp;seconds later, as omni expects it.</sub>

<kbd>↑</kbd> <kbd>↓</kbd> or a click ask about another one. <kbd>←</kbd> <kbd>→</kbd> run the planets back and up to 60 samples ahead. <kbd>Enter</kbd> writes a law that breaks when the clock stops, and <kbd>o</kbd> folds the past at its period, so that its beats stand one behind the other.

<details>
<summary><b>How it works</b></summary>

<br>

**What is listened to.** Every program that begins to work or is started, and the CPU and the network as a whole when they become busy: 17 signs of life in the demo.

**The filter.** A clock and a timer are the same equation with the error in another place. Kalman's filter[^kalman] learns period and phase from beat to beat, and Student's distribution, because the size of the errors is learned as well, foretells the next one. Many stories are followed at once, for nobody says which starts belong together, which beats were left out and which have nothing to do with it.

**The bet.** Each beat is foretold before it is looked at, and the foretelling bets against chance: against any process whatever that does not favour one length of a gap by more than a factor of three. By Ville's inequality[^ville] chance ever wins a factor of 1/α with a probability of at most α, however often one looks. Of all clocks that are told, at most one in a hundred is chance, on average,[^ebh] however many programs there are.

**The picture.** Rings, planets, their shadows on the dust and the light of the sun are found by formulas, not by a search. A ring thinner than a pixel is as bright as the part of the pixel that it covers. Without colours it is an engraving: rings are dots, planets have a dark side, and what shines has rays.

**Cost.** Nothing while it is closed. Open, a picture takes 10&nbsp;ms at 120 × 36 and 19&nbsp;ms at 200 × 60. The planets move on between two samples, seven or eight times a second, which is 16% and 28% of one core, and with `--still` 2% and 6%. To listen to all signs of life in an hour takes 56&nbsp;ms. All of this on a machine that was busy with other things.

**Tests.** An exact clock is told after eight to ten beats, and one that is up to a tenth of its period late after some 25. Chance, tried 4,000 times each with random calls and with gaps of 30 to 90&nbsp;s, never won even 20-fold. The usual way, to fold time at every possible length, needs more beats, takes nine times as long and hears a clock in all of 100 bursty programs, where omni heard one in none. The filter is held against a straight line by least squares, the distribution against closed forms, and the promised range against thousands of beats.

[`beats.md`](docs/beats.md) has the whole of it: the stories, the four tables of how well it hears, what every part of the picture means and how each claim was checked.

**Limits.** At least five beats, and at most the last 7,200 samples ([Known limits](#limit-beats)).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The forecast

_Every forecast band counts its own misses and widens after each one, so its error rate has a proved limit on any data, even data chosen to break it._

**Source.** [`forecast.rs`](crates/omni-core/src/forecast.rs) · [`analog.rs`](crates/omni-core/src/analog.rs) · [`outlook.rs`](crates/omni-tui/src/app/outlook.rs) · [`backtest.rs`](crates/omni-tui/src/backtest.rs)<br>
**Tests.** in the same four files · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

How one sample becomes sixty bands, and how the outcomes come back:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: The forecast
    accDescr: Each new CPU sample updates the search for twins, the past stretches most like the last 40 samples. Six experts (uniform, habit, inertia, twin values, twin changes, rhythm) each spread their belief over 100 bins of 1 per cent. A Bayesian mixture weighs them for each horizon. A guard decides how much belief the band may leave outside. The result is a 50 and a 90 per cent band for each of the next 60 samples. When a forecast sample arrives, it corrects the mixture's weights and the guard's balance.
    x["new sample"] --> tw["AnalogSearch<br/>twins of the last 40 samples"]
    x --> ex
    tw --> ex["six experts<br/>uniform · habit · inertia<br/>twin values · twin changes<br/>rhythm"]
    ex --> mix["mixture<br/>one set of weights per horizon"]
    mix --> band["bands for the<br/>next 60 samples"]
    g["guard<br/>balance of hits and misses"] --> band
    band --> scr["chart, warning,<br/>later the verdict"]
    band -.->|"what then happened"| mix
    band -.->|"hit +1, miss −9"| g
    class tw,ex,mix,g,band core
    class scr tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
```

<sub>Purple is `omni-core`, which holds the whole engine without the standard library; blue is `omni-tui`.</sub>

<a name="how-good-are-the-forecasts"></a>**How good are the forecasts?** omni kept its 90% promise on every recording tested. How narrow its bands are depends on the load:

| CPU load | omni | Usual<br>range | Seasonal |
|---|---:|---:|---:|
| Demo, a build every 75&nbsp;s | **15** | 86 | 16–17 |
| Demo, every 45 or 130&nbsp;s | **12–20** | 86 | 14–23 |
| Demo, every 65–75&nbsp;s | **56–62** | 86 | 89–96 |
| Demo, every 22–75&nbsp;s | 93–94 | **85–86** | 109–114 |
| A Mac at work, 2½ hours at 1&nbsp;Hz | **46.5** | 50.9 | 64.5 |
| The same Mac, 51 minutes at 4&nbsp;Hz | **47.7** | 51.9 | 63.4 |
| The same Mac, 1½ hours at 1&nbsp;Hz | **58.9** | 67.9 | 75.7 |

<sub>Interval score: width in points of CPU plus 20 times each miss, lower is better. Every method here has omni's guard.</sub>

The demo's strict clocks suit the rhythm expert; the Mac never showed it a period, so it gained nothing there. On the Mac the usual range scores 9–15% higher than omni, and the target set beforehand (25% below a plain smoothed band) was missed. Without the guard, the usual range and AR(5) come within 7% of omni there but hold only 79–86%. [`forecast.md`](docs/forecast.md) has every result and the commands.

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** A monitor with a memory holds the answer to a second question: when it last looked like this, what came next? A forecast drawn as one line would hide how unsure it is. A band shows it, but only if the 90% on its label is true.

**Principle.** A _twin_ is a past stretch of 40 samples whose CPU curve is close to the last 40. Its distance to the present is the sum of squared differences, updated in constant time per lag as both windows slide:

```math
D_k(t) = D_k(t-1) + (x_t - x_{t-k})^2 - (x_{t-40} - x_{t-40-k})^2
```

Samples are whole hundredths of a percent, so the sum is exact and never drifts. Up to 12 twins, each a local minimum of `$D_k$`, feed two of the six experts. The sixth, _rhythm_, looks for a period of 20 to 300 samples: the same sum of squares, over half the memory instead of 40 samples. If one lag is five times better than the average lag, the expert repeats the median of the last eight cycles, spread by how far that was off before. Otherwise it is silent. The mixture multiplies each expert's weight by the probability it gave to what happened, then shares 2% of all weight equally (the _fixed share_ of Herbster and Warmuth[^fixedshare]). An expert that was wrong for an hour can therefore return within a few lessons. An expert with nothing to say, such as the twins of a short history, sits the lesson out.[^sleeping]

The mixture can still be wrong, so the guard assumes nothing about it. Each horizon `$h$` has a balance that starts at 200. A hit adds 1, up to 1,800, and a miss takes 9. The band leaves out a share of belief proportional to the balance, and at zero or below it is the whole scale, which cannot be missed. Only the forecasts already on their way can miss then, at most `$h$` of them, so the balance always exceeds `$-9h$`. After `$n$` outcomes of which `$m$` missed, it is at most `$200 + n - 10m$`. Therefore, for every `$n$` and any data:

```math
m < \frac{n}{10} + 20 + 0.9\,h
```

This is adaptive conformal inference[^aci] with an integer balance and a delayed answer. The limit is about misses, not usefulness: a forecaster that always drew the whole scale would keep it too. That is why [the results](#how-good-are-the-forecasts) score width as well.[^winkler]

**Structure.** Three things on the screen come from it:

- **The chart.** Past now, dithered dots show the 90% band and denser ones the 50% band. A warning names the first sample whose median is 20 points or more away from now, and the level it settles at.
- **The verdict.** Every forecast is kept with its sample. When the view is paused, the forecast made then is drawn over what followed, with its misses in red and a count such as "kept 57 of 60".
- **The programs.** The panel lists the median CPU use of each program after the three closest twins. While that list has not clearly beaten "the same as now", omni shows the present list and says so.

**Cost.** One sample costs 0.5–0.8&nbsp;ms in the benchmark on a busy machine, against about 10&nbsp;µs for the reducer without it, and 1.5&nbsp;ms of CPU on a recording with about 900 processes. Of that, following the demo's period is a fifth; on the recording the search for a period is 1%. Drawing a frame takes 4% more instructions. The bands of 600 samples take about 1&nbsp;MiB. <kbd>f</kbd> or `--no-forecast` switches all of it off.

**Tests.** A property test checks the inequality on arbitrary series, and another test on an adversary that sees every band and then moves outside it. The distances are compared with brute force. Other tests check that a rhythm is foreseen and a shuffled one is not, that the period found is not one of its multiples, and that noise, steps and random gaps have none. A forecast depends only on the samples it remembers, so a replay repeats it.

**Limits.** [Known limits](#limit-forecast) has the list. The main ones: where nothing repeats, the plain usual range is 8–10% better, and only CPU and memory are forecast. The bound also counts from the start of a session, so after a long good run up to about 200 misses in a row are possible.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Two recordings, lined up

_Two runs of a job never keep the same time, so omni pairs their samples by what the CPU did and finds the cheapest of all pairings._

**Source.** [`align.rs`](crates/omni-core/src/align.rs) · [`reference.rs`](crates/omni-tui/src/app/reference.rs)<br>
**Tests.** the same two files · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

From two files to one screen:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: Comparing two recordings
    accDescr: The total CPU of the earlier and the replayed recording go into align, which pairs every sample of the replay with one of the earlier recording. With the time cursor, the pairs give the matching moment of the earlier run. From it come a reference line on the CPU and memory charts, the list of programs that differ, and the CPU time both have used so far.
    a(["before.omni"]):::io --> al["align<br/>cheapest pairing<br/>of the two CPU curves"]
    b(["after.omni"]):::io --> al
    al --> m["matching moment<br/>for every sample"]
    c["time cursor"] --> m
    m --> l["white line on the<br/>CPU and memory charts"]
    m --> d["programs that differ"]
    m --> w["CPU time so far"]
    class al core
    class m,c,l,d,w tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Purple is `omni-core`, blue `omni-tui`; dark boxes with a cyan outline are files.</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** "Is this build slower than yesterday's, and what is slower about it?" Two recordings hold the answer, but second 90 of one is not second 90 of the other.

**Principle.** A pair of samples costs the difference of their CPU, and each sample that one run lingers costs ten points more. The cheapest way to pair the two curves is dynamic time warping.[^dtw] Both start together. The pairing ends where either recording does, at the end with the lowest cost per sample, so a run that was stopped early is compared only as far as it went. Its textbook table would take 600&nbsp;MB for two recordings of 2½ hours. omni keeps two rows: it finds where the best way crosses the middle, then solves each half in turn.[^hirschberg] With the search for the end that is three times the work, and it still finds the best pairing, not merely a good one.

**What it is worth.** Three pairs of demo sessions, with up to 10 or 30 idle samples removed at random from each 75-sample cycle ("idle gone") so that each kept its own time, tested once after the method was fixed. "Cut short" means that one of the two stops at 40–70% of the other's length. Paired within two samples of the true moment, among the samples of a build:

| Idle gone | Lined up | Cut short | By clock |
|---|---:|---:|---:|
| 0–10 | **100.0%** | **100.0%** | 10–11% |
| 0–30 | **99.6%** | **99.3%** | 7–10% |

<sub>These sessions differ in their noise and their pauses, not in the order of their work. No pair of real recordings with a known answer was at hand.</sub>

**Structure.** The earlier run is a thin line of dots over the filled CPU and memory charts (white in the dark themes), and their titles give its value as "was". The `VERSUS` panel lists the programs whose CPU differs by a point or more, averaged over ten samples, `▲` for more and `▽` for less. Its last line compares the CPU time both runs have used up to this moment. <kbd>v</kbd> switches between that panel and the inspector. In the compact layout the line and the titles remain, and <kbd>v</kbd> lays the panel over the table.

**Cost.** It is paid once, before the screen opens: 0.4&nbsp;s to line up 8,659 with 12,299 samples on an Apple M4, 3.4&nbsp;s with reading both files. Longer pairs are lined up a few samples at a time, so the cost stays bounded.

**Tests.** A property test compares the cost of the pairing with the textbook table on random series. Another test delays a session by 17 samples and doubles the CPU of one program: every sample finds its own again, and only that program is listed. A third cuts one session at six pairs of lengths and finds every shared sample.

**Limits.** Only total CPU is matched, in order and from a common start, so work that moved to another place is not found ([Known limits](#limit-whole-file)).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Laws over time

_A law says what must hold and when; omni answers at every sample whether it did, by how much, and which reading decided it._

**Source.** [`law.rs`](crates/omni-core/src/law.rs) · [`laws.rs`](crates/omni-tui/src/app/laws.rs)<br>
**Tests.** the same two files · [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs) · [fuzz target](fuzz/fuzz_targets/law.rs)

From a line of text to a verdict per sample:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: How a law is judged
    accDescr: The text of a law is parsed into a formula, whose negations are moved into its comparisons. The formula becomes a chain of nodes with small memories. Every sample goes through it and gives verdicts that are certain, and a best and a worst case for those that still wait. They fill a lane under the CPU chart, the event journal and the report of --check.
    t(["cpu > 80 -> cpu < 50 within 1m"]):::io --> f["formula<br/>negations moved into<br/>the comparisons"]
    s["samples"] --> n["one small memory<br/>per time word"]
    f --> n
    n --> c["certain verdicts<br/>holds · by how much · why"]
    n --> o["open verdicts<br/>at best · at worst"]
    c --> l["lane under<br/>the CPU chart"]
    o --> l
    c --> e["events"]
    c --> r(["report and<br/>exit status"]):::io
    class f,n,c,o core
    class s,l,e tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Purple is `omni-core`, blue `omni-tui`; dark boxes with a cyan outline are text you write or read.</sub>

<a name="the-language"></a>**The language.** Values are compared, and time words stretch a comparison over time:

| Write | Meaning |
|---|---|
| `cpu` `core` `mem` `swap` `temp`<br>`load` `procs` `rx` `tx` | the machine: percentages (`core` is the busiest one), °C, the one-minute load, a count, bytes per second |
| `rustc` · `rustc.mem` · `rustc.count`<br>`"Google Chrome*"` | CPU, memory and number of every process of that name, or whose name begins like that |
| `… for 10s` · `… in last 10s` | throughout the last ten seconds · at some moment of them |
| `… within 10s` · `… for next 10s` | at some moment from now to ten seconds on · throughout them |
| `avg(cpu, 30s)` · `min(…)` · `max(…)` | one value for the last thirty seconds |
| `and` · `or` · `not` · `a -> b` | `a -> b`: whenever a, then b |

Units are `ms s m h`, `%` and `B KB MB GB TB KiB MiB GiB TiB`, the last nine also as `/s`. A time word belongs to the comparison before it; parentheses extend it, and the prompt shows how it read you.

omni does not only say whether a law held but by how much: the distance of the deciding reading from its limit. Nothing is guessed: a verdict about the next minute waits for that minute, unless its best and its worst case already agree. What was not measured breaks no law and proves none, and a law that was never tested is "untested", not "kept". Every law has a lane that shares the CPU chart's time axis: green where it held, amber where it had less than a tenth to spare, red where it was broken. Laws speak about what omni samples, so a spike between two samples is not seen ([Known limits](#limit-laws)).

[`laws.md`](docs/laws.md#laws-over-time) has the definition of that distance, the lane and the journal in full, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The smallest story

_Why a law was broken is shown by the shortest stretch that proves it, and what a law forbids by a story that is made up to break it._

**Source.** [`law/story.rs`](crates/omni-core/src/law/story.rs) · [`app/story.rs`](crates/omni-tui/src/app/story.rs) · [`ui/story.rs`](crates/omni-tui/src/ui/story.rs)<br>
**Tests.** the first two · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`cli.rs`](crates/omni-tui/tests/cli.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)

One judge has the last word on both ways, what was and what might be:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: Two ways to a story that breaks a law
    accDescr: A law goes two ways. With a recording, all stretches that could show a break are looked at, and the shortest is cut out; everything the law does not read is left out. Without one, the law is taken backwards, from being broken to what every reading would have to be at every sample, and values are chosen that fit. Both ways end at the same strict judge. What it finds broken is shown, or written to a recording. If the second way has no choice left that was not tried, nothing can break the law.
    l(["a law"]):::io --> x["every stretch that<br/>could show a break"]
    r(["a recording"]):::io --> x
    x --> s["the shortest one,<br/>without what the law<br/>does not read"]
    l --> b["the law backwards<br/>what every reading would<br/>have to be, sample by sample"]
    b --> v["values that fit"]
    b -- "no choice is left" --> n(["nothing can break it"]):::io
    s --> j["strict judge<br/>sees this and nothing else"]
    v --> j
    j -- "broken" --> o(["a picture, or a<br/>recording of its own"]):::io
    class x,b,v,j core
    class s tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Violet is `omni-core` and blue `omni-tui`; the outlined boxes are what goes in and what comes out.</sub>

There is a lane for every reading that matters, with the numbers of the law as dotted lines. The brackets below are the spans of time that the law speaks of, and the arrow is the moment at which it did not hold.

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** "Law 2 was broken 45 times" is an answer that raises a question. The usual next step is to scroll through an hour of charts, and if somebody else is to have a look, to send them the hour, with the name of every program that ran in it. And a law that was never broken may be a good one, or one that cannot be broken because it does not say what was meant.

**The shortest proof.** A stretch of samples is a proof if a judge who sees nothing else finds the law broken in it, whatever may have come later, and finds the same after seeing everything. The judge is strict: an average over 30 seconds counts for nothing until 30 seconds were seen. The longer a stretch, the more it shows, so for each beginning the first end that will do is found by halving. Most beginnings are never tried. To show that `cpu < 50 within 1m` was broken takes a minute, whatever the readings are, and such a least time follows from the law alone. A beginning that cannot do better than the best so far is skipped. If several are equally short, the one with the worst break is taken.

**What is left out.** What the law does not read is not in the file. A program that it names stays under that name; one that it matches with `my*` is called `my`, and nothing tells what it was called. Numbers that were not asked for are zero, and the host is called `excerpt`. The times are the real ones.

**The law backwards.** To make up a story, begin at the end: at this moment the law is broken. So `cpu > 80 for 10s` held and `cpu < 50 within 1m` did not. So for ten seconds cpu was above 80, and for a minute not below 50. Every step turns a demand into smaller ones, until what is left is a range for one reading at one sample. Where there is a choice, the way that takes less time goes first, and the next one if that leads to an empty range. When all ways of a law have failed, it cannot be broken, and that is what omni says. The values are round numbers well inside their ranges, and whatever comes out goes before the strict judge. A story that it does not find broken is not shown.

**How often it finds one.** Of 2,000 laws drawn at random, 1,925 got a story and 42 were found to be unbreakable. For the other 33 omni says that it found no example. For 2 of those, trying values at random did find one.

**Cost.** On a Mac M4, a story took 0.02–0.33&nbsp;ms in the three laws of the benchmark, and up to 8&nbsp;ms in laws chosen to be hard. The shortest stretch of 600 samples took 0.13&nbsp;ms. In a day of 86,400 samples it took 1.4–1.6&nbsp;s, reading the file included.

**Tests.** For random laws and pasts with silences in them, every stretch there is is judged one by one: none is shorter than the one found, and none of the same length is worse. When omni says that nothing can break a law, random readings do not break it either. An excerpt is written, read again and judged again; one sample less at either end, and nothing is shown any more. No name that the law does not mention is in its bytes.

**Limits.** That nothing can break a law holds for samples taken evenly, at the pace that is named ([Known limits](#limit-story)).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Experiments

_To find out what a program causes, omni takes it away for a moment, at moments that coins decide._

**Source.** [`trial.rs`](crates/omni-core/src/trial.rs) · [`experiment.rs`](crates/omni-tui/src/app/experiment.rs) · [`hold.rs`](crates/omni-collect/src/hold.rs)<br>
**Tests.** the same three files · [`tests/warden.rs`](crates/omni-tui/tests/warden.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

From ten coins to a sentence, and who sees to it that nobody stays stopped:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: How an experiment is made and judged
    accDescr: Ten coins decide in which half of each pair the program is paused. The main thread tells a second process, the warden, to pause it and to let it go. The means of the two halves of every pair give ten differences per program. All 1,024 ways in which the coins could have fallen are applied to them, which gives a probability and an interval for every program, and from those the verdict. If omni ends, the pipe closes and the warden lets go. If both are killed, a note tells the next omni.
    c(["ten coins"]):::io --> h["ten pairs<br/>one half with the program<br/>one half without"]
    h --> d["ten differences<br/>for every program"]
    d --> s["all 1,024 ways the<br/>coins could have fallen"]
    s --> v(["it uses 1.4% and<br/>makes node use 2.6%"]):::io
    h -- "hold · free" --> w["warden<br/>SIGSTOP · SIGCONT"]
    w -- "omni ends, the pipe closes<br/>or the time is up" --> f["lets go"]
    w -- "both are killed" --> n["a note, for<br/>the next omni"]
    n --> f
    class h,d tui
    class s core
    class w,f,n collect
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Blue is `omni-tui`, teal `omni-collect` and purple `omni-core`; the outlined boxes are the coins and the answer.</sub>

Pauses are marked over the CPU chart, and when the last pair is complete the card gives the verdict. In the demo it reads:

```text
python3 uses 1.4% of a core and makes node use 2.6%, and moves 2 more
```

An experiment has ten pairs of stretches, one with the program and one without, and a coin decides which half comes first. If the program does nothing to the others, the coin alone gave every difference its sign, so all 2¹⁰ patterns of signs were equally likely, whatever else the machine was busy with. omni applies every one of them, which holds the chance of _any_ false alarm at 5%, however many programs are watched. omni never stops anything itself. A second, small omni does, the _warden_: it holds the program with every descendant, and lets go when it is told to, when its time is up and when omni ends, however it ends. Ten pairs show large effects, not small ones: "not shown" is not "none" ([Known limits](#limit-experiments)).

[`cause.md`](docs/cause.md#experiments) has the formulas, the three rules that keep the measurement honest, what happens if the warden is killed, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Without a program

_What the machine would have looked like without one program is a subtraction, except for what nobody can know; there omni gives two numbers, not one._

**Source.** [`without.rs`](crates/omni-tui/src/app/without.rs) · [`laws.rs`](crates/omni-tui/src/app/laws.rs) · [`law.rs`](crates/omni-core/src/law.rs) · [`ui/without.rs`](crates/omni-tui/src/ui/without.rs)<br>
**Tests.** the first three files · [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

From one sample to a verdict that holds whatever the truth was:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: How a program is thought away
    accDescr: From every sample the program and all that ever ran below it are removed. What an experiment has shown it to cause goes with it. CPU time in no row, work held up on a full machine and swapped memory make the rest uncertain. The result is a lowest and a highest value for every reading. One judge takes the end that is worst for the law and another the end that is best. If the law holds even at the worst end it would have been kept, if it fails even at the best end it would still have been broken, and otherwise it is unclear.
    s["a sample"]:::tui --> g["the program and<br/>everything below it<br/>taken away"]:::tui
    x["what an experiment<br/>has shown it to cause"]:::tui --> g
    g --> r["every reading<br/>from … to"]:::tui
    u["CPU time in no row<br/>work held up · swap"]:::tui --> r
    r --> w["judged at the<br/>worst end"]:::core
    r --> b["judged at the<br/>best end"]:::core
    w -- "holds" --> k(["kept"]):::io
    b -- "fails" --> f(["still broken"]):::io
    w -- "fails" --> n(["unclear"]):::io
    b -- "holds" --> n
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Blue is `omni-tui`, purple `omni-core`; the outlined boxes are the three answers. "Unclear" takes both of its arrows.</sub>

In the middle of a build, the panel of the demo reads:

```text
WITHOUT rustc
cpu       8.9–23.2% not 92.6%
memory    8.9 GiB at least not 22.5 GiB
processes 34 not 46
average   6.5–13.7% not 31.0%, 192 samples
peak      17.6–30.1% not 94.4%
law 1     kept not broken at 40 samples
```

A plain subtraction hides several ways to be wrong. Programs that start and end between two lists leave no trace in them; on a full machine others may have waited for the cores it held; and its row does not show what it made others do. Each of these widens the range instead of being guessed. A law is judged at both ends of it: if even the worst holds, the law would have been kept, whatever the truth was. The bounds rest on a few assumptions, such as that nobody else would have acted differently ([Known limits](#limit-without)).

[`cause.md`](docs/cause.md#without-a-program) has the bounds as a formula, every way to be wrong, the hatching in the charts, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Lulls

_A job that can wait is done while nobody else needs the machine, and is still done in time._

**Source.** [`core/lull.rs`](crates/omni-core/src/lull.rs) · [`app/lull.rs`](crates/omni-tui/src/app/lull.rs) · [`job.rs`](crates/omni-tui/src/job.rs) · [`attend.rs`](crates/omni-tui/src/attend.rs) · [`rehearsal.rs`](crates/omni-tui/src/rehearsal.rs) · [`ui/lull.rs`](crates/omni-tui/src/ui/lull.rs)<br>
**Tests.** all but the last two · [`tests/job.rs`](crates/omni-tui/tests/job.rs) · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)

What the decision rests on, and what does not rest on the decision:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: How a job finds the lulls
    accDescr: The load of all others feeds two things: habits, which are how often each of twelve levels of load follows every other, and the forecast of the next 60 samples. From the habits a plan is solved backwards from the deadline, for every moment, every amount of work left and every level. Forecast and plan decide at every sample whether the job runs or rests. The keeper, a thread of its own, passes that on to the warden, which stops and wakes the job. If the time is up the keeper runs the job without asking, and if omni ends the warden wakes it.
    o(["what all others use"]):::io --> h["habits<br/>how often each level of load<br/>follows every other"]
    o --> f["forecast<br/>the next 60 samples"]
    h --> p["plan, from the deadline backwards<br/>every moment · every amount<br/>of work left · every level"]
    f --> d["run or rest?<br/>at every sample"]
    p --> d
    d --> k["keeper"]
    k -- "the time is up:<br/>runs it, unasked" --> j
    k -- "hold · free" --> w["warden<br/>SIGSTOP · SIGCONT"]
    w -- "omni is gone:<br/>wakes it" --> j(["the job"]):::io
    class h,p,f core
    class d,k tui
    class w collect
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Violet is `omni-core`, blue `omni-tui` and teal `omni-collect`; the outlined boxes are the machine and the job.</sub>

The panel is a map of time and load. On the left stands what was: a column wherever the job ran, as high as what the others used meanwhile, and a dotted line wherever it rested. On the right lies a sea: at every hour to come, the loads at which the job would run if none of its work were done until then. It is shallow at first, for there is time to be choosy, and rises until it covers everything. That is the last moment. This is the demo after ten minutes, with eight minutes of work and twenty-five for it:

```text
▶ runs: others use 14%                                        13m 48s to spare
▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄          6m 47s of 8m 00s
100      ┊   ┊      ┊   ┊      ┊                                           ░░░
 55  ┊┊  ┊  █┊  █┊  ┊   ┊  █┊  ┊█                                     ░░░░░░░░
 31  ┊┊██┊┊ █┊  █┊█ ┊█ █┊█ █┊  ┊██░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░
 12 █┊┊██┊┊██┊███┊██┊███┊███┊██┊██░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░
  5 █┊┊██┊┊██┊███┊██┊███┊███┊██┊██░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░
    09:00:00                     ↑                                    09:25:00
others used 12% while it ran, 30% in all · 9 breaks
```

<kbd>r</kbd> shows and hides it, and the CPU chart has a green line over every stretch in which the job ran.

Whether this lull is good enough depends on those to come. Under the habits of the machine that question has an exact answer, worked out from the last step to the first, and for the next 60 samples the [forecast](#the-forecast) is weighed as well. The deadline is kept whatever the habits say, and not by the screen but by a thread that does nothing else: if it hears no more in time, it runs the job by itself, and should omni be killed, the [warden](#experiments) wakes the job.

In 80 made-up days omni met about the same load as the simple rule "whenever below 20%", with fewer interruptions. On seven recordings of a Mac at work it won by 7 and 9 points where the machine is seldom below 20%, the rule won by 2 to 4 on the four short ones, and on the remaining one everybody who waited lost. The promise is about starting in time: if the job takes longer than you said, it ends later than you wanted ([Known limits](#limit-lull)).

[`habits.md`](docs/habits.md#lulls) has the recurrence, what counts as others, how the job runs in a script and with a screen, both tables of results, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Rings and sliding windows

_`Ring<T>` counts every push, so any retained sample is found in O(1) by its sequence number._

**Source.** [`ring.rs`](crates/omni-core/src/ring.rs) · [`window.rs`](crates/omni-core/src/window.rs)<br>
**Tests.** [`ring.rs`](crates/omni-core/src/ring.rs) · [`window.rs`](crates/omni-core/src/window.rs)

History must be fixed-size, cheap to push and addressable by a cursor that outlives eviction. With capacity $`C`$ and $`P`$ pushes a ring holds $`\min(P, C)`$ items, and the sequence number of a sample says at once whether it is still there and where. The peak over a window comes from a queue in which a new value pops every older one it dominates, so each sample is pushed and popped at most once: O(1) amortised, a few nanoseconds.

[`streams.md`](docs/streams.md#rings-and-sliding-windows) draws a ring of six after nine pushes and has the principle and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Moments without storage

_Welford's method updates the mean and the variance in one pass, in constant memory, and exponential weights give the smoothed value._

**Source.** [`stats.rs`](crates/omni-core/src/stats.rs)<br>
**Tests.** [`stats.rs`](crates/omni-core/src/stats.rs)

Every metric needs a mean, σ and a smoothed value over an unbounded session. Welford's method does it with five numbers of state and without the cancellation of the textbook formula, and two partial results merge exactly. Baselines that must _adapt_ give a sample of age $`k`$ the weight $`\alpha(1-\alpha)^k`$ with $`\alpha = 2/(N+1)`$: the span $`N`$ is 45 samples for the CPU detector and 8 for the `ewma` readout under the CPU chart.

[`streams.md`](docs/streams.md#moments-without-storage) has the formulas, the weight by age as a chart, and what the tests do not hold.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Quantiles without samples

_The P² algorithm estimates p95 and p99 of an unbounded stream from five markers each, keeping no samples._

**Source.** [`quantile.rs`](crates/omni-core/src/quantile.rs)<br>
**Tests.** [`quantile.rs`](crates/omni-core/src/quantile.rs)

An exact p95 or p99 of an unbounded stream needs every sample kept. P² keeps five markers instead, and moves each by at most one position per sample, whatever the stream's length. On skewed test data, p90 and p99 come within 2% of the exact quantiles. The price is a lag after a sudden jump: the first compile storm of the synthetic workstation lifts the exact p95 to 92% within three samples; the estimate takes 11.

[`streams.md`](docs/streams.md#quantiles-without-samples) has the derivation, that lag as a chart, and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Anomaly detection

_Each value is scored against an EWMA baseline before the baseline learns from it, so a spike cannot hide in its own statistics._

**Source.** [`anomaly.rs`](crates/omni-core/src/anomaly.rs) · [`events.rs`](crates/omni-tui/src/app/events.rs)<br>
**Tests.** [`anomaly.rs`](crates/omni-core/src/anomaly.rs) · [`events.rs`](crates/omni-tui/src/app/events.rs)

One step of a detector:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
```

<sub>Purple is `omni-core` (the detector); red is the event it raises.</sub>

A statistic that learns from a spike before judging it will call the spike normal. There are five detectors. CPU surges, runaway cores, download bursts and thermal rises are scored in units of σ, each with a span, a threshold, a floor under σ and a refractory period of its own; memory pressure is a band that raises the alarm at 90% and clears it at 85%. A CPU surge names the program that _rose_ the most and says how much of the rise it explains, because the busiest process is often not the cause.

Every constant was set by hand, and on the synthetic source the CPU-surge detector does no better than an alarm that fires each time total CPU rises through 90% ([Known limits](#limit-detector-constants)).

[`habits.md`](docs/habits.md#anomaly-detection) has the rule, the table of all five detectors, the first six minutes of a synthetic hour, the comparison with the fixed alarm, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Surprise

_How unusual a moment was is the number of bits it takes to tell someone who has watched the machine all along; no threshold was set for anything._

**Source.** [`surprise.rs`](crates/omni-tui/src/app/surprise.rs) · [`learned.rs`](crates/omni-collect/src/learned.rs) · [`charts.rs`](crates/omni-tui/src/ui/charts.rs)<br>
**Tests.** the first two files · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs)

The bottom edge of the CPU chart is a seismograph. It is a thin line as long as the machine does what it always does, thickens (`━`) for a moment among the most surprising 5% and stands up (`█`) for one among the top 1%:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: From a sample to the seismograph
    accDescr: The model that writes recordings weighs each sample and gives the bits that each program and each part of the machine cost. What it usually costs when it does something is taken away. The sum is compared with the 95th and 99th percentile of all moments before. The result is a mark under the CPU chart, and for the most surprising a line in the journal.
    s["a sample"]:::collect --> l["weighed by the<br/>learnt model"]:::collect
    l --> b["bits per program<br/>and per part"]:::collect
    b --> h["beyond what each<br/>usually costs"]:::collect
    h --> q["against all moments<br/>before: p95, p99"]:::tui
    q --> e(["━ and █ under<br/>the CPU chart"]):::io
    q --> j(["a line in<br/>the journal"]):::io
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Teal is `omni-collect`, blue `omni-tui`; the outlined boxes are what you see.</sub>

Go back to such a moment and the line under the chart says how many bits it brought and who brought most. `--inspect` lists the most surprising ones of a recording; those of the synthetic hour are:

```text
  the most surprising moments
    +7m 59s   114 bits  led by the cores
    +10m 31s  93 bits   led by rustc
    +15m 35s  100 bits  led by rustc
    +24m 20s  89 bits   led by rustc
    +26m 50s  101 bits  led by rustc
```

<sub>Shortened: the real lines say "bits nobody expected".</sub>

<details>
<summary><b>How it works</b></summary>

<br>

**Why.** A [detector](#anomaly-detection) watches one number for one kind of trouble that somebody thought of. Much of what is worth knowing is in no such number: a program that never ran before, a dozen that end at once, a disk that was not there. The model that makes [recordings](#a-model-that-learns-the-machine) small has to have an opinion on all of it, and when it is wrong it pays in bits.

**Principle.** The information in an event of probability $`p`$ is $`-\log_2 p`$ bits.[^shannon] A sample is a few thousand events, and the sum is what the sample would add to a recording. Some programs are never quiet and always cost something, and others do the same once an hour; neither is news. So every program and every part of the machine has a habit, an average of what it costs whenever it does something at all, and only what goes beyond it counts:

```math
S_t = \sum_{k} \bigl(c_{k,t} - h_k\bigr) \quad \text{over all } k \text{ with } c_{k,t} - h_k \ge 16 \text{ bits}
```

**Structure.** The [P² estimators](#quantiles-without-samples) for the 95th and the 99th percentile judge a moment by those before it, before they learn from it. A mark stays what it was when it happened. Zoomed out, where hundreds of samples share a dot, the marks go to the most surprising of what is in view, or the border would be solid. The model is taught for 60 samples and compares after 120; before that there are no marks. After a silence, such as a laptop asleep or a damaged stretch of a recording, everything has moved on, and that sample does not count.

**In the journal.** A moment far beyond the 99th percentile gets a line, "Something new" if a program led it whose name was never seen and "Something unusual" otherwise. In 4.2&nbsp;hours of recordings of a Mac at work that made 44 lines, one in six minutes; nine led with programs never seen before, such as the screen saver. What it calls unusual there is often a browser or a build doing much at once: rare, but not wrong.

**Cost.** The same as writing a recording, about 90&nbsp;µs a sample with 900 processes, and 1&nbsp;MB. It runs with or without `-r`. It is the longest part of a summary: `--inspect` takes eleven seconds or more for a day of the demo, because the model has to see one sample after the other, while `--contents`, which does without it, takes four ([Reading ahead](#reading-ahead)).

**Tests.** One test lets a flock of new processes in and expects their name, a line in the journal and only one while the same goes on. Another changes the parent of a family, stops the clock for ten minutes and repeats a build every 75&nbsp;s, and expects silence. Others count the marks zoomed out, and hold that a paused chart does not move when more is learnt.

**Limits.** A bit is not a verdict: surprise says rare, not bad, and a leak that grows steadily is soon expected ([Known limits](#limit-surprise)).

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Chapters

_The past is a sequence of things the machine was doing, and omni finds where one ended and the next began, by the best division there is instead of a threshold._

**Source.** [`core/chapters.rs`](crates/omni-core/src/chapters.rs) · [`app/chapters.rs`](crates/omni-tui/src/app/chapters.rs) · [`ui/chapters.rs`](crates/omni-tui/src/ui/chapters.rs) · [`pace.rs`](crates/omni-tui/src/app/pace.rs)<br>
**Tests.** the first two files and `pace.rs` · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

Under the CPU chart, on the same axis of time, runs a ribbon with a letter and a name for every chapter. Two minutes of the demo:

```text
  ‹B ┊A quiet 58s                 ┊C   ┊B  ┊A quiet 28s   B rustc in 9s
```

What was a chart is now a story: a build, a quiet minute, a download (C), another build, and now it is quiet again. A thin line (`▏`) is a beginning that no future sample can move, a dotted one (`┊`) still may. Where the forecast is drawn, the ribbon says what usually comes next, and when.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: From samples to chapters
    accDescr: Each sample becomes a point with one coordinate per program and one for the network. The best division of the whole stream into stretches around a common centre is kept up to date. Cuts that no future sample can move are certain and leave the memory. A stretch near the centre of an earlier one is the same activity. The ribbon, the chapters panel, the contents of a recording and a line in the journal come from that.
    s["a sample"]:::collect --> p["a point: cores used<br/>by each program"]:::tui
    p --> d["the best division<br/>of all points"]:::core
    d --> c["cuts that are<br/>certain"]:::core
    c --> a["like one before?<br/>the same activity"]:::tui
    a --> r(["the ribbon and<br/>the panel"]):::io
    a --> t(["the table of<br/>contents"]):::io
    a --> j(["longer than ever:<br/>a line in the journal"]):::io
    classDef core fill:#6D28D9,stroke:#5EE7FF,color:#FFFFFF
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Teal is `omni-collect`, violet `omni-core`, blue `omni-tui`; the outlined boxes are what you see.</sub>

<kbd>[</kbd> and <kbd>]</kbd> turn a page, to the beginning of a chapter, and <kbd>Shift</kbd>+<kbd>C</kbd> opens the panel with all activities up to the moment on display. A recording has a [table of contents](#table-of-contents). This is how the one of the synthetic hour ends:

```text
  154 chapters, 3 activities
    A quiet     68×  66%  usually 38s (6s–58s)  then B 39 of 67×
    B rustc     49×  24%  usually 20s (6s–24s)  then A 40 of 49×
    C network   37×   9%  usually 9s (8s–10s)   then A 27 of 37×
```

<sub>Shortened: the real columns are wider.</sub>

In a good chapter the samples lie close to one centre, and every chapter has a price, so that a new one has to be worth it. omni keeps the cheapest division. A chapter lasts at least 6 seconds; shorter work belongs to the one around it. One that resembles an activity seen before gets its letter, and a chapter that goes on for a quarter longer than its programs ever took is a line in the journal. In twenty hours of the demo, the one activity named after the compiler takes up more than half of 922 of the 960 builds. The ribbon knows which programs use the CPU and that the network is busy, and nothing else ([Known limits](#limit-chapters)).

[`habits.md`](docs/habits.md#chapters) has the recurrence, when a cut is certain, how activities get their names, the accuracy, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Unwritten laws

_A machine keeps to many rules that nobody has written down, and omni finds them, tries them on a past they were not made from, and says how much of that is trust and how much is hope._

**Source.** [`mine.rs`](crates/omni-core/src/mine.rs) · [`law/blank.rs`](crates/omni-core/src/law/blank.rs) · [`app/customs.rs`](crates/omni-tui/src/app/customs.rs) · [`ui/customs.rs`](crates/omni-tui/src/ui/customs.rs)<br>
**Tests.** the first three files · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

This is part of what the synthetic hour gives away. No number in it was typed by anybody, and each line is a law in [omni's own language](#the-language):

```text
# 48×, usually 18s, at most 18s
cpu > 47 -> cpu < 47 within 20s

# 48×, usually 458%, at least 387%
cpu > 47 -> rustc > 380

# 36×, usually 1m 30s, at most 1m 30s
rx > 18MiB/s within 100s
```

A busy time is over within twenty seconds; behind it there is always the compiler; and a download comes back at least every hundred seconds. The first one breaks when a build hangs, the last one when the network has died and everything looks quiet.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: How unwritten laws are found
    accDescr: The past is cut in two halves. In the first half omni finds the level that tells at work from at rest for every program, and writes laws with a limit. The second half tries them. Those that went too far beyond are thrown away. The others say how much room a limit needs. Then the limits are drawn around all of the past, and a monitor judges each law once more before it is shown.
    p["the past,<br/>cut in two"]:::tui --> w["the first half<br/>writes laws"]:::core
    w --> t["the second half<br/>tries them"]:::core
    t -->|"changed"| x(["thrown away"]):::io
    t -->|"stood, or nearly"| r["how much room<br/>a limit needs"]:::core
    r --> l["limits around<br/>all of the past"]:::tui
    l --> m["the monitor has<br/>the last word"]:::core
    m --> u(["the panel and<br/>a file of laws"]):::io
    classDef core fill:#6D28D9,stroke:#5EE7FF,color:#FFFFFF
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Violet is `omni-core`, blue `omni-tui`; the outlined boxes are what you see.</sub>

<kbd>u</kbd> opens the panel. Every law has a number, and a strip in which each bar is one occasion: a full one would have been at the limit. `:keep 1` lays a law down, `:keep all` all that are not in force, and from then on it is [watched like any other](#laws-over-time). Where there is no room for the whole list, <kbd>Shift</kbd>+<kbd>U</kbd> turns it.

The first half of the past writes the laws, and the second one tries them: a law that went too far beyond its limit there goes, and the others say how much room limits like these need. Among hundreds of pairs of programs some agree by luck, so only so many pairs are kept that at most a tenth of them can be expected to be flukes. Laws found in the first two thirds of a past were judged by its last third: in twenty hours of the demo 11 of 315 were broken, in five recordings of a Mac at work 1 of 38, but one of them, cut into shorter overlapping pieces, broke 13 of 80. What was always so need not stay so, and what a law says is not why ([Known limits](#limit-customs)). To find out why, [make an experiment](#experiments).

[`laws.md`](docs/laws.md#unwritten-laws) has the `?` and how its value is found, the levels at work and at rest, the room, the accuracy in full, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The atlas

_A list says how much every program uses; the atlas says which of them are one thing, and shows it as a land that rises and sinks as you travel in time._

**Source.** [`accord.rs`](crates/omni-core/src/accord.rs) · [`omni-core/atlas.rs`](crates/omni-core/src/atlas.rs) · [`app/atlas.rs`](crates/omni-tui/src/app/atlas.rs) · [`ui/atlas.rs`](crates/omni-tui/src/ui/atlas.rs)<br>
**Tests.** the first three files · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

This is a part of the map of the demo during a build. A ring is a contour line, as on a hiking map: where they crowd it is steep. `rustc` and `cargo` are one mountain with two summits, because one starts the other and both work at the same time. The dotted coast around a dot is where a program that sleeps now usually has its shore:

```text
⠔⡰⠉ ⠱⡀⠄              ⡠⣒⣶⣶⣶⡶⣄                  ⢐
⢅⢣ ▲⢠gnome-shell 2.8%⢞⣭⣶⠿⠿⣞⡮⣳⡄                ⠐
 ⠐⠉⠒⠁            ⡰⠁⣜⢮⣟⢮⣊⠭⢍⢎⡿⡞⣟⡄           postg
           cargo 7.0%⡟▲⣟⣧⢣▲⡰rustc 836%
                 ⠱⡀⠑⢵⡫⣿⣭⠿⠷⡳⣻⡿⡝   ⢀⢀⢀
  ⢀⠄⠐⠐            ⠈⠒⠒⠽⣶⣭⣿⣿⣝⣕⠏ ⢀⠔⠁    ⠑⢄
 ⢀⠁ ▲⡄GPU Process 2.1%⠒⣛⠭⡉⢫  ⢀⠄        ⢅
  ⢀ ⠉⠉⢀⠄           ⢠⢪⣊⠭⠒⠒⠪⡢⡱⡀⠐⠄   · restic
   ⠁⠐⠐⠁           ⢠⢣⢣⢃⠎▲⠉rust-analyzer 43%
                  ⠈⡞⡜⡌⠢⣀⣀⠎⡰⡝⡜  ⠑⠄⢀  ⢀⠄
      ⢀⠄⠐⠐⠄        ⠑⢕⠵⣒⠤⠤⢔⠕⡱⠁     ⠁⠁
     ⠔     ⠐⠄        ⠉⠒⠭⠭⠥⠊
     ⢁  · systemd
```

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: How the atlas is drawn
    accDescr: The past of the 24 busiest programs is cut into pieces of time and what is slow is taken out of it. A Fourier transform gives the correlation of every pair at every shift in time. The agreement around no shift is held against the agreement around all others. Pairs that luck does not explain are tied, the others only have to keep their distance. A layout with the least stress places the programs, and the CPU at the moment on display raises the land, whose contour lines are drawn in Braille dots.
    p["the past of the<br/>24 busiest"]:::tui --> q["without what<br/>is slow"]:::tui
    q --> f["every pair at<br/>every shift"]:::core
    f --> c["could luck<br/>do as well?"]:::core
    c -->|"hardly"| t["tied: near,<br/>with a ridge"]:::tui
    c -->|"yes"| a["apart: at least<br/>so far away"]:::tui
    t --> l["the layout with<br/>the least stress"]:::core
    a --> l
    l --> m(["land as high as<br/>the CPU of now"]):::io
    classDef core fill:#6D28D9,stroke:#5EE7FF,color:#FFFFFF
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Violet is `omni-core`, blue `omni-tui`; the outlined box is what you see.</sub>

<kbd>a</kbd> opens and closes it. <kbd>↑</kbd> <kbd>↓</kbd>, the wheel or a click choose a program; beside the map stand those that move with it, how well, how much later or earlier, and what each of them did lately, one line above the other. In a window of less than 98 columns one line below the map names them instead. <kbd>←</kbd> <kbd>→</kbd> travel in time, and the land goes along. <kbd>w</kbd> and <kbd>e</kbd> ask about the program chosen there. `--atlas` prints the same as text:

```text
  3600 samples over 59m 59s: 14 programs at work
  1 of 91 pairs stand out: they move together

  rustc · cargo
    1.00  rustc and cargo  (one starts the other)

  no partner stands out for: rust-analyzer, Web Content, firefox, …
```

In the demo `rust-analyzer` works during every build as well, at 0.93. It is left alone on purpose: all of that happens on one clock, every 75 seconds, and on a clock any two strangers agree at every turn.

What belongs together rises and falls at once, but so do two strangers now and then, and among 24 programs there are 276 pairs. So omni works out the correlation of every pair at every shift in time and holds the agreement around no shift against the best around every other place. Only pairs that luck does not explain are tied and lie near each other. In 20 synthetic worlds with 280 pairs that belong together it found 192 after ten minutes and 279 after thirty, and no false one. To move together is not to cause ([Known limits](#limit-atlas)); to find out who is behind it, [make an experiment](#experiments).

[`habits.md`](docs/habits.md#the-atlas) has the correlation, the chance that it was luck, the layout, the contour lines, the accuracy by length of the past, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Several machines

_The web server and the database both grew busy; omni says which came first, and says so only if no clock and no slow line could have turned it around._

**Source.** [`fleet.rs`](crates/omni-collect/src/fleet.rs) · [`app/constellation.rs`](crates/omni-tui/src/app/constellation.rs) · [`ui/constellation.rs`](crates/omni-tui/src/ui/constellation.rs) · [`clock.rs`](crates/omni-core/src/clock.rs)<br>
**Tests.** all four files · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs) · [`state_machine.rs`](crates/omni-tui/tests/state_machine.rs) · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs)

Four fictional machines run the same kind of story, but three, seven and forty seconds later than the first. Their clocks are wrong by seconds. After four minutes the common journal says of their second build:

```text
ci   CPU surge 92% (+3.9σ)   31.0–35.0s after db
db   CPU surge 92% (+3.9σ)   2.0–6.0s after api
api  CPU surge 92% (+3.9σ)   1.0–5.0s after web
```

The truth is 33, 4 and 3 seconds. omni does not know it, and says what it does know: a range that holds it.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: How several machines are asked
    accDescr: Every interval omni begins a round and sends one byte to each machine that does not owe an answer. The other end, omni with the pipe flag, started over ssh, takes a sample and sends it back as part of a recording. By this machine's own clock the sample was taken between question and answer. Each machine then has a complete model of its own. Above them are the common time axis, the certain order of events and the laws between machines.
    r["a round,<br/>every interval"]:::collect -->|"one byte"| f["far omni --pipe<br/>takes a sample"]:::collect
    f -->|"a piece of .omni"| b["taken between<br/>question and answer"]:::collect
    b --> m["a whole omni<br/>for each machine"]:::tui
    m --> o["events between<br/>two known times"]:::tui
    m --> l["laws between<br/>machines"]:::core
    o --> u(["after, or too<br/>close to tell"]):::io
    l --> v(["kept, broken<br/>or untested"]):::io
    classDef core fill:#6D28D9,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Teal is `omni-collect`, blue `omni-tui` and violet `omni-core`; the outlined boxes are what you see.</sub>

<kbd>Enter</kbd>, or the number of a machine, opens it with everything omni does for one: time travel, forecast, chapters, laws of its own. <kbd>Shift</kbd>+<kbd>M</kbd> leads back, to the moment you were looking at. Laws for all are written with <kbd>:</kbd>, and a name after an `@` says whose reading is meant: `cpu@web > 60 -> "Web Content"@db < 5 within 10s`.

What a far clock says is not used for the order. A sample was taken after its question left and before its answer came, and both of these times are read from this machine's clock. If two such ranges do not overlap, one event came first and the distance is known within limits; if they do, the journal says "too close to tell". There is no server, no port and no protocol of omni's own: `omni --pipe` at the other end writes [a recording](#-the-omni-session-format), and every byte that goes there asks for one sample. No key of omni sends a far machine anything else, and what it says is not trusted. An order can only be as fine as the interval, and omni has to be installed on both ends ([Known limits](#limit-machines)).

[`fleet.md`](docs/fleet.md) has the rounds, how the beginning of an event is bounded, the clocks, the laws between machines, what a far machine can do to yours, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Fuzzy search

_`FuzzyMatcher` scores the best alignment of the query in each name by dynamic programming, so the best-looking match wins, not the first one found._

**Source.** [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs)<br>
**Tests.** [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs) · [`fuzzy_match.rs`](fuzz/fuzz_targets/fuzzy_match.rs)

Typing `gchrnd` should find `Google Chrome Helper (Renderer)`. omni implements fzy's optimal match: a letter scores more at the start, after a separator, at a capital or right behind another match, and gaps cost a little. Scoring 1,000 names takes 59.0–86.8&nbsp;µs across the three benchmarked needles ([Performance](#-performance)). The letters must appear in order, so a swapped or mistyped letter finds nothing, and only the first 256 characters of a name are scored.

[`screen.md`](docs/screen.md#fuzzy-search) has the recurrence, every bonus and penalty, `wsr` matched against `WindowServer`, and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Braille charts

_Each terminal cell is a 2&nbsp;×&nbsp;4 grid of Braille dots, so a chart gets two samples per cell across and a drawn line along the crest._

**Source.** [`braille.rs`](crates/omni-core/src/braille.rs)<br>
**Tests.** [`braille.rs`](crates/omni-core/src/braille.rs)

Drawn with block characters, a chart gets one sample per cell across and can only fill bars up from the bottom. Unicode encodes the eight Braille dots as bits above U+2800, so omni can light each one alone: a line that rises across two cells is `⡠⠊`. A 100-column chart shows 200 samples, as a solid body with a crest that has 4× the vertical resolution of the cell grid.

[`screen.md`](docs/screen.md#braille-charts) shows the bit of every dot and has the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Colour: OKLab gradients and 256-colour fallback

_Gradients are interpolated in OKLab, where lightness changes evenly between stops, and each is baked once into a 256-entry table._

**Source.** [`theme.rs`](crates/omni-tui/src/ui/theme.rs)<br>
**Tests.** [`theme.rs`](crates/omni-tui/src/ui/theme.rs)

Halfway from blue to yellow, sRGB gives neutral grey and OKLab a light sky blue. When the terminal cannot show 24-bit colour, a single post-pass maps every RGB value in the finished buffer to the xterm 256-colour palette, by comparing the nearest colour of the cube with a step of the grey ramp. With `NO_COLOR` set, the same pass removes every colour; the header badge and the time cursor turn to reverse video, and the heatmap uses shades from `·` to `█`.

[`screen.md`](docs/screen.md#colour-oklab-gradients-and-256-colour-fallback) shows both gradients side by side and has the distance formula, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Rendering and SVG export

_The inside of every panel is drawn cell by cell by omni's own widgets into one buffer, and that buffer goes to the terminal, to the tests or to an SVG file._

**Source.** [`widgets.rs`](crates/omni-tui/src/ui/widgets.rs) · [`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs) · [`svg.rs`](crates/omni-tui/src/ui/svg.rs)<br>
**Tests.** [`tests/cli.rs`](crates/omni-tui/tests/cli.rs) · [`svg.rs`](crates/omni-tui/src/ui/svg.rs) · [`widgets.rs`](crates/omni-tui/src/ui/widgets.rs) · [`ui/tests.rs`](crates/omni-tui/src/ui/tests.rs)

The panels need things chart libraries do not draw, such as a crest over a shaded body or a heatmap that never averages away a pegged core: with more cores than half-rows, neighbours merge by their _maximum_. The finished buffer goes to the terminal, which receives only changed cells, to a test buffer or to the SVG exporter, so the screenshots on this page come from the drawing code itself. Where there is little room, the header drops whole fields rather than cut one mid-word.

[`screen.md`](docs/screen.md#rendering-and-svg-export) draws the pipeline and has the layouts, the SVG export, the cost and what the tests do not check.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### Signals that guard against PID reuse

_A process is identified by its PID and its start time together, and the start time is read again immediately before a signal is sent._

**Source.** [`signal.rs`](crates/omni-collect/src/signal.rs)<br>
**Tests.** [`signal.rs`](crates/omni-collect/src/signal.rs) · [`app/mod.rs`](crates/omni-tui/src/app/mod.rs)

Between choosing a process and confirming the kill, the original can exit and an unrelated process can receive its number. The signal prompt captures PID and start time when it opens, so neither a re-sort nor a new process can redirect the signal; if the start time no longer matches, nothing is sent. The prompt opens only on a live view, never while time travelling, in `--demo` or in `--replay`. The check narrows the race rather than closing it: start times have one-second resolution, and the comparison and the signal are two system calls apart.

[`safety.md`](docs/safety.md#signals-that-guard-against-pid-reuse) follows a signal from the key press to its outcome and names the tests.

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
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Teal is `omni-collect` (`RecordingReader` and `Tail`); blue is `omni-tui` (the summaries and `EventLog::observe`).</sub>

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
journal would show. A second thread weighs the same frames and keeps the five [most surprising](#surprise) moments that lie at least half a minute apart, and a third divides the recording into [chapters](#chapters), of which the six activities that took the most time are listed at the very end. `inspect` then prints the host, the frame count and duration, the size per frame, how
the file ends (clean, truncated or corrupt, from the reader's `Tail`, with every damaged place) and the statistics table. The
busiest minute is the sixty seconds with the highest mean CPU, each reading counted for as long as it covers. Of the events, all are counted and the first 12 are shown.

**Cost.** Time is linear in the frames; the statistics are a fixed-size state per metric, whatever
the length of the recording. The file itself is read into memory whole ([Known limits](#limit-whole-file)).

**Tests.** `inspect_summarises_a_session` (headless.rs) checks the frame count, a clean ending and, against a journal that was awake all the time, every event on
240 synthetic frames; two more hold the count of a thousand events and the busiest minute. The CLI test `inspects_recordings_and_reports_damage` cuts three bytes off a
200-frame file and expects 199 frames and "truncated", `a_damaged_recording_is_read_past_the_damage` spoils one in the middle, and `rejects_bad_input_with_a_message` expects
"bad magic" for a file that is not a recording.

</details>

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### The synthetic workstation

_`--demo` runs a seeded 12-core, 32&nbsp;GiB synthetic workstation, so screenshots, tests and a first run all see the same busy machine._

**Source.** [`synthetic.rs`](crates/omni-collect/src/synthetic.rs)<br>
**Tests.** [`synthetic.rs`](crates/omni-collect/src/synthetic.rs) · [`rng.rs`](crates/omni-core/src/rng.rs) · [`tests/cli.rs`](crates/omni-tui/tests/cli.rs)

Screenshots, tests and newcomers need a machine that is busy, varied and identical every time. A PCG32 generator and fractal value noise drive 32 resident processes; a compile storm starts every 75&nbsp;s and lasts 22&nbsp;s, and now and then a single core runs away for the detector to find. After the first minute four programs do small chores, each by a clock of its own, for [somebody to hear](#the-hidden-clocks). A seed fully determines a session, and the source never sleeps, so tests and exports never wait for a clock.

[`streams.md`](docs/streams.md#the-synthetic-workstation) plots seed 42 and has the generator, how many of the planted runaways are found, the cost and the tests.

<p align="right"><a href="#-deep-dives">↑&nbsp;Deep&nbsp;dives</a> · <a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

### A correctly rounded square root without std

_`math::sqrt` returns exactly what `f64::sqrt` would, without calling libm, so σ is the same in every build._

**Source.** [`math.rs`](crates/omni-core/src/math.rs)<br>
**Tests.** [`math.rs`](crates/omni-core/src/math.rs)

`core` has no `sqrt`, and `omni-core` is `no_std` in every build, the desktop one included. omni halves the exponent for a first guess, iterates Newton's method and settles the last bit with an exact comparison in `u128`. A property test compares the result with `std` **exactly**, on random bit patterns from the whole finite non-negative range.

[`streams.md`](docs/streams.md#a-correctly-rounded-square-root-without-std) has the steps as a diagram, why the comparison is exact, and the cost.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ The `.omni` session format

_A recording learns the machine it records: what it saw coming costs it almost nothing, and what it did not is written out in full._

**Source.** [`recording.rs`](crates/omni-collect/src/recording.rs) · [`learned.rs`](crates/omni-collect/src/learned.rs) · [`entropy.rs`](crates/omni-core/src/entropy.rs)<br>
**Tests.** the same three files · [`learned.rs`](fuzz/fuzz_targets/learned.rs) and [`decode_recording.rs`](fuzz/fuzz_targets/decode_recording.rs) (fuzzing) · for version 1 an [independent decoder](docs/omni-format.md#checking-the-specification)

A sample of a Mac with about 900 processes takes 98&nbsp;bytes on average, over 31,636 samples in eight recordings. That is half of what `xz -9e` makes of the older format, although omni writes each sample out as soon as it is taken ([Where the bytes go](#where-the-bytes-go)).

omni writes version 2 and reads versions 1 and 2; an older omni cannot read version 2. The bytes of both are pinned by tests, so a file of today stays readable. `omni --repack old.omni -r new.omni` brings an old recording into the new version, and checks that nothing in it was damaged.
[`omni-format.md`](docs/omni-format.md) specifies both.

### The header, byte by byte

The header is the same in both versions, but for the version byte. It holds the signature, the version and its own length, the names of the host, the system, the kernel and the processor, the core counts, the memory, the PID of omni itself and a CRC-32. In a two-frame demo recording of version 1 that makes 109&nbsp;bytes. The first data frame, which has no predecessor, follows with a 1,043-byte payload; the second, a delta, needs only 272&nbsp;bytes.

[`omni-format.md`](docs/omni-format.md#signature-and-header) draws the header field by field and walks through the same file offset by offset, with a hexdump.

### A model that learns the machine

Every field of a sample passes through a model that has seen all the samples before it. The model says how likely each bit is, and a bit that was expected with probability $`p`$ takes $`-\log_2 p`$ bits of the file:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: How a sample becomes bits
    accDescr: A field of the sample is split into yes-or-no decisions. For each, six contexts such as the program, this process so far or its neighbour in the list look up how often the answer was yes. A small logistic regression mixes their opinions into one probability. An arithmetic coder turns the answer into bits, few if it was likely. The answer then teaches the contexts and the mixer. The same bits can go into a file, come out of one, or only be weighed, which gives the surprise.
    f["a field of the sample<br/>is it still the same? by how much not?"]:::collect --> d["yes-or-no decisions"]:::collect
    d --> c["six opinions<br/>this program · this process so far<br/>its neighbour · the machine …"]:::core
    c --> m["mixed by how often<br/>each was right"]:::core
    m --> p["probability p"]:::core
    p --> a["arithmetic coder<br/>−log₂ p bits"]:::core
    a -- "the answer teaches<br/>opinions and mixer" --> c
    a --> w(["written to a file"]):::io
    a --> r(["read from one"]):::io
    a --> s(["only weighed:<br/>the surprise"]):::io
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Teal is `omni-collect` (`Learner`), purple `omni-core` (`Predictor` and the coder). The outlined boxes are the three ports the same walk can be given.</sub>

Between two samples of a machine almost nothing changes, and most of what changes does so in its usual way. Six simple models each give an opinion on the next bit, and an online logistic regression mixes them. One function goes through a sample for all three ports, so there is no encoder and decoder that could drift apart, and the port that only weighs is the [surprise](#surprise) on the screen. The model is 1&nbsp;MB, all integers, and forgets everything every 600 samples, so that reading can begin at a key frame. With 918 processes a sample takes about 90&nbsp;µs each way.

[`omni-format.md`](docs/omni-format.md#a-model-that-learns-the-machine) has the formula, what the contexts are, the cost and the tests, and the [specification](docs/omni-format.md#version-2) the frames and the coder.

### Where the bytes go

A sample of a Mac with some 900 processes takes 98&nbsp;bytes on average. The chart shows the mean over eight recordings from that Mac, 31,636 samples in all, first as version 1 wrote them, then that file compressed as hard as `xz` can, then version 2:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#1D4ED8"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"xyChart":{"height":300},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.bar-plot-0 rect{fill:#5EE7FF !important;stroke:#5EE7FF !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
xychart-beta horizontal
    accTitle: Bytes per sample, three ways
    accDescr: Over 31,636 samples of a Mac with some 900 processes, a sample took 4,007 bytes on average in version 1, 183 when the finished version 1 file was compressed with xz -9e, and 98 in version 2.
    title "Bytes per sample, Mac"
    x-axis ["version 1 · 4,007", "with xz -9e · 183", "version 2 · 98"]
    y-axis "bytes" 0 --> 4100
    bar [4007, 183, 98]
```

<sub>`xz` sees a whole finished file and can look back as far as it likes. omni sees one sample at a time, keeps nothing back, and starts afresh every 600.</sub>

| Recording | Version 1 | Version 1, `xz -9e` | Version 2 |
|---|---:|---:|---:|
| Mac, 2.5&nbsp;h at 1&nbsp;Hz, 918 processes | 34,958,988 | 2,018,632 | **1,027,306** |
| Mac, 1&nbsp;h at 4&nbsp;Hz, 913 processes | 48,876,374 | 1,391,576 | **838,348** |
| Mac, 1.5&nbsp;h at 1&nbsp;Hz, 931 processes | 21,894,708 | 1,529,544 | **769,206** |
| Mac, five shorter ones, 74 to 2,376 samples | 21,043,984 | 841,652 | **453,711** |
| Synthetic hour, 36 processes | 1,279,255 | 487,220 | **286,711** |

<sub>Whole files, in bytes. The Mac's recordings are not in the repository, because they list the author's own processes; the synthetic hour comes from the [`synth` example](#make-your-own-synthetic-recording). On another machine the ratios will differ: a build farm surprises more than a desk.</sub>

<a name="version-1-bytes"></a>**Version 1.** Delta coding made a steady-state frame 6.1× smaller on a Mac with about 790 processes, 3,421&nbsp;bytes instead of 20,845, and 3.1× smaller on the synthetic workstation. [`omni-format.md`](docs/omni-format.md#where-the-bytes-of-version-1-went) says where they went, section by section, and how that was measured.

### What a snapshot is

Every frame encodes one `Snapshot` ([`model.rs`](crates/omni-collect/src/model.rs)); the header encodes the `HostInfo` once. A snapshot has one CPU, memory and network sample and lists of disks, sensors and processes. A process is identified by PID and start time and refers to its parent by PID. [`streams.md`](docs/streams.md#what-a-snapshot-is) draws the types with all their fields.

### Inside a frame

A frame of version 2 is its length, the bits of the arithmetic coder and a CRC-32. Every 600th is a key frame, which begins with a mark and the time and can be read without any other. A coded sample has no fields to point at: a bit in the middle means something only to a reader that has followed every bit before it.

<a name="version-1-frame"></a>In version 1 most values are the change since the previous frame, so a process that was there before, unchanged in start time, parent and name, costs about 4&nbsp;bytes. `omni-format.md` draws [the frames of version 2](docs/omni-format.md#version-2) and, to scale, [one of version 1](docs/omni-format.md#frame-1-the-first-delta-frame).

### Reading a damaged file

Damage costs what it hits, and at most the samples from there to the next key frame, ten minutes at one a second. The reader steps over it, goes on at the next intact key and says what is missing. In version 1, where each frame needs the one before it, reading ends at the damage. A damaged header makes the reader reject the whole file.

What is missing is never passed over in silence: `--inspect` lists every hole, a replay notes the damage in its journal, and `--check` answers "cannot tell" instead of "kept" if a hole might hide a broken law. The reader also bounds every count before it allocates anything.

[`safety.md`](docs/safety.md#reading-a-damaged-file) draws the checks, from the signature to the end of the file, and says what tells a truncated file from a corrupt one.

### Any moment at once

`--at` opens a recording at a time of day or so far from its beginning, with the past before that moment already in the charts:

```sh
omni --replay today.omni --at 14:30
omni --replay today.omni --at 1h20m
```

A reader finds the key frames by hopping from length to length, without decoding anything. It starts far enough before the wanted time to fill the history. From a day of the demo, 86,400 samples in 6.6&nbsp;MiB, the picture of 23:50 is there after 0.20&nbsp;s; from the same day in version 1, which has to be read from its start, after 0.56&nbsp;s. (On an Apple M4, three runs each.) A clock that was set back during the recording can make a time come twice. omni takes the first.

### Reading ahead

A bit of version 2 cannot be read before the bit in front of it, so one file would keep one core busy however many there are. But a key frame forgets everything. The stretches between them have nothing to do with each other, and up to eight threads read one each. Whoever asks takes the stretches in their order, and what is damaged is read alone, frame by frame, so what is said about it cannot depend on who read first.

Over a day of the demo, 86,400 samples, `--mine` takes 3.4–3.5&nbsp;s instead of 10.3–12.1, and `--contents` 3.7–4.0&nbsp;s instead of 12.2–13.6. Writing and weighing go through one model from beginning to end, so `--repack` gains little and `--inspect` next to nothing.

[`omni-format.md`](docs/omni-format.md#reading-ahead) has the figure, how much is read ahead, all five measurements and the tests.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Reference

_Every flag, environment variable, key and mouse action is here, for looking up rather than reading through._

Flags are defined in [`src/cli.rs`](crates/omni-tui/src/cli.rs) and listed by the `--help` output; keys are defined in [`app/mod.rs`](crates/omni-tui/src/app/mod.rs) and mouse actions in `hit_test` in [`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs); `COLORTERM` and `TERM_PROGRAM` are read in
[`theme.rs`](crates/omni-tui/src/ui/theme.rs).

### Command line

Seven flags cover most sessions: `--demo`, `--record`, `--replay`, `--law`, `--check`, `--inspect` and `--export-svg`.

What has a flag of its own also has a verb, which is shorter to write and has a page with examples: `omni help check`.

```sh
omni check today.omni -l 'mem < 85'
omni compare new.omni old.omni
omni lull 20m 2h -- make release
omni help
```

<details>
<summary><b>All 20 verbs, and the flags they stand for</b></summary>

<br>

| Verb | Stands for |
|---|---|
| `demo` · `overlook` · `beats` | `--demo` · `--overlook` · `--beats` |
| `watch TARGET …` | `-m TARGET` for each |
| `try NAME` · `lull TAKES WITHIN` | `--try NAME` · `--lull TAKES --within WITHIN` |
| `replay FILE` · `compare NEW OLD` | `--replay FILE` · `--replay NEW --against OLD` |
| `inspect FILE` · `contents FILE` · `atlas FILE` | `--inspect FILE` · `--contents FILE` · `--atlas FILE` |
| `check FILE` · `mine FILE` · `excerpt FILE` | `--check FILE` · `--mine FILE` · `--excerpt FILE` |
| `imagine LAW` · `backtest FILE` · `hear FILE` | `--imagine LAW` · `--backtest FILE` · `--hear FILE` |
| `rehearse FILE TAKES WITHIN` | `--rehearse FILE --lull TAKES --within WITHIN` |
| `repack OLD NEW` · `picture OUT.svg` | `--repack OLD --record NEW` · `--export-svg OUT.svg` |

A verb comes first; its words and any flags may follow in any order. It is turned into flags before anything else reads the line, so both ways of writing do the same, and lines that begin with a flag mean what they always meant. Source: [`verbs.rs`](crates/omni-tui/src/verbs.rs).

</details>

<details>
<summary><b>All 48 flags, with defaults</b></summary>

<br>

| Name | Default | What it does |
|---|---|---|
| `-i`, `--interval <ms>` | `1000` | Sampling interval, 100–60,000. |
| `--demo` | off | Observe the deterministic synthetic workstation. Conflicts with `--replay`. |
| `--seed <n>` | `42` | Seed for `--demo`; any u64. |
| `-r`, `--record <file>` | none | Tee every sample into a `.omni` recording. A file of that name is moved to the same name with a `~`. Conflicts with `--replay`. |
| `--replay <file>` | none | Play a recording back at its recorded cadence. |
| `--at <when>` | none | Begin `--replay` at a time of day (`14:30`, UTC, as shown on screen) or a time from its beginning (`90s`, `1h20m`), with the past before it. Conflicts with `--against` and `--frames`. |
| `--against <file>` | none | Compare `--replay` with an earlier recording, lined up by what the CPU did. Needs `--replay`. |
| `-l`, `--law <law>` | none | Hold the machine to a [law](#the-language); can be given several times. With `--mine`, one with a `?` in it. |
| `--laws <file>` | none | Read laws from a file, one per line; empty lines and lines that begin with `#` are skipped. |
| `-m`, `--machine <[name=]target>` | none | Watch [another machine](#several-machines) as well; can be given several times. The target is what `ssh` takes, `.` for this machine, `!command` for anything that leads to an `omni --pipe`, or `demo:seed+seconds` for a fictional one. Conflicts with recording, replaying and everything that reads a file. |
| `--pipe` | off | The other end of `-m`: answer every byte of standard input with a sample, as a recording on standard output. With `--demo`, a fictional one. |
| `--try <name\|pid>` | none | Find out what a program causes ([Experiments](#experiments)). Needs an interval of 2&nbsp;s or less; conflicts with `--replay`. |
| `--without <name>` | none | Start with the past [without that program](#without-a-program); with `--check`, judge the laws a second time without it. Conflicts with `--inspect` and `--backtest`. |
| `--speed <x>` | `1` | Playback multiplier; zero, negative or NaN means 1. |
| `--history <n>` | `600` | Samples kept one by one, 16–100,000; older ones are kept in [larger groups](#deep-time). |
| `--zoom <n>` | `0` | Start with charts of 2ⁿ samples a dot, 0–20. |
| `--no-forecast` | off | Start without the forecast; <kbd>f</kbd> switches it on. |
| `--ahead <n>` | `0` | Start this many samples past now, 0–60, once there is a forecast. Conflicts with `--no-forecast` and `--rewind`. |
| `-t`, `--theme <name>` | `nebula` | Colour theme: `nebula`, `aurora`, `ember` or `paper`. |
| `--overlook` | off | Start with the [past as land](#the-past-as-land). |
| `--beats` | off | Start with the [hidden clocks](#the-hidden-clocks). Conflicts with `--overlook`. |
| `--sea <law>` | none | For `--overlook`: let the sea stand at the number of this law, counted from 1. |
| `--cells <kind>` | `auto` | The characters pictures are made of: `half`, `quadrant`, `sextant`, `octant`, `braille` or `letters`. `auto` takes sextants where the terminal is known to draw them itself, quadrants elsewhere, and octants for `--export-svg`. |
| `--still` | off | Move nothing but what has happened: the eye goes at once where it is sent. |
| `--tree` | off | Start in process-tree view. |
| `--sort <key>` | `cpu` | Initial sort column: `cpu`, `mem`, `pid` or `name`. |
| `--color <depth>` | `auto` | Colour depth: `auto`, `truecolor`, `256` or `none`; all but `auto` outrank [`NO_COLOR`](#environment). Under `auto` an SVG export has 24-bit colour, whatever the terminal can show. |
| `--export-svg <file>` | none | Render one frame headlessly and exit (synthetic source unless `--replay`). |
| `--frames <n>` | `150` | Samples to collect before `--export-svg` renders. |
| `--rewind <n>` | `0` | Samples to travel back before rendering. |
| `--size <COLSxROWS>` | `164x50` | Size of the exported frame, at least `20x8`; `x`, `X` or `×` between the numbers. |
| `--repack <file>` | none | Write a recording anew to `--record`, in the newest format, and exit. Status 1 if some of it could not be read. |
| `--inspect <file>` | none | Print a statistical summary of a recording and exit. Conflicts with `--replay`, `--record` and `--export-svg`. |
| `--contents <file>` | none | Print the [table of contents](#table-of-contents) of a recording and exit. Conflicts with the same flags, and with `--inspect`, `--backtest` and `--check`. |
| `--atlas <file>` | none | Print which programs of a recording [move together](#the-atlas) and exit. Conflicts with the same flags as `--contents`, with that, and with `--mine`, `--machine`, `--pipe` and `--without`. |
| `--hear <file>` | none | Print what [comes back at regular times](#the-hidden-clocks) in a recording, by what kind of clock and when next, and exit. Conflicts with the same flags as `--atlas`, and with that. |
| `--lull <takes>` | none | Do a job in the [lulls](#lulls) of the machine: the command after `--`, which takes so long (`90s`, `20m`, `1h30m`). With `--demo`, `--replay` or `--export-svg` there is no command and the job is only imagined. Needs `--within`; conflicts with every flag that prints something and exits, but `--rehearse`, and with `--try`, `--machine` and `--pipe`. |
| `--within <time>` | none | For `--lull`: it has to be done after so long at the latest. |
| `--whole` | off | For `--lull`: wait for the right moment, but do not pause the job once it has begun. |
| `--learn <file>` | none | For `--lull`: learn the habits of the machine from this recording first. |
| `--rehearse <file>` | none | For `--lull`: print what would have become of such a job in this recording, beside simpler ways and the best there was, and exit. |
| `--backtest <file>` | none | Score the forecasts on a recording beside simpler methods and exit. Conflicts with the same flags and `--inspect`. |
| `--check <file>` | none | Judge a recording by the laws given and exit: status 0 if all were kept, 1 if one was broken, 2 if it could not tell. Conflicts with the same flags as `--backtest`, and with that. |
| `--excerpt <file>` | none | Find the shortest stretch of a recording that [shows a law broken](#the-smallest-story) and exit; `-r` writes it as a recording of its own. Needs one `-l`. Status 1, and no file, if the law was not broken. |
| `--imagine <law>` | none | Make up a [small story that breaks a law](#the-smallest-story) and exit; `-r` writes it as a recording. |
| `--mine <file>` | none | Print the [laws a recording has kept](#unwritten-laws) without being told, for `--laws`, or fill in the `?` of those given with `-l`, and exit. Conflicts with `--laws`, `--without` and the same flags as `--check`, and with that. |
| `-h`, `--help` | none | Print help and exit; `-h` gives one line per flag, `--help` the full text. |
| `-V`, `--version` | none | Print the version and exit. |

</details>

### Environment

omni needs no environment variable; four can change what it does.

<details>
<summary><b>The four variables</b></summary>

<br>

| Name | Default | What it does |
|---|---|---|
| `NO_COLOR` | not set | Any non-empty value turns colour off under `--color auto` and outranks `COLORTERM` and `TERM_PROGRAM`, as [the convention](https://no-color.org) asks. Bold, underline, reverse video and shades carry the meaning instead. |
| `COLORTERM` | not set | A value containing `truecolor` or `24bit` forces 24-bit colour under `--color auto`, even in Apple Terminal; elsewhere 24-bit colour is already the default. |
| `TERM_PROGRAM` | not set | The value `Apple_Terminal` selects the 256-colour palette under `--color auto`, because, as the code's comment says, Apple Terminal mangles 24-bit escapes. The 24-bit support reported for Apple Terminal in macOS 26 is untested here. |
| `OMNI_MONKEY_CASES` | `24` | Number of random sessions in the state-machine test; CI uses 2,000. |

</details>

### Keyboard and mouse

Every action has a key, and <kbd>?</kbd> shows the main ones. With the mouse, click a process row to select it or a chart to seek there. Scroll over the table to move three rows, or over a chart to step one sample.

<details>
<summary><b>Every key, by task</b></summary>

<br>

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
| **Experiments** | |
| <kbd>e</kbd> | find out what the selected process causes; <kbd>y</kbd> or <kbd>Enter</kbd> begins |
| <kbd>Shift</kbd>+<kbd>E</kbd> | show or hide the experiment; while one is being made and in front, end it |
| **The past as land** | |
| <kbd>o</kbd> | show or hide the [land](#the-past-as-land); <kbd>Esc</kbd> leaves it too |
| <kbd>&lt;</kbd> <kbd>&gt;</kbd> · <kbd>PgUp</kbd> <kbd>PgDn</kbd> · <kbd>+</kbd> <kbd>-</kbd> | there: turn round it / rise and sink / nearer and further; a drag turns and raises too |
| <kbd>,</kbd> <kbd>.</kbd> · <kbd>z</kbd> <kbd>Shift</kbd>+<kbd>Z</kbd> · <kbd>0</kbd> | there: rows shorter / longer, twice / half as long, one turn of the rhythm |
| <kbd>c</kbd> <kbd>m</kbd> <kbd>n</kbd> · <kbd>↑</kbd> <kbd>↓</kbd> | there: CPU, memory or network is high / one row back or on |
| <kbd>s</kbd> · <kbd>:</kbd> · <kbd>→</kbd> | there: the sea to the next law's number and at last away / write a law, which it follows / past now, into the forecast |
| **The hidden clocks** | |
| <kbd>b</kbd> | show or hide the [clocks](#the-hidden-clocks) |
| <kbd>↑</kbd> <kbd>↓</kbd> · <kbd>Enter</kbd> · <kbd>o</kbd> | there: which one is asked about / write a law that breaks when it stops / the past as land, folded at its period |
| <kbd>&lt;</kbd> <kbd>&gt;</kbd> · <kbd>PgUp</kbd> <kbd>PgDn</kbd> · <kbd>+</kbd> <kbd>-</kbd> | there: turn / rise and sink / nearer and further |
| **The atlas** | |
| <kbd>a</kbd> | show or hide the map of the programs; there the keys that select, the wheel and a click choose a program, and <kbd>w</kbd>, <kbd>e</kbd> and <kbd>x</kbd> are about the one chosen |
| **Lulls** | |
| <kbd>r</kbd> | show or hide the job of [`--lull`](#lulls); after <kbd>q</kbd> it goes on without the screen |
| **Without a program** | |
| <kbd>w</kbd> | the past without the selected program; again, with every one |
| **Time travel** | |
| <kbd>Space</kbd> | pause / resume |
| <kbd>←</kbd> <kbd>→</kbd> · <kbd>h</kbd> <kbd>l</kbd> | step one dot of the charts, which is a sample unless zoomed out; at the live edge, forward steps enter the forecast |
| <kbd>Shift</kbd>+<kbd>←</kbd> <kbd>Shift</kbd>+<kbd>→</kbd><br><kbd>Shift</kbd>+<kbd>H</kbd> <kbd>Shift</kbd>+<kbd>L</kbd> | step ten |
| <kbd>Home</kbd> | oldest moment kept |
| <kbd>z</kbd> · <kbd>Shift</kbd>+<kbd>Z</kbd> · <kbd>0</kbd> | zoom out / in / back to a dot per sample |
| <kbd>End</kbd> | back to live |
| <kbd>Esc</kbd> | back to live, or else clear the filter, or else put away the panel that was called last |
| <kbd>[</kbd> <kbd>]</kbd> | to the beginning of this or the previous [chapter](#chapters) / of the next |
| <kbd>d</kbd> | go to the past moment most like this one |
| <kbd>f</kbd> | show or hide the forecast, which goes on unseen |
| **Laws** | |
| <kbd>:</kbd> | write a law, with a `?` for a number the past shall fill in; repeal one with `drop 1` or `drop all`; lay down an unwritten one with `keep 1` or `keep all` |
| <kbd>1</kbd> … <kbd>9</kbd> | go back to the last break of that law, then to the one before |
| <kbd>y</kbd> | show [why](#the-smallest-story) the last law up to the moment on display was broken, or put that away |
| <kbd>u</kbd> · <kbd>Shift</kbd>+<kbd>U</kbd> | show or hide the [unwritten laws](#unwritten-laws) / turn the list where it is too long |
| **With several machines** | |
| <kbd>Enter</kbd> · <kbd>1</kbd> … <kbd>9</kbd> | look closely at the selected machine / at that one; there, the digits go back to the breaks of its laws again |
| <kbd>Shift</kbd>+<kbd>M</kbd> · <kbd>Tab</kbd> | back to all of them, at the same moment / on to the next |
| <kbd>:</kbd> | write a law about several, such as `cpu@web > 80 -> cpu@db > 50 within 5s` |
| **View** | |
| <kbd>+</kbd> <kbd>=</kbd> · <kbd>-</kbd> <kbd>_</kbd> | interval up / down |
| <kbd>Shift</kbd>+<kbd>T</kbd> | next theme |
| <kbd>Shift</kbd>+<kbd>C</kbd> | show or hide the chapters and what comes back in them |
| <kbd>v</kbd> | with `--against`: show or hide the differences |
| <kbd>?</kbd> <kbd>F1</kbd> | help |
| <kbd>q</kbd> | quit |
| <kbd>Ctrl</kbd>+<kbd>C</kbd> | quit, from any mode |
| **In the search box** | |
| <kbd>Enter</kbd> | keep the filter |
| <kbd>Esc</kbd> | clear it |
| <kbd>Backspace</kbd> · <kbd>Ctrl</kbd>+<kbd>W</kbd> · <kbd>Ctrl</kbd>+<kbd>U</kbd> | delete a character, a word or the line |
| <kbd>↑</kbd> <kbd>↓</kbd> | move the selection |
| **While writing a law** | |
| <kbd>Enter</kbd> | lay it down, once it can be read |
| <kbd>Esc</kbd> | cancel |
| <kbd>Backspace</kbd> · <kbd>Ctrl</kbd>+<kbd>W</kbd> · <kbd>Ctrl</kbd>+<kbd>U</kbd> | delete a character, a word or the line |
| **In the signal prompt** | |
| <kbd>y</kbd> <kbd>Shift</kbd>+<kbd>Y</kbd> <kbd>Enter</kbd> | SIGTERM |
| <kbd>Shift</kbd>+<kbd>K</kbd> | SIGKILL |
| <kbd>Esc</kbd> <kbd>n</kbd> <kbd>Shift</kbd>+<kbd>N</kbd> <kbd>q</kbd> | cancel |

The help overlay lists all of the first eight groups, those of the land while it is shown, also at 60&nbsp;×&nbsp;16, where it shortens the descriptions. Any key closes it, and <kbd>q</kbd> also quits. The footer names the most useful keys of the moment, as many as fit, and always <kbd>?</kbd>.

- **One place, several panels.** The inspector, the differences, the past without a program, the chapters, the unwritten laws and the experiment share the place beside the table. The one that was called last is in front; <kbd>Esc</kbd> puts it away and shows the one before. That changes nothing else: the charts stay hatched. <kbd>w</kbd> and <kbd>Shift</kbd>+<kbd>E</kbd> first bring their panel back to the front, and end what it shows only when it is there. An experiment that is still going on is not put away. The map covers all of them; a key that is about the table or a panel puts the map away first.

- **Upper and lower case.** Keys are case-sensitive: <kbd>t</kbd> toggles the tree, <kbd>Shift</kbd>+<kbd>T</kbd> changes the theme. omni reads the letter the terminal sends, so with Caps Lock on, <kbd>q</kbd> no longer quits and <kbd>t</kbd> changes the theme.
- **Replays.** `--replay` refuses the interval keys: a replay keeps its recorded cadence unless `--speed` changes it.
- **Experiments.** The interval stays as it is while one is being made.

</details>

<details>
<summary><b>Keys that Apple Terminal keeps for itself</b></summary>

<br>

Apple Terminal's default key table keeps <kbd>Home</kbd>, <kbd>End</kbd>, <kbd>PgUp</kbd> and
<kbd>PgDn</kbd> for scrolling its own window (on a Mac laptop they are <kbd>Fn</kbd> with an arrow),
so they do not reach omni there. The paused footer still offers <kbd>Home</kbd> and <kbd>End</kbd>.

Use instead:

- for <kbd>End</kbd>, <kbd>Space</kbd> or <kbd>Esc</kbd> (back to live);
- for <kbd>Home</kbd>, <kbd>Shift</kbd>+<kbd>←</kbd> held until the cursor reaches the oldest moment;
- for <kbd>PgUp</kbd> and <kbd>PgDn</kbd>, <kbd>↑</kbd> <kbd>↓</kbd> for single rows and <kbd>g</kbd> or
  <kbd>Shift</kbd>+<kbd>G</kbd> for the top or bottom of the table.

</details>

> [!WARNING]
> <kbd>Shift</kbd>+<kbd>K</kbd> both opens the signal prompt and means SIGKILL inside it, so pressing it twice, or holding it, kills the selected process. With Caps Lock on, <kbd>k</kbd> does the same. To stop a process gently, open the prompt with <kbd>x</kbd>.

<details>
<summary><b>More about that key</b></summary>

<br>

Shift locked by Sticky Keys (Shift pressed twice) has the same effect as Caps Lock, because omni cannot tell those letters from shifted ones. The prompt then no longer cancels on <kbd>q</kbd>; <kbd>n</kbd> and <kbd>Esc</kbd> still do. On Windows every signal is a hard kill.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Performance

_All of this costs a mean of 4.0% of one core on a Mac with about 850 processes._

The forecast adds 0.5–0.8&nbsp;ms per sample in the benchmark and 1.5&nbsp;ms on a real process list; the other figures here predate it unless they say so. Criterion benchmarks come first, then live runs; a recording's size on disk is under [Where the bytes go](#where-the-bytes-go).

**Environment.** Apple M4 MacBook Air (`Mac16,12`, 10 cores), macOS 26.6.2, rustc 1.87.0, Criterion 0.5.1, `bench` profile (the release settings), measured 2026-12-21.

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

Time per item: each bar is blue up to the faster run, then pale blue on to the slower one.

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#A9C1F7, #1D4ED8"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.bar-plot-0 rect{fill:#BFDBFE !important;stroke:#BFDBFE !important}.bar-plot-1 rect{fill:#3B74F0 !important;stroke:#3B74F0 !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
xychart-beta horizontal
    accTitle: Benchmark results
    accDescr: Nanoseconds per item, each bar blue to the faster run and pale blue on to the slower. Ring push 5.5 to 6.1. SlidingMax 600 6.6 to 9.3. Welford 7.6 to 13.0. P² p99 10.0 to 18.1. Braille cell 15.7 to 34.4. SpikeDetector 28.3 to 59.0. fuzzy gchrnd 59.0 to 72.2. fuzzy c 63.8 to 86.8.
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

<details>
<summary><b>Every benchmark, both runs</b></summary>

<br>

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
| `Model::update`, forecast off<br><sub>one `Sample` into a 600-sample history; the search for a surge's cause came later and adds about 4&nbsp;µs</sub> | 5.2&nbsp;µs<br>7.0&nbsp;µs |  |
| `Model::update`, forecast on<br><sub>2026-12-29, lowest and highest median of 7 runs, load average 9–28</sub> | 0.45–0.78&nbsp;ms |  |
| full `view` + buffer diff, 120&nbsp;×&nbsp;36<br><sub>1 frame of an unchanged model</sub> | 0.23&nbsp;ms<br>0.33&nbsp;ms |  |
| full `view` + buffer diff, 200&nbsp;×&nbsp;60<br><sub>1 frame of an unchanged model</sub> | 0.94&nbsp;ms<br>0.80&nbsp;ms |  |

</details>

**The past as land.** Closed, it costs nothing. Open, a picture that moves takes 78 to 167&nbsp;ms of processor time in truecolour, shared by all cores; [`overlook.md`](docs/overlook.md#what-was-measured) has the table and what the plain methods take.

**The hidden clocks.** Closed, they cost nothing. Open, a picture takes 10 to 19&nbsp;ms seven or eight times a second, and every so often all signs of life are listened to anew, which takes 56&nbsp;ms for an hour of samples ([`beats.md`](docs/beats.md#what-it-costs)).

**The budget.** On the synthetic workstation at the default 1&nbsp;Hz, the benchmarks put the main thread's work at about 1.5&nbsp;ms per second, terminal write excluded. On a Mac with about 790 processes, a live sample that refreshed every process took 99.0&nbsp;ms on average, on the sampler's own thread.

<details>
<summary><b>What the budget counts, and how it was measured</b></summary>

<br>

On the synthetic workstation (33–46 processes) at the default 1&nbsp;Hz, the main thread spends about 1.5&nbsp;ms per second: one reducer call with its forecast and one full 200&nbsp;×&nbsp;60 frame from the benchmark table. That frame is drawn to a test buffer, so the terminal write is not included. The main thread's time was not recorded on the Mac (the recording did not log the header's frame-time readout). With about 790 processes there, the recording's `collect` field gives the sampler's time alone. A whole live sample (processes, CPU, memory, network, disks and sensors through `sysinfo`) took 99.0&nbsp;ms on average (p50 96.6&nbsp;ms, max 155&nbsp;ms) over the 30 samples that refreshed every process. (They were captured on 2026-12-21, with no load-average reading; the file is not in the repository.) The sample after the 155&nbsp;ms one reused the cached lists and took 0.9&nbsp;ms. That is wall time on the sampler's own thread, which is why the sampler has one; what it costs in CPU is under [omni's own cost](#omnis-own-cost).

</details>

<a name="omnis-own-cost"></a>**omni's own cost, live.** On a Mac with about 850 processes, omni used a mean of 4.0% of one core in an 11.5-minute run at the default 1&nbsp;Hz, UI included. Its memory footprint levelled at 38&nbsp;MiB once the history was full. The forecast came later: on 2,376 recorded samples of about 900 processes it cost 1.5&nbsp;ms of CPU each, 0.15% of a core at 1&nbsp;Hz, and about 1&nbsp;MiB.

<details>
<summary><b>How the two self-cost runs were measured, and what they cannot show</b></summary>

<br>

Several runs on the same Mac measured it; two are described here. The later of them, on about 850 processes, is the _Mac self-cost run_ that later sections cite. In it, the release binary ran live at the default 1&nbsp;Hz in a 200&nbsp;×&nbsp;60 pseudo-terminal for 11.5 minutes, past the 600 samples it keeps. A script that is not in the repository read its CPU time every 30&nbsp;s, as the `time` field of `ps`. Between the readings at 10&nbsp;s and 670&nbsp;s it grew by 26.7&nbsp;s: a mean of 4.0% of one core, about 40&nbsp;ms a second with the UI included. The rate rose over the run: 3.5% over the first 300&nbsp;s and 4.7% over the last 300&nbsp;s; the last two 30&nbsp;s readings gave 6.2% (610–640&nbsp;s) and 4.5% (640–670&nbsp;s). The load average was read only at the end (11.3, 12.0 and 22.4 over 1, 5 and 15 minutes), so the run cannot separate load from history growth, and it did not count how many samples refreshed the process list. Its memory footprint (macOS's `phys_footprint`, read every 30&nbsp;s with `footprint -p`) grew from 6.9&nbsp;MiB after 10&nbsp;s to 38&nbsp;MiB once the history was full; the last two readings, 30&nbsp;s apart, were both 38&nbsp;MiB. A straight line fitted to the readings from 40&nbsp;s to 610&nbsp;s rises about 50&nbsp;KiB per sample, in line with the 56&nbsp;B per process per retained sample of [What the model is made of](#what-the-model-is-made-of).

The earlier run lasted 12 minutes on about 830 processes (1-minute load average 3–8) and was read every 10&nbsp;s from the `%cpu` and `rss` fields of `ps`. It averaged 3.4% of one core in those `%cpu` readings (median 1.2%, peak 35%), which macOS computes as a decaying estimate. Its resident set size (RSS) is no measure of the footprint, because macOS compresses and pages out memory. RSS moved both ways: it grew by about 50&nbsp;KiB per sample to 28&nbsp;MiB at 280&nbsp;s and fell to 15.5&nbsp;MiB 10&nbsp;s later. It stayed between 13.6 and 18.4&nbsp;MiB until 610&nbsp;s and was 25.5&nbsp;MiB at 720&nbsp;s.

</details>

<details>
<summary><b>What the screen says about omni's own cost</b></summary>

<br>

The storage and sensors panel shows the source's time per sample as `collect` (scripted for the synthetic source: 0.64–1.06&nbsp;ms). The header shows the median and the p99 of the frame time while omni runs in a terminal; a headless render draws to no terminal, so it leaves that readout out rather than invent one. The header's `self` CPU and memory belong to the process the source names as the observer. Live, that is this omni. In demo mode and in every synthetic render, including the Gallery's stills, it is a scripted process (0.6–1.0%, 9.4&nbsp;MiB). In a replay it is whichever process the recording's header names: the omni that made a live recording, with the values it had then, or the scripted process for a `synth` or demo recording.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Quality and correctness

_774 tests and five fuzz targets check that the numbers, the recordings, the rewound view, the forecast and the verdicts are right._

The 774 are 738 unit, property and end-to-end tests plus 36 doctests. One, a survey of 200,000 numbers per function, takes minutes and runs only when it is asked for; 30 are about signals, pipes and real processes and exist on Unix only, so Windows runs 744.

```sh
# 738 unit, property and
# end-to-end tests
cargo test --workspace \
  --all-targets --locked
# 36 doctests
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
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#FFFFFF","titleColor":"#FFFFFF","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace","themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}"}}%%
block-beta
    columns 9
    space:3 fz["fuzz · 5 targets<br/>60 s each in CI"]:3 space:3
    space:2 e2e["end-to-end · 47<br/>CLI 24 · replay 1 · state machine 5,<br/>themselves property tests"]:5 space:2
    space prop["property · 94 in-crate<br/>each against an oracle<br/>or an invariant"]:7 space
    unit["unit · 597, plus 36 doctests<br/>hand-picked examples, one function at a time"]:9
    class fz collect
    class e2e io
    class prop core
    class unit tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Here the hues are test levels, not crates: blue unit tests, purple property tests, end-to-end tests
in a cyan outline and teal fuzzing.</sub>

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/diagrams/test-pyramid-dark.svg">
  <img src="docs/media/diagrams/test-pyramid-light.svg" alt="A test pyramid: 597 unit tests and 36 doctests at the base, 94 in-crate property tests above them, 47 end-to-end tests above those and 5 fuzz targets, run for 60 seconds each in CI, at the top.">
</picture>

</details>

### Property tests and their oracles

Every property pits an algorithm against a naive oracle or an invariant. When one fails, `proptest` shrinks the input to a minimal case and saves it in `proptest-regressions/`.

<details>
<summary><b>The 99 properties, by module</b></summary>

<br>

A line gives the module, its properties and, after the arrow, the oracle or the deep dive that explains it.

- [`ring`](crates/omni-core/src/ring.rs): `behaves_like_bounded_deque` → [Rings and sliding windows](#rings-and-sliding-windows)
- [`window`](crates/omni-core/src/window.rs): `matches_brute_force` → [Rings and sliding windows](#rings-and-sliding-windows)
- [`stats`](crates/omni-core/src/stats.rs): `welford_matches_two_pass` · `merge_is_equivalent_to_concatenation` · `ewma_stays_within_observed_range` · `ewm_stats_are_a_weighted_mean_and_variance` → [Moments without storage](#moments-without-storage)
- [`quantile`](crates/omni-core/src/quantile.rs): `estimate_is_bounded_by_extremes` · `markers_stay_sorted` → [Quantiles without samples](#quantiles-without-samples)
- [`analog`](crates/omni-core/src/analog.rs): `distances_equal_brute_force` · `nearest_is_the_best_of_the_local_minima` → [The forecast](#the-forecast)
- [`overlook`](crates/omni-tui/src/app/overlook.rs): `every_place_leads_to_a_sample_and_back` · `islands_are_counted_like_numbers_that_spread` · `the_eye_arrives_however_time_is_cut` → [The past as land](#the-past-as-land)
- [`cells`](crates/omni-lumen/src/cells/tests.rs): `no_grouping_is_better` · `a_glyph_changes_if_and_only_if_it_pays` · `neighbours_mix_what_a_palette_lacks` · `with_a_limit_only_what_goes_together_shares_a_cell` · `a_colour_that_the_palette_has_is_left_alone`, in [`palette`](crates/omni-lumen/src/cells/palette.rs) `no_pair_and_no_pattern_is_better`, and in [`letters`](crates/omni-lumen/src/cells/letters.rs) `no_letter_is_better` → [The past as land](#the-past-as-land)
- [`field`](crates/omni-lumen/src/land/field.rs): `the_surface_keeps_to_its_samples` · `the_surface_has_no_kinks_and_its_normal_is_exact` · `a_ray_hits_where_a_dense_march_does` · `the_first_zero_is_the_first`, in [`horizon`](crates/omni-lumen/src/land/horizon.rs) `a_sweep_finds_the_steepest_look`, in [`camera`](crates/omni-lumen/src/land/camera.rs) `a_point_is_where_its_ray_goes_through` · `a_framed_box_is_in_the_picture_and_only_just` · `no_way_goes_through_the_land`, and in [`trace`](crates/omni-lumen/src/land/trace.rs) `every_scene_is_light_and_every_label_finds_its_sample` → [The past as land](#the-past-as-land)
- [`light`](crates/omni-lumen/src/light.rs): `the_closest_byte_is_found` · `lanes_agree_with_one_at_a_time` · `oklab_and_back` · `the_slope_is_that_of_a_small_step` · `what_no_screen_has_keeps_lightness_and_hue` · `film_keeps_the_hue_and_the_order_of_light` · `a_vivid_colour_keeps_its_lightness_and_hue` → the standard formula; a small step; there and back
- [`real`](crates/omni-maths/src/real/tests.rs): `near_the_standard_library_everywhere` · `swift_ones_are_right_to_seven_digits` → the standard library
- [`chance`](crates/omni-maths/src/chance.rs): `what_lies_between_is_the_area_under_the_density` · `the_two_ends_of_beta_make_up_the_whole` · `a_share_leads_to_a_value_and_back` → [The hidden clocks](#the-hidden-clocks)
- [`pulse`](crates/omni-oracle/src/pulse.rs): `neither_the_beginning_nor_the_unit_changes_what_is_heard` → [The hidden clocks](#the-hidden-clocks)
- [`forecast`](crates/omni-core/src/forecast.rs): `bands_are_nested_and_the_guarantee_holds_on_any_series` · `a_forecast_depends_only_on_what_was_remembered` → [The forecast](#the-forecast)
- [`rhythm`](crates/omni-core/src/rhythm.rs): `differences_equal_their_definition` → [The forecast](#the-forecast)
- [`align`](crates/omni-core/src/align.rs): `no_pairing_is_cheaper` → [Two recordings, lined up](#two-recordings-lined-up)
- [`pyramid`](crates/omni-core/src/pyramid.rs): `every_bucket_covers_its_samples_and_nothing_is_lost` · `a_part_of_a_bucket_ends_where_it_is_told_to` · `joining_late_is_like_having_heard_nothing` · `an_extent_is_what_a_loop_finds` → [Deep time](#deep-time)
- [`history`](crates/omni-tui/src/app/history.rs): `the_whole_past_stays_within_reach` → [Deep time](#deep-time)
- [`law`](crates/omni-core/src/law.rs): `verdicts_equal_their_definition` · `a_law_written_out_reads_back_the_same` · `any_text_is_a_law_or_an_error` → [Laws over time](#laws-over-time)
- [`chapters`](crates/omni-core/src/chapters.rs): `no_division_is_better` → [Chapters](#chapters)
- [`mine`](crates/omni-core/src/mine.rs): `no_level_parts_a_series_better` · `luck_counts_the_shifts_that_would_do` → [Unwritten laws](#unwritten-laws)
- [`blank`](crates/omni-core/src/law/blank.rs): `no_tighter_value_is_kept` → [Unwritten laws](#unwritten-laws)
- [`lull`](crates/omni-core/src/lull.rs): `nobody_plans_better`, `the_deadline_is_kept`, `the_deadline_is_kept_in_moments`, and in [`app/lull.rs`](crates/omni-tui/src/app/lull.rs) `no_deadline_is_missed` → [Lulls](#lulls)
- [`accord`](crates/omni-core/src/accord.rs): `every_shift_is_what_the_definition_says`, and in [`atlas`](crates/omni-core/src/atlas.rs) `no_step_makes_it_worse_and_none_leads_out_of_the_frame` → [The atlas](#the-atlas)
- [`clock`](crates/omni-core/src/clock.rs): `the_true_difference_is_never_ruled_out` · `nothing_false_is_said_about_a_clock_that_somebody_sets`, in [`fleet`](crates/omni-collect/src/fleet.rs) `the_clock_of_a_story_is_found_out`, in [`constellation`](crates/omni-tui/src/app/constellation.rs) `no_order_is_claimed_that_is_not_true` · `what_is_claimed_holds_for_the_work_and_not_only_for_its_samples`, and in [`law`](crates/omni-core/src/law.rs) `whose_a_reading_is_survives_being_written_out` → [Several machines](#several-machines)
- [`law/story`](crates/omni-core/src/law/story.rs): `no_stretch_is_shorter` · `a_part_shows_nothing_that_the_whole_denies` · `what_cannot_be_broken_is_not` → [The smallest story](#the-smallest-story)
- [`trial`](crates/omni-core/src/trial.rs): `false_discoveries_are_as_rare_as_promised` · `intervals_miss_as_rarely_as_promised` → [Experiments](#experiments)
- [`experiment`](crates/omni-tui/src/app/experiment.rs): `a_family_is_everybody_with_the_ancestor` → [Experiments](#experiments)
- [`without`](crates/omni-tui/src/app/without.rs): `nothing_grows_by_what_is_missing`, and in [`law`](crates/omni-core/src/law.rs) `the_two_judges_have_every_reading_between_them` → [Without a program](#without-a-program)
- [`fuzzy`](crates/omni-core/src/fuzzy.rs): `positions_spell_the_needle`&nbsp;· `non_subsequences_never_match` → [Fuzzy search](#fuzzy-search)
- [`braille`](crates/omni-core/src/braille.rs): `line_lights_both_endpoints_and_is_connected` (despite its name, it checks the dot count, not connectivity) → [Braille charts](#braille-charts)
- [`math`](crates/omni-core/src/math.rs): `sqrt_is_correctly_rounded` · `abs_matches_std` → [A correctly rounded square root without std](#a-correctly-rounded-square-root-without-std); `f64::abs`
- [`entropy`](crates/omni-core/src/entropy.rs): `numbers_come_back` · `garbage_is_read_without_harm` → identity; no panic
- [`codec`](crates/omni-core/src/codec.rs): `uvarint_roundtrip` · `mixed_stream_roundtrip` · `decoder_never_panics` → identity; no panic
- [`recording`](crates/omni-collect/src/recording.rs): `arbitrary_sessions_roundtrip` · `very_large_values_come_back_too` · `garbage_never_panics` · `a_forged_frame_never_panics` (128 cases each) → `decode(encode(s)) == s` over whole sessions; no panic. The garbage test cuts a valid file inside its header, so the header is rejected, as truncated or failing its CRC, and no frame is decoded. Only the `decode_recording` fuzz target reaches damaged frames.
- [`verbs`](crates/omni-tui/src/verbs.rs): `words_and_flags_mix_in_any_order` · `typos_are_counted` → the same line in another order; the laws of a distance
- [`state_machine`](crates/omni-tui/tests/state_machine.rs): `random_sessions_preserve_every_invariant` · `random_sessions_with_a_forecast_preserve_them_too` · `random_sessions_on_the_map_preserve_them_as_well` · `random_sessions_on_the_land_preserve_them_too` · `several_machines_that_come_and_go_preserve_theirs` → the invariants under [The reducer under random abuse](#the-reducer-under-random-abuse)

</details>

<a name="the-reducer-under-random-abuse"></a>**The reducer under random abuse.** The state-machine test drives the model with random keystrokes, clicks, scrolls, samples, ticks and terminal resizes, and checks the invariants after every step. CI runs 2,000 such sessions of each of five kinds.

On its first run it found a real bug ([`ca268a8`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/ca268a8)): `bool::then_some` evaluates its argument eagerly, so `rows.len() - 1` underflowed whenever the table was empty. A drawn frame with an empty table, such as a search with no matches, panicked debug builds; release builds do not check for overflow, so they wrapped and then discarded the value. The failing case is now a committed regression seed (`state_machine.proptest-regressions`).

A property that holds 600 times may fail the next time. `verdicts_equal_their_definition` passed in every run until one drew a law, an implication inside an "or" with two spans still open, of which omni said too early that it was certainly tested. The verdict was right, its weight was not. The seed is committed, and the property has since held for 60,000 cases in one run.

<details>
<summary><b>What each session does and checks</b></summary>

<br>

Each session has 1–119 actions on a history of 4–39 samples. A second kind starts from 30–129 samples, so that a forecast is in play, takes 1–79 actions and compares with another recording half of the time. A third begins on the [map](#the-atlas), after 110–259 samples. A fourth looks at the past [as land](#the-past-as-land), with up to 399 samples. A fifth watches several machines that come, go and fall silent. For each kind, a plain `cargo test` runs 24 sessions and one saved regression seed, and CI
runs 2,000, through `OMNI_MONKEY_CASES`.
Clicks and scrolls go through the real hit map of the last rendered frame. After every step the test checks that:

- the cursor never dangles;
- a paused chart shows the cursor, and no sample that has not arrived;
- the view is past now only at the newest sample, by at most 60 samples and with a forecast in hand;
- the selected row _is_ the selected process;
- whoever is selected on the map is on it, and everybody lies inside its frame;
- the theme index stays in range;
- history never exceeds its capacity;
- every retained sample has a standing before every law, and an open one has a due time;
- a process is paused exactly while the experiment says so, and never after it;
- the synthetic workstation is never signalled and its signal prompt never opens;
- only <kbd>q</kbd> quits (the generated actions never include <kbd>Ctrl</kbd>+<kbd>C</kbd>).

Then it draws the frame, so a panic while drawing fails the test too. It always runs on the
synthetic source and draws in 256 colours, checking only that drawing does not panic, so the live-only
signal prompt and kill flow, and the 24-bit colour path, get no random testing.

</details>

### Fuzzing

Five libFuzzer targets feed arbitrary bytes to the parsers, the learnt model and the matcher for 60 seconds each in CI.

<details>
<summary><b>The five targets and how to run them</b></summary>

<br>

CI starts each from an empty corpus (the corpus is git-ignored), so a passing job means 60 seconds without a failure, not broad coverage.

- [`decode_recording`](fuzz/fuzz_targets/decode_recording.rs): _Input:_ arbitrary bytes; half of the inputs carry a valid signature, so the fuzzer gets past it to the header (frame
decoding also needs a header with a valid CRC; coverage was not measured). _Must hold:_ never panic, hang or over-allocate (CI sets no per-input `-timeout`, so a hang shorter than libFuzzer's default of 1,200&nbsp;s would pass).
- [`fuzzy_match`](fuzz/fuzz_targets/fuzzy_match.rs): _Input:_ a needle (≤ 16 characters) and a haystack (≤ 256). _Must hold:_ match iff a naive folded subsequence test matches; positions strictly increase and spell the needle.
- [`law`](fuzz/fuzz_targets/law.rs): _Input:_ a text, and samples with steps of up to 65&nbsp;s. _Must hold:_ the text is a law or an error; a law reads back from its own text; every sample is judged or open, and no verdict is worse at best than at worst.
- [`learned`](fuzz/fuzz_targets/learned.rs): _Input:_ up to four coded samples of arbitrary bits. _Must hold:_ never panic, hang or over-allocate; whatever sample the bits turn into comes back the same when it is written and read again. (It found a load average above 65,536 that did not.)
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

</details>

### End-to-end equivalence

[`replay_equivalence.rs`](crates/omni-tui/tests/replay_equivalence.rs) records a demo session through the real sampler thread, replays the file through a second sampler and requires the two sessions to agree:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Teal is `omni-collect` (the sources and samplers); blue is `omni-tui` (both models and the checks).</sub>

<details>
<summary><b>When the frame counts can differ</b></summary>

<br>

The test allows the replay to stop one frame short and compares the frames both have. That cannot happen, because every frame is written and flushed before it is sent. The opposite can.
The test samples every 1&nbsp;ms, so on a loaded machine up to three more frames can reach the file before `Shutdown` does: two waiting in the events channel and one being sent. The final frame-count
check then fails. On the Apple M4, under load averages
of 20–62, 2 of 86 runs of the test binary failed this way (2026-12-22); no CI run has failed on it.

</details>

### Continuous integration

Every push to `main` and every pull request starts seven jobs ([`ci.yml`](.github/workflows/ci.yml));
the OS and fuzz-target matrices expand them to 11 runs. They build with `RUSTFLAGS=-D warnings`
and `RUSTDOCFLAGS=-D warnings`; the nightly fuzz build clears `RUSTFLAGS`.

One run, [50771616667](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/runs/50771616667) on commit [`5add7fa`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/5add7fa), started at 09:36:54 UTC. Each bar is one job, from start to finish; ✗ marks the one that failed:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#1D4ED8, #FBFAF7"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.bar-plot-0 rect{fill:#5EE7FF !important;stroke:#5EE7FF !important}.bar-plot-1 rect{fill:#0F121F !important;stroke:#0F121F !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
xychart-beta horizontal
    accTitle: Timing of one CI run
    accDescr: no_std, MSRV, Ubuntu and lint finish within half a minute, lint failing. The state machine, bench and Windows take one to two minutes. macOS starts five minutes late and takes one minute. The three fuzz targets run about two minutes each.
    title "Seconds since the first job started"
    x-axis ["no_std", "MSRV", "Ubuntu", "lint ✗", "state machine", "bench", "Windows", "macOS", "fuzz decode", "fuzz fuzzy", "fuzz varint"]
    y-axis "seconds" 0 --> 370
    bar [14, 22, 32, 33, 79, 91, 98, 361, 110, 144, 142]
    bar [4, 5, 4, 5, 15, 4, 0, 301, 3, 16, 4]
```

> [!NOTE]
> The **lint** job failed in all 17 runs on `main` up to [`c7227e1`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/c7227e1), each time on lints that a newer Clippy reports. The code they point at is fixed, and the job now runs on Rust 1.87 instead of the latest stable. Every other job that started has passed.
>
> Live status: [![CI](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml)

<details>
<summary><b>What each job does, the 17 runs, and why there is no Miri job</b></summary>

<br>

The seven jobs:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: CI jobs
    accDescr: A push to main or a pull request starts seven jobs, 19 runs with the matrices. Formatting, Clippy and rustdoc on Rust 1.87. Tests on Ubuntu, macOS and Windows, on each in three parts at once. The state machine with 2,000 sessions under the deep profile. An MSRV check on 1.87. A no_std build of omni-core, omni-maths, omni-lumen and omni-oracle for thumbv7em-none-eabihf. Benchmark compilation. Sixty seconds of fuzzing for each of five targets on nightly.
    push(["push to main<br/>pull request"]) --> lint & test & monkey & msrv & nostd & fuzz & bench
    lint["lint · 1.87<br/>fmt, Clippy pedantic, doc"]
    test["test · Ubuntu, macOS, Windows<br/>in three parts: layers, app, program"]
    monkey["state machine · 2,000 sessions, --profile deep"]
    msrv["MSRV · cargo check on 1.87"]
    nostd["no_std · core, maths, lumen, oracle<br/>for thumbv7em-none-eabihf"]
    fuzz["fuzz · nightly, 60 s each<br/>five targets"]
    bench["bench · every suite compiles"]
```

No run on `main` had passed by [`c7227e1`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/c7227e1), the 17th: every one failed **lint**. The first four, from
[`d8bb3be`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d8bb3be) to [`0639112`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/0639112), stopped on Clippy lints in `omni-core` that
[`7879622`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/7879622) fixed, the next
11 on `needless_range_loop` and the last two on `unnecessary_lazy_evaluations`, which Clippy 1.100
had not reported. Both are fixed now, and the job is pinned to Rust 1.87 like the MSRV check, so a new Clippy cannot turn
an unchanged `main` red.

`test (macos-latest)` never started in six of the 17 ([`d8bb3be`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d8bb3be), [`d02bd26`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d02bd26), [`8c597c9`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/8c597c9), [`3386c00`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/3386c00), [`3600628`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/3600628) and [`c7227e1`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/c7227e1)): it waited 15 minutes for a runner and was cancelled
with no step run. Every other job passed in every run.

There is no Miri job: the omni crates forbid `unsafe`, so Miri would only exercise the
`unsafe` code inside their dependencies ([`282db5d`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/282db5d)).

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Accessibility

_Colour is never the only sign of an event, every action has a key, and a recording can be read as plain text._

| Need | What omni does |
|---|---|
| Colour-independent meaning | Event severity has a glyph as well as a colour (`•` info, `▲` warning, `◆` critical), CPU surges a `▾` on the chart, the selected row a bar and the sort order an arrow. A chapter has a line where it begins, a letter and, where there is room, its name. |
| No mouse | Every action has a [key](#keyboard-and-mouse); the mouse is optional. |
| Plain text | `omni --inspect` summarises a recording without drawing a screen, `omni --contents` tells what went on in it, line by line, and `omni --excerpt` and `--imagine` say in words what a law was broken by, above a picture made of characters. A job of `--lull` without a terminal is told of in lines, too. |
| Light backgrounds | The `paper` theme is made for light terminals; <kbd>Shift</kbd>+<kbd>T</kbd> switches live. |
| Limited colour | A [256-colour mode](#colour-oklab-gradients-and-256-colour-fallback) maps every colour in one pass; with [`NO_COLOR`](#environment) set there is none, and glyphs, bold and reverse video carry the meaning. |
| Small terminals | A [compact layout](#compact-layout) takes over below 120&nbsp;×&nbsp;34; below 60&nbsp;×&nbsp;16 a message gives the minimum size. |
| Less motion | `--still`, or a pause, keeps the land from moving: the eye is at once where it was sent, and nothing else on the screen moves by itself. |
| Slower updates | <kbd>Space</kbd> holds the screen still, <kbd>+</kbd> lengthens the interval to 10&nbsp;s, and `-i` to 60&nbsp;s. |
| Reading this page | Every informative image has alt text, and `prefers-reduced-motion` replaces the moving demo with a still. |

<details>
<summary><b>Where it falls short</b></summary>

<br>

- **Screen readers.** The live view redraws cells and emits no text a screen reader can follow. Nothing is planned for it; the inspect summary is the alternative.
- **Low contrast.** Secondary grey text is 1.7–2.5:1, and CPU% and temperatures fall below 4.5:1 in places. Events after the time cursor fade to as little as 1.1:1.
- **The land is a picture.** Its label, its summits and the moment chosen are text, but its shape is not told in words; the charts and `--inspect` give the same numbers.
- **Colour-only cues.** The core heatmap shows load by colour, with only the busiest core named in text. The time cursor is a faint tint. Without colour (`NO_COLOR`) the heatmap uses shades and the cursor reverse video.
- **Motion.** Pausing holds the panels, the charts and the heatmap; only the forecast beside them fills in. The REC dot alternates on every sample and cannot be turned off.
- **Mouse capture.** No flag turns it off, so selecting text needs the terminal's bypass key.
- **Short-lived messages.** The result of a refused signal shows only in the footer, for about 4&nbsp;s.

</details>

[`accessibility.md`](docs/accessibility.md) has the full record: every need, every contrast figure and how the diagrams on this page are described.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Design decisions

_Twenty choices shape the code; each names why it was made, what it costs and what holds it._

- **Algorithms in a `no_std`, dependency-free crate.** _Why:_ testable in isolation, portable, no supply chain. _Cost:_ `sqrt` and `floor` written by hand (`core` lacks them; omni's own `abs` and `clamp`, which maps NaN to the lower bound, are choices, not costs). _Held by:_ CI's no_std job and the `sqrt` property test; nothing automated checks that the crate has no dependencies.
- **No async runtime.** _Why:_ one sampler thread and one UI loop waiting in `select!` need no
executor. The prototype's manifest listed tokio, but its code never used it, and [`122ad36`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/122ad36) removed it
(see [History](#-history)). _Cost:_ each new input needs its
own thread or channel. _Held by:_ nothing automated; `Cargo.lock` lists no tokio.
- **`sysinfo` on every platform.** _Why:_ one crate reads processes, CPU, memory, network, disks and sensors on macOS, Linux and Windows. _Cost:_ listing every process means refreshing every process. On a Mac with about 790 of them a refresh takes about 99&nbsp;ms, the longest step in a sample. _Held by:_ `live_snapshot_is_plausible`, which CI runs on all three systems; nothing checks the network, disk or sensor readings.
- **One pure reducer.** _Why:_ every state change goes through `Model::update`, and `view` only reads the model, so the state-machine test, `--export-svg` and replay drive the same code as a live session. _Cost:_ side effects (signals, interval changes, quitting) come back from `update` as values the runtime carries out, and a signal's outcome returns as one more message (`Msg::Signalled`). _Held by:_ `kill_flow_targets_the_process_chosen_before_the_resort` and `interval_steps_through_presets_and_emits_effects`, which check the effects `update` returns; `random_sessions_preserve_every_invariant` checks the model's invariants.
- **Sampling on its own thread.** _Why:_ a slow `sysinfo` refresh never blocks a key. _Cost:_ a second thread and two channels; the events channel holds two snapshots, so a stalled UI pauses sampling and recording ([The sampler thread](#the-sampler-thread)). _Held by:_ the structure of [`runtime.rs`](crates/omni-tui/src/runtime.rs), whose main loop waits only on channels. `drop_never_deadlocks_even_when_the_ui_stops_reading` holds the shutdown side.
- **Quantisation at the source.** _Why:_ a recording loses nothing the screen showed, so replay equals live, with rare exceptions ([Known limits](#replay-exceptions)). _Cost:_ values stored to 0.01% and 0.1&nbsp;°C. _Held by:_ replay equivalence, `roundtrip_is_bit_exact`, `records_what_it_emits` and `replays_frames_with_recorded_cadence`, which all fail if `quantize_pct` stops rounding.
- **A sequence number as the cursor.** _Why:_ survives eviction and new samples. _Cost:_ a lookup on every read of the shown sample, and a re-seek when the cursor's own sample is evicted. _Held by:_ `evicted_cursor_is_clamped`, `the_whole_past_stays_within_reach` and the state machine, for the lookup; nothing holds a paused cursor in place under eviction (see [Untested decisions](#untested-decisions)).
- **Coarser, never gone.** _Why:_ the question about lunch comes after lunch, so every scale has to be kept before anyone asks for it. _Cost:_ about 45% more snapshots after a day at the default settings, and an older dot that leads only to its busiest moment. _Held by:_ `every_bucket_covers_its_samples_and_nothing_is_lost` and `the_whole_past_stays_within_reach`.
- **A second process does the pausing.** _Why:_ whoever stops a program must outlive omni long enough to let it go, even after `kill -9`. _Cost:_ another `omni` in the process list once an experiment has begun, and a small protocol between the two. _Held by:_ the four tests in [`warden.rs`](crates/omni-tui/tests/warden.rs) and those in [`hold.rs`](crates/omni-collect/src/hold.rs).
- **Two numbers where one would be a guess.** _Why:_ a counterfactual with a single number looks precise and cannot be checked; a range says how much the samples settle. _Cost:_ "unclear" is a frequent answer, above all for memory, heat and full machines. _Held by:_ `the_two_judges_have_every_reading_between_them` and `cpu_time_that_is_in_no_row_may_have_been_its_own`.
- **Whole snapshots in the history.** _Why:_ any retained moment is drawn straight from its own snapshot, so the past and the present go through the same view code. _Cost:_ about 56&nbsp;B per process per retained sample, against about a tenth of a byte in a recording. _Held by:_ the history's type (`Ring<Arc<Snapshot>>`, [`history.rs`](crates/omni-tui/src/app/history.rs)) and `time_travel_pins_a_moment_while_data_keeps_flowing`.
- **A forecast that is guarded, not trusted.** _Why:_ no model fits every machine, so the promise rests on counting misses, not on the model. _Cost:_ after a run of misses a band can grow to the whole scale, and on real load two unguarded methods scored about the same. _Held by:_ `the_guarantee_survives_an_adversary_who_sees_every_band` and a property test on arbitrary series. Two tests hold the bands' narrowness, on a constant load and on a rhythm; nothing holds it on real load.
- **The order of events rests on one clock.** _Why:_ a far clock may be wrong, slewed or set at any moment, so nothing that is called certain may depend on it. _Cost:_ a range of two to four intervals where a trusted clock would give a point, and "too close to tell" for what lies within it. _Held by:_ `no_order_is_claimed_that_is_not_true` and `what_is_claimed_holds_for_the_work_and_not_only_for_its_samples`.
- **Laws are judged once, in the order of time.** _Why:_ a monitor that never looks back costs the same after an hour as after a minute, and one that waits for its future never has to take a verdict back. _Cost:_ a law about the next minute is answered a minute late, unless it is certain before. _Held by:_ `verdicts_equal_their_definition`, against loops over every sample, and `a_law_laid_down_late_judges_the_past_as_if_it_had_been_there`.
- **Scoring before learning.** _Why:_ a spike cannot hide in its own baseline. _Cost:_ every sample is then learned, the flagged one included, so a level that stays high becomes the new baseline. A compile storm also widens each core's spread for tens of samples. _Held by:_ the `SpikeDetector` doctest, which flags a 50-point jump after calm samples, and `drops_need_bidirectional_mode`.
- **A model of the machine instead of a general compressor.** _Why:_ no dependency, every sample readable as soon as it is written, half the size of `xz -9e`, and the same model measures surprise. _Cost:_ writing and reading take 10 to 25 times as long as in version 1 (still about 50&nbsp;µs a sample of the demo), a key frame every 600 samples is dear, and nobody can read a coded sample by eye. _Held by:_ `the_second_version_is_what_it_was`, `arbitrary_sessions_roundtrip`, `wherever_it_is_cut_every_whole_frame_comes_back`.
- **One `write_all` and flush per frame.** _Why:_ if omni crashes, at most one partial frame is left. _Cost:_ a syscall per sample. omni does
not `fsync`, so a power loss or kernel panic can lose what the OS had not yet written. _Held by:_ no test directly; `truncated_recording_recovers_intact_frames` checks only the reader side, on a file cut short in memory.
- **Hand-written widgets.** _Why:_ ratatui's `Chart`, `Canvas` and `Sparkline` cannot shade a body under a Braille crest or merge neighbouring cores' heatmap rows by maximum. _Cost:_ about 495 lines of widget code, plus about 980 lines of panel drawing and layout in `src/ui/`. _Held by:_ 9 widget and 15 view unit tests, none of which holds the merge by maximum.
- **`(pid, start_time)` as identity.** _Why:_ a re-sort or a new process cannot redirect a signal or the selection, and PID reuse is caught
unless it happens within the same second ([the PID-reuse limit](#signals-that-guard-against-pid-reuse)). _Cost:_ a start-time lookup before signalling. _Held by:_ `only_signals_the_original_process` for signals and `selection_follows_identity_across_resorts` for a re-sorted selection; nothing holds the selection against a reused PID.
- **A `deep` profile, and no Miri.** _Why:_ release-speed runs that still trap on overflow and debug assertions; Miri checks for undefined behaviour, which forbidden `unsafe` rules out in omni's own code ([Continuous integration](#continuous-integration)). _Cost:_ a third build profile. _Held by:_ the CI [state-machine job](#the-reducer-under-random-abuse), which runs under it; nothing checks the profile's settings.

<details>
<summary><b>Longer notes on six of these decisions</b></summary>

<br>

- **`sysinfo` on every platform.** Processes, disks and sensors share one 900&nbsp;ms gate; the split of the 99&nbsp;ms between them was not measured. In the Mac self-cost run, omni as a whole used about 40&nbsp;ms of CPU a second. The two figures come from different runs; together they suggest that most of a refresh's wall time is spent waiting, not computing, but this was not measured. omni already asks for only CPU and memory per process. Disks and sensors could be refreshed less often, but they share the process gate. The test checks the memory total, the core count, the PID order and that omni sees itself.
- **Sampling on its own thread.** The main loop has one exception to waiting on channels: one process's start-time check before a signal. A regression in the shutdown hangs its test rather than failing it. No test times a slow refresh against a key.
- **Quantisation at the source.** Recordings are lossless for every integer field and for every percentage, load average and temperature ([Quantised at the source](#quantised-at-the-source)). `arbitrary_sessions_roundtrip` holds the codec's losslessness on values that are already quantised, PIDs that come back with another program behind them included.
- **Whole snapshots in the history.** The Mac self-cost run's footprint grew by 31&nbsp;MiB, from 6.9 to 38&nbsp;MiB, while 600 samples of about 850 processes filled the history; the 56&nbsp;B model accounts for about 27&nbsp;MiB of it. The time-travel test checks the behaviour, not the representation.
- **Scoring before learning.** A burst is flagged once and its remaining samples arrive in the refractory period. The widened spread is the main reason the runaway-core detector misses about two thirds of the 51 seed-1 runaways it is allowed to report. In experiments outside the repository, skipping just the flagged sample when learning changed nothing. Not learning any value above the threshold caught 44 of those 51, but a lasting change of level was then never learned and was reported again after every refractory period. `detects_cpu_surge_once_and_marks_chart` passes in either order; `a_surge_is_as_bad_as_it_is_high_and_a_new_level_is_soon_the_usual_one` holds that every sample is learnt, and `a_third_of_the_lone_cores_of_the_demo_are_found_and_no_others` holds the 17 that are found.
- **Hand-written widgets.** The counts leave out tests, comments and blank lines: `widgets.rs` has 392, `omni-core`'s `braille.rs` 104, and the 980 are `view` and the `draw_*` functions. Merging by minimum passes the suite. SVG export is checked for determinism and, in two `svg.rs` tests, for escaping, `textLength` and the full and eighth blocks' rectangles. It is not checked against a stored image or for `▖`.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Lineage

_omni stands on published work._

The module documentation of most algorithms names its source; this table names all of them.

| Work | What this project takes from it |
|---|---|
| **1935** · Fisher, _The Design of Experiments_[^fisher] | Coins that decide, and a test that rests on nothing else<br>`trial::judge` |
| **1939** · Ville, the notion of a collective[^ville] | A bet that chance cannot win, however often one looks<br>`Ear::evidence` |
| **1948** · Shannon, the mathematical theory of communication[^shannon] | Information as −log₂ of a probability<br>`Scale`, `Surprise` |
| **1957** · Bellman, _Dynamic Programming_[^bellman] | What is best now, from what is best later<br>`lull::Plan` |
| **1960** · Kalman, linear filtering and prediction[^kalman] | Period and phase, learned from beat to beat<br>`pulse::listen` |
| **1962** · Welford, corrected sums of squares[^welford] | One-pass mean and variance<br>`Welford` |
| **1965** · Bresenham, control of a digital plotter[^bresenham] | Integer line rasterisation<br>`braille` lines |
| **1965** · Cooley and Tukey, the fast Fourier transform[^fft] | The correlation at every shift at the price of one<br>`Accords` |
| **1966** · Moore, interval analysis[^moore] | Reading a range at the end that counts<br>`Law::between` |
| **1969** · Hartigan, typical values[^hartigan] | Intervals from the means of all groups of pairs<br>`trial::judge` |
| **1972** · Winkler, interval estimation[^winkler] | A score for bands: width plus a charge per miss<br>`backtest` |
| **1975** · Hirschberg, common subsequences in linear space[^hirschberg] | An optimal alignment without its table<br>`align` |
| **1977** · de Leeuw, majorisation for scaling[^smacof] | A map that no step makes worse<br>`atlas::Layout` |
| **1978** · Sakoe and Chiba, dynamic programming for spoken words[^dtw] | Pairing two series that differ in pace<br>`align` |
| **1979** · Chan, Golub and LeVeque, pairwise sample variances[^chan] | Parallel combination of moments<br>`Welford::merge` |
| **1979** · West, updating mean and variance estimates[^west] | Incremental weighted variance<br>`EwmStats` |
| **1979** · van Leer, conservative difference schemes[^minmod] | Slopes that invent no peak<br>`Field` |
| **1979** · Otsu, a threshold from a histogram[^otsu] | The level between two groups<br>`mine::split` |
| **1984** · Marzullo, time in a distributed system[^marzullo] | A clock as a range that holds the truth<br>`Clock`, `Range` |
| **1985** · Jain and Chlamtac, the P² algorithm[^p2] | Quantiles without storing observations<br>`P2Quantile` |
| **1987** · Witten, Neal and Cleary, arithmetic coding[^arith] | Codes as short as the probabilities allow<br>`BitWriter` |
| **1987** · Lorensen and Cline, marching cubes[^mc] | Contour lines, cell by cell<br>`ui::atlas` |
| **1990** · Davison and Smith, exceedances over thresholds[^pot] | How rare an agreement is that nothing has reached before<br>`Accord::chance` |
| **1990** · Manski, bounds on treatment effects[^manski] | A range where the data cannot decide<br>`Without` |
| **1990** · Koymans, metric temporal logic[^mtl] | Time words with a span<br>`Law` |
| **1993** · Westfall and Young, resampling for many tests[^maxt] | One error rate for all programs at once<br>`trial::judge` |
| **1993** · Nishita et al., the earth and its atmosphere[^nishita] | The colours of a sky, from scattering<br>`Sky` |
| **1995** · Benjamini and Hochberg, the false discovery rate[^bh] | Few flukes among many pairs<br>`mine::discoveries` |
| **1997** · Freund, Schapire, Singer and Warmuth, experts that specialise[^sleeping] | Experts that may sit a lesson out<br>`Forecaster` |
| **1998** · Herbster and Warmuth, tracking the best expert[^fixedshare] | A share of weight handed round after each lesson<br>`Forecaster` |
| **2002** · Zeller and Hildebrandt, delta debugging[^dd] | The same wish for the smallest failing case. There it is found by trial and may not be the smallest; here every stretch that could be shorter is ruled out<br>`Law::excerpt` |
| **2005** · Mahoney, context mixing (PAQ)[^paq] | Many small models, mixed by online logistic regression<br>`Predictor` |
| **2005** · Vovk, Gammerman and Shafer, conformal prediction[^conformal] | How much room a limit needs<br>`mine::room` |
| **2008** · Tevs, Ihrke and Seidel, maximum mipmaps[^maxmip] | Rays that pass over what they cannot touch<br>`Field::cast` |
| **2009** · Finch, incremental weighted mean and variance[^finch] | The exponentially weighted form of that variance<br>`EwmStats` |
| **2009** · Fainekos and Pappas, robustness of temporal logic[^robust] | By how much a law held, not only whether<br>`Verdict` |
| **2010** · Timonen and Westerholm, height field self-shadowing[^horizons] | Horizons in time proportional to the samples<br>`Horizons` |
| **2011** · Asarin, Donzé, Maler and Nickovic, parametric temporal logic[^pstl] | A law with a blank, filled by halving<br>`Blank` |
| **2012** · Killick, Fearnhead and Eckley, change points at linear cost[^pelt] | The best division of a stream, with beginnings struck off for good<br>`Chapters` |
| **2014** · O'Neill, PCG[^pcg] | Permuted congruential generator<br>`rng::Pcg32` |
| **2014** · Steele, Lea and Flood, splittable generators[^splitmix] | SplitMix64 finaliser<br>`rng::mix64` |
| **2019** · Lemire, random integers in an interval[^lemire] | Multiply-shift with rejection<br>`rng` bounded integers |
| **2020** · Ottosson, OKLab[^oklab] | A perceptual colour space<br>`ui::theme` gradients, `cells::fit` |
| **2021** · Gibbs and Candès, adaptive conformal inference[^aci] | A band steered by its own misses<br>`Guard` |
| **2022** · Wang and Ramdas, false discoveries with e-values[^ebh] | How much each of many bets has to win<br>`pulse::bar` |
| DWARF, Protocol Buffers and IEEE 802.3 | LEB128 varints, zig-zag signed coding and reflected CRC-32 (0xEDB88320)<br>`codec` |
| Hawthorn, fzy[^fzy] | Optimal fuzzy alignment and its bonuses<br>`FuzzyMatcher` |
| Riemersma, CompuPhase, "Colour metric"[^redmean] | A low-cost weighted colour distance ("redmean")<br>`theme::to_ansi256` |
| The Elm Architecture[^elm] | Model · update · view<br>`app` |
| The Linux scheduler's load average | 1-, 5- and 15-minute exponential decay<br>`synthetic` load averages |
| The PNG specification[^png] | The `0x89` high-bit signature byte<br>`recording::MAGIC` |

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Codebase

_The six crates and the fuzz targets hold 142 Rust files, and nearly a third of their code lines are tests._

Tests are 17,364 of 47,446 code lines, blanks and comments aside; the capture tool under `docs/media/tools` is not counted. No line is `unsafe`: each library crate declares `#![forbid(unsafe_code)]`, and the workspace's lint table forbids it in every workspace crate, the binary included. The fuzz crate sits outside the workspace and has no unsafe code. `omni-core` has no dependencies outside its tests and benchmarks. [`codebase-map.md`](docs/codebase-map.md) lists every file. The lines by kind, comments and blanks included:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#1D4ED8"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"xyChart":{"height":300},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.bar-plot-0 rect{fill:#5EE7FF !important;stroke:#5EE7FF !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
xychart-beta horizontal
    accTitle: Lines of Rust by kind
    accDescr: Of 58,772 lines, 29,141 are library and binary code, 17,364 test code, 7,259 comments and 4,067 blank lines. The benches, the synth example and the fuzz targets hold the other 941.
    title "The 58,772 lines of Rust, by kind"
    x-axis ["code · 29,141", "tests · 17,364", "comments · 7,259", "blank · 4,067", "bench, fuzz · 941"]
    y-axis "lines" 0 --> 29500
    bar [29141, 17364, 7259, 4067, 941]
```

<details>
<summary><b>Code lines by crate, and how they were counted</b></summary>

<br>

| Part | Files | Code |
|---|---:|---:|
| `omni-core` source | 28 | 5,068 |
| `omni-core` tests (inline) |  | 3,104 |
| `omni-maths` source | 12 | 780 |
| `omni-maths` tests (inline) |  | 556 |
| `omni-lumen` source | 16 | 2,621 |
| `omni-lumen` tests (inline) |  | 1,353 |
| `omni-oracle` source | 2 | 385 |
| `omni-oracle` tests (inline) |  | 249 |
| `omni-collect` source | 12 | 3,899 |
| `omni-collect` tests (inline) |  | 1,398 |
| `omni-tui` source | 52 | 16,388 |
| `omni-tui` tests (6 files + inline) | 6 | 10,704 |
| benches (6), the `land`, the `hearing` and the `synth` example | 9 | 841 |
| fuzz targets | 5 | 100 |
| **total** | **142** | **47,446** |

<sub>Counted by a small script: a line is test code if it is in `tests/` or at or after a top-level `#[cfg(test)]` or `#[cfg(all(test, …))]` in a source file, or in one that holds only tests. (Every test module here is the last item of its file.) A line whose trimmed text starts with `//` is a comment.</sub>

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Development

_These are the commands CI runs, so a change can be checked locally before it is pushed._

CI runs `fmt`, Clippy and rustdoc on Rust 1.87, the MSRV; a newer Clippy may flag more. CI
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
  -p omni-maths -p omni-lumen \
  -p omni-oracle \
  --release --locked \
  --target thumbv7em-none-eabihf
# benchmarks compile
cargo bench --workspace \
  --no-run --locked
```

| Profile | Settings | Used for |
|---|---|---|
| `release` | fat LTO, 1 codegen unit, stripped | the binary |
| `bench` | release with `debug = true`, not stripped | Criterion |
| `deep` | release without LTO, 16 codegen units, overflow checks and debug assertions on | long randomised test runs |

The `release` binary is 4,136,128&nbsp;bytes (3.9&nbsp;MiB) on macOS arm64 with rustc 1.87, built with:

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

_omni's git history runs from a single-crate prototype, `system_monitor_core`, to six crates._

| Date&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp; | Commit | What changed |
|---|---|---|
| 2026-12-18 | [`17cb99f`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/17cb99f)<br>[`5df2467`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/5df2467) | the `no_std` crate begins: rings, maths, moments, quantiles, windows and spike detection (both titled "-") |
| 2026-12-18 | [`24f0a30`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/24f0a30) | Braille, the varint codec, number formats, fuzzy search and the RNG; the collector's model and live source (titled "-") |
| 2026-12-18 | [`9f79241`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/9f79241) | sources, the sampler thread and the `.omni` codec |
| 2026-12-18 | [`f966645`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/f966645) | history, the process table and the themes in `omni-tui` (titled "-") |
| 2026-12-18 | [`17f4f38`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/17f4f38) | the terminal screens, one reducer behind them |
| 2026-12-18 | [`82c78fc`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/82c78fc) | the replay test, CLI tests and libFuzzer targets |
| 2026-12-18 | [`7a839f6`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/7a839f6) | the single-crate prototype removed |
| 2026-12-18 | [`ca268a8`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/ca268a8) | the state-machine test; the empty-table underflow fixed |
| 2026-12-18 | [`cace3ad`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/cace3ad) | the `deep` profile and its CI job |
| 2026-12-18 | [`d8bb3be`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/d8bb3be) | recording size measured on a real machine |
| 2026-12-21 | [`7879622`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/7879622) | fixes for a newer Clippy and Cargo in `omni-core`, `omni-tui` and the tests; an unused manifest field dropped |

The single-crate prototype took 39 commits from 2025-12-19 to 2026-12-16. The three-crate rewrite, with a first README and CI, took 20 commits on 2026-12-18.

<details>
<summary><b>More on the prototype and the commit titles</b></summary>

<br>

After the initial commit (LICENSE only), the prototype took 32 commits on 2025-12-19, 5 on 2026-01-05 and 2 on 2026-12-16. It already sampled on a plain thread and sent over crossbeam-channel; its manifest also listed tokio, parking_lot and chrono, which no source file ever used.

The first of the two commits on 2026-12-16, [`122ad36`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/122ad36), dropped those three and the prototype's direct crossterm&nbsp;0.29. That left the crossterm&nbsp;0.28 that ratatui&nbsp;0.29 brings in, and parking_lot is still in the lockfile through it.

The present README and fixes for a newer Clippy and Cargo followed from 2026-12-21. Most commits are titled only "-", and [`03169ca`](https://github.com/667700996/Mk.03-Rust-SystemMonitor/commit/03169ca), titled as the `no_std` core crate, changes only `Cargo.lock`; the table therefore says what the main commits add.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Roadmap

_The next work is safer recording and a test for every detector; the limits behind it are listed first._

### Known limits

These are the limits that matter most when you decide whether to use omni:

- **Run by hand only on macOS.** CI runs the test suite on Linux and Windows too, but nobody has yet used the live screen there.
- **Forecasts reach 60 samples and cover two metrics.** Only CPU and memory have bands. On a load where nothing repeats, a plain range of the usual values is a little better ([details](#limit-forecast)).
- **Detectors are tuned by hand.** Their thresholds are constants, not configurable and not tuned on real telemetry.
- **History lives in memory.** Time travel ends with the session; only a [recording](#-the-omni-session-format) outlives it. Each sample kept whole takes about 56&nbsp;B per process.
- **Some keys are dangerous.** <kbd>Shift</kbd>+<kbd>K</kbd> twice kills the selected process.
- **Installing needs a Rust toolchain.** There are no prebuilt binaries.

The full list names the file each limit lives in, where there is one. A limit without an entry under [Next](#next) has no planned fix.

<a name="limit-forecast"></a><a name="limit-detector-constants"></a>

<details>
<summary><b>The forecast: 6 limits</b></summary>

<br>

- **Which periods it knows.** 20 to 300 samples, seen at least twice. A slower rhythm is left to the twins, and one that drifts by a few samples has no period at all. Source: [`rhythm.rs`](crates/omni-core/src/rhythm.rs).
- **Irregular load.** Where nothing repeats, the twins help little, and the usual range scores 8–10% better. The rhythm expert costs up to 2% there, and up to 4% when the gaps vary by ten samples.
- **Memory.** On two of the three real recordings, two unguarded one-line methods beat omni's memory bands; on the third, one did.
- **What the bound does not say.** It holds per horizon, counted from the start of the session, and the band keeps it by growing to the whole scale if it must. Sixty samples ahead, it allows 74 misses before it means much.
- **Samples, not seconds.** The reach is 60 samples: a minute at 1&nbsp;Hz, 15&nbsp;s at 4&nbsp;Hz. A forecast learns from at most the last 600 samples, however long `--history` is.
- **The program list.** It needs three separate similar episodes. On the Mac recordings it never beat "the same as now", so omni showed that instead.

</details>

<details>
<summary><b>Detection: 3 limits</b></summary>

<br>

- **Hand-set detector constants.** The detectors' spans (which also set their warm-ups), z thresholds, noise floors, refractory periods and fixed lines (the 60% runaway gate, the 90% critical line, the 90/85% memory band) are hand-set constants. They are not configurable and were not tuned on real telemetry (see [Anomaly detection](docs/habits.md#anomaly-detection)). The Mac recording (32 frames) is shorter than the CPU detector's 45-sample warm-up, and the Mac runs that measured omni's own cost recorded only omni's own CPU time and memory, not its event journal. Source: [`events.rs`](crates/omni-tui/src/app/events.rs).
- **Smaller anomalies after a storm.** After a compile storm the detectors' widened spread hides smaller anomalies. The runaway-core detector catches about a third of the planted runaways it is allowed to report (those with a sample whose total is under 60%, as [The synthetic workstation](docs/streams.md#the-synthetic-workstation) explains). Source: [`events.rs`](crates/omni-tui/src/app/events.rs).
- **The program a surge names.** It is the one that rose the most, which is not proof that it began it. Programs are told apart by name only. In a 4&nbsp;Hz recording of a Mac at work, all five listed surges were explained by less than half, because omni cannot read every process. Source: [`cause.rs`](crates/omni-tui/src/app/cause.rs).

</details>

<a name="replay-exceptions"></a><a name="limit-whole-file"></a><a name="limit-truncated"></a><a name="limit-surprise"></a>

<details>
<summary><b>Recordings, replay and surprise: 9 limits</b></summary>

<br>

- **Old recordings pile up.** Recording to a file that is there already moves the old one to the same name with a `~`, or `~2` and so on if that is taken, and says so at the end. omni never deletes one. Where a file cannot be moved, such as in a folder that cannot be written to, it refuses to record. Source: [`headless.rs`](crates/omni-tui/src/headless.rs).
- **Replay exception, very large values.** In a file of version 1, values from 65,536.02 to 83,886.02 (a CPU% on a host with more than 655 logical cores, or such a load average on any host) can come back one 0.01 step high, from a tie between the two `f32` roundings. Source: [`recording.rs`](crates/omni-collect/src/recording.rs).
- **Whole files in memory.** Inspecting and replaying a recording both read the whole file into memory (the statistics themselves are streaming). A day of the demo is 6.6&nbsp;MiB. Source: [`headless.rs`](crates/omni-tui/src/headless.rs), [`replay.rs`](crates/omni-collect/src/replay.rs).
- **Damage reported as truncation.** A damaged frame length (the CRC covers only the payload) that points past the end is reported as `Truncated`, not `Corrupt`: it looks exactly like a file that was cut short. How many bytes could not be read is right all the same. Source: [`recording.rs`](crates/omni-collect/src/recording.rs).
- **Reading begins at a key frame.** In version 2 every 600th sample is one, so damage can cost up to 600 samples. A version 1 file has none: it is read from its start, and only to the first damage. Source: [`recording.rs`](crates/omni-collect/src/recording.rs).
- **Smaller files take longer to read.** Every bit is predicted again on the way back, about 90&nbsp;µs for a sample of 900 processes. [Several cores](#reading-ahead) make up for part of it. `--inspect` weighs every moment too, one after the other, and still takes some ten seconds for a day of the demo. Source: [`learned.rs`](crates/omni-collect/src/learned.rs).
- **Surprise means rare, not bad.** What has gone on for a while is expected, so a slow leak soon brings no surprise. A program that a second one looks like by name shares its habit. After 65,536 different names the model starts anew. Source: [`surprise.rs`](crates/omni-tui/src/app/surprise.rs).
- **Very large machines.** A recording takes at most 262,144 processes in a sample and as many letters in a name; beyond that writing stops with an error. Source: [`learned.rs`](crates/omni-collect/src/learned.rs).
- **What a comparison can line up.** Two recordings are matched by total CPU alone, from a common start. Work that was moved to another place in the run is not found, and long quiet stretches may be matched a little early or late. It works on finished recordings, not on a live machine. Source: [`reference.rs`](crates/omni-tui/src/app/reference.rs).

</details>

<a name="limit-chapters"></a>

<details>
<summary><b>Chapters: 6 limits</b></summary>

<br>

- **CPU and network only.** A chapter is what programs used of the CPU and how busy the network was. Work that waits for a disk, or fills the memory slowly, is not told apart from quiet. Source: [`chapters.rs`](crates/omni-tui/src/app/chapters.rs).
- **Short work is swallowed.** One busy core has to go on for 42&nbsp;s and three for 10&nbsp;s to be a chapter of their own, and nothing shorter than 6&nbsp;s ever is. Source: the same file.
- **Two things at once are one chapter.** A build during a download is named after both or after the larger; it is not taken for a build and a download. Source: the same file.
- **The price was chosen by hand.** It was tried on the demo and on recordings of one Mac. Another machine may want coarser or finer chapters, and there is no flag for it. Source: the same file.
- **The best division, up to 512 beginnings.** After about eight minutes in which nothing at all could be ruled out, only a part of the older beginnings is kept, so a cut far back in a very even stretch may not be at the very best place. Source: [`core/chapters.rs`](crates/omni-core/src/chapters.rs).
- **It begins where the samples begin.** Opened with `--at`, a replay reads only the last samples before that moment, so letters and usual lengths are those of that part. `--contents` always reads all. Source: [`headless.rs`](crates/omni-tui/src/headless.rs).

</details>

<a name="limit-customs"></a>

<details>
<summary><b>Unwritten laws: 8 limits</b></summary>

<br>

- **The past is no promise.** A mined law says what was so. The first big build of the year breaks it, and should not alarm anybody. The panel shows how the laws of one half fared in the other; that is all the evidence there is. Source: [`customs.rs`](crates/omni-tui/src/app/customs.rs).
- **Laws about two are the weakest.** In the demo a third of them were broken later. They are given the same room as the others, and those about pairs of programs have no say in how much that is. Source: the same file.
- **Together is not because.** Two programs that always work at the same time may both be set off by a third. Source: the same file.
- **Friends take time.** The more programs are busy, the more pairs there are and the longer the past must be before one of them stands out: with nine busy programs some fifty minutes, at a sample a second. Two that always work at the same distance on the same clock may never. Source: [`mine.rs`](crates/omni-core/src/mine.rs).
- **It takes ten occasions.** Five in each half, seen from beginning to end, of a program that is among the 24 busiest and is clearly on or off. A program that always works at half speed has only its limits. Source: [`customs.rs`](crates/omni-tui/src/app/customs.rs).
- **Two hours, live.** A live omni remembers 7,200 samples for this, whatever `--history` says; `--mine` reads a whole recording. Source: the same file.
- **The numbers move.** While the panel is open the laws are looked for again now and then, and number 3 may become number 4. Not while you write `:keep`, though. Source: [`app/mod.rs`](crates/omni-tui/src/app/mod.rs).
- **Some names cannot be written.** A program whose name has a quote, a star at its end or a control character in it gets no law. Source: [`laws.rs`](crates/omni-tui/src/app/laws.rs).

</details>

<a name="limit-atlas"></a>

<details>
<summary><b>The atlas: 8 limits</b></summary>

<br>

- **Together is not because.** Two programs may both be set off by a third. Source: [`app/atlas.rs`](crates/omni-tui/src/app/atlas.rs).
- **Ten minutes are short.** In the synthetic worlds two thirds of the pairs were found by then, nearly all after half an hour. The panel says "no pair stands out yet", not that there is none. Source: the same file.
- **A clock hides friends.** Two programs that always work on the same beat are not tied unless one starts the other, in the demo `rust-analyzer` and `rustc`. If the past holds only three or four beats, that can fail, and strangers on one slow timer are tied: in tests with four such jobs among 24 programs on one map in forty. Source: [`accord.rs`](crates/omni-core/src/accord.rs).
- **Three stretches are not enough.** Who worked together during less than about three eighths of the past, all in one go, is not tied. Source: [`app/atlas.rs`](crates/omni-tui/src/app/atlas.rs).
- **Relatives are believed sooner.** For one that starts the other it is enough that most other places in time do worse, so a tie marked as kin says less than another. Source: [`app/atlas.rs`](crates/omni-tui/src/app/atlas.rs).
- **Late by ten pieces at most.** After 120 samples it is one piece, after 300 four, and ten from about 700 on. With more than 1,024 samples a piece is 2, 4 or 8 of them, and a delay shorter than a piece is not seen. `--atlas` uses up to 16,384 pieces. Source: the same file.
- **24 programs, two hours, live.** The rest is counted in the title but not drawn. Source: the same file.
- **Place means nothing by itself.** Only nearness between tied programs is measured; which range lies in the west is chance. Source: [`omni-core/atlas.rs`](crates/omni-core/src/atlas.rs).

</details>

<a name="limit-overlook"></a>

<details>
<summary><b>The past as land: 6 limits</b></summary>

<br>

- **48 rows of 144 heights at most.** In longer rows a height is the mean of several samples, so a spike of one sample stands lower than it was. Source: [`app/overlook.rs`](crates/omni-tui/src/app/overlook.rs).
- **Old edges are blurred.** What is long ago is known only as the mean of several samples ([Deep time](#deep-time)). Source: the same file.
- **Rhythms of 20 to 300 samples.** The rows can be made as long as you like, but only such a rhythm is found without being told. Source: [`rhythm.rs`](crates/omni-core/src/rhythm.rs).
- **Few dark colours among 256.** There the land is drawn brighter, in stronger colours, and its shaded side can look like the water. Source: [`ui/overlook.rs`](crates/omni-tui/src/ui/overlook.rs).
- **Your font draws the characters.** omni takes sextants where the terminal is known to draw them itself (kitty, Ghostty, WezTerm, foot) and quadrants everywhere else. The stills here are made of octants, which need `--cells octant` and a terminal that has them. A font that leaves gaps between blocks shows a grid. Source: [`cli.rs`](crates/omni-tui/src/cli.rs).
- **The network has no names.** Which program sent what is not known, so its summits bear only their time. Source: [`ui/overlook.rs`](crates/omni-tui/src/ui/overlook.rs).

</details>

<a name="limit-beats"></a>

<details>
<summary><b>The hidden clocks: 9 limits</b></summary>

<br>

- **Five beats at least, mostly eight to ten.** What comes once a day is not heard in an hour. Source: [`pulse.rs`](crates/omni-oracle/src/pulse.rs).
- **The last 7,200 samples.** That is two hours at the usual pace. Source: [`customs.rs`](crates/omni-tui/src/app/customs.rs).
- **Nothing between two samples.** Work that begins and ends there is not seen, and a period is at least four samples long. Source: [`pulse.rs`](crates/omni-oracle/src/pulse.rs).
- **One clock to a sign of life.** To each of two clocks in one program the beats of the other are strays. With 60 and 300&nbsp;s the quicker is told, with 60 and 97 neither was within two hours ([the cases](docs/beats.md#limits)). Source: the same file.
- **Strays hide a clock.** One that is up to a twentieth of its period late can bear that one start in ten is none of its own. Source: the same file.
- **Small work is rest.** What takes less than 2% of a core is not heard by its CPU, only by its name if it is started anew. Source: [`customs.rs`](crates/omni-tui/src/app/customs.rs).
- **Late by a fifth is too late.** A clock that is now and then late by that part of its period is hardly ever told. Source: [`pulse.rs`](crates/omni-oracle/src/pulse.rs).
- **One in a hundred is an average.** It holds for signs of life that favour no length of a gap by more than a factor of three. Bursts do, and can be taken for a clock ([the measurement](docs/beats.md#how-well-it-hears)). Source: the same file.
- **Together is not because.** That two strike at the same time does not say that one makes the other. For that there are [experiments](#experiments). Source: [`app/beats.rs`](crates/omni-tui/src/app/beats.rs).

</details>

<a name="limit-lull"></a>

<details>
<summary><b>Lulls: 10 limits</b></summary>

<br>

- **You say how long it takes.** omni does not guess. If the job needs longer it is let run to the end, but that end is late. While it rests its caches cool down, and what that costs is not measured. Source: [`app/lull.rs`](crates/omni-tui/src/app/lull.rs).
- **CPU only.** A job that fills the disk or the line is in the way of others at any load, and omni does not see it. Source: the same file.
- **Paused is not gone.** A stopped job keeps its memory, its files and its locks, and a connection it holds may time out. Whatever must not stand still needs `--whole`. Source: [`job.rs`](crates/omni-tui/src/job.rs).
- **Nobody can tell who began a process that lived for a moment.** If another build begins while the job is one too, part of its load is taken for the job's, until the job rests the next time. The other way round, a job of one process beside a busy build is charged with nothing. Source: [`app/lull.rs`](crates/omni-tui/src/app/lull.rs).
- **A rule may be better.** Where a machine is either quiet or busy and nothing between, "below 20%" finds the same lulls, and in the four short recordings above it found better ones. Source: [`rehearsal.rs`](crates/omni-tui/src/rehearsal.rs).
- **Habits are short.** How each level of load follows the one before is all that is remembered, not the time of day. That the nights are quiet it learns from a recording only as "there are long lulls". Source: [`core/lull.rs`](crates/omni-core/src/lull.rs).
- **A job that asks waits for ever.** While omni draws, the keys are omni's, and one that reads the terminal is stopped by the system; the panel says so. Without a screen it can ask. Source: [`job.rs`](crates/omni-tui/src/job.rs).
- **The two streams meet out of order.** What a job writes to standard output and to standard error behind the screen is passed on one after the other. What it leaves behind in the background is no longer heard after its end. Source: the same file.
- **Sleep counts.** Nobody works while the machine sleeps, and the deadline comes nearer. Wake it in time. Source: [`app/lull.rs`](crates/omni-tui/src/app/lull.rs).
- **Not on Windows.** There the job runs, but nothing can pause it, so it begins at a good moment and goes on to the end. That was not tried. Source: [`hold.rs`](crates/omni-collect/src/hold.rs).

</details>

<a name="limit-machines"></a>

<details>
<summary><b>Several machines: 10 limits</b></summary>

<br>

- **Not tried over a real ssh line yet.** The tests and the measurements used pipes on one Mac, `!omni --pipe` among them. What ssh adds in time and traffic was not measured. Source: [`fleet.rs`](crates/omni-collect/src/fleet.rs).
- **omni on both ends, and no password.** The other machine needs omni in its search path, `~/.cargo/bin`, `~/.local/bin`, `/usr/local/bin` or `/opt/homebrew/bin`. ssh is told never to ask, so it needs a key that works without a question. Source: the same file.
- **As fine as the interval.** Two events less than two to four samples apart are too close to tell. A shorter interval helps until the answers take longer than it. Source: [`constellation.rs`](crates/omni-tui/src/app/constellation.rs).
- **What only seems new has no order.** "Something unusual", new chapters and the like depend on all that was seen before, so nobody can say when they began; the journal gives the time at which they were noticed. Source: the same file.
- **An answer slower than the interval counts for no law between machines.** A note beside those laws says who is too slow. Source: the same file.
- **Together only as far back as `--history`.** One machine by itself remembers more ([Deep time](#deep-time)). Coming back from an older moment leads to the oldest that all share, and says so. Source: the same file.
- **No recording of several.** Run `omni -r` on each machine; those files can be [compared](#two-recordings-lined-up) later. Source: [`cli.rs`](crates/omni-tui/src/cli.rs).
- **A small step of a clock goes unnoticed for a while.** If a clock is set by less than the answers take, it may be minutes until that contradicts what is known, and one that is slewed quickly looks as if it had been set. What the card says about it is true all the same. Source: [`clock.rs`](crates/omni-core/src/clock.rs).
- **The 4,096 busiest programs of a far machine.** Beyond that its card shows a ≥ before the count, and sums over programs are too low. One that sends as many with new names in every sample still took 0.7&nbsp;GB in a test, once the history was full, and up to 0.3&nbsp;s for a key. Source: [`fleet.rs`](crates/omni-collect/src/fleet.rs).
- **After `kill -9`.** ssh and `omni --pipe` end by themselves when omni is gone. A command behind `!` that ignores the end of its input does not, and neither does a child that left its process group, however omni ends. Source: the same file.

</details>

<a name="limit-laws"></a>

<details>
<summary><b>Laws: 5 limits</b></summary>

<br>

- **Only what is sampled.** A law sees one reading per sample, so a spike between two samples breaks nothing. Processes, disks and sensors refresh at most every 900&nbsp;ms ([The refresh gate](#limit-refresh-gate)). Source: [`laws.rs`](crates/omni-tui/src/app/laws.rs).
- **Gaps are judged by their length.** A pause of up to five times the usual step counts as measured time; a longer one closes the open verdicts, even if the machine was only very busy. Source: [`law.rs`](crates/omni-core/src/law.rs).
- **Long spans.** Laws about the next hours keep an entry per open sample, and their breaks can be told as late as they are due. Source: [`laws.rs`](crates/omni-tui/src/app/laws.rs).
- **Laws live for a session.** Those written with <kbd>:</kbd> are not saved; keep them in a file for `--laws`. In a small terminal only the first ones have a lane. Source: [`app/mod.rs`](crates/omni-tui/src/app/mod.rs).
- **Exact names.** A misspelt program is a program that never ran. The report and the prompt say so, but the exit status does not. Source: [`laws.rs`](crates/omni-tui/src/app/laws.rs).

</details>

<a name="limit-story"></a>

<details>
<summary><b>The smallest story: 11 limits</b></summary>

<br>

- **"Nothing can break it" is about even steps.** It holds for samples taken exactly at the pace that is named, one second for `--imagine`. Uneven ones may break a law that even ones cannot. Source: [`law/story.rs`](crates/omni-core/src/law/story.rs).
- **Stories know no machine.** Every reading may take any value it can have by itself, so the busiest core may be idle while the whole CPU is at 90%. What breaks the law on paper may never happen, and if its readings contradict each other `-r` refuses to write it. Source: [`app/story.rs`](crates/omni-tui/src/app/story.rs).
- **It may find no example.** After 300,000 demands, or thirty stories that the judge did not accept, or if averages are mixed with other demands in an unlucky way, omni says that it found none. That is not "nothing can".
- **Not always the smallest.** An excerpt is as short as can be. A made-up story takes the shorter of two ways and leaves out what does not matter, but a shorter one may exist.
- **Long spans, long steps.** A law that looks further than 240 samples is told in longer steps, up to five minutes. Then omni never says that nothing can break it. Source: [`law/story.rs`](crates/omni-core/src/law/story.rs).
- **Averages need all of their time.** A break that rests on an average whose window was not full yet, just after the start or a silence, has no excerpt. Source: the same file.
- **None reaches across a silence.** After one every judge begins anew. Source: the same file.
- **Shortest in samples.** Where the interval changed, another stretch may be shorter in seconds. Source: the same file.
- **The times and what the law names stay.** An excerpt says when it happened, and the law beside it says what about. A law about `mem` or `swap` brings their size along, for a share needs both. Look at it before you publish it. Source: [`app/story.rs`](crates/omni-tui/src/app/story.rs).
- **One machine.** Laws between machines can neither be excerpted nor imagined on the command line, and <kbd>y</kbd> is about the machine in front. Source: [`headless.rs`](crates/omni-tui/src/headless.rs).
- **<kbd>y</kbd> reaches as far as `--history`.** Older samples are not kept one by one. `--excerpt` sees the whole recording. Source: [`app/story.rs`](crates/omni-tui/src/app/story.rs).

</details>

<a name="limit-experiments"></a>

<details>
<summary><b>Experiments: 7 limits</b></summary>

<br>

- **Small effects stay hidden.** With ten pairs, what is not shown may still be there. Programs that use less than 0.5% of a core on average are not looked at one by one, and those of the same name are looked at together. Source: [`experiment.rs`](crates/omni-tui/src/app/experiment.rs).
- **Work that is put off.** A program that makes up for its pauses does more between them, and so do those it drives; the effect then looks larger than it is. omni says so if it knows at least five samples from before the experiment. A second to settle may also be too short for a slow queue. Source: [`experiment.rs`](crates/omni-tui/src/app/experiment.rs).
- **A pause is felt.** The program stands still for up to two stretches on end, 6&nbsp;s at the default interval: connections can time out, and a shell reports a paused job as suspended until `fg` brings it back. omni warns of the shell, and of nothing else. Source: [`ui/experiment.rs`](crates/omni-tui/src/ui/experiment.rs).
- **After `kill -9` for both.** If omni and its warden are killed together during a pause, the program stays stopped until omni is started live again, or until `kill -CONT` with its PID. Source: [`hold.rs`](crates/omni-collect/src/hold.rs).
- **What must not be paused.** omni refuses PID&nbsp;1, itself and whatever it runs below, such as its terminal. It does not know what else the system cannot do without, which matters when it runs as root. Source: [`experiment.rs`](crates/omni-tui/src/app/experiment.rs).
- **Not on Windows, and not on Linux by hand.** Windows has no `SIGSTOP`. On Linux the tests of real pauses have not been run yet; so far they ran on one Mac. Source: [`hold.rs`](crates/omni-collect/src/hold.rs).
- **Not in recordings.** A recording holds what the machine did during an experiment, but not that there was one. Source: [`recording.rs`](crates/omni-collect/src/recording.rs).

</details>

<a name="limit-without"></a>

<details>
<summary><b>Without a program: 6 limits</b></summary>

<br>

- **Others would have done the same.** omni takes a program away, not the decisions that hang on it: no other program starts, ends or changes its mind. What it makes others do is only known from an experiment, whose interval misses in up to 5% of trials. Source: [`without.rs`](crates/omni-tui/src/app/without.rs).
- **Full from 95% on.** Below that, omni takes it that nobody waited for a core. A second at 94% can hide a moment at 100%. Work that was held up is taken to be done as soon as there is room for it. Source: [`without.rs`](crates/omni-tui/src/app/without.rs).
- **Readings are taken at their word.** The CPU of the machine and that of its processes are not measured at the very same moment. At intervals under 900&nbsp;ms the rows are repeated ([The refresh gate](#limit-refresh-gate)). Source: [`live.rs`](crates/omni-collect/src/live.rs).
- **It begins at most an hour back.** The past without a program begins with the oldest sample kept one by one when you ask, 600 back by default and never more than 3,600. From there on it is kept as long as the history itself. What ran before is not known to have run, and neither is a program that no list ever caught. Source: [`without.rs`](crates/omni-tui/src/app/without.rs).
- **Exact readings for some laws.** `rx / tx > 3` has no best and worst end to read, so such a law is unclear without a program. Dividing or multiplying by a number is fine. Source: [`law.rs`](crates/omni-core/src/law.rs).
- **CPU and memory only, in the charts.** The core map, the network chart, the disks, the sensors and the forecast show the machine as it was. Source: [`ui/without.rs`](crates/omni-tui/src/ui/without.rs).

</details>

<a name="limit-refresh-gate"></a>

<details>
<summary><b>Sampling and memory: 5 limits</b></summary>

<br>

- **The refresh gate.** Process, disk and sensor lists refresh at most every 900&nbsp;ms, or a sixteenth sooner to make up for a sample that came late, counted from the start of the last refresh. At a shorter interval the samples in between repeat them. Each retained sample keeps its own copy. Source: [`live.rs`](crates/omni-collect/src/live.rs).
- **Memory growth.** Memory grows with the history length × the number of processes (about 56&nbsp;B per process per retained sample). The allowed maximum of 100,000 samples would need about 4.1&nbsp;GiB at 790 processes by that model, and more at the Mac self-cost run's own rate of growth. Keep the history short on a busy machine. Source: [`history.rs`](crates/omni-tui/src/app/history.rs).
<a name="limit-deep-time"></a>

- **The reach of time travel.** Beyond the history length, only the busiest moment of each group of samples can be visited, and a moment that was remarkable for its memory or its network alone may not be among them; the charts still show it. Per-process traces keep 90 samples. Source: [`history.rs`](crates/omni-tui/src/app/history.rs).
- **A stalled UI.** A UI stall pauses sampling; the gap does not show on the sample-indexed charts ([The sampler thread](#the-sampler-thread)). Source: [`sampler.rs`](crates/omni-collect/src/sampler.rs).
- **The unmeasured refresh.** The slow `sysinfo` refresh, the longest step in a sample, has no benchmark: its 99&nbsp;ms rests on the 30 full refreshes in one 32-frame Mac recording. The reducer and view were timed only on the synthetic workstation (33–46 processes). Source: [`live.rs`](crates/omni-collect/src/live.rs).

</details>

<a name="limit-windows-signals"></a>

<details>
<summary><b>Terminal, keys and signals: 6 limits</b></summary>

<br>

- **Keyboard and mouse hazards.** <kbd>Shift</kbd>+<kbd>K</kbd> twice or held, or <kbd>k</kbd> twice with Caps Lock or a locked Shift, can send SIGKILL. Mouse capture cannot be turned off. The help overlay does not list <kbd>Ctrl</kbd>+<kbd>C</kbd>, which quits from any mode ([Accessibility](#-accessibility)). Source: [`app/mod.rs`](crates/omni-tui/src/app/mod.rs), [`terminal.rs`](crates/omni-tui/src/terminal.rs), [`ui/mod.rs`](crates/omni-tui/src/ui/mod.rs).
- **Raw mode after `kill -9`.** SIGKILL cannot be caught, so it leaves the terminal in raw mode ([FAQ and troubleshooting](#-faq-and-troubleshooting)). Source: [`signals.rs`](crates/omni-tui/src/signals.rs).
- **Signals on Windows.** Windows has no SIGTERM, so "terminate" is a hard kill there. Source: [`signal.rs`](crates/omni-collect/src/signal.rs).
- **Remaining PID races.** PID reuse within the same second as the original start, or between the start-time check and the signal, is not caught; the guard's test runs on Unix only; on Linux, `pidfd_send_signal` would close the second race. Source: [`signal.rs`](crates/omni-collect/src/signal.rs).
- **Search in very long names.** Only the first 256 characters of a name are scored, and a match that needs a later letter ranks last ([Fuzzy search](#fuzzy-search)). Source: [`fuzzy.rs`](crates/omni-core/src/fuzzy.rs).
- **Screen readers and contrast.** There is no screen-reader output. Secondary text and the CPU% and temperature colours fall as low as 1.7:1 in 24-bit colour and 1.3:1 in 256 colours, and faded future events down to 1.1:1 ([Accessibility](#-accessibility)); the inspect summary's plain text is the alternative. Nothing is planned for the live view. Source: [`theme.rs`](crates/omni-tui/src/ui/theme.rs).

</details>

<details>
<summary><b>Tests, CI and installation: 4 limits</b></summary>

<br>

- **Hand-run only on macOS.** The live terminal UI has been run by hand only on macOS. CI on Linux and Windows runs the test suite, which never enters raw mode or runs the event loop. [`tests/cli.rs`](crates/omni-tui/tests/cli.rs) runs only the binary's headless commands: version and help, SVG exports (with a forecast and with a comparison among them), the inspect summary of a clean and of a torn recording, a backtest and the refusal of bad input.
- **The untested event loop.** Of the event loop, only the batching has a test. One draw per batch, the effects and the exit on a signal have none; the state machine drives the same reducer and view one message at a time. Source: [`runtime.rs`](crates/omni-tui/src/runtime.rs).
- **Test gaps.** The view has no golden-image test. The state-machine test never drives the signal flow or 24-bit colour. Several decisions are held by no test (see [Untested decisions](#untested-decisions)). Source: [`tests/`](crates/omni-tui/tests).
- **No prebuilt binaries.** Installing needs a Rust toolchain.

</details>

<a name="untested-decisions"></a>**Untested decisions.** Changing the code in a copy and running the whole suite found behaviours that no test holds. [`test-gaps.md`](docs/test-gaps.md) lists every one found so far and how the search was done.

### Next

These come next; none is implemented yet. Reading a file bit by bit instead of whole is no longer planned: a day takes a few megabytes, and [reading ahead](#reading-ahead) needs them all at hand.

- **A golden picture of each main screen.** A change that nobody meant would show.
- **The live-only prompts in the state machine.** So far it plays with the synthetic machine only, where nothing can be signalled.
- **omni over a real ssh line.** Time and traffic measured between two machines.

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ FAQ and troubleshooting

_Short answers about alerts, signals, colours, terminal size, recordings and a garbled terminal._

<details>
<summary><b>Why is no spike flagged at first?</b></summary>

<br>

Each spike detector must see 30–60 samples (half a minute to a minute at the default interval) before it may raise an alert; memory pressure needs no warm-up. [Anomaly detection](docs/habits.md#anomaly-detection) explains it.

</details>

<details>
<summary><b>The footer said "permission denied" after a signal</b></summary>

<br>

The process exists and has the same start time, but the operating system refused the signal, usually because the process belongs to another user. omni does not escalate privileges ([Signals that guard against PID reuse](#signals-that-guard-against-pid-reuse)).

</details>

<details>
<summary><b>Colours look wrong or flicker</b></summary>

<br>

Your terminal probably cannot show 24-bit colour. Run with `--color 256` ([Colour: OKLab gradients and 256-colour fallback](#colour-oklab-gradients-and-256-colour-fallback)).

</details>

<details>
<summary><b>The screen says "omni needs 60×16"</b></summary>

<br>

The terminal is smaller than the minimum layout. Enlarge the window; omni redraws on resize ([Rendering and SVG export](docs/screen.md#rendering-and-svg-export)).

</details>

<details>
<summary><b>My recording was cut short by a crash. Is it lost?</b></summary>

<br>

No, if omni itself crashed: every whole sample is recovered, and `omni --inspect` says how the file ends (after a power loss, only what the OS had written to disk is there):

```text
  integrity  truncated: the last 61 B could not be read
```

`--replay` plays everything else ([Reading a damaged file](#reading-a-damaged-file)).

</details>

<details>
<summary><b>"not an omni recording (bad magic)" or "unsupported recording version"</b></summary>

<br>

The file does not start with the `.omni` signature, or it was written in a format version that this build does not know (it reads versions 1 and 2; an omni from before version 2 reads only version 1). In both cases omni exits with status 1 without decoding further ([The header, byte by byte](#the-header-byte-by-byte)).

</details>

<details>
<summary><b>Can a recording be replayed on another operating system?</b></summary>

<br>

It should. The format is made of varints, UTF-8 strings and little-endian CRCs, with no platform-dependent layout, so nothing in a recording depends on the OS that made it. CI round-trips recordings on each OS but does not replay one made on another ([The `.omni` session format](#-the-omni-session-format)).

</details>

<details>
<summary><b>How big does a recording get?</b></summary>

<br>

On a Mac with about 900 processes, some 0.4&nbsp;MB an hour at one sample a second; [Where the bytes go](#where-the-bytes-go) has the measurements. `omni --repack old.omni -r new.omni` shrinks a recording of an earlier version.

</details>

<details>
<summary><b>The terminal is garbled after `kill -9`</b></summary>

<br>

omni restores the terminal when it exits, when it panics and, on macOS and Linux, when SIGTERM, SIGHUP or SIGINT ends it. `kill -9` cannot be caught by any program. After that, type `reset` and press <kbd>Enter</kbd>.

</details>

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

## ◆ Glossary

_The terms this page uses, in the sense the code uses them._

| Term | Meaning here |
|---|---|
| **Activity** | something the machine does now and again: the chapters around one centre share a letter ([Chapters](#chapters)) |
| **Atlas** | the map on which programs that move together are one mountain range ([The atlas](#the-atlas)) |
| **Band** | the range a forecast says will hold an outcome, here with a 90% or a 50% promise |
| **Bounds** | the lowest and the highest value that something can have had, given what was measured |
| **Chapter** | a stretch of time in which the same programs were at work |
| **Compile storm** | the synthetic workstation's burst of `rustc` jobs, every 75&nbsp;s |
| **Context-free** | encoded with no previous frame and no strings carried over from earlier ones |
| **Delta frame** | in version 1 of the format, a frame that stores changes against the previous frame |
| **Excerpt** | the shortest stretch of a recording that shows a law broken, without what the law does not read ([The smallest story](#the-smallest-story)) |
| **EWMA** | exponentially weighted moving average ([formula](#moments-without-storage)) |
| **Frame** | in a recording, one encoded snapshot; on screen, one drawn picture of the terminal |
| **Guard** | the counter of hits and misses that sets how wide a forecast band must be |
| **Half-life** | the number of samples after which an EWMA's weight on a value has halved |
| **Hidden clock** | whatever makes a program come back at regular times: a clock, a timer or a rest ([The hidden clocks](#the-hidden-clocks)) |
| **Hit map** | the screen areas the last frame drew, so a click becomes the message for what is under it |
| **Hysteresis** | raising an alarm at one level and clearing it at a lower one, so a value near the line does not flicker |
| **Key frame** | a sample in a recording that needs no other before it; every 600th |
| **Land** | the past as a landscape: height is a reading, a row one turn of its rhythm ([The past as land](#the-past-as-land)) |
| **Law** | one line of temporal logic that the machine has to keep ([the language](#the-language)) |
| **LEB128 varint** | 7 bits per byte, high bit set on every byte but the last |
| **Lull** | a stretch of time in which others use little of the machine ([Lulls](#lulls)) |
| **Margin** | how far the reading that decided a law was from its limit, as a share of the larger of the two |
| **MSRV** | minimum supported Rust version: 1.87, checked by a CI job |
| **Nearest-rank** | the percentile that is the ⌈p·n⌉-th smallest of n samples, with no interpolation |
| **no_std** | a crate built without the standard library: `omni-core` uses only `core` and `alloc`, so it compiles for a microcontroller that has no operating system |
| **Noise floor** (σ floor) | the smallest σ a detector will divide by |
| **Octant** | a character cell divided into two by four parts, of which any may be drawn |
| **OKLab** | a perceptual colour space; gradients are interpolated in it, and pictures fitted to characters |
| **Oracle** | a slow, obviously correct implementation that a property test checks the real one against |
| **P²** | the five-marker streaming quantile estimator |
| **ProcessKey** | `(pid, start_time)`, a process identity that survives PID reuse |
| **Pyramid** | the newest buckets of a stream at every power of two: all of its past, in logarithmic memory |
| **Redmean** | a weighted RGB distance used for the 256-colour fallback |
| **Reducer** | `Model::update`, the one function that turns a message into the next state |
| **Refractory period** | samples a detector stays silent after an alert |
| **Ring** | a fixed-capacity buffer that evicts its oldest item on push |
| **Round** | one moment at which all [machines](#several-machines) are asked, and one place on all of their charts |
| **Sequence number** | a sample's lifetime index (0, 1, 2, …), never reused; the time-travel cursor is one |
| **Signature** | the 8&nbsp;bytes `OMNI 0x89 REC` that open every recording (`recording::MAGIC`; the error message calls it "magic") |
| **Stretch** | the part of an experiment, three seconds or three samples, in which a program is paused or runs |
| **Snapshot** | everything sampled at one instant: CPU, memory, network, disks, sensors, processes |
| **Span** | the number of samples an EWMA roughly averages over |
| **Story** | made-up readings, as few as possible, that break a law ([The smallest story](#the-smallest-story)) |
| **Surprise** | the bits a moment brought beyond what each program and part usually brings ([Surprise](#surprise)) |
| **Tail** | how a recording ends: clean, truncated or corrupt |
| **The Elm Architecture** | model, update, view: state changes only in `update`, and `view` only reads it |
| **Twin** | an earlier moment whose last 40 samples of CPU look like the present ones |
| **ulp** | unit in the last place: the gap between a float and the next one |
| **Unwritten law** | a law the past has kept without being told, with its numbers taken from there ([Unwritten laws](#unwritten-laws)) |
| **Warm-up** | samples a detector must see before it may alert |
| **Warden** | the second, small omni that pauses a program during an experiment, or a job until the next lull, and lets it go, whatever happens to omni |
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
  [signal-hook](https://crates.io/crates/signal-hook) for termination signals,
  [clap](https://crates.io/crates/clap) for the command line and [anyhow](https://crates.io/crates/anyhow) for errors. Tested with [proptest](https://crates.io/crates/proptest),
  [Criterion](https://crates.io/crates/criterion) and
  [cargo-fuzz](https://crates.io/crates/cargo-fuzz).
- **Fonts.** The README artwork uses glyph outlines from
  [JetBrains Mono](https://www.jetbrains.com/lp/mono/) (SIL Open Font License 1.1).
- **Contact.** [hwan@onnuripg.com](mailto:hwan@onnuripg.com)

<p align="right"><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/divider-dark.svg">
  <img src="docs/media/divider-light.svg" width="100%" alt="">
</picture>

<div align="center">

<sub><b>omni</b> · Mk.03&nbsp;Rust&nbsp;SystemMonitor<br>Mk&nbsp;series&nbsp;№&nbsp;3&nbsp;of&nbsp;3 · MIT</sub><br>
<sub><a href="#-contents">↑&nbsp;Contents</a> · <a href="#top">↑&nbsp;Back&nbsp;to&nbsp;top</a></sub>

</div>

[^shannon]: C. E. Shannon, "A Mathematical Theory of Communication", _Bell System Technical Journal_ 27, 1948.
[^arith]: I. H. Witten, R. M. Neal and J. G. Cleary, "Arithmetic Coding for Data Compression", _Communications of the ACM_ 30(6), 1987.
[^paq]: M. V. Mahoney, "Adaptive Weighing of Context Models for Lossless Data Compression", Florida Institute of Technology report CS-2005-16, 2005.
[^welford]: B. P. Welford, "Note on a Method for Calculating Corrected Sums of Squares and Products", _Technometrics_ 4(3), 1962.
[^chan]: T. F. Chan, G. H. Golub and R. J. LeVeque, "Updating Formulae and a Pairwise Algorithm for Computing Sample Variances", Stanford University report STAN-CS-79-773, 1979.
[^west]: D. H. D. West, "Updating Mean and Variance Estimates: An Improved Method", _Communications of the ACM_ 22(9), 1979.
[^finch]: Tony Finch, "Incremental calculation of weighted mean and variance", University of Cambridge Computing Service, 2009.
[^hirschberg]: D. S. Hirschberg, "A Linear Space Algorithm for Computing Maximal Common Subsequences", _Communications of the ACM_ 18(6), 1975.
[^dtw]: H. Sakoe and S. Chiba, "Dynamic Programming Algorithm Optimization for Spoken Word Recognition", _IEEE Transactions on Acoustics, Speech, and Signal Processing_ 26(1), 1978.
[^winkler]: R. L. Winkler, "A Decision-Theoretic Approach to Interval Estimation", _Journal of the American Statistical Association_ 67(337), 1972.
[^sleeping]: Y. Freund, R. E. Schapire, Y. Singer and M. K. Warmuth, "Using and Combining Predictors That Specialize", STOC 1997.
[^fixedshare]: M. Herbster and M. K. Warmuth, "Tracking the Best Expert", _Machine Learning_ 32(2), 1998.
[^pstl]: E. Asarin, A. Donzé, O. Maler and D. Nickovic, "Parametric Identification of Temporal Properties", Runtime Verification 2011, LNCS 7186.
[^dd]: A. Zeller and R. Hildebrandt, "Simplifying and Isolating Failure-Inducing Input", _IEEE Transactions on Software Engineering_ 28(2), 2002.
[^otsu]: N. Otsu, "A Threshold Selection Method from Gray-Level Histograms", _IEEE Transactions on Systems, Man, and Cybernetics_ 9(1), 1979.
[^bh]: Y. Benjamini and Y. Hochberg, "Controlling the False Discovery Rate: A Practical and Powerful Approach to Multiple Testing", _Journal of the Royal Statistical Society, Series B_ 57(1), 1995.
[^fft]: J. W. Cooley and J. W. Tukey, "An Algorithm for the Machine Calculation of Complex Fourier Series", _Mathematics of Computation_ 19(90), 1965.
[^pot]: A. C. Davison and R. L. Smith, "Models for Exceedances over High Thresholds", _Journal of the Royal Statistical Society, Series B_ 52(3), 1990.
[^smacof]: J. de Leeuw, "Applications of Convex Analysis to Multidimensional Scaling", in _Recent Developments in Statistics_, North-Holland, 1977.
[^mc]: W. E. Lorensen and H. E. Cline, "Marching Cubes: A High Resolution 3D Surface Construction Algorithm", _Computer Graphics_ 21(4), 1987. In two dimensions the cubes are squares.
[^conformal]: V. Vovk, A. Gammerman and G. Shafer, _Algorithmic Learning in a Random World_, Springer, 2005.
[^pelt]: R. Killick, P. Fearnhead and I. A. Eckley, "Optimal Detection of Changepoints With a Linear Computational Cost", _Journal of the American Statistical Association_ 107(500), 2012.
[^aci]: I. Gibbs and E. Candès, "Adaptive Conformal Inference Under Distribution Shift", NeurIPS 2021.
[^fisher]: R. A. Fisher, _The Design of Experiments_, Oliver and Boyd, 1935, chapter III.
[^hartigan]: J. A. Hartigan, "Using Subsample Values as Typical Values", _Journal of the American Statistical Association_ 64(328), 1969.
[^maxt]: P. H. Westfall and S. S. Young, _Resampling-Based Multiple Testing: Examples and Methods for p-Value Adjustment_, Wiley, 1993.
[^manski]: C. F. Manski, "Nonparametric Bounds on Treatment Effects", _American Economic Review_ 80(2), 1990.
[^bellman]: R. Bellman, _Dynamic Programming_, Princeton University Press, 1957.
[^moore]: R. E. Moore, _Interval Analysis_, Prentice-Hall, 1966.
[^marzullo]: K. Marzullo, _Maintaining the Time in a Distributed System_, PhD thesis, Stanford University, 1984.
[^mtl]: R. Koymans, "Specifying Real-Time Properties with Metric Temporal Logic", _Real-Time Systems_ 2(4), 1990.
[^robust]: G. E. Fainekos and G. J. Pappas, "Robustness of Temporal Logic Specifications for Continuous-Time Signals", _Theoretical Computer Science_ 410(42), 2009.
[^p2]: R. Jain and I. Chlamtac, "The P² Algorithm for Dynamic Calculation of Quantiles and Histograms Without Storing Observations", _Communications of the ACM_ 28(10), 1985.
[^fzy]: John Hawthorn, fzy, a fuzzy finder for the terminal, written in C.
[^bresenham]: J. E. Bresenham, "Algorithm for computer control of a digital plotter", _IBM Systems Journal_ 4(1), 1965.
[^minmod]: B. van Leer, "Towards the Ultimate Conservative Difference Scheme. V", _Journal of Computational Physics_ 32, 1979.
[^nishita]: T. Nishita, T. Sirai, K. Tadamura and E. Nakamae, "Display of the Earth Taking into Account Atmospheric Scattering", _SIGGRAPH_, 1993.
[^maxmip]: A. Tevs, I. Ihrke and H.-P. Seidel, "Maximum Mipmaps for Fast, Accurate, and Scalable Dynamic Height Field Rendering", _I3D_, 2008.
[^horizons]: V. Timonen and J. Westerholm, "Scalable Height Field Self-Shadowing", _Computer Graphics Forum_ 29, 2010.
[^oklab]: Björn Ottosson, "A perceptual color space for image processing", 2020, <https://bottosson.github.io/posts/oklab/>.
[^redmean]: Thiadmer Riemersma, "Colour metric", CompuPhase, <https://www.compuphase.com/cmetric.htm>.
[^pcg]: M. E. O'Neill, "PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms for Random Number Generation", Harvey Mudd College report HMC-CS-2014-0905, 2014.
[^lemire]: D. Lemire, "Fast Random Integer Generation in an Interval", _ACM Transactions on Modeling and Computer Simulation_ 29(1), 2019.
[^splitmix]: G. L. Steele Jr., D. Lea and C. H. Flood, "Fast Splittable Pseudorandom Number Generators", OOPSLA 2014.
[^elm]: Evan Czaplicki, The Elm Architecture, <https://guide.elm-lang.org/architecture/>.
[^png]: W3C, _Portable Network Graphics (PNG) Specification_, section "PNG signature".
[^kalman]: R. E. Kalman, "A New Approach to Linear Filtering and Prediction Problems", _Journal of Basic Engineering_ 82(1), 1960.
[^ville]: J. Ville, _Étude critique de la notion de collectif_, Gauthier-Villars, 1939.
[^ebh]: R. Wang and A. Ramdas, "False Discovery Rate Control with E-values", _Journal of the Royal Statistical Society, Series B_ 84(3), 2022.
[^monitors]: `htop` draws it in its graph meters, and `zenith` keeps it between runs. The view `atop` brings back beside a running measurement is its twin mode (`atop -t`), new in version 2.11.
