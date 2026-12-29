# Codebase map

This is the annotated tree behind the [Codebase section of the README](../README.md#-codebase). The numbers are lines per file, comments and blanks included.

```text
crates/
├── omni-core/                  #![no_std] streaming algorithms, no dependencies
│   ├── src/lib.rs          53  crate docs, re-exports
│   ├── src/ring.rs        290  Ring<T> with lifetime sequence numbers
│   ├── src/window.rs      153  SlidingMax / SlidingMin (monotonic deque)
│   ├── src/stats.rs       328  Welford, Chan merge, Ewma, EwmStats (West)
│   ├── src/quantile.rs    242  P2Quantile (Jain and Chlamtac)
│   ├── src/anomaly.rs     171  SpikeDetector
│   ├── src/fuzzy.rs       313  FuzzyMatcher (fzy)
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
│   ├── src/replay.rs      133  ReplaySource
│   ├── src/recording.rs   755  Encoder, Decoder, RecordingWriter, RecordingReader
│   ├── src/sampler.rs     272  Sampler thread
│   ├── src/signal.rs       75  PID-reuse-safe terminate
│   ├── examples/synth.rs   32  write a synthetic session without a terminal
│   └── benches/codec.rs    40
└── omni-tui/                   the `omni` binary
    ├── src/lib.rs          21  crate docs, module list
    ├── src/main.rs         85  wiring
    ├── src/cli.rs         132  clap flags
    ├── src/runtime.rs     175  select! event loop
    ├── src/signals.rs     74  SIGTERM, SIGHUP and SIGINT as messages
    ├── src/terminal.rs     53  TerminalGuard (RAII, panic hook)
    ├── src/headless.rs    201  --export-svg, --inspect
    ├── src/app/mod.rs     685  Model, Msg, Effect, reducer
    ├── src/app/history.rs 347  History, Series, process traces
    ├── src/app/procs.rs   495  ProcessView, rows, tree guides
    ├── src/app/events.rs  228  EventLog and the detectors
    ├── src/ui/mod.rs     1060  view, layout, panels, hit map
    ├── src/ui/widgets.rs  437  area chart, heatmap, bars, sparklines
    ├── src/ui/theme.rs    482  OKLab, gradients, themes, ColorDepth
    ├── src/ui/svg.rs      240  Buffer → SVG
    ├── tests/cli.rs        84  the built binary
    ├── tests/replay_equivalence.rs 100
    ├── tests/state_machine.rs      139
    ├── tests/state_machine.proptest-regressions
    └── benches/frame.rs    40
fuzz/fuzz_targets/              decode_recording · fuzzy_match · varint
docs/media/                     README images and the tools that make them
```
