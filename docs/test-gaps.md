# Test gaps found by changing the code

This page lists the behaviours of omni that no test holds, as summarised under [Known limits in the README](../README.md#known-limits).

## How the gaps were found

Each gap was found by hand: the code was changed in a copy and the whole
suite still passed. The state machine ran at its local 24 random sessions and one saved regression seed
(CI's 2,000 find more, such as a theme index that overruns). The list is a sample, not a survey: changes were tried where a gap was suspected,
and every new search has found more. What decides the outcome is whether some test feeds the code the
exact case it handles. Removing a check that a test was written for fails: the frame CRC, the signature
and version, varint overflow, invalid UTF-8, a NaN in the sliding window, `Reader::len`'s bounds check,
the refractory periods. So does replacing an algorithm or zeroing a constant that a test compares
with an oracle or a fixed expectation: the P² parabolic step, `sqrt`'s exact rounding, the fuzzy
matcher's capital, word or slash bonus. In each listed gap no test feeds the code its case: some have
no test at all, others a test that stops short of it. They are in the algorithms as well as in
settings, policy and presentation.

## The gaps, by area

Each entry is a change after which every test still passed. What has got a test since then is no longer listed; for each such test the change was made again, and it failed.

- **Detectors and events.**
  - The runaway-core detector's σ floor removed (without any floor at all, the tests of heat and of downloads fail).
  - The refractory periods that [`events.rs`](../crates/omni-tui/src/app/events.rs) sets shortened.
  - The detectors skipped while paused, so anomalies during a pause would be lost.
- **Recording format.**
  - `Reader::len` counting every element as one byte (ignoring its per-element minimum).
  - A string id that skips ahead of the table accepted.
  - A narrow delta wrapping instead of being rejected.
  - A frame of version 1 with bytes left over after its last field accepted instead of rejected.
  - A delta for an unknown PID accepted.
  - A value too large for its `u32` field accepted.
  - Process-state codes 6 and 7 accepted.
- **Recording and replay.**
  - The live source not quantising its readings.
  - Scrubbing to the newest sample resuming live after a replay has finished.
  - The interval keys working during a replay.
- **Sampling.** The sampler taking the present for the moment at which a sample was due, so that small delays would add up again. The sum itself is tested, that the thread uses it is not.
- **Time travel and selection.**
  - A paused cursor sliding with each eviction, as the state machine checks only that it never dangles.
  - A step back on a one-sample history not pausing.
  - Process traces of 6 samples instead of 90.
- **Search.**
  - A PID-prefix match scoring above every name match instead of its fixed 0.5.
  - The fuzzy matcher's bonus after a `.`, or its leading or trailing gap penalty, set to 0.
  - Tree-search context rows drawn as bright as matching rows.
- **Layout and messages.**
  - The compact layout ignoring the 34-row condition, or its 120-column threshold moved to 100.
  - The 63-level limit on tree guides removed.
  - The minimum size lowered from 60&nbsp;×&nbsp;16 to 41&nbsp;×&nbsp;11.
- **Statistics and randomness.**
  - The `ewma` readout's span of 8 cut to 4.
  - The stat row's σ computed with the population formula instead of the sample one, its avg covering only the retained samples or its peak every sample since launch.
  - P² rounding its small-count rank down (p95 of four samples then returns the third value, not the largest) or advancing its second marker's desired position by $`p/4`$ a sample instead of $`p/2`$.
  - Lemire's bounded integers without their rejection step.
- **Colour.**
  - Plain RGB distance in place of redmean, as no test colour tells them apart.
  - OKLab's cube root removed, or made a square root, in both directions.
- **Heatmap and export.**
  - The heatmap merging neighbouring cores by minimum instead of maximum.
  - The heatmap drawn without its cursor column.
  - The "hottest" readout naming the coolest core.
  - Events after the time cursor drawn unfaded and without their `+`.
