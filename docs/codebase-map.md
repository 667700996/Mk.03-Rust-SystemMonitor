# Codebase map

This is the annotated tree behind the [Codebase section of the README](../README.md#-codebase). The numbers are lines per file, comments and blanks included.

```text
crates/
├── omni-core/                  #![no_std] streaming algorithms, no dependencies
│   ├── src/lib.rs          66  crate docs, re-exports
│   ├── src/ring.rs        302  Ring<T> with lifetime sequence numbers
│   ├── src/window.rs      153  SlidingMax / SlidingMin (monotonic deque)
│   ├── src/stats.rs       328  Welford, Chan merge, Ewma, EwmStats (West)
│   ├── src/quantile.rs    242  P2Quantile (Jain and Chlamtac)
│   ├── src/anomaly.rs     171  SpikeDetector
│   ├── src/align.rs       197  align: cheapest pairing of two series (DTW, Hirschberg)
│   ├── src/analog.rs      238  AnalogSearch: twins, exact streaming distances
│   ├── src/forecast.rs   742  Forecaster: experts, mixture, Guard
│   ├── src/rhythm.rs      167  Rhythm: the period of a series
│   ├── src/pyramid.rs     380  Pyramid<T>: a stream at every scale
│   ├── src/chapters.rs    325  Chapters: the best division of a stream, with certain cuts
│   ├── src/law.rs        1878  Law, Monitor: metric temporal logic over a stream
│   ├── src/law/blank.rs   425  Blank: a law with a ?, and the tightest value that fits
│   ├── src/clock.rs       215  Range, Clock: how far another clock is off, for certain
│   ├── src/mine.rs        302  two groups, waits, luck, discoveries, room: what laws need
│   ├── src/accord.rs     469  Accords: every pair at every shift by FFT, and the chance of luck
│   ├── src/atlas.rs      222  Layout: a map with the least stress, by majorisation
│   ├── src/lull.rs       495  Chain, Plan: when to run what can wait, by dynamic programming
│   ├── src/trial.rs       193  judge: exact tests and intervals for paired experiments
│   ├── src/fuzzy.rs       313  FuzzyMatcher (fzy)
│   ├── src/braille.rs     225  BrailleCanvas, Bresenham
│   ├── src/codec.rs       275  LEB128, zig-zag, CRC-32, Reader
│   ├── src/entropy.rs     497  Predictor, BitWriter, BitReader, Scale: learnt arithmetic coding
│   ├── src/math.rs        165  correctly rounded sqrt, abs, floor, clamp
│   ├── src/rng.rs         166  Pcg32, Lemire bounded, SplitMix64, value noise, fbm
│   ├── src/fmt.rs         198  allocation-free Display for bytes, rates, durations
│   ├── proptest-regressions/math.txt
│   └── benches/core.rs    143
├── omni-collect/               sources, sampler thread, .omni codec, signals
│   ├── src/lib.rs          31  crate docs, re-exports
│   ├── src/model.rs       292  Snapshot, HostInfo, ProcessKey
│   ├── src/source.rs      126  Source trait, string interner
│   ├── src/live.rs        238  LiveSource (sysinfo)
│   ├── src/synthetic.rs   406  SyntheticSource
│   ├── src/replay.rs      133  ReplaySource
│   ├── src/recording.rs   755  Encoder, Decoder, RecordingWriter, RecordingReader, keys, holes
│   ├── src/learned.rs     908  Learner: the model of a machine behind version 2, and its surprise
│   ├── src/sampler.rs     272  Sampler thread
│   ├── src/signal.rs       75  PID-reuse-safe terminate
│   ├── src/hold.rs        616  Warden: pausing processes with a dead man's switch
│   ├── src/fleet.rs      1050  Fleet: several machines over ssh or a pipe, rounds, omni --pipe
│   ├── examples/synth.rs   32  write a synthetic session without a terminal
│   └── benches/codec.rs    40
└── omni-tui/                   the `omni` binary
    ├── src/lib.rs          23  crate docs, module list
    ├── src/main.rs        133  wiring
    ├── src/cli.rs         169  clap flags
    ├── src/runtime.rs     175  select! event loop
    ├── src/signals.rs     74  SIGTERM, SIGHUP and SIGINT as messages
    ├── src/terminal.rs     53  TerminalGuard (RAII, panic hook)
    ├── src/headless.rs    220  --export-svg, --inspect, --contents, --atlas, --mine, --check, --repack
    ├── src/backtest.rs   291  --backtest
    ├── src/job.rs        467  Job: a real process begun, paused and let go on, and its output
    ├── src/attend.rs     133  the job of --lull without a screen
    ├── src/rehearsal.rs  376  --rehearse
    ├── src/app/mod.rs    1109  Model, Msg, Effect, reducer
    ├── src/app/history.rs 366  History, Series, process traces
    ├── src/app/procs.rs   495  ProcessView, rows, tree guides
    ├── src/app/events.rs  249  EventLog and the detectors
    ├── src/app/cause.rs   238  Suspects: the program behind a surge
    ├── src/app/outlook.rs 275  Outlook: issued forecasts, likely programs
    ├── src/app/laws.rs    990  Laws: names tied to readings, breaks, the --check report
    ├── src/app/experiment.rs 769  Experiment: coins, stretches, findings, verdict
    ├── src/app/reference.rs 242  Reference: an earlier recording, lined up
    ├── src/app/without.rs 622  Program, Gone, Without: the past minus one program, with bounds
    ├── src/app/surprise.rs 222  Surprise: bits beyond habit, ranked against the past
    ├── src/app/chapters.rs 789  Book: chapters, activities that come back, their usual length
    ├── src/app/customs.rs 1024  Ledger: the laws the past has kept without being told
    ├── src/app/atlas.rs   559  Atlas: which programs move together, and where they lie
    ├── src/app/constellation.rs 1441  Constellation: a Model per machine, certain order, laws between them
    ├── src/app/lull.rs   910  Habits, Pilot, Lull: when the job runs, and what others used meanwhile
    ├── src/app/pace.rs     71  Pace: late samples told from silences
    ├── src/ui/mod.rs     1805  view, layout, header, footer, hit map
    ├── src/ui/charts.rs   490  CPU, cores, memory, network, storage, the forecast on them
    ├── src/ui/table.rs    255  the processes, and those likely later
    ├── src/ui/side.rs     220  beside the table: inspector, versus, twins, events
    ├── src/ui/laws.rs     146  a lane per law, and the line one is written on
    ├── src/ui/overlay.rs  108  help, the question before a signal
    ├── src/ui/tests.rs    787  rendered screens
    ├── src/ui/widgets.rs  641  area chart, heatmap, bars, sparklines
    ├── src/ui/experiment.rs 351  the experiment card, its marks and its question
    ├── src/ui/without.rs  164  hatching, the panel of what would have been
    ├── src/ui/chapters.rs 181  the ribbon under the chart, the panel of activities
    ├── src/ui/customs.rs  113  the panel of unwritten laws
    ├── src/ui/atlas.rs    443  the map: land, contour lines, summits, legend
    ├── src/ui/lull.rs    164  the panel of the job: past, sea and deadline
    ├── src/ui/constellation.rs 696  cards or a list of machines, the common journal
    ├── src/ui/theme.rs    482  OKLab, gradients, themes, ColorDepth
    ├── src/ui/svg.rs      240  Buffer → SVG
    ├── tests/cli.rs       192  the built binary
    ├── tests/replay_equivalence.rs 107
    ├── tests/state_machine.rs      205
    ├── tests/job.rs               224  the job of --lull with real processes
    ├── tests/warden.rs             130  pausing real processes
    ├── tests/state_machine.proptest-regressions
    └── benches/frame.rs    40
fuzz/fuzz_targets/              decode_recording · fuzzy_match · law · learned · varint
docs/media/                     README images and the tools that make them
```
