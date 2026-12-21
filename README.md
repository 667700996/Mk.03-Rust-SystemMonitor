<div align="center">

<img src="docs/screenshot.svg" alt="omni during a compile storm: a CPU chart with anomaly markers, a per-core heatmap, memory, network, storage and sensors, a process tree with per-process CPU trends, an inspector and an event journal" width="100%">

# ◆ omni

### A real-time system observatory for the terminal, with a memory.

*It watches your machine, remembers what it saw, notices what was unusual, tells you who did it,<br/>
and lets you rewind to look again while it keeps watching.*

<br/>

[![CI](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml/badge.svg)](https://github.com/667700996/Mk.03-Rust-SystemMonitor/actions/workflows/ci.yml)
![Rust 2024](https://img.shields.io/badge/rust-2024_edition-E43717?logo=rust&logoColor=white)
![MSRV 1.87](https://img.shields.io/badge/MSRV-1.87-5EE7FF)
![no_std core](https://img.shields.io/badge/omni--core-no__std-8B5CF6)
![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-4ADE80)
![tests 128](https://img.shields.io/badge/tests-128_+_3_fuzzers-4ADE80)
![platforms](https://img.shields.io/badge/linux_·_macOS_·_windows-supported-939CB8)
![License MIT](https://img.shields.io/badge/license-MIT-FBBF24)

<br/>

**[Quick start](#-quick-start)** ·
**[Tour](#-a-tour)** ·
**[Architecture](#-architecture)** ·
**[Time travel](#-time-travel)** ·
**[Anomalies](#-anomaly-detection)** ·
**[`.omni` format](#-the-omni-session-format)** ·
**[Rendering](#-rendering)** ·
**[Performance](#-performance)** ·
**[Correctness](#-correctness)**

<sub>Every screenshot on this page is real output, not a mock-up. <code>omni --demo --export-svg</code> renders it with the same
<code>view</code> function the terminal uses, from a deterministic synthetic workstation.</sub>

</div>

<br/>

## ✦ At a glance

<table>
<tr>
<td align="center" width="25%"><h3>6.1×</h3><sub>smaller session recordings<br/>than context-free encoding,<br/>measured on a real 783-process Mac</sub></td>
<td align="center" width="25%"><h3>1.5 ms</h3><sub>to lay out and diff a full<br/>200×60 frame, with every<br/>widget drawn by hand</sub></td>
<td align="center" width="25%"><h3>0</h3><sub>lines of <code>unsafe</code>: it is<br/>forbidden in every crate<br/>of the workspace</sub></td>
<td align="center" width="25%"><h3>1 bug</h3><sub>found by the state-machine<br/>property test on its<br/>very first run</sub></td>
</tr>
<tr>
<td align="center"><h3>O(1)</h3><sub>per sample for every statistic:<br/>mean, σ, p95, p99, sliding<br/>peak, EWMA, z-score</sub></td>
<td align="center"><h3>bit-exact</h3><sub>replay: the replayed session's<br/>statistics, anomalies and<br/>frames equal the original's</sub></td>
<td align="center"><h3>no_std</h3><sub>algorithm crate, built in CI<br/>for a bare-metal Cortex-M<br/>target</sub></td>
<td align="center"><h3>1.5 MB</h3><sub>stripped release binary,<br/>fat LTO, a single<br/>codegen unit</sub></td>
</tr>
</table>

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','fontSize':'15px','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#5EE7FF','cScale0':'#1E3A8A','cScale1':'#3B0F6B','cScale2':'#064E3B','cScale3':'#7C2D12','cScale4':'#4A0F1D','cScale5':'#0E3A4A','cScale6':'#262E52','cScale7':'#3B2F6B','cScaleLabel0':'#E0FBFF','cScaleLabel1':'#F5EEFF','cScaleLabel2':'#ECFDF5','cScaleLabel3':'#FFF1E6','cScaleLabel4':'#FFE4EA','cScaleLabel5':'#E0FBFF','cScaleLabel6':'#E4E9F5','cScaleLabel7':'#E4E9F5'}}}%%
mindmap
  root((**omni**))
    Remembers
      Rings of 600 samples
      Constant-time mean σ p95 peak EWMA
      Per-process CPU traces
    Notices
      Adaptive z-score detectors
      Log-space network bursts
      Memory hysteresis
      Runaway single cores
    Explains
      Names the likely culprit
      Event journal with severity
      Markers on the CPU chart
    Travels in time
      Pause the view, not the sampler
      Step, jump or click to seek
      Every panel follows the cursor
    Records
      Delta-coded .omni sessions
      CRC-32 on every frame
      Survives a crash mid-write
    Replays
      Bit-exact, at any speed
      Streaming --inspect reports
    Acts safely
      PID-reuse-proof signals
      Refused in demo and replay
```

<br/>

## ⚡ Quick start

```sh
cargo install --path crates/omni-tui     # or: cargo run --release

omni                                     # observe this machine
omni --demo                              # a deterministic synthetic workstation (no host access needed)
omni -r today.omni                       # observe and record
omni --replay today.omni --speed 4       # play it back at 4×
omni --inspect today.omni                # summarise a recording, no terminal needed
omni --demo --export-svg shot.svg        # render one frame to SVG
```

| Flag | What it does | Default |
|---|---|---|
| `-i, --interval <ms>` | sampling interval, 100 ms to 60 s | `1000` |
| `--demo` · `--seed <n>` | observe a deterministic synthetic workstation | seed `42` |
| `-r, --record <file>` | tee every sample into a `.omni` recording | |
| `--replay <file>` · `--speed <x>` | play a recording back at its original cadence, scaled | `1` |
| `--history <n>` | samples kept for charts and time travel | `600` |
| `-t, --theme <name>` | `nebula` · `aurora` · `ember` · `paper` | `nebula` |
| `--tree` · `--sort <key>` | start in tree view · sort by `cpu`, `mem`, `pid` or `name` | `cpu` |
| `--color <depth>` | `auto` · `truecolor` · `256` | `auto` |
| `--export-svg <file>` · `--frames` · `--rewind` · `--size` | render one frame headlessly | `150` · `0` · `164x50` |
| `--inspect <file>` | print a streaming statistical report of a recording | |

<br/>

## 🔭 A tour

| | |
|---|---|
| **Remembers** | Every chart is backed by a ring of the last *N* samples (`--history`, default 600), with running mean, σ, p95 (P²), sliding-window peak and EWMA, all O(1) per sample. |
| **Notices** | Per-metric anomaly detectors write to an event journal and drop `▾` markers on the CPU chart: an adaptive z-score with warm-up, noise floor and refractory period, in log space for network, with hysteresis for memory, and a runaway-core detector. |
| **Explains** | Every event names a likely culprit. A CPU surge reports the process that contributed most; a pinned core reports the process consistent with it. |
| **Travels in time** | `space` freezes the *view*, not the sampler. Step with `←` `→`, jump with `Home`, or click or scroll on any chart to seek. Every panel shows the moment under the cursor, the process table and inspector included. Events after the cursor are dimmed and marked `+`. |
| **Records** | `-r file.omni` writes about 4 bytes per process per sample: 354 B a frame for the 33-process demo machine, 3.4 KiB for a real 783-process laptop (12 MiB an hour at 1 Hz). Every frame is checksummed, and a recording survives a crash. |
| **Replays** | `--replay` feeds the file back through the same pipeline. An integration test proves the replayed statistics, anomalies and rendered frames are identical to the original's. |
| **Finds** | `/` filters processes with an fzy-style optimal fuzzy matcher and highlights the matched characters; PIDs match by prefix. In tree view, the ancestors of matches stay visible. |
| **Acts, safely** | `x` opens a prompt: `y` sends SIGTERM, `K` sends SIGKILL. Identity is `(pid, start time)`: if the PID is reused between selection and confirmation, the signal is refused rather than delivered to a stranger. Signals are refused in demo and replay mode, and while time-travelling. |
| **Degrades gracefully** | Truecolor, or the xterm-256 palette (auto-detected, including Apple Terminal). Layouts reflow from 200+ columns down to 60×16, dropping whole words, never half of one. |

<table>
<tr>
<td width="62%"><img src="docs/time-travel.svg" alt="Time travel in the aurora theme: the view is paused 25 seconds in the past during a compile storm, with a cursor line through every chart and future events dimmed"></td>
<td width="38%"><img src="docs/paper.svg" alt="The paper theme at 120×36"></td>
</tr>
<tr>
<td><sub><code>--rewind 25 --theme aurora</code>: paused 25 s in the past. The cursor runs through every chart, and the heatmap,
process table and inspector all show that moment.</sub></td>
<td><sub><code>--theme paper --size 120x36</code>: the per-core labels go, and the header drops the CPU brand but keeps the OS.</sub></td>
</tr>
</table>

<br/>

## 🏛 Architecture

Three crates, three responsibilities, one direction of dependency.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#2A304A','lineColor':'#8B93B0','clusterBkg':'#0F121F','clusterBorder':'#2A304A','titleColor':'#5EE7FF','edgeLabelBackground':'#141829'}}}%%
flowchart TB
    subgraph TUI["🖥  omni-tui · the binary"]
        direction LR
        cli["cli<br/><sub>clap derive</sub>"]
        runtime["runtime<br/><sub>select! event loop</sub>"]
        app["app<br/><sub>Model · Msg · Effect</sub>"]
        ui["ui<br/><sub>view · widgets · themes · svg</sub>"]
        headless["headless<br/><sub>SVG export · inspect</sub>"]
        cli --> runtime --> app
        runtime --> ui
        headless --> app & ui
    end

    subgraph COLLECT["📡  omni-collect · turning the world into Snapshots"]
        direction LR
        source["Source trait<br/><sub>live · synthetic · replay</sub>"]
        sampler["Sampler<br/><sub>its own thread</sub>"]
        recording["recording<br/><sub>.omni codec</sub>"]
        signal["signal<br/><sub>PID-reuse-safe</sub>"]
        source --> sampler --> recording
    end

    subgraph CORE["🧮  omni-core · no_std · zero dependencies"]
        direction LR
        ring["Ring"] ~~~ window["SlidingMax/Min"] ~~~ stats["Welford · EWMA"] ~~~ p2["P²"]
        anomaly["SpikeDetector"] ~~~ fuzzy["FuzzyMatcher"] ~~~ braille["BrailleCanvas"] ~~~ codec["varint · CRC-32"]
    end

    EXT1[["sysinfo"]]:::ext
    EXT2[["ratatui · crossterm"]]:::ext
    EXT3[["crossbeam-channel"]]:::ext

    TUI ==> COLLECT ==> CORE
    TUI ==> CORE
    COLLECT -.-> EXT1 & EXT3
    TUI -.-> EXT2

    classDef ext fill:#1A1D2E,stroke:#4A526E,color:#939CB8,stroke-dasharray:4 3
    classDef tui fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef col fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef cor fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    class cli,runtime,app,ui,headless tui
    class source,sampler,recording,signal col
    class ring,window,stats,p2,anomaly,fuzzy,braille,codec cor
```

- **`omni-core`** is the algorithmic heart: `#![no_std]`, `forbid(unsafe_code)`, no dependencies.
  Every type is a streaming algorithm with O(1) amortised update and bounded memory, so every
  piece can be property-tested in isolation, benchmarked, and dropped onto a microcontroller.
- **`omni-collect`** turns the world into `Snapshot`s. A `Source` trait has three implementations;
  the `Sampler` runs one on its own thread, paces it against absolute deadlines, tees snapshots
  into an optional recorder, and hands them to the UI over a bounded channel. Values are quantised
  *at the source*, which is what makes the recording format exactly lossless.
- **`omni-tui`** is The Elm Architecture in Rust. `Model::update(Msg) -> Option<Effect>` is a pure
  reducer, and `view(&Model)` is a pure function of the model. That is why the same code renders
  to a terminal, to a test buffer, and to the SVGs on this page.

### The life of one sample

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','textColor':'#939CB8','actorBkg':'#141829','actorBorder':'#5EE7FF','actorTextColor':'#E4E9F5','actorLineColor':'#4A526E','signalColor':'#8B93B0','signalTextColor':'#E4E9F5','labelBoxBkgColor':'#262E52','labelBoxBorderColor':'#5EE7FF','labelTextColor':'#E4E9F5','loopTextColor':'#5EE7FF','noteBkgColor':'#3B2F6B','noteTextColor':'#F5EEFF','noteBorderColor':'#8B5CF6','activationBkgColor':'#0E3A4A','activationBorderColor':'#5EE7FF','sequenceNumberColor':'#0B0D17'}}}%%
sequenceDiagram
    autonumber
    box rgb(15,18,31) sampler thread
        participant S as Source
        participant P as Sampler
        participant W as RecordingWriter
    end
    box rgb(20,24,41) UI thread
        participant L as Event loop
        participant M as Model
        participant V as view()
    end
    participant T as Terminal

    rect rgb(15,18,31)
        P->>+S: sample()
        Note over S: live: one sysinfo refresh,<br/>about 96 ms on a 783-process Mac.<br/>That is why it has its own thread.
        S-->>-P: Snapshot (quantised at the source)
        opt recording with -r
            P->>W: write(&snapshot)
            Note right of W: delta-encode, length + CRC-32,<br/>flush the whole frame
            W-->>P: RecordingStats
        end
        P-)L: SamplerEvent::Snapshot over a bounded channel (cap 2)
        Note over P: then sleep until started + interval,<br/>while still listening for Control
    end

    rect rgb(20,24,41)
        L->>L: drain every pending message (≤ 256)
        L->>+M: update(Msg::Sample)
        M->>M: history.push · events.observe · procs.rebuild
        M-->>-L: Option<Effect>
        L->>+V: view(&model) into a fresh buffer
        V-->>-L: Buffer + HitMap for the next mouse event
        L->>T: diff, then write only the changed cells
        L->>M: update(Msg::Rendered(frame time))
    end
```

**The event loop** blocks in one `crossbeam::select!` over input, sampler and a slow ticker: when
nothing happens, `omni` uses no CPU at all. When things *do* happen, it drains every pending
message before drawing once, so a burst of mouse events or a 1000× replay costs one frame, not
hundreds. Frame time is measured and shown in the header (`frame`, `p99`), estimated with the same
P² algorithm the charts use.

**Terminal state is RAII.** A `TerminalGuard` enters raw mode, the alternate screen and mouse
capture, and restores all three on drop *and* from a chained panic hook. A panic prints a
readable backtrace on a sane terminal instead of garbage on a raw one.

### The sampler thread

The sampler never queues without bound, never drifts, and can always be stopped. Every place it
can block (the warm-up, a full channel, the wait for the next deadline) is a `select!` that also
listens to the control channel, so `Shutdown` is honoured from any of them.

- **Warm-up.** Live CPU usage is the difference of two readings, so the first sample waits for
  `sysinfo`'s minimum update interval.
- **Deadline pacing.** The next sample is due at `started + next_delay(interval)`, measured from
  when the previous one *started*, so collection cost never accumulates into drift. `SetInterval`
  moves the current deadline immediately rather than after a possibly 10-second wait.
- **Backpressure, not bloat.** The channel holds two events. If the UI stalls, the sampler blocks.
- **A failed recorder is not fatal.** An I/O error becomes a `RecorderFailed` event, the recorder
  is dropped, and observation carries on.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#0E3A4A','primaryTextColor':'#E0FBFF','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0','edgeLabelBackground':'#141829','tertiaryColor':'#141829','tertiaryTextColor':'#E4E9F5','textColor':'#939CB8','compositeBackground':'#0F121F','compositeTitleBackground':'#141829','compositeBorder':'#2A304A','stateLabelColor':'#E0FBFF','altBackground':'#0F121F','transitionLabelColor':'#E4E9F5'}}}%%
stateDiagram-v2
    direction LR
    [*] --> Running: spawn
    state Running {
        direction LR
        [*] --> WarmUp
        WarmUp --> Sampling: warmup elapsed
        Sampling --> Recording: snapshot, with -r
        Sampling --> Sending: snapshot
        Recording --> Sending: flushed, or RecorderFailed
        Sending --> Waiting: delivered
        Waiting --> Sampling: deadline reached
        Waiting --> Waiting: SetInterval
        Sampling --> Finished: source exhausted
        Finished --> Idle: Finished delivered
    }
    Running --> [*]: Shutdown, at any blocking point
```

### The data model

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#8B5CF6','lineColor':'#8B93B0','tertiaryColor':'#0F121F','attributeBackgroundColorOdd':'#141829','attributeBackgroundColorEven':'#0F121F','rowOdd':'#141829','rowEven':'#0F121F','textColor':'#939CB8'}}}%%
erDiagram
    HostInfo ||--o{ Snapshot : "header of a session"
    Snapshot ||--|| CpuSample : cpu
    Snapshot ||--|| MemorySample : memory
    Snapshot ||--|| NetworkSample : network
    Snapshot ||--o{ DiskSample : disks
    Snapshot ||--o{ SensorSample : sensors
    Snapshot ||--o{ ProcessSample : "processes, PID-sorted"
    ProcessSample ||--|| ProcessKey : "identity"
    ProcessSample }o--o| ProcessSample : "parent"

    HostInfo {
        String hostname
        String os
        String cpu_brand
        u32 logical_cores
        u64 total_memory
        Option_u32 observer_pid "omni's own PID"
    }
    Snapshot {
        u64 timestamp_ms
        u64 uptime
        u32 collect_us "cost of this sample"
    }
    CpuSample {
        Vec_f32 per_core "0.01 percent steps"
        f32 total
        f32_3 load "1, 5, 15 min"
    }
    MemorySample {
        u64 used
        u64 total
        u64 swap_used
        u64 swap_total
    }
    NetworkSample {
        u64 rx_rate "bytes per second"
        u64 tx_rate
        u64 rx_total
        u64 tx_total
    }
    DiskSample {
        Arc_str name
        Arc_str mount
        u64 used
        u64 total
    }
    SensorSample {
        Arc_str label
        f32 celsius "0.1 degree steps"
    }
    ProcessSample {
        u32 pid PK
        Option_u32 parent FK
        Arc_str name "interned"
        f32 cpu
        u64 memory
        u64 start_time
        ProcState state
    }
    ProcessKey {
        u32 pid
        u64 start_time "defeats PID reuse"
    }
```

### Sources are interchangeable

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0'}}}%%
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
        sysinfo processes, networks, disks, sensors
        warmup = MINIMUM_CPU_UPDATE_INTERVAL
    }
    class SyntheticSource {
        PCG32 + fractal value noise
        compile storms every 75 s
        download bursts, process churn
    }
    class ReplaySource {
        RecordingReader over .omni bytes
        next_delay = recorded gap / speed
        ends when the file does
    }
    class Sampler {
        +spawn(source, interval, recorder) Sampler
        +events() Receiver~SamplerEvent~
        +set_interval(Duration)
    }
    Source <|.. LiveSource
    Source <|.. SyntheticSource
    Source <|.. ReplaySource
    Sampler o-- Source : owns one
```

<br/>

## ⏪ Time travel

The time-travel cursor is a **lifetime sequence number**, not an index. It stays valid while new
samples arrive and old ones are evicted, and it is clamped when the sample it points at falls off
the end of the ring. Pausing freezes only the *view*: the sampler, the recorder and the anomaly
detectors keep running.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#262E52','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0','edgeLabelBackground':'#141829','tertiaryColor':'#141829','tertiaryTextColor':'#E4E9F5'}}}%%
stateDiagram-v2
    direction LR
    state "● LIVE" as Live
    state "⏸ PAUSED at T−n" as Paused
    [*] --> Live
    Live --> Paused: space, ←, h, Home, click or scroll a chart
    Paused --> Paused: ← → step 1, ⇧ step 10, click to seek
    Paused --> Paused: a sample arrives, the cursor is clamped if evicted
    Paused --> Live: space, End, Esc, or step onto the newest sample
```

The reducer is a small state machine of input modes. Every transition below is a unit test or is
exercised by the [random-session property test](#-correctness). The confirmation prompt captures
the process's `(pid, start_time)` when it opens, so neither a re-sort nor a new process that reuses
the PID can redirect the signal; `y` and `K` return an `Effect::Signal` for the runtime to perform.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#064E3B','primaryTextColor':'#ECFDF5','primaryBorderColor':'#4ADE80','lineColor':'#8B93B0','edgeLabelBackground':'#141829','tertiaryColor':'#141829','tertiaryTextColor':'#E4E9F5','noteBkgColor':'#3B2F6B','noteTextColor':'#F5EEFF','noteBorderColor':'#8B5CF6'}}}%%
stateDiagram-v2
    direction LR
    [*] --> Normal
    Normal --> Search: /
    Search --> Search: type, Backspace, Ctrl-W, Ctrl-U
    Search --> Normal: Enter keeps the filter, Esc clears it
    Normal --> Help: ? or F1
    Help --> Normal: any other key
    Normal --> Confirm: x, only when LIVE and not paused
    Confirm --> Normal: y SIGTERM, K SIGKILL, n cancels
    Normal --> [*]: q
    Help --> [*]: q
```

<br/>

## 🚨 Anomaly detection

Each metric has its own detector. A `SpikeDetector` scores a value against an exponentially
weighted baseline *before* learning from it, so a spike can't mask itself.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0','edgeLabelBackground':'#141829'}}}%%
flowchart LR
    x(["observe(x)"]) -- NaN --> none(["None"])
    x --> warm{"warmed up?"}
    warm -- yes --> thr{"(x − μ) / max(σ, floor)<br/>> threshold?"}
    thr -- yes --> cand["candidate"] --> learn
    thr -- no --> learn
    warm -- no --> learn
    learn["learn μ and σ²<br/><sub>EWMA · West, 1979</sub>"] --> quiet{"in the refractory<br/>period?"}
    quiet -- "yes: count down" --> none
    quiet -- no --> verdict{"candidate?"}
    verdict -- no --> none
    verdict -- yes --> some(["Some(Anomaly)<br/><sub>and arm the refractory period</sub>"])

    classDef good fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    classDef step fill:#141829,stroke:#5EE7FF,color:#E4E9F5
    classDef ask fill:#262E52,stroke:#8B5CF6,color:#F5EEFF
    class some bad
    class none good
    class learn,cand step
    class warm,thr,quiet,verdict ask
```

| Detector | Signal | Span | Threshold | σ floor | Refractory | Why it is shaped this way |
|---|---|---:|---:|---:|---:|---|
| CPU surge | total % | 45 | 3.5σ | 4.0 | 20 | Critical above 90 %; names the top process. |
| Runaway core | each core % | 30 | 4.5σ | 9.0 | 25 | Reported only while the total is under 60 %: one pegged core hidden behind a calm average is a runaway thread. |
| Download burst | `ln(1 + rx B/s)` | 45 | 4.0σ | 0.9 | 15 | Network spans orders of magnitude, so it is scored in log space and reported as a multiple of the baseline. |
| Thermal rise | hottest sensor °C | 60 | 4.0σ | 1.5 | 30 | Slow-moving, so a long baseline and a long silence. |
| Memory pressure | used % | | 90 % | | clears at 85 % | A hysteresis band, not a z-score: one alarm per episode, no flapping at the edge. |

What the detectors found in the first six minutes of a synthetic hour
(`cargo run -p omni-collect --example synth -- hour.omni 3600 1 && omni --inspect hour.omni`):

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','cScale0':'#064E3B','cScale1':'#4A0F1D','cScale2':'#064E3B','cScale3':'#4A0F1D','cScale4':'#064E3B','cScale5':'#4A0F1D','cScale6':'#7C2D12','cScale7':'#4A0F1D','cScaleLabel0':'#ECFDF5','cScaleLabel1':'#FFE4EA','cScaleLabel2':'#ECFDF5','cScaleLabel3':'#FFE4EA','cScaleLabel4':'#ECFDF5','cScaleLabel5':'#FFE4EA','cScaleLabel6':'#FFF1E6','cScaleLabel7':'#FFE4EA','primaryTextColor':'#E4E9F5','lineColor':'#8B93B0'}}}%%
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
```

<br/>

## 📼 The `.omni` session format

A recording is a header and a stream of self-delimiting, checksummed frames. Each frame is
encoded as a **delta against the previous one**.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryTextColor':'#E4E9F5','lineColor':'#4A526E','clusterBkg':'#0F121F','clusterBorder':'#2A304A','titleColor':'#939CB8'}}}%%
flowchart LR
    subgraph FILE["a .omni file"]
        direction LR
        magic["<b>magic</b><br/>OMNI 0x89 REC<br/><sub>8 bytes</sub>"]:::sig
        ver["<b>ver</b><br/>1<br/><sub>1 byte</sub>"]:::sig
        subgraph H["header frame"]
            direction LR
            hl["len<br/><sub>varint</sub>"]:::len --> hp["HostInfo<br/><sub>payload</sub>"]:::pay --> hc["CRC-32<br/><sub>4 bytes LE</sub>"]:::crc
        end
        subgraph F1["frame 1 · full"]
            direction LR
            f1l["len"]:::len --> f1p["Snapshot<br/><sub>vs empty context</sub>"]:::pay --> f1c["CRC-32"]:::crc
        end
        subgraph F2["frame 2 … n · deltas"]
            direction LR
            f2l["len"]:::len --> f2p["Δ Snapshot<br/><sub>vs frame n−1</sub>"]:::pay --> f2c["CRC-32"]:::crc
        end
        magic --> ver --> H --> F1 --> F2
    end
    classDef sig fill:#3B0F6B,stroke:#D8B4FE,color:#F5EEFF
    classDef len fill:#262E52,stroke:#8B93B0,color:#E4E9F5
    classDef pay fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef crc fill:#7C2D12,stroke:#F97316,color:#FFF1E6
```

Inside a frame, every scalar counter is a zig-zag varint of its change, per-core CPU is the change
of a 0.01 %-resolution integer, and strings are interned in-band. Processes are where the bytes
are, so they get the most care:

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0','edgeLabelBackground':'#141829'}}}%%
flowchart LR
    p(["next process,<br/>in PID order"]) --> gap["Δ pid<br/><sub>zig-zag varint</sub>"]
    gap --> known{"same pid, start_time,<br/>parent and name as in<br/>the previous frame?"}
    known -- "yes: known" --> k["tag = KNOWN | state<br/>Δ cpu · Δ memory"]
    known -- "no: new or changed" --> n["tag = state<br/>parent · name · start_time<br/>cpu · memory"]
    n --> name{"name already<br/>interned?"}
    name -- yes --> id["string id<br/><sub>varint</sub>"]
    name -- no --> lit["new id + UTF-8 bytes<br/><sub>spelled out once per recording</sub>"]
    k --> sz(["≈ 4 bytes"])
    classDef small fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef mid fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    class sz,k small
    class n,id,lit mid
```

**Where the bytes go.** These are real measurements of steady-state frames, on the 33-process demo
machine and on a 783-process macOS laptop recorded live with `omni -r`. "Context-free" encodes each
frame on its own, with no previous frame to diff against and no string table.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','xyChart':{'backgroundColor':'#0F121F','titleColor':'#E4E9F5','xAxisLabelColor':'#939CB8','yAxisLabelColor':'#939CB8','xAxisTitleColor':'#939CB8','yAxisTitleColor':'#939CB8','xAxisLineColor':'#4A526E','yAxisLineColor':'#4A526E','xAxisTickColor':'#4A526E','yAxisTickColor':'#4A526E','plotColorPalette':'#FF4D6D, #4ADE80'}}}}%%
xychart-beta
    title "Bytes per frame, real 783-process Mac"
    x-axis ["context-free", ".omni delta frame"]
    y-axis "bytes" 0 --> 22000
    bar [20838, 0]
    bar [0, 3415]
```

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','fontSize':'13px'},'sankey':{'showValues':true,'linkColor':'gradient','nodeAlignment':'justify','width':900,'height':380}}}%%
sankey-beta
Context-free frame,Removed by deltas and interning,17423
Context-free frame,Written .omni frame,3415
Written .omni frame,Processes (783),3231
Written .omni frame,Disks and sensors,128
Written .omni frame,Scalars and timestamps,38
Written .omni frame,Per-core CPU (10),18
```

| Steady-state frame | Demo machine (33 processes, 12 cores) | Real Mac (783 processes, 10 cores) |
|---|---:|---:|
| Context-free encoding | 1 105 B | 20 838 B |
| **`.omni` delta frame** | **349 B (3.2× smaller)** | **3 415 B (6.1× smaller)** |
| ↳ processes | 232 B | 3 231 B (4.1 B per process) |
| ↳ disks and sensors | 51 B | 128 B |
| ↳ scalars and timestamps | 45 B | 38 B |
| ↳ per-core CPU | 21 B | 18 B |
| + framing (length varint and CRC-32) | 5 B | 5 B |

**Exactly lossless.** The model is quantised at the source, so `decode(encode(s)) == s`, bit for bit.
Property tests check this on arbitrary snapshots, and the end-to-end test checks it across a real
file written by the real sampler thread.

**Defensive.** The `0x89` byte (borrowed from PNG) catches 7-bit-stripping transports. Every length
is bounds-checked and every addition is `checked_`. Three libFuzzer targets hammer the decoder, the
varint codec and the fuzzy matcher. And a damaged file is never all-or-nothing:

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0','edgeLabelBackground':'#141829'}}}%%
flowchart LR
    open(["RecordingReader::new(bytes)"]) --> sig{"magic and<br/>version ok?"}
    sig -- no --> err(["Err: bad magic or<br/>unsupported version"])
    sig -- yes --> next["next_frame()"]
    next --> eof{"at the end<br/>of the bytes?"}
    eof -- yes --> clean(["Tail::Clean"])
    eof -- no --> take{"len, payload and<br/>CRC-32 complete?"}
    take -- "cut short" --> trunc(["Tail::Truncated<br/><sub>the recorder died mid-write;<br/>every earlier frame is kept</sub>"])
    take -- yes --> crc{"CRC<br/>matches?"}
    crc -- no --> corrupt(["Tail::Corrupt(Checksum)<br/><sub>every earlier frame is kept</sub>"])
    crc -- yes --> dec{"payload<br/>decodes?"}
    dec -- no --> corrupt2(["Tail::Corrupt(Decode)"])
    dec -- yes --> snap["yield Snapshot"] --> next
    classDef ok fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef warn fill:#7C2D12,stroke:#FBBF24,color:#FFF1E6
    classDef bad fill:#4A0F1D,stroke:#FF4D6D,color:#FFE4EA
    class clean,snap ok
    class trunc warn
    class err,corrupt,corrupt2 bad
```

`omni --inspect` streams a recording through the decoder, P², Welford and the anomaly detectors in
constant memory, whatever the file's length, and reports exactly how it ends:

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
    …
    … and 89 more
```

<br/>

## 🎨 Rendering

No chart widgets from a library: every panel is drawn cell by cell into ratatui's buffer, and the
finished buffer can go to three different places.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0','clusterBkg':'#0F121F','clusterBorder':'#2A304A','titleColor':'#5EE7FF','edgeLabelBackground':'#141829'}}}%%
flowchart LR
    model[("Model")] --> view["view(&model)"]
    subgraph W["hand-written widgets"]
        direction TB
        area["area_chart<br/><sub>gradient body + Braille crest</sub>"]
        heat["heatmap<br/><sub>▀ two cores per row</sub>"]
        gauge["slim_gauge<br/><sub>▄ ▖ half-cell steps</sub>"]
        spark["sparkline<br/><sub>▁▂▃▄▅▆▇█</sub>"]
    end
    lut[["OKLab gradient LUTs<br/><sub>256 entries, baked once</sub>"]]
    view --> W --> buf[("Buffer")]
    lut -.-> W
    buf --> depth{"colour<br/>depth"}
    depth -- truecolor --> term["terminal<br/><sub>diffed</sub>"]
    depth -- "256" --> post["one post-pass:<br/>RGB → nearest xterm-256<br/><sub>redmean distance</sub>"] --> term
    buf --> svg["to_svg<br/><sub>styled runs → text spans<br/>block glyphs → exact rects</sub>"] --> file["docs/*.svg"]
    buf --> test["TestBackend<br/><sub>unit tests · benches</sub>"]
    classDef out fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    class term,file,test out
```

- **Area charts** combine a solid body, shaded bottom-up through a gradient, with a Braille crest
  that has 4× the vertical resolution of the cell grid.
- **Gradients are interpolated in OKLab** (Ottosson, 2020), a perceptually uniform space, so a
  blue-to-cyan ramp doesn't pass through mud. Each is baked once into a 256-entry LUT, so a lookup
  per cell is just an index.
- **The per-core heatmap** packs up to two cores per character row using `▀`, with independent
  foreground and background colours. When there are more cores than pixel rows, neighbours are
  merged by their *maximum*, so a single pegged core is never averaged away.
- **The 256-colour fallback** is a single post-pass over the finished buffer that maps every RGB
  value to the nearest xterm-256 colour under a redmean-weighted distance. Widgets never know.
- **SVG export** walks the same buffer, merges runs of identical style into `<text>` spans, and
  turns block elements (`█ ▀ ▄ ▐ ▖ ▁…▇ ▏…▉`) into exact `<rect>`s so fills tile without seams.
- **Layout degrades by whole words.** A panel's right-hand title is dropped rather than allowed
  to collide with the left one, and the header picks the most informative host description that fits.

<br/>

## 🧮 The algorithms

All of these live in `omni-core` and are documented at the module level, with references.

| | Algorithm | Why this one |
|---|---|---|
| `Ring<T>` | Fixed-capacity circular buffer addressed by **lifetime sequence numbers** | A time-travel cursor stays valid while samples arrive and are evicted; exact-size, double-ended iteration. |
| `SlidingMax` / `SlidingMin` | **Monotonic deque**, direction chosen by a const generic | Window peaks in amortised O(1) instead of O(window) per sample. |
| `Welford` | **Welford's online moments** + **Chan, Golub & LeVeque's parallel merge** | Numerically stable mean and variance in one pass; merging lets statistics roll up. |
| `Ewma`, `EwmStats` | Exponentially weighted mean and **variance (West, 1979)** | Baselines that adapt as a machine's "normal" changes. |
| `P2Quantile` | **P² (Jain & Chlamtac, 1985)** | p95 and p99 with five markers and no stored samples, within 2 % of the exact tail quantiles of skewed test data. |
| `SpikeDetector` | EWMA z-score, scored **before** learning, with warm-up, noise floor and refractory period | A spike can't mask itself, an idle machine doesn't cry "40σ" at a 0.3 % blip, and one sustained burst is one event. |
| `FuzzyMatcher` | **fzy's optimal dynamic programme** over two score matrices, with backtracking | The best alignment, not the first; match positions for highlighting; no allocation after warm-up. |
| `BrailleCanvas` | 2×4 sub-cell rasteriser with **Bresenham** lines and column fills | 4× the vertical resolution of character cells for chart crests. |
| `codec` | **LEB128** varints, **zig-zag** signed coding, **CRC-32** (IEEE) with its table built by a `const fn` | Compact, self-delimiting, checksummed frames; the CRC table costs nothing at runtime. |
| `math::sqrt` | Newton–Raphson **plus an exact `u128` midpoint test** | `core` has no `sqrt`. This one is *correctly rounded*: a property test checks it bit for bit against `std`. |
| `Pcg32`, `fbm` | **PCG-XSH-RR** and fractal value noise | A synthetic workstation that is deterministic per seed but looks organic. |
| `fmt` | Allocation-free `Display` for bytes, rates, durations and clocks | Formatting in the render loop shouldn't allocate. |

<br/>

## 🏎 Performance

Criterion medians on an Apple M4 laptop, rustc 1.87, release profile. To reproduce:
`cargo bench -p omni-core --bench core -p omni-collect --bench codec -p omni-tui --bench frame`.

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','xyChart':{'backgroundColor':'#0F121F','titleColor':'#E4E9F5','xAxisLabelColor':'#939CB8','yAxisLabelColor':'#939CB8','xAxisTitleColor':'#939CB8','yAxisTitleColor':'#939CB8','xAxisLineColor':'#4A526E','yAxisLineColor':'#4A526E','xAxisTickColor':'#4A526E','yAxisTickColor':'#4A526E','plotColorPalette':'#5EE7FF'}}}}%%
xychart-beta
    title "Nanoseconds per observation (lower is better)"
    x-axis ["Ring push", "SlidingMax", "Welford", "Braille cell", "P² p99", "SpikeDetector", "fuzzy score"]
    y-axis "ns" 0 --> 125
    bar [5.2, 8.8, 12.5, 44, 61, 97, 116]
```

| Benchmark | Work | Median | Per item |
|---|---|---:|---:|
| `Ring::push` (capacity 600) | 10 000 samples | 52 µs | 5.2 ns |
| `SlidingMax` (window 600) | 10 000 samples | 88 µs | 8.8 ns |
| `Welford::push` | 10 000 samples | 125 µs | 12.5 ns |
| `P2Quantile` (p99) | 10 000 samples | 606 µs | 61 ns |
| `SpikeDetector::observe` | 10 000 samples | 974 µs | 97 ns |
| `FuzzyMatcher::score`, `"gchrnd"` | 1 000 process names | 116 µs | 116 ns |
| `BrailleCanvas` area chart | 200×20 cells | 176 µs | 44 ns per cell |
| `.omni` encode | 600 frames | 1.50 ms | 2.5 µs per frame |
| `.omni` decode + CRC check | 600 frames | 2.09 ms | 3.5 µs per frame |
| `Model::update(Sample)` | 1 snapshot into a 600-sample history | 10 µs | |
| full `view` + buffer diff, 120×36 | 1 frame | 0.69 ms | |
| full `view` + buffer diff, 200×60 | 1 frame | 1.51 ms | |

At the default 1 Hz, the reducer and a full 200×60 frame together cost about 1.5 ms of CPU per
second. The expensive part of a live sample is the operating system: one `sysinfo` refresh of 783
processes takes about 96 ms of wall time on this laptop. That cost lands on the sampler's own
thread, which is the reason it has one. The UI never waits for it, and keystrokes stay instant.
The storage panel shows each sample's cost as `collect`.

When live, the header shows `omni`'s own CPU, memory and frame-time p99 at all times, so you don't
have to take this table's word for it. (Headless SVG renders have no terminal to time, so they
leave the frame time out rather than invent one.)

<br/>

## 🛡 Correctness

```sh
cargo test --workspace                       # 111 unit + property tests, 11 doctests, 6 integration tests
OMNI_MONKEY_CASES=1000 cargo test --profile deep -p omni-tui --test state_machine   # optimised + overflow checks
cd fuzz && cargo +nightly fuzz run decode_recording                                 # or fuzzy_match, varint
```

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','quadrant1Fill':'#0E3A4A','quadrant2Fill':'#3B0F6B','quadrant3Fill':'#141829','quadrant4Fill':'#064E3B','quadrant1TextFill':'#5EE7FF','quadrant2TextFill':'#D8B4FE','quadrant3TextFill':'#939CB8','quadrant4TextFill':'#4ADE80','quadrantPointFill':'#FBBF24','quadrantPointTextFill':'#E4E9F5','quadrantXAxisTextFill':'#939CB8','quadrantYAxisTextFill':'#939CB8','quadrantTitleFill':'#939CB8','quadrantInternalBorderStrokeFill':'#2A304A','quadrantExternalBorderStrokeFill':'#4A526E'}}}%%
quadrantChart
    title Seven kinds of tests, by scope and by who picks the inputs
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
    Replay equivalence: [0.9, 0.38]
    CLI tests: [0.84, 0.14]
```

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','pie1':'#8B5CF6','pie2':'#5EE7FF','pie3':'#4ADE80','pie4':'#FBBF24','pie5':'#FF4D6D','pieStrokeColor':'#0B0D17','pieStrokeWidth':'2px','pieOuterStrokeWidth':'0px','pieTitleTextColor':'#939CB8','pieSectionTextColor':'#0B0D17','pieLegendTextColor':'#939CB8','pieOpacity':'0.95'}}}%%
pie showData
    title 128 tests, by suite
    "omni-core unit + property" : 48
    "omni-tui unit" : 42
    "omni-collect unit + property" : 21
    "doctests" : 11
    "integration: CLI, replay, state machine" : 6
```

- **Property tests** (proptest) pit each algorithm against a naive oracle or an invariant: ring vs.
  a bounded `VecDeque`, sliding max vs. a brute-force window scan, Welford vs. two-pass variance,
  Chan's merge vs. concatenation, P² markers stay ordered and within the extremes, fuzzy match
  positions spell the needle, Bresenham lines are connected, `sqrt` vs. `std` *bit-exactly*,
  varints round-trip, and whole sessions of arbitrary snapshots encode and decode losslessly.
- **The reducer is tested like a state machine**: selection survives re-sorting by process
  identity, a kill confirmation targets the identity it was opened for, and time travel pins a
  moment while samples keep arriving, then clamps when that moment is evicted.
- **The reducer under random abuse** (`crates/omni-tui/tests/state_machine.rs`): proptest drives
  the model with long random interleavings of keystrokes, clicks and scrolls (routed through the
  real hit map of the last rendered frame), samples, ticks, source exhaustion and terminal resizes.
  It renders after every step and checks the invariants: the cursor never dangles, the selected row
  *is* the selected process, a synthetic machine can never be signalled, and nothing but `q` quits.
  On its first run it found a real bug. `bool::then_some` evaluates its argument eagerly, so
  `rows.len() - 1` underflowed whenever the table was empty, which meant a search with no matches
  crashed debug builds (release builds wrapped silently). It is now a named regression test, and the
  `deep` profile exists so that long randomised runs are fast *and* still trap on overflow.
- **CLI tests** run the built binary: SVG export is deterministic byte for byte, `--inspect`
  detects a torn file and reports the last good frame, and bad input fails with a message.
- **Fuzzing**: the decoder must never panic, hang or over-allocate on arbitrary bytes (half of all
  inputs get a valid signature so the fuzzer reaches frame decoding). The fuzzy matcher must agree
  with a naive oracle and return strictly increasing, correctly folded match positions.
- **End-to-end equivalence** (`crates/omni-tui/tests/replay_equivalence.rs`) records a session
  through the real sampler thread, replays the file through a second one, and compares everything:

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0','clusterBkg':'#0F121F','clusterBorder':'#2A304A','titleColor':'#939CB8','edgeLabelBackground':'#141829'}}}%%
flowchart LR
    subgraph A["original"]
        direction TB
        syn["SyntheticSource(2026)"] --> s1["Sampler thread"]
        s1 --> w["RecordingWriter"] --> f[("session.omni")]
        s1 --> m1["Model A"]
    end
    subgraph B["replayed"]
        direction TB
        rs["ReplaySource(speed 1000)"] --> s2["Sampler thread"] --> m2["Model B"]
    end
    f --> rs
    m1 & m2 --> eq{{"assert_eq!"}}
    eq --> e1["snapshots: bit-identical"]
    eq --> e2["mean · p95 · peak of cpu, mem, rx"]
    eq --> e3["every anomaly title"]
    eq --> e4["the rendered 170×50 frame"]
    eq --> e5["under 400 B a frame, clean tail"]
    classDef ok fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    class e1,e2,e3,e4,e5 ok
```

### Continuous integration

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','primaryColor':'#141829','primaryTextColor':'#E4E9F5','primaryBorderColor':'#5EE7FF','lineColor':'#8B93B0','clusterBkg':'#0F121F','clusterBorder':'#2A304A','titleColor':'#5EE7FF','edgeLabelBackground':'#141829'}}}%%
flowchart LR
    push(["push · pull request"]) --> lint & test & monkey & msrv & nostd & fuzz & bench
    lint["<b>lint</b><br/>rustfmt --check<br/>clippy pedantic -D warnings<br/>rustdoc -D warnings"]
    subgraph test["test matrix"]
        direction TB
        lin["ubuntu"] ~~~ mac["macOS"] ~~~ win["windows"]
    end
    monkey["<b>monkey</b><br/>2 000 random sessions<br/>--profile deep"]
    msrv["<b>msrv</b><br/>cargo check on 1.87"]
    nostd["<b>no_std</b><br/>omni-core for<br/>thumbv7em-none-eabihf"]
    subgraph fuzz["fuzz · 60 s each, nightly"]
        direction TB
        fz1["decode_recording"] ~~~ fz2["fuzzy_match"] ~~~ fz3["varint"]
    end
    bench["<b>bench</b><br/>every Criterion<br/>suite compiles"]
    classDef job fill:#0E3A4A,stroke:#5EE7FF,color:#E0FBFF
    classDef os fill:#064E3B,stroke:#4ADE80,color:#ECFDF5
    classDef fz fill:#7C2D12,stroke:#F97316,color:#FFF1E6
    class lint,monkey,msrv,nostd,bench job
    class lin,mac,win os
    class fz1,fz2,fz3 fz
```

There is no Miri job: every workspace crate forbids `unsafe`, so the code under test has no
undefined behaviour for it to find. Overflow is caught by debug tests and the `deep` profile.

<br/>

## ⌨ Key bindings

| Processes | | Time travel | | View | |
|---|---|---|---|---|---|
| `↑ ↓` `j k` | select | `space` | pause / resume | `+ -` | sampling interval |
| `PgUp PgDn` | page | `← →` `h l` | step one sample | `T` | next theme |
| `g G` | top / bottom | `⇧← ⇧→` `H L` | step ten samples | `?` | help |
| `/` | fuzzy search | `Home End` | oldest / live | `q` | quit |
| `s` · `c m p n` | cycle sort · cpu/mem/pid/name | click | seek on any chart | | |
| `t` | process tree | scroll | scrub on any chart | | |
| `x` | signal (TERM / KILL) | `Esc` | back to live | | |

The mouse works too: click a process to select it, scroll the table, and click or scroll on a chart to seek.

<br/>

## 🗂 Project layout

```mermaid
%%{init: {'theme':'base','themeVariables':{'fontFamily':'ui-monospace, SFMono-Regular, Menlo, monospace','pie1':'#4ADE80','pie2':'#8B5CF6','pie3':'#5EE7FF','pie4':'#F97316','pieStrokeColor':'#0B0D17','pieStrokeWidth':'2px','pieOuterStrokeWidth':'0px','pieTitleTextColor':'#939CB8','pieSectionTextColor':'#0B0D17','pieLegendTextColor':'#939CB8','pieOpacity':'0.95'}}}%%
pie showData
    title Lines of Rust, tests and benches included
    "omni-tui" : 4801
    "omni-core" : 2661
    "omni-collect" : 2379
    "fuzz targets" : 73
```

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
    ├── tests/          replay equivalence · state machine · CLI
    └── benches/
fuzz/                   libFuzzer targets: decode_recording · fuzzy_match · varint
```

<br/>

<div align="center">

<sub>MIT licensed. See [LICENSE](LICENSE).</sub>

<sub>◆ omni · built with Rust, ratatui, crossterm, sysinfo and crossbeam</sub>

</div>
