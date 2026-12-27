# The `.omni` format, byte by byte

This is the specification behind the [format section of the README](../README.md#-the-omni-session-format):
the complete [field reference](#field-reference), one real file walked through byte by byte and the
decoder's validation rules in the order it applies them.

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
| 8 (1) | version | `01` |
| 9 (varint) | header length *L* |  |
| … (*L*) | header payload | see below |
| … (4) | CRC-32 of the header payload | little-endian |
| … | frames | `uvarint len`<br>`‖ payload ‖ crc32`<br>until end of file |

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
| 14 | disks | uvarint *n*, then per disk: interned name, interned mount, uvarint used, uvarint total |
| 15 | sensors | uvarint *n*, then per sensor: interned label, ivarint tenths of °C |
| 16 | processes | uvarint *n*, then per process (ascending PID): ivarint PID gap, tag byte, then the known or new record below |

### Process record

| Tag | Then |
|---|---|
| `0b1000 \| state` (known) | ivarint $`n_{\text{cpu}} - n^{\text{prev}}_{\text{cpu}}`$, ivarint Δ memory |
| `state` (new) | uvarint parent + 1, interned name, uvarint start_time, uvarint $`n_{\text{cpu}}`$, uvarint memory |

`state` is 0 Running, 1 Sleeping, 2 Idle, 3 Stopped, 4 Zombie, 5 Unknown.
[Checking the specification](#checking-the-specification) decodes real files from these tables alone. The script does not handle a file cut
off mid-frame; the inspect summary reports those as truncated.

## The example file

The file is a two-sample recording of the demo machine:

```sh
cargo run --release -p omni-collect --example synth -- two.omni 2 42
# two.omni: 2 frames, 1436 bytes (718 B/frame)
```

| Bytes | Part | Size |
|---|---|---:|
| 0 – 8 | signature and version | 9 |
| 9 – 108 | header frame: 1-byte length, 95-byte payload, 4-byte CRC | 100 |
| 109 – 1157 | frame 0: 2-byte length, 1 043-byte payload, CRC | 1 049 |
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
| 109 | `93 08` | frame 0 payload length, 1 043 |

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

All 33 processes of frame 1 are *known* (same PID, start time, parent and name as in frame 0), so
each costs a PID gap, a tag byte and two deltas. Frame 0, which has no predecessor, spells out every
name and value and is about four times larger.

## The decoder's checks, in order

1. The file is at least 9 bytes long and starts with the magic; otherwise `NotARecording`.
2. The version byte is 1; otherwise `UnsupportedVersion`.
3. The header frame's length fits in the file, its CRC matches and it decodes; otherwise `Header`.
4. For each frame: a length varint, that many payload bytes and four CRC bytes must be present
   (otherwise the tail is `Truncated`), and the CRC must match (otherwise `Corrupt(Checksum)`).
5. Inside the payload:
   * no varint may exceed 64 bits;
   * every count must be plausible for the bytes that remain;
   * every string must be UTF-8;
   * a string id may be at most the table's length;
   * the process state must be 0 to 5, and a known record must refer to a PID of the previous frame;
   * `collect_us`, PIDs and parents must fit 32 bits;
   * a delta into a narrower type (per-core and process CPU, PIDs) must land in range (`checked_`
     arithmetic), while 64-bit counters wrap exactly as the encoder wrapped them;
   * the payload must end exactly after its last field.

   Any failure here is `Corrupt(Decode)`, except that running out of bytes is reported as
   `Truncated` (see [Known limitations](../README.md#-known-limitations-and-roadmap)).
6. Every frame before the first failure has already been yielded.

## Checking the specification

[`tools/omni_decode.py`](media/tools/omni_decode.py) is a decoder written only from the
[field reference](#field-reference), sharing no code with omni. It decodes the file above, a 3 600-frame demo hour and a
real 32-frame macOS recording to their last byte, with every CRC matching:

```text
decoded 2 frames, ends at 1436 of 1436
decoded 3600 frames, ends at 1279255 of 1279255
decoded 32 frames, ends at 127031 of 127031
```
