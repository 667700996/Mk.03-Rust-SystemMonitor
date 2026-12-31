# The `.omni` format, byte by byte

This is the specification behind the [format section of the README](../README.md#-the-omni-session-format):
the complete [field reference](#field-reference), one real file walked through byte by byte and the
decoder's validation rules in the order it applies them.

There are two versions. They share the signature and the header; [version 2](#version-2), which omni writes,
has its own section, and everything else here is about version 1, which omni still reads.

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
a full record (its _no_ branch: new, or with a changed start time, parent or name). The [frame diagram](../README.md#inside-a-frame) shows how much of a frame these records fill.</sub>

`state` is 0 Running, 1 Sleeping, 2 Idle, 3 Stopped, 4 Zombie, 5 Unknown.
[Checking the specification](#checking-the-specification) decodes real files from these tables alone. The script does not handle a file cut
off mid-frame; the inspect summary reports those as truncated.

## Version 2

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
