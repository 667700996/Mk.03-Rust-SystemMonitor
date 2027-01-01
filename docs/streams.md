# From samples to numbers

This page is the long version of seven sections of the README. They follow a reading from the machine, or from the made-up one of `--demo`, into the statistics that omni keeps of it. Nearly all of it is in `omni-core`, which has no dependencies; the sources and the sampler are in `omni-collect`.

- [The sampler thread](#the-sampler-thread)
- [The synthetic workstation](#the-synthetic-workstation)
- [What a snapshot is](#what-a-snapshot-is)
- [Rings and sliding windows](#rings-and-sliding-windows)
- [Moments without storage](#moments-without-storage)
- [Quantiles without samples](#quantiles-without-samples)
- [A correctly rounded square root without std](#a-correctly-rounded-square-root-without-std)

## The sampler thread

<sub>In short: [README](../README.md#the-sampler-thread)</sub>

The sampler's states, from spawn to stop:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","stateBkg":"#252C4A","stateLabelColor":"#FFFFFF","labelColor":"#FFFFFF","transitionColor":"#8088A6","transitionLabelColor":"#FFFFFF","compositeBackground":"#8B93B01F","compositeTitleBackground":"#4B5580","compositeBorder":"#8088A6","altBackground":"#8B93B01F","specialStateColor":"#8088A6","innerEndBackground":"#8088A6","labelBackgroundColor":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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

**Why.** The `sysinfo` refresh of every process, disk and sensor is the slowest thing omni does
([Performance](../README.md#-performance)). That work must
never block a keystroke, queue without bound or ignore a request to stop.

**Principle.** Every place the sampler waits (the first CPU refresh, the next deadline, a full events channel)
is a `select!` that also listens to the control channel, so `Shutdown` is honoured from any of them. A sample or a frame write already in progress finishes first. The next sample is due one interval after this one was due, so neither collection time nor the wake-up latency of a sleep accumulates as drift. At most a sixteenth of an interval is made up for at a time, so two samples never come much closer than was asked for, and after a stall nobody hurries to catch up. `SetInterval` re-paces
that deadline from the same start. If writing a frame fails, the sampler reports `RecorderFailed`,
drops the recorder and keeps sampling.

**Structure.** A live sample comes from [`LiveSource`](../crates/omni-collect/src/live.rs), which refreshes CPU,
memory and network on every sample, and processes, disks and sensors at most every 900&nbsp;ms. It skips
Linux threads (listed as tasks, they would be counted twice), which also hides kernel threads such
as `kworker`. It also skips the sealed macOS system volumes under `/System/Volumes`.

**Cost.** One operating-system thread, asleep between samples; it shares no lock with the UI, only the
channels. In four minutes side by side on a Mac at the default interval, omni took 240 samples; counting from when each sample began, as it did before, took 238.

**Tests.** [`sampler.rs`](../crates/omni-collect/src/sampler.rs) checks that interval changes apply
immediately, that dropping the sampler never deadlocks even when the UI stops reading, that the recorder writes exactly what was emitted, that small delays do not add up while a large one is not caught up with, and that sampling goes on after the recorder has failed.

**Limits.** If the UI stalls, the sampler blocks rather than buffers: memory stays bounded, but sampling and
recording pause with the UI. When the UI catches up, the first three snapshots it receives are from
the start of the stall (two in the channel, one waiting to be sent). It folds in what has
arrived and draws once per batch, one frame or two depending on how the two threads interleave. The
history then has a gap that the charts, indexed by sample rather than by time, do not show.

## The synthetic workstation

<sub>In short: [README](../README.md#the-synthetic-workstation)</sub>

This is seed 42's total CPU, plotted at every other sample:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#1D4ED8"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.line-plot-0 path{stroke:#5EE7FF !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
xychart-beta
    accTitle: Total CPU of the synthetic workstation
    accDescr: 240 samples with seed 42: about 10 per cent idle with small bumps and three plateaus near 92 to 94 per cent around samples 30, 105 and 180, the compile storms.
    title "Seed 42: total CPU % over 240 samples"
    x-axis "sample" 0 --> 238
    y-axis "CPU %" 0 --> 100
    line [10,10,11,11,11,11,10,11,11,11,11,11,11,10,11,65,92,93,91,92,92,92,93,67,39,11,11,11,11,10,10,17,17,17,9,9,10,16,16,17,9,11,11,10,10,11,18,18,18,10,10,10,37,92,93,93,94,92,91,91,78,52,23,10,10,10,10,10,10,11,10,10,10,10,9,9,17,16,10,10,10,10,10,10,10,10,10,10,10,9,63,93,92,93,93,92,93,93,65,38,11,11,12,12,13,11,11,10,10,10,10,10,10,9,9,9,9,9,9,9]
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/demo-cpu-dark.svg">
  <img src="media/diagrams/demo-cpu-light.svg" alt="Line chart of the synthetic workstation's total CPU: about 10 per cent idle with small bumps and three plateaus near 92 to 94 per cent around samples 30, 105 and 180, the compile storms.">
</picture>

</details>

**Why.** Screenshots, tests and newcomers need a machine that is busy, varied and identical every
time.

**Principle.** [`SyntheticSource`](../crates/omni-collect/src/synthetic.rs) is a 12-core, 32&nbsp;GiB
"workstation" running 32 resident processes (33 with its scripted omni process), driven by a PCG32 (PCG-XSH-RR) generator[^pcg] on stream `0x0DD5EED5`
and fractal value noise. A compile storm starts every 75&nbsp;s and lasts 22&nbsp;s, fanning out `rustc`
children under `cargo`. From sample 41 on it also plants a rare single-core runaway (a
chance of 1 in 53 per sample; one random core pinned for 3–6 samples) for the per-core detector to
find.

`--demo` also has four chores, small work that comes back by itself: `systemd` every 60&nbsp;s and
`postgres: checkpointer` every 300&nbsp;s by the clock, `NetworkManager` 120&nbsp;s after it last began, and
`restic` 180&nbsp;s after it was done. They are there to be [heard](beats.md), begin after the first minute and
leave the totals of the machine as they are. The recordings of the `synth` example are without them unless its
last argument is `chores`.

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

## What a snapshot is

<sub>In short: [README](../README.md#what-a-snapshot-is)</sub>

Every frame encodes one `Snapshot` ([`model.rs`](../crates/omni-collect/src/model.rs)); the header
encodes the `HostInfo` once. The types and their fields:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","attributeBackgroundColorOdd":"#313A5E","attributeBackgroundColorEven":"#252C4A","rowOdd":"#313A5E","rowEven":"#252C4A","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.edgeLabel p{font-size:14px !important;color:#FFFFFF !important;margin:0 3px;border-radius:10px;padding:0 6px;background:#5B6482}.edgeLabel rect,.relationshipLabelBox,.labelBkg{fill:#5B6482 !important;background:#5B6482 !important;opacity:1 !important}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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

## Rings and sliding windows

<sub>In short: [README](../README.md#rings-and-sliding-windows)</sub>

A ring of capacity 6 after 9 pushes, with a cursor at sequence 4:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: A ring addressed by sequence numbers
    accDescr: A ring of capacity 6 after 9 pushes, so first_seq is 3 and sequences 0 to 2 are evicted. Slots 0 to 5 hold sequences 6, 7, 8, 3, 4 and 5. The head, slot 3, holds the oldest. A cursor at sequence 4 resolves to slot 4, highlighted.
    subgraph ring["Ring, capacity 6, after 9 pushes:<br/>first_seq = 3, seq 0–2 evicted"]
        direction LR
        s0["slot 0<br/>seq 6"] --- s1["slot 1<br/>seq 7"] --- s2["slot 2<br/>seq 8<br/>newest"] --- s3["slot 3<br/>head<br/>seq 3<br/>oldest"] --- s4["slot 4<br/>seq 4<br/>cursor"] --- s5["slot 5<br/>seq 5"]
    end
    class s0,s1,s2,s3,s5 core
    class s4 tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
```

<sub>A ring of capacity 6 after 9 pushes: `first_seq` is 3 and sequences 0–2 are evicted; slots 0–5
hold sequences 6, 7, 8, 3, 4 and 5, and the head, slot 3, holds the oldest. A cursor at sequence 4
resolves to slot 4. Purple is `omni-core` (the ring); blue is `omni-tui` (the cursor that reads it).</sub>

**Why.** History must be fixed-size, cheap to push and addressable by a cursor that outlives
eviction; the peak over the retained history must not cost O(history) per sample.

**Principle.** [`Ring<T>`](../crates/omni-core/src/ring.rs) counts every push. With capacity $`C`$ and
$`P`$ pushes it holds $`\min(P, C)`$ items, and the oldest has sequence number
$`\text{first\_seq} = P - \text{len}`$. Sequence $`s`$ is present iff $`\text{first\_seq} \le s < P`$, at offset
$`s - \text{first\_seq}`$ from the head. [`SlidingMax`](../crates/omni-core/src/window.rs) keeps a
_monotonic deque_ of `(seq, value)`: a new value pops every older value it dominates, and the front
expires when it leaves the window. Each sample is pushed and popped at most once, so the cost is O(1)
amortised. Minimum and maximum share one type, `SlidingExtremum<const MAX: bool>`, with no runtime
branch on the direction.

**Cost.** O(1) per push, and amortised O(1) per sliding-window update with O(w) memory, both a few
nanoseconds.

**Tests.** Property tests compare the ring with a bounded `VecDeque`
and the window with a brute-force scan; NaN occupies a slot but never becomes the extremum.

## Moments without storage

<sub>In short: [README](../README.md#moments-without-storage)</sub>

The weight an EWMA gives a sample of each age, for the CPU
detector (span 45, half-life 15.6 samples; bars) and for the `ewma` readout under the CPU chart (span 8, half-life 2.8 samples; line):

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#A9C1F7, #6D28D9"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.bar-plot-0 rect{fill:#3B4A7A !important;stroke:#3B4A7A !important}.line-plot-1 path{stroke:#5EE7FF !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/ewma-weights-dark.svg">
  <img src="media/diagrams/ewma-weights-light.svg" alt="Bars and a line: a span-45 EWMA (bars) gives the newest sample 4.35 per cent weight, decaying slowly to 0.30 per cent at age 60; a span-8 EWMA (line) gives 22.2 per cent, falling below 1 per cent by age 15.">
</picture>

</details>

**Why.** Every metric needs a mean, σ and a smoothed value over an unbounded session, in constant
memory and without the catastrophic cancellation of the textbook formula $`\sum x^2 - n\bar{x}^2`$.

**Principle.** [`Welford`](../crates/omni-core/src/stats.rs)[^welford] updates the mean and the sum of squared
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

## Quantiles without samples

<sub>In short: [README](../README.md#quantiles-without-samples)</sub>

The estimated p95 (bars) against the exact one (line) as the first compile storm arrives in the synthetic
workstation's CPU history (seed 42):

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#A9C1F7, #6D28D9"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.bar-plot-0 rect{fill:#3B4A7A !important;stroke:#3B4A7A !important}.line-plot-1 path{stroke:#5EE7FF !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/p2-lag-dark.svg">
  <img src="media/diagrams/p2-lag-light.svg" alt="Bar and line chart of p95 of total CPU over samples 25 to 49. The exact p95 line jumps from 11 to 92 per cent between samples 29 and 32; the P² estimate bars climb from 11 to 91 per cent over samples 30 to 39, then both sit near 93 per cent.">
</picture>

</details>

**Why.** An exact p95 or p99 of an unbounded stream needs every sample kept; omni must estimate
both in a fixed state per metric.

**Principle.** [`P2Quantile`](../crates/omni-core/src/quantile.rs) implements Jain and Chlamtac's P²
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

## A correctly rounded square root without std

<sub>In short: [README](../README.md#a-correctly-rounded-square-root-without-std)</sub>

A guess, a loop and an exact check:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: A correctly rounded square root
    accDescr: Halving the exponent of x gives a first guess y. Newton steps repeat while each next value is smaller than y. An exact comparison in u128 then checks x against the squared midpoints on either side of y. If x is outside them, y moves one float down or up and is checked again; if it is between them, y is the correctly rounded root.
    g["y = first guess:<br/>halve the exponent of x"] --> n["next = (y + x / y) / 2"] --> q{"next < y?"}
    q -->|"yes: y = next"| n
    q -->|"no: y is within an ulp"| c{"where is x, exactly,<br/>in u128?"}
    c -->|"below the squared midpoint<br/>under y: y = the float below"| c
    c -->|"above the squared midpoint<br/>over y: y = the float above"| c
    c -->|"between them"| r(["y: the correctly<br/>rounded root"])
    class g,n,q,c,r core
    classDef core fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
```

<sub>Purple is `omni-core`.</sub>

**Why.** `core` has no `sqrt` (it would be a libm call), and `omni-core` is `no_std` in every build,
the desktop one included. A correctly rounded square root gives exactly what `f64::sqrt` would, so σ
is the same everywhere.

**Principle.** [`math::sqrt`](../crates/omni-core/src/math.rs) halves the biased exponent in the IEEE 754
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
([`math.txt`](../crates/omni-core/proptest-regressions/math.txt)) replays an input it once found
(≈ 1.99&nbsp;×&nbsp;10⁻²⁶⁵) on every run. `sqrt_special_values` checks the inputs outside that range.

**Limits.** Outside the finite non-negative range there is no root to round: a negative number or NaN returns NaN, and
±0 and +∞ come back unchanged. omni calls it only on variances.

[^welford]: B. P. Welford, "Note on a Method for Calculating Corrected Sums of Squares and Products", _Technometrics_ 4(3), 1962.
[^chan]: T. F. Chan, G. H. Golub and R. J. LeVeque, "Updating Formulae and a Pairwise Algorithm for Computing Sample Variances", Stanford University report STAN-CS-79-773, 1979.
[^west]: D. H. D. West, "Updating Mean and Variance Estimates: An Improved Method", _Communications of the ACM_ 22(9), 1979.
[^finch]: Tony Finch, "Incremental calculation of weighted mean and variance", University of Cambridge Computing Service, 2009.
[^p2]: R. Jain and I. Chlamtac, "The P² Algorithm for Dynamic Calculation of Quantiles and Histograms Without Storing Observations", _Communications of the ACM_ 28(10), 1985.
[^pcg]: M. E. O'Neill, "PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms for Random Number Generation", Harvey Mudd College report HMC-CS-2014-0905, 2014.
[^lemire]: D. Lemire, "Fast Random Integer Generation in an Interval", _ACM Transactions on Modeling and Computer Simulation_ 29(1), 2019.
