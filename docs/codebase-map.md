# Codebase map

This is the annotated tree behind the [Codebase section of the README](../README.md#-codebase). The numbers are lines per file, comments and blanks included.

```text
crates/
├── omni-core/                  #![no_std] streaming algorithms, no dependencies
│   ├── src/lib.rs          85  crate docs, re-exports
│   ├── src/ring.rs        312  Ring<T> with lifetime sequence numbers
│   ├── src/window.rs      152  SlidingMax / SlidingMin (monotonic deque)
│   ├── src/stats.rs       342  Welford, Chan merge, Ewma, EwmStats (West)
│   ├── src/quantile.rs    242  P2Quantile (Jain and Chlamtac)
│   ├── src/anomaly.rs     195  SpikeDetector
│   ├── src/align.rs       197  align: cheapest pairing of two series (DTW, Hirschberg)
│   ├── src/analog.rs      238  AnalogSearch: twins, exact streaming distances
│   ├── src/forecast.rs   742  Forecaster: experts, mixture, Guard
│   ├── src/rhythm.rs      167  Rhythm: the period of a series
│   ├── src/pyramid.rs     308  Pyramid<T>: a stream at every scale
│   ├── src/chapters.rs    325  Chapters: the best division of a stream, with certain cuts
│   ├── src/law.rs        2270  Law, Monitor: metric temporal logic over a stream
│   ├── src/law/blank.rs   425  Blank: a law with a ?, and the tightest value that fits
│   ├── src/law/story.rs 1173  Excerpt, Story: the shortest proof of a break, and one made up
│   ├── src/clock.rs       219  Range, Clock: how far another clock is off, for certain
│   ├── src/mine.rs        302  two groups, waits, luck, discoveries, room: what laws need
│   ├── src/accord.rs     470  Accords: every pair at every shift by FFT, and the chance of luck
│   ├── src/atlas.rs      222  Layout: a map with the least stress, by majorisation
│   ├── src/lull.rs       495  Chain, Plan: when to run what can wait, by dynamic programming
│   ├── src/trial.rs       193  judge: exact tests and intervals for paired experiments
│   ├── src/fuzzy.rs       313  FuzzyMatcher (fzy)
│   ├── src/braille.rs     225  BrailleCanvas, Bresenham
│   ├── src/codec.rs       275  LEB128, zig-zag, CRC-32, Reader
│   ├── src/entropy.rs     497  Predictor, BitWriter, BitReader, Scale: learnt arithmetic coding
│   ├── src/math.rs        183  correctly rounded sqrt, abs, floor, clamp
│   ├── src/rng.rs         166  Pcg32, Lemire bounded, SplitMix64, value noise, fbm
│   ├── src/fmt.rs         198  allocation-free Display for bytes, rates, durations
│   ├── proptest-regressions/math.txt
│   └── benches/core.rs    195
├── omni-maths/                 #![no_std] numbers: the same bits on every machine
│   ├── src/lib.rs                11  crate docs
│   ├── src/real.rs               50  what there is, and how exact it is
│   ├── src/real/exponential.rs  228  exp, exp_m1, ln, ln_1p, pow
│   ├── src/real/circle.rs       202  sin_cos, cos, tan, asin, and the reduction of huge angles
│   ├── src/real/roots.rs         21  cbrt
│   ├── src/real/swift.rs         68  the same to seven digits, for pictures
│   ├── src/real/wide.rs         138  Wide: a number as the sum of two floats
│   ├── src/real/constants.rs    132  π and ln 2, worked out by the compiler
│   ├── src/real/oracle.rs       215  Big: the 320-bit second opinion of the tests
│   ├── src/real/tests.rs        316  errors in units of the last place
│   ├── src/space.rs             131  Vec3, Ray
│   ├── src/chance.rs          260  ln_gamma, beta_part, Student: how likely something is
│   └── benches/real.rs 37
├── omni-lumen/                 #![no_std] light for terminals
│   ├── src/lib.rs                14  crate docs, module list
│   ├── src/light.rs             339  linear light, OKLab, sRGB, film, Picture
│   ├── src/land.rs               13  module list
│   ├── src/land/field.rs        678  Field: the smooth surface, its pyramid, where a ray meets it
│   ├── src/land/horizon.rs      300  Horizons, Skylight: what the land hides of the sky
│   ├── src/land/sky.rs          586  Air, Sky: scattering, sun, moon, stars, the Milky Way
│   ├── src/land/camera.rs       202  Camera, View: the frame that just holds the land
│   ├── src/land/trace.rs        512  Scene: land, water, air and the glowing row along a ray
│   ├── src/land/ground.rs       146  Ground: a land with its light, and what it is made of
│   ├── src/orrery.rs            608  Orrery: a sun, planets, rings and dust along a ray
│   ├── src/cells.rs             229  fit: from pixels to characters, and why it is the best
│   ├── src/cells/split.rs        93  the best two groups in any colours
│   ├── src/cells/palette.rs     493  Palette: the best pair out of given colours
│   ├── src/cells/glyphs.rs      175  Family: halves, quadrants, sextants, octants, Braille
│   ├── src/cells/letters.rs     370  letters as drawings
│   ├── src/cells/tests.rs       268  against every grouping there is
│   ├── examples/land.rs         179  a landscape as a PNG, without omni
│   └── benches/cells.rs, land.rs
├── omni-oracle/                #![no_std] what the past says about the future
│   ├── src/lib.rs                10  crate docs
│   ├── src/pulse.rs             852  Ear, Pulse: what comes back, by what kind of clock, and when next
│   └── examples/hearing.rs      189  the tables of docs/beats.md
├── omni-collect/               sources, sampler thread, .omni codec, signals
│   ├── src/lib.rs          38  crate docs, re-exports
│   ├── src/model.rs       320  Snapshot, HostInfo, ProcessKey
│   ├── src/source.rs      136  Source trait, string interner
│   ├── src/live.rs        310  LiveSource (sysinfo)
│   ├── src/synthetic.rs   549  SyntheticSource
│   ├── src/replay.rs      338  ReplaySource
│   ├── src/recording.rs  1907  Encoder, Decoder, RecordingWriter, RecordingReader, keys, holes
│   ├── src/learned.rs     909  Learner: the model of a machine behind version 2, and its surprise
│   ├── src/sampler.rs     369  Sampler thread
│   ├── src/signal.rs      113  PID-reuse-safe terminate
│   ├── src/hold.rs        618  Warden: pausing processes with a dead man's switch
│   ├── src/fleet.rs      1053  Fleet: several machines over ssh or a pipe, rounds, omni --pipe
│   ├── examples/synth.rs   40  write a synthetic session without a terminal
│   └── benches/codec.rs    28
└── omni-tui/                   the `omni` binary
    ├── src/lib.rs          30  crate docs, module list
    ├── src/main.rs        357  wiring
    ├── src/cli.rs         369  clap flags
    ├── src/verbs.rs      539  verbs that stand for flags, and their help pages
    ├── src/runtime.rs     320  select! event loop
    ├── src/signals.rs    127  SIGTERM, SIGHUP and SIGINT as messages
    ├── src/terminal.rs     63  TerminalGuard (RAII, panic hook)
    ├── src/headless.rs    956  --export-svg, --inspect, --contents, --atlas, --mine, --check, --repack
    ├── src/backtest.rs   299  --backtest
    ├── src/job.rs        467  Job: a real process begun, paused and let go on, and its output
    ├── src/attend.rs     133  the job of --lull without a screen
    ├── src/rehearsal.rs  376  --rehearse
    ├── src/app/mod.rs    3183  Model, Msg, Effect, reducer
    ├── src/app/history.rs 601  History, Series, process traces
    ├── src/app/procs.rs   495  ProcessView, rows, tree guides
    ├── src/app/events.rs  508  EventLog and the detectors
    ├── src/app/cause.rs   244  Suspects: the program behind a surge
    ├── src/app/outlook.rs 275  Outlook: issued forecasts, likely programs
    ├── src/app/laws.rs   1629  Laws: names tied to readings, breaks, the --check report
    ├── src/app/experiment.rs 763  Experiment: coins, stretches, findings, verdict
    ├── src/app/reference.rs 280  Reference: an earlier recording, lined up
    ├── src/app/without.rs 723  Program, Gone, Without: the past minus one program, with bounds
    ├── src/app/surprise.rs 210  Surprise: bits beyond habit, ranked against the past
    ├── src/app/chapters.rs 790  Book: chapters, activities that come back, their usual length
    ├── src/app/customs.rs 1118  Ledger: the laws the past has kept without being told
    ├── src/app/atlas.rs   625  Atlas: which programs move together, and where they lie
    ├── src/app/constellation.rs 1447  Constellation: a Model per machine, certain order, laws between them
    ├── src/app/lull.rs   910  Habits, Pilot, Lull: when the job runs, and what others used meanwhile
    ├── src/app/overlook.rs 751  Overlook, Field: the past folded at its rhythm, and the eye
    ├── src/app/beats.rs 864  Beats, Clockwork: signs of life, who strikes with whom, the law of a clock
    ├── src/app/story.rs 576  Scene, Proof: excerpts with nothing else in them, made-up samples
    ├── src/app/pace.rs     71  Pace: late samples told from silences
    ├── src/ui/mod.rs      620  view, layout, header, footer, hit map
    ├── src/ui/charts.rs   535  CPU, cores, memory, network, storage, the forecast on them
    ├── src/ui/table.rs    255  the processes, and those likely later
    ├── src/ui/side.rs     243  beside the table: inspector, versus, twins, events
    ├── src/ui/laws.rs     213  a lane per law, and the line one is written on
    ├── src/ui/overlay.rs  214  help, the question before a signal
    ├── src/ui/tests.rs   2868  rendered screens
    ├── src/ui/widgets.rs  762  area chart, heatmap, bars, sparklines
    ├── src/ui/experiment.rs 372  the experiment card, its marks and its question
    ├── src/ui/without.rs  181  hatching, the panel of what would have been
    ├── src/ui/chapters.rs 181  the ribbon under the chart, the panel of activities
    ├── src/ui/customs.rs  113  the panel of unwritten laws
    ├── src/ui/atlas.rs    448  the map: land, contour lines, summits, legend
    ├── src/ui/lull.rs    164  the panel of the job: past, sea and deadline
    ├── src/ui/overlook.rs 799  the land drawn: hours, rays on all cores, labels, engraving
    ├── src/ui/beats.rs 827  the planets, their names, the list, the two strips, omni hear
    ├── src/ui/story.rs  223  a lane per reading, brackets for the spans, the moment of the break
    ├── src/ui/constellation.rs 680  cards or a list of machines, the common journal
    ├── src/ui/theme.rs    591  OKLab, gradients, themes, ColorDepth
    ├── src/ui/svg.rs      326  Buffer → SVG
    ├── tests/architecture.rs 96  which crate may need which
    ├── tests/cli.rs       736  the built binary
    ├── tests/replay_equivalence.rs 111
    ├── tests/state_machine.rs      418
    ├── tests/job.rs               224  the job of --lull with real processes
    ├── tests/warden.rs             130  pausing real processes
    ├── tests/state_machine.proptest-regressions
    └── benches/frame.rs   130
fuzz/fuzz_targets/              decode_recording · fuzzy_match · law · learned · varint
docs/*.md                       accessibility · beats · cause · codebase-map · fleet · forecast · habits · laws
                                omni-format · overlook · regenerating-images · safety · screen · streams · test-gaps
docs/media/                     README images and the tools that make them
```
