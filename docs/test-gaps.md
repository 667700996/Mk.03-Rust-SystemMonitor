# Test gaps found by changing the code

This page lists the behaviours of omni that no test holds, as summarised under [Known limits in the README](../README.md#known-limits).

## How the gaps were found

Each gap was found by hand: the code was changed in a copy and the whole
suite still passed. The state machine ran at its local 24 random sessions and one saved regression seed
(CI's 2,000 find more, such as a theme index that overruns). A failure of the replay test's frame count, a
known race, was ignored. The list is a sample, not a survey: changes were tried where a gap was suspected,
and every new search has found more. What decides the outcome is whether some test feeds the code the
exact case it handles. Removing a check that a test was written for fails: the frame CRC, the signature
and version, varint overflow, invalid UTF-8, a NaN in the sliding window, `Reader::len`'s bounds check,
the refractory periods. So does replacing an algorithm or zeroing a constant that a test compares
with an oracle or a fixed expectation: the P² parabolic step, `sqrt`'s exact rounding, the fuzzy
matcher's capital, word or slash bonus. In each listed gap no test feeds the code its case: some have
no test at all, others a test that stops short of it. They are in the algorithms as well as in
settings, policy and presentation.

## The gaps, by area

Each entry is a change after which every test still passed.

- **Detectors and events.**
  - A detector **not** learning values above its threshold, as no test holds one at a changed level past its refractory period.
  - Every detector's warm-up cut to 2 samples (on its own; with the σ floor also removed, three tests fail).
  - The σ floor removed (on its own).
  - The CPU-surge event naming the least busy process instead of the busiest.
  - Every CPU surge marked critical, as the one surge test peaks at 97%.
  - Every refractory period shortened, even to a quarter (only removing them fails two tests).
  - The detectors skipped while paused, so anomalies during a pause would be lost.
  - The per-core detectors not rebuilt when the core count changes.
- **Recording format.**
  - The version byte written and accepted as 2, or the header's host name and OS swapped in both the encoder and the decoder, as no stored recording pins the byte layout. The first change would make every existing file unreadable, and the second would swap each one's host name and OS.
  - `Reader::len` counting every element as one byte (ignoring its per-element minimum).
  - A string id that skips ahead of the table accepted.
  - A narrow delta wrapping instead of being rejected.
  - A frame with bytes left over after its last field accepted instead of rejected.
  - The header frame's CRC not checked.
  - A delta for an unknown PID accepted.
  - A value too large for its `u32` field accepted.
  - Process-state codes 6 and 7 accepted.
- **Recording and replay.**
  - The encoder treating a process as known (and writing only its changes) without comparing its start time, parent or name, so a reused PID would replay with the earlier process's details. (The property test draws fresh PIDs every frame, so it never reaches that case.)
  - The quantisation steps coarsened (CPU to 0.1%, temperatures to 1&nbsp;°C) or CPU clamped at 100% instead of 10⁷%, as the tests check only that live and replay agree.
  - The live source not quantising its readings.
  - Scrubbing to the newest sample resuming live after a replay has finished.
  - The interval keys working during a replay.
  - The replay delay's 10&nbsp;ms–10&nbsp;s clamp removed.
  - 0 or NaN for `--speed` not replaced by 1.
- **Sampling.** The sampler's next deadline set from after the snapshot is sent rather than from the sample's start, so collection time would drift.
- **Time travel and selection.**
  - A paused cursor sliding with each eviction, as the state machine checks only that it never dangles.
  - The selection compared by PID alone, so a reused PID would take it over.
  - The signal prompt opening while time travelling.
  - Searching moving the cursor back to live.
  - A step back on a one-sample history not pausing.
  - Process traces of 6 samples instead of 90.
- **Search.**
  - The results sorted by the sort key alone instead of by match.
  - A PID-prefix match scoring above every name match instead of its fixed 0.5.
  - The fuzzy matcher's bonus after a `.`, or its leading or trailing gap penalty, set to 0.
  - Tree-search context rows drawn as bright as matching rows.
- **Layout and messages.**
  - The compact layout ignoring the 34-row condition, or its 120-column threshold moved to 100.
  - The 63-level limit on tree guides removed.
  - The minimum size lowered from 60&nbsp;×&nbsp;16 to 41&nbsp;×&nbsp;11.
  - Footer messages lasting one tick instead of eight, though they are the only report of a refused signal.
- **Keys and input.**
  - <kbd>Ctrl</kbd>+<kbd>C</kbd> not quitting.
  - <kbd>Enter</kbd> clearing the filter.
  - <kbd>Ctrl</kbd>+<kbd>W</kbd> clearing the whole line.
  - <kbd>q</kbd> not quitting from the help overlay.
  - The wheel scrolling one row instead of three.
- **Statistics and randomness.**
  - The `ewma` readout's span of 8 cut to 4.
  - The stat row's σ computed with the population formula instead of the sample one, its avg covering only the retained samples or its peak every sample since launch.
  - An `EwmStats` variance that never forgets old samples.
  - `Ewma` or `EwmStats` mapping a span of $`N`$ to $`\alpha = 1/N`$ or $`1/(N+1)`$ instead of $`2/(N+1)`$ (in `EwmStats`, which feeds the detectors, that about doubles the CPU detector's baseline half-life).
  - P² rounding its small-count rank down (p95 of four samples then returns the third value, not the largest) or advancing its second marker's desired position by $`p/4`$ a sample instead of $`p/2`$.
  - Lemire's bounded integers without their rejection step.
- **Colour.**
  - Plain RGB distance in place of redmean, as no test colour tells them apart.
  - The theme gradients interpolated in sRGB instead of OKLab.
  - OKLab's cube root removed, or made a square root, in both directions.
  - The 256-colour pass doing nothing.
  - The colour cube's levels evenly spaced instead of xterm's.
  - The 256-colour grey step rounded to the nearest, or its clamp at the last step dropped (paper's surface would turn black).
  - `auto` picking 24-bit colour in Apple Terminal.
- **Heatmap and export.**
  - The heatmap merging neighbouring cores by minimum instead of maximum.
  - The SVG export drawing `▀` as the lower half, which would swap the two cores in each packed heatmap row of an export (rows pack two cores only when the cores outnumber the heatmap's rows).
  - The heatmap drawn without its cursor column.
  - The "hottest" readout naming the coolest core.
  - Events after the time cursor drawn unfaded and without their `+`.
- **Inspect and recorder.** `inspect` detecting no anomalies at all, as `inspect_summarises_a_session` checks the anomaly line only for the word "anomalies", which the summary always prints. Not found by a change but by reading: no test covers a recorder write that fails (sampling should go on without it).
