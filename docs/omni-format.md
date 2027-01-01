# The `.omni` format, byte by byte

This is the specification behind the [format section of the README](../README.md#-the-omni-session-format):
the complete [field reference](#field-reference), one real file walked through byte by byte and the
decoder's validation rules in the order it applies them. It also has the long version of what the README says
about [the model](#a-model-that-learns-the-machine), [reading ahead](#reading-ahead) and [the bytes of version 1](#where-the-bytes-of-version-1-went).

There are two versions. They share the signature and the header; [version 2](#version-2), which omni writes,
has its own section, as have its model and how it is read by several threads. Everything else here is about version 1, which omni still reads.

## Field reference

All integers except the version byte, the tag bytes and the CRCs are LEB128 varints: `uvarint` is
unsigned; `ivarint` is zig-zag signed,
$`z = (v \ll 1) \oplus (v \gg 63)`$. A `string` written with `put_str` is `uvarint length ‖ UTF-8`.
An interned `string` is `uvarint id`, followed by a `put_str` only when the id equals the table's
current length. Percentages are stored as integers in hundredths ($`n = \mathrm{round}(100\,q)`$),
temperatures in tenths, load averages in hundredths ([Quantised at the source](../README.md#quantised-at-the-source)).

### File

| Offset (size) | Field | Value |
|---|---|---|
| 0 (8) | signature | `4F4D 4E49`<br>`8952 4543`<br><sub>"OMNI\x89REC"</sub> |
| 8 (1) | version | `01` or `02` |
| 9 (varint) | header length _L_ |  |
| … (_L_) | header payload | see below |
| … (4) | CRC-32 of the header payload | little-endian |
| … | frames | version 1: `uvarint len`<br>`‖ payload ‖ crc32`<br>until end of file |

### Header payload

| Field | Encoding |
|---|---|
| hostname, os, kernel, cpu_brand | `put_str` each |
| logical_cores | uvarint |
| physical_cores | uvarint, value + 1 (0 = unknown) |
| total_memory | uvarint, bytes |
| observer_pid | uvarint, value + 1 (0 = none) |

### Frame payload

| # | Field | Encoding |
|---:|---|---|
| 1 | timestamp_ms | ivarint Δ |
| 2 | uptime | ivarint Δ |
| 3 | collect_us | uvarint |
| 4 | ncores | uvarint |
| 5 | per-core CPU | ivarint per core: $`n_i - n_i^{\text{prev}}`$ if the core count is unchanged, else $`n_i`$ |
| 6 | total CPU | uvarint $`n`$ |
| 7 | load averages | 3 × uvarint, hundredths |
| 8 | memory used | ivarint Δ |
| 9 | memory total | uvarint |
| 10 | swap used | ivarint Δ |
| 11 | swap total | uvarint |
| 12 | rx_rate, tx_rate | uvarint each, B/s |
| 13 | rx_total, tx_total | ivarint Δ each |
| 14 | disks | uvarint _n_, then per disk: interned name, interned mount, uvarint used, uvarint total |
| 15 | sensors | uvarint _n_, then per sensor: interned label, ivarint tenths of °C |
| 16 | processes | uvarint _n_, then per process (ascending PID): ivarint PID gap, tag byte, then the known or new record below |

### Process record

| Tag | Then |
|---|---|
| `0b1000 \| state` (known) | ivarint $`n_{\text{cpu}} - n^{\text{prev}}_{\text{cpu}}`$, ivarint Δ memory |
| `state` (new) | uvarint parent + 1, interned name, uvarint start_time, uvarint $`n_{\text{cpu}}`$, uvarint memory |

Processes are where the bytes are, so they get the most care. A process counts as _known_ when the
previous frame had the same PID with the same start time, parent and name:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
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
    classDef outcome fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef hot fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
```

<sub>Every step is the `omni-collect` encoder. Blue marks a known process (the first decision's _yes_ branch, deltas only) and purple
a full record (its _no_ branch: new, or with a changed start time, parent or name). The [frame diagram](#frame-1-the-first-delta-frame) shows how much of a frame these records fill.</sub>

`state` is 0 Running, 1 Sleeping, 2 Idle, 3 Stopped, 4 Zombie, 5 Unknown.
[Checking the specification](#checking-the-specification) decodes real files from these tables alone. The script does not handle a file cut
off mid-frame; the inspect summary reports those as truncated.

## Version 2

A frame of version 2 is its length, the bits of the arithmetic coder and a CRC-32. Every 600th is a key frame, which begins with a mark and the time and can be read without any other:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"13px","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"packet":{"bitsPerRow":32,"bitWidth":27,"rowHeight":36,"showBits":false,"paddingX":4},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.packetBlock{fill:#252C4A !important;stroke:#8B93B0 !important}.packetLabel{font-size:11px !important;fill:#FFFFFF !important}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
packet-beta
    accTitle: The two kinds of frame in version 2
    accDescr: A key frame is the mark, five bytes 0x00 0x89 K E Y, then eight bytes of time, the length plus one as a varint, the coded sample and a CRC-32 over time and sample. Every other frame is the length plus one, the coded sample and a CRC-32 over the sample. Widths are not to scale.
0-4: "0 0x89 KEY"
5-12: "time (8 bytes)"
13-14: "len+1"
15-27: "the sample, coded"
28-31: "CRC"
32-33: "len+1"
34-41: "coded"
42-45: "CRC"
46-47: "len+1"
48-55: "coded"
56-59: "CRC"
60-63: "…"
```

<sub>A key frame above, the frames after it below; the coded parts are not to scale. A frame's length is stored plus one, so no frame but a key begins with a zero.</sub>

A coded sample has no fields to point at: a bit in the middle means something only to a reader that has followed every bit before it. Its fields, their order and the coder are described [below](#the-coder).

A file of version 2 has the version byte `02`. After the header come frames of two kinds:

| Frame | Bytes |
|---|---|
| key | `00 89 4B 45 59` ‖ timestamp_ms, 8 bytes little-endian ‖ `uvarint len + 1` ‖ coded sample ‖ CRC-32 of the time and the coded sample |
| other | `uvarint len + 1` ‖ coded sample ‖ CRC-32 of the coded sample |

The first frame is a key frame, and then every 600th. A length is stored plus one, so no other frame begins with
`00`. At a key frame the model below, its table of strings and the sample before are forgotten. A reader may begin
at any key frame; the time in front lets it find the right one without decoding.

### The coder

A coded sample is one number between two bounds, narrowed by one binary decision after another. `low` starts at 0 and
`high` at 2³² − 1. A decision whose answer is _yes_ with probability _one_ / 65536 (1 to 65535) divides the range at

```math
\mathrm{mid} = \mathrm{low} + \left\lfloor \frac{(\mathrm{high} - \mathrm{low}) \cdot \mathrm{one}}{65536} \right\rfloor
```

_yes_ sets `high = mid`, _no_ sets `low = mid + 1`. While the first bytes of the two are equal, that byte is written and
shifted out, zeros following in `low` and ones in `high`. At the end one more byte is written, the first byte of `low` plus
one, unless `low` is zero. A reader takes missing bytes for zeros; more than four of them mean damage.

### The probabilities

Each decision has a _kind_, which selects six weights, and six contexts, each hashed to one of 2¹⁸ memories. A memory
holds a probability of 22 bits and a count of up to 30 sightings; the logits of the six are added up with the weights, and
the sum gives _one_. After the decision each memory moves towards the answer by 1 / (count + 1.6) of the way, and each
weight by the product of the error and its logit. All of it is integer arithmetic.
[`Predictor`](../crates/omni-core/src/entropy.rs) is the reference for the exact scales, the tables and how a number is
split into decisions: first how many bits it has, then the bits.

### The fields

[`Learner::walk`](../crates/omni-collect/src/learned.rs) is the reference for the order of the fields and for the contexts of
each decision. In outline:

1. time, uptime and duration of the sample, each against the step before;
2. the cores, the total and the three loads, in hundredths, each against the sample before;
3. memory, swap and the network's rates and totals;
4. disks and sensors: their number, then each one against the one that was in its place;
5. the largest power of two, at most 2²⁰, that divides every process's memory;
6. for every process of the sample before, by PID: whether it still runs; if so, whether nothing about it changed, and
   otherwise its parent, CPU, memory and state;
7. the number of new processes, then each with its PID, parent, name, start time, CPU, memory and state.

A string is the number it has in the table of strings, or the table's length followed by its letters.

This section is no substitute for the source: a decoder needs every context exactly as it is there. No independent
decoder of version 2 has been written. What the format promises is held by tests instead: the bytes of a session are
pinned (`the_second_version_is_what_it_was`), so neither the model nor the coder can change without a new version.

### Damage in version 2

A frame is damaged if its bytes run out, its checksum is wrong, the coded sample ends too early or too late, or a
decoded value is impossible: more than 2¹⁸ of anything, text that is not UTF-8, a PID out of order or beyond 32 bits. The
reader then looks for the mark of a key frame whose checksum is right, notes a hole and goes on there. If there is none, the
file ends as `Truncated` or `Corrupt`. The search looks through at most eight times the length of the file, so a file made of
false marks costs no more than that.

### Over a pipe

`omni --pipe` writes the same bytes to its standard output, one frame for every byte that comes in on standard input, whatever
that byte is ([Several machines](../README.md#several-machines)). There is nothing else in either direction. A reader that
follows a stream cannot look ahead: it takes a frame as soon as all of it is there, and gives the line up at the first damage
instead of looking for the next key frame.

## A model that learns the machine

<sub>In short, with the figure: [README](../README.md#a-model-that-learns-the-machine)</sub>

**Why.** Between two samples of a machine almost nothing changes, and most of what changes does so in its usual way. The first version of the format wrote every change down, however ordinary; of its 4,000&nbsp;bytes per sample almost all said "as before". A general compressor finds that out afterwards, over a whole file. A recorder has to find it out while it writes, and must be able to lose power at any moment.

**Principle.** Arithmetic coding[^arith] turns a probability into the shortest code there can be, so all that is left is to predict. omni does it as the strongest general compressors do, by context mixing:[^paq] several simple models each give an opinion, in the form $`\ln\frac{p}{1-p}`$, and an online logistic regression adds them up:

```math
p = \sigma\Bigl(\sum_{i=1}^{6} w_i \ln\frac{p_i}{1-p_i}\Bigr), \qquad
w_i \leftarrow w_i + \eta\,(b - p)\,\ln\frac{p_i}{1-p_i}
```

Here $`b`$ is the bit that came. Each $`p_i`$ is a memory of how often the answer was yes in one context, and what the contexts are is where knowledge of the machine comes in. Whether a process stands still, for example, is asked of its program, of its own last samples, of its PID, and of the process before it in the list. Memory that moves by whole pages is counted in pages. A child of the same parent as its neighbour inherits the guess, and orphans that lose a parent together are expected together.

**One function for both directions.** `Learner::walk` goes through a sample and hands every decision to a [`Port`](../crates/omni-core/src/entropy.rs). A port that writes gives the answer back; one that reads gives the answer that was written; one that weighs adds up what it would have cost. There is no encoder and decoder that could drift apart, and the third port is the [surprise](../README.md#surprise) on the screen.

**Structure.** The model is 2¹⁸ memories of four bytes, 1&nbsp;MB, whatever it records. It is all integers, with tables that the compiler works out, so a file means the same on every processor. Every 600 samples it forgets everything and writes a key frame, from which reading can begin.

**Cost.** For a sample of the demo 49&nbsp;µs to write and 59&nbsp;µs to read (version 1: 2 and 5&nbsp;µs); with 918 processes, about 90&nbsp;µs each way. (Criterion, and 8,659 samples of a Mac read and written again in 1.6&nbsp;s, on an Apple M4 under a load average of 6–11.) Once a second, that is a hundredth of a per cent of one core.

**Tests.** A property test sends arbitrary sessions through both versions and compares every bit. Fuzzing feeds the model arbitrary bits, and writes and reads again whatever they turn into. Another test holds that what the scale weighs is what the file takes. The exact bytes of a session are pinned for both versions.

**Limits.** Only omni's own code reads version 2: the [specification](#version-2) names the frames and the coder, but for the contexts it refers to the source. A key frame has nothing to go by: on the Mac it takes about 7,900&nbsp;bytes, as much as eighty other samples.

## Reading ahead

<sub>In short: [README](../README.md#reading-ahead)</sub>

A bit of version 2 cannot be read before the bit in front of it, so one file would keep one core busy however many there are. But a key frame forgets everything. The stretches between them have nothing to do with each other, and omni reads several at a time:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart LR
    accTitle: How a recording is read by several threads
    accDescr: The recording is cut at its key frames, every 600 samples, into stretches. Up to eight threads read one stretch each. The one who asks takes the stretches in their order. If anything in a stretch is damaged, it is handed back unread, and the one who asks reads it alone, one frame after the other, and finds out what is wrong.
    k["cut at the key frames<br/>every 600 samples"]:::collect --> a["stretch 1"]:::collect & b["stretch 2"]:::collect & c["stretch 3 …"]:::collect
    a & b & c --> o["taken in order"]:::collect
    c -- "damaged: handed back" --> s["read alone,<br/>frame by frame"]:::collect
    s --> o
    o --> t(["the same samples,<br/>only sooner"]):::io
    classDef collect fill:#0E7490,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

The threads answer only for a stretch that is flawless from end to end. What is said about damage is found out in one place, so it cannot depend on who read first. How many stretches are on their way depends on how large they are: omni aims at two million programs in all samples that wait to be used and never goes beyond three. If the stretches grow, fewer are read at a time; if a single one does not fit, omni stops reading ahead and takes one frame at a time.

| A day of the demo, 86,400 samples | One thread | Reading ahead |
|---|---:|---:|
| `--mine` | 10.3–12.1&nbsp;s | **3.4–3.5&nbsp;s** |
| `--contents` | 12.2–13.6&nbsp;s | **3.7–4.0&nbsp;s** |
| `--check` with one law | 8.5–13.6&nbsp;s | **3.0–3.4&nbsp;s** |
| `--repack` | 15.6–19.0&nbsp;s | **10.7–13.3&nbsp;s** |
| `--inspect` | 12.1–18.8&nbsp;s | **10.9–14.4&nbsp;s** |

<sub>Two runs each, five for `--inspect`, on an Apple M4 that had other work to do (load average 6–20), so read them as proportions. The output was the same byte for byte. Memory rose from 17 to 57&nbsp;MB for `--contents`. Writing and weighing go through one model from beginning to end, so `--repack` gains little and `--inspect` next to nothing.</sub>

`whoever_is_in_a_hurry_reads_the_same_whole_or_damaged` compares both ways over files with a wrong bit in every kind of place, with pieces missing, and with keys that are intact and yet hold nothing. `reading_ahead_never_takes_more_room_than_it_may` holds the limit on a machine that suddenly has many more programs.

## Where the bytes of version 1 went

<sub>In short: [README](../README.md#where-the-bytes-go)</sub>

Delta coding made a steady-state frame 6.1× smaller on a busy Mac and 3.1× smaller on the synthetic workstation.
The chart shows the Mac recording's mean steady-state frame, first encoded alone and then as a delta, with the delta's two parts below it:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#1D4ED8"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"xyChart":{"height":300},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.bar-plot-0 rect{fill:#5EE7FF !important;stroke:#5EE7FF !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
xychart-beta horizontal
    accTitle: Bytes in one frame of the Mac recording
    accDescr: The mean steady-state frame takes 20,845 bytes when encoded alone and 3,421 as a delta frame. Of those, processes take 3,231 and everything else 190.
    title "Bytes per frame, Mac recording"
    x-axis ["alone · 20,845", "delta · 3,421", "processes · 3,231", "the rest · 190"]
    y-axis "bytes" 0 --> 21000
    bar [20845, 3421, 3231, 190]
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/frame-bytes-dark.svg">
  <img src="media/diagrams/frame-bytes-light.svg" alt="Bar chart of one frame of the Mac recording: 20,845 bytes encoded alone, 3,421 as a delta frame, of which processes take 3,231 and everything else 190.">
</picture>

</details>

Mean bytes per steady-state frame, length and CRC included, frame 0 excluded:

| Measure | Synthetic hour | Mac recording |
|---|---:|---:|
| Context-free encoding | 1,110.8&nbsp;B | 20,844.8&nbsp;B |
| **Version 1 delta frame** | **355.1&nbsp;B**<br><sub>3.1× smaller</sub> | **3,420.9&nbsp;B**<br><sub>6.1× smaller</sub> |
| Bytes per process (processes section) | 6.4&nbsp;B<br><sub>231.9&nbsp;B, 36.1 processes</sub> | 4.1&nbsp;B<br><sub>3,230.9&nbsp;B, 790 processes</sub> |
| Disks and sensors | 51.0&nbsp;B | 128.0&nbsp;B |
| Scalars and timestamps | 45.3&nbsp;B | 38.4&nbsp;B |
| Per-core CPU | 20.9&nbsp;B | 17.5&nbsp;B |
| Framing (length varint + CRC-32) | 6.0&nbsp;B | 6.0&nbsp;B |

**How this was measured.** The measurements come from two recordings: the synthetic hour (33–46 processes) and the Mac recording, an
`omni -r` capture of 31 steady-state frames on a Mac with 783–801 processes (mean 790) and 10 cores. "Context-free" encodes each frame with a fresh
encoder: no previous frame to diff against and no strings carried over from earlier frames (a name
repeated within the frame is still interned).

At 1&nbsp;Hz, the Mac's 31 frames extrapolate to about 11.7&nbsp;MiB an hour. Each section's
cost is measured by re-encoding the stream without that section, using
[`measure`](media/tools/capture/src/main.rs) in the capture tool:

```sh
cd docs/media/tools/capture
cargo run -r -- measure \
  /path/to/recording.omni
```

> [!NOTE]
> On another machine the ratio will differ: it depends mostly on how many processes change identity
> between samples. The Mac recording is not in the repository, because it lists the author's own
> processes; the synthetic hour is regenerated by the [`synth` example](../README.md#make-your-own-synthetic-recording).
> "Context-free" is the baseline against which delta coding is measured, not a general compressor:
> `gzip -9` still halves the synthetic hour's file ([Design decisions](../README.md#-design-decisions)).

## The example file

The file is a two-sample recording of the demo machine:

```sh
cargo run --release -p omni-collect --example synth -- two.omni 2 42 1
# two.omni: 2 frames, 1436 bytes (718 B/frame)
```

| Bytes | Part | Size |
|---|---|---:|
| 0 – 8 | signature and version | 9 |
| 9 – 108 | header frame: 1-byte length, 95-byte payload, 4-byte CRC | 100 |
| 109 – 1157 | frame 0: 2-byte length, 1,043-byte payload, CRC | 1,049 |
| 1158 – 1435 | frame 1: 2-byte length, 272-byte payload, CRC | 278 |

## Signature and header

The header is the same in both versions, but for the version byte. The diagram shows the real start of a two-frame demo recording of version 1 (`synth -- two.omni 2 42 1`). Each field is as wide as its
bytes, and strings include their length byte; `1·95` is the version and header length, `12 7` the
core counts.
Below the diagram the same file is walked through offset by offset, with a hexdump. The first 109 bytes, field by field:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"13px","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"packet":{"bitsPerRow":55,"bitWidth":16,"rowHeight":36,"showBits":false,"paddingX":4},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.packetBlock{fill:#252C4A !important;stroke:#8B93B0 !important}.packetLabel{font-size:11px !important;fill:#FFFFFF !important}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
packet-beta
    accTitle: The first 109 bytes of a recording
    accDescr: Bytes 0 to 7 are the signature OMNI 0x89 REC, byte 8 the version 1, byte 9 the header length 95. Then hostname, os, kernel and cpu_brand, each a length byte and UTF-8 text. Then 12 logical cores, physical cores plus one (7), total memory 2 to the 35 as a 6-byte varint, the observer PID plus one and a 4-byte little-endian CRC-32 in bytes 105 to 108.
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
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/omni-header-dark.svg">
  <img src="media/diagrams/omni-header-light.svg" alt="Byte layout of the header: an 8-byte signature, a version byte, a length byte, four length-prefixed strings (hostname, OS, kernel, CPU brand), the core counts, total memory, the observer PID and a 4-byte CRC-32.">
</picture>

</details>

The first data frame, which has no predecessor, follows with a 1,043-byte payload; the second, a delta, needs only 272&nbsp;bytes.

```text
00000000: 4f4d 4e49 8952 4543 015f 096f 6d6e 692d  OMNI.REC._.omni-
00000010: 6465 6d6f 164c 696e 7578 2036 2e31 3220  demo.Linux 6.12
00000020: 2873 796e 7468 6574 6963 290b 362e 3132  (synthetic).6.12
00000030: 2e30 2d6f 6d6e 6927 5379 6e74 6865 7469  .0-omni'Syntheti
00000040: 6320 576f 726b 7374 6174 696f 6e20 3132  c Workstation 12
00000050: 2d43 6f72 6520 4020 342e 3620 4748 7a0c  -Core @ 4.6 GHz.
00000060: 0780 8080 8080 0186 0caf 3b65 c793 0880  ..........;e....
```

| Offset | Bytes | Meaning |
|---:|---|---|
| 0 | `4f 4d 4e 49 89 52 45 43` | magic `OMNI\x89REC` |
| 8 | `01` | format version 1 |
| 9 | `5f` | header payload length, 95 |
| 10 | `09` + 9 bytes | hostname `omni-demo` |
| 20 | `16` + 22 bytes | OS `Linux 6.12 (synthetic)` |
| 43 | `0b` + 11 bytes | kernel `6.12.0-omni` |
| 55 | `27` + 39 bytes | CPU brand `Synthetic Workstation 12-Core @ 4.6 GHz` |
| 95 | `0c` | 12 logical cores |
| 96 | `07` | 6 physical cores, stored + 1 |
| 97 | `80 80 80 80 80 01` | total memory 2³⁵ B = 32 GiB |
| 103 | `86 0c` | observer PID 1541, stored + 1 |
| 105 | `af 3b 65 c7` | IEEE CRC-32 `0xC7653BAF` of bytes 10–104 (the 95 payload bytes), little-endian |
| 109 | `93 08` | frame 0 payload length, 1,043 |

## Frame 1, the first delta frame

In version 1 a data frame has the same envelope as the header frame, `len ‖ payload ‖ crc32(payload)`, and its payload always holds the same groups in the same order. The second frame of the [two-frame demo recording](#the-example-file), drawn to scale and wrapped every 59&nbsp;bytes:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"13px","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"packet":{"bitsPerRow":59,"bitWidth":15,"rowHeight":36,"showBits":false,"paddingX":4},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.packetBlock{fill:#252C4A !important;stroke:#8B93B0 !important}.packetLabel{font-size:11px !important;fill:#FFFFFF !important}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
packet-beta
    accTitle: The second frame of a recording, drawn to scale
    accDescr: A delta frame of 278 bytes in file order. Length 2 bytes, time 5, CPU 26, memory 16, network 10, three disks 43, three sensors 10, 33 processes 162 and the CRC-32 4.
0-1: "len"
2-6: "time"
7-32: "CPU: 12 cores, total, load"
33-48: "memory, swap"
49-58: "network"
59-101: "3 disks: name, mount, used, total"
102-111: "3 sensors"
112-117: "33 proc"
118-235: "33 processes, sorted by PID: 162 of the 278 bytes"
236-273: "33 processes, about 5 bytes each"
274-277: "CRC"
```

<sub>Most values are the change since the previous frame, which is why 33 processes fit in 162&nbsp;bytes.</sub>

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/omni-frame-dark.svg">
  <img src="media/diagrams/omni-frame-light.svg" alt="A delta frame of 278 bytes in file order, to scale: length 2, time 5, CPU 26, memory 16, network 10, three disks 43, three sensors 10, 33 processes 162, CRC-32 4.">
</picture>

</details>

Processes take most of the bytes, so they get the most care: one that was in the previous frame, unchanged in start time, parent and name, costs about 4&nbsp;bytes. The [field reference](#field-reference) has every field, and [how one process is encoded](#process-record).

Frame 1 starts at byte 1158 with the length `90 02` (272). Its first fields, with offsets from the
start of the frame:

| Offset | Field | Bytes | Decoded |
|---:|---|---|---|
| 2 | Δ timestamp_ms | `d0 0f` | zig-zag 2000 → +1000 ms |
| 4 | Δ uptime | `02` | +1 s |
| 5 | collect_us | `e0 06` | 864 µs |
| 7 | ncores | `0c` | 12, unchanged, so each core is a delta |
| 8 – 27 | Δ per core | `96 02`, `7e`, `bf 02`, … | one to two bytes each |
| 28 | total CPU | `99 08` | 1049 → 10.49 % |
| 30 | load averages | `79 64 5a` | 1.21, 1.00, 0.90 |
| 33 | Δ memory used | `80 80 e8 0c` | |
| 37 | memory total | `80 80 80 80 80 01` | 32 GiB |
| 43 | Δ swap used | `00` | unchanged |
| 44 | swap total | `80 80 80 80 10` | 4 GiB |
| 49 | rx_rate, tx_rate | `e2 8f 01`, `bd 2c` | B/s |
| 54 | Δ rx_total, Δ tx_total | `c4 9f 02`, `fa 58` | |
| 59 | ndisks | `03` | then three disks, three sensors, 33 processes |

All 33 processes of frame 1 are _known_ (same PID, start time, parent and name as in frame 0), so
each costs a PID gap, a tag byte and two deltas. Frame 0, which has no predecessor, spells out every
name and value and is about four times larger.

## The decoder's checks, in order

1. The file is at least 9 bytes long and starts with the magic; otherwise `NotARecording`.
2. The version byte is 1 or 2; otherwise `UnsupportedVersion`.
3. The header frame's length fits in the file, its CRC matches and it decodes; otherwise `Header`.
4. For each frame of version 1 (for version 2 see [there](#damage-in-version-2)): a length varint, that many payload bytes and four CRC bytes must be present
   (otherwise the tail is `Truncated`), and the CRC must match (otherwise `Corrupt(Checksum)`).
5. Inside the payload:
   - no varint may exceed 64 bits;
   - every count must be plausible for the bytes that remain;
   - every string must be UTF-8;
   - a string id may be at most the table's length;
   - the process state must be 0 to 5, and a known record must refer to a PID of the previous frame;
   - `collect_us`, PIDs and parents must fit 32 bits;
   - a delta into a narrower type (per-core and process CPU, PIDs) must land in range (`checked_`
     arithmetic), while 64-bit counters wrap exactly as the encoder wrapped them;
   - the payload must end exactly after its last field.

   Any failure here is `Corrupt(Decode)`, running out of bytes too: the frame is all there, so nobody cut
   it short.
6. Every frame before the first failure has already been yielded.

The reader checks every count against the bytes that remain before it allocates anything (`Reader::len` requires a minimum size per element).

Not all of this has a test. Each of these changes passes the suite: dropping the per-element minimum, or letting a narrow delta wrap. So does accepting a string id that skips ahead, a frame with bytes left over, a delta for an unknown PID or a value too large for its `u32` field ([test gaps](test-gaps.md)).

**Why `0x89`?** Borrowed from PNG: a transport that strips the eighth bit turns the signature into something else, so the reader rejects the file at the signature check, before the first frame.

## Checking the specification

[`tools/omni_decode.py`](media/tools/omni_decode.py) is a decoder written only from the
[field reference](#field-reference), sharing no code with omni. It decodes the file above, a 3,600-frame demo hour and a
real 32-frame macOS recording to their last byte, with every CRC matching:

```text
decoded 2 frames, ends at 1436 of 1436
decoded 3600 frames, ends at 1279255 of 1279255
decoded 32 frames, ends at 127031 of 127031
```

[^arith]: I. H. Witten, R. M. Neal and J. G. Cleary, "Arithmetic Coding for Data Compression", _Communications of the ACM_ 30(6), 1987.
[^paq]: M. V. Mahoney, "Adaptive Weighing of Context Models for Lossless Data Compression", Florida Institute of Technology report CS-2005-16, 2005.
