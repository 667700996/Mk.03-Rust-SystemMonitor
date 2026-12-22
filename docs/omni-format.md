# The `.omni` format, byte by byte

This is a companion to the [format section of the README](../README.md#-the-omni-session-format),
which has the complete field reference. Here, one real file is walked through byte by byte, and the
decoder's validation rules are listed in the order it applies them.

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
| 105 | `af 3b 65 c7` | CRC-32 `0xC7653BAF` of bytes 10–104, little-endian |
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
3. The header frame's length fits in the file, its CRC matches, and it decodes; otherwise `Header`.
4. For each frame: a length varint, that many payload bytes and four CRC bytes must be present
   (otherwise the tail is `Truncated`), and the CRC must match (otherwise `Corrupt(Checksum)`).
5. Inside the payload:
   * no varint may exceed 64 bits;
   * every count must be plausible for the bytes that remain;
   * every string must be UTF-8;
   * a string id may be at most the table's length;
   * a delta into a narrower type (per-core and process CPU, PIDs) must land in range (`checked_`
     arithmetic), while 64-bit counters wrap exactly as the encoder wrapped them;
   * the payload must end exactly after its last field.

   Any failure here is `Corrupt(Decode)`, except that running out of bytes is reported as
   `Truncated` (see the known limitations in the README).
6. Every frame before the first failure has already been yielded.

## Checking the specification

[`tools/omni_decode.py`](media/tools/omni_decode.py) is a decoder written only from the README's
field reference, sharing no code with omni. It decodes the file above, a 3 600-frame demo hour and a
real 32-frame macOS recording to their last byte, with every CRC matching:

```text
decoded 2 frames, ends at 1436 of 1436
decoded 3600 frames, ends at 1279255 of 1279255
decoded 32 frames, ends at 127031 of 127031
```
