# README review

Every round was scored by a **fresh, independent reviewer** (a subagent that had never seen an earlier
draft and was given only the repository, README_FACTS.md and rendered light/dark screenshots). Its
scores take precedence over the author's. Twelve criteria, each out of 10; the target is every score
≥ 9 and a mean ≥ 9.5.

Criteria: 1 first-screen impact · 2 overwhelm · 3 10-second comprehension · 4 time to first success ·
5 depth · 6 diagrams · 7 visual consistency · 8 accuracy · 9 navigation · 10 light/dark ·
11 accessibility · 12 no repetition.

## Round 1

Reviewer A checked more than 25 claims against the code (channel capacities, detector parameters, the
fuzzy constants, CLI ranges, the replay clamp, redmean, the colour detection, MIN_SIZE, the P²
vectors, load-average decay, the sqrt scaling, signal outcomes, error strings) and confirmed that all
28 test names cited exist; it re-ran `synth` and `--inspect` and matched the timeline and hex dump.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 7 | strong banner and cards, but a red CI badge first, the tagline three times, 12 badges |
| 2 | Overwhelm | 9 | 15 deep dives, a format spec, fuzzing, a state machine, a no_std sqrt, real measurements |
| 3 | 10-second comprehension | 8 | clear tagline; the defining paragraph is a run-on sentence |
| 4 | Time to first success | 8 | commands correct; no build-time or storm-timing hint |
| 5 | Depth | 8 | four deep dives lacked a Cost, one lacked a diagram |
| 6 | Diagrams | 7 | many types; several render tiny; quadrant coordinates are not facts; mindmap repeats a table |
| 7 | Visual consistency | 7 | packet diagram uses another theme; gallery is always dark |
| 8 | Accuracy | 7 | ~6 mismatches (below) |
| 9 | Navigation | 8 | good; deep-dive count wrong |
| 10 | Light/dark | 6 | one dark-node palette on both backgrounds; dark edge-label chips on white |
| 11 | Accessibility | 6 | no Mermaid accTitle/accDescr; two charts colour-only; 4.2:1 text claimed as a win |
| 12 | No repetition | 4 | many facts stated 3–5 times |
| | **Mean** | **7.1** | |

### Changes made after round 1

Accuracy:

* The deep-dive count is 15, not 14 (contents and the section lead).
* The accessibility row no longer says that every demo frame is in the gallery, or that every image has
  light and dark variants. It states the contrast honestly: #707893 is 4.38:1 on white and 4.32:1 on
  #0d1117, the most one colour can reach on both. 4.5:1 on both is impossible; this was computed and
  the grey was re-tuned from #737B96 (4.20 / 4.51).
* The OKLab claim now says only what `oklab_midpoint_is_not_muddy` asserts. The chroma figures, which
  were not in the repository, were removed.
* The 0.9 fuzzy bonus applies after `/` **or `\`** (fuzzy.rs:51).
* The sampler's SetInterval transition reads `deadline = started + pace(new)` (sampler.rs:135).
* The decoder-tail diagram carries a footnote for the length-check exception (`Truncated` rather than
  `Corrupt(Decode)`).
* The anomaly timeline says "seed 1", which is what `synth -- hour.omni 3600 1` uses.
* "the 33-process demo" was removed together with the repeated FAQ numbers.

Rule 7 (GitHub URLs): links to dependency repositories became crates.io links. The fzy footnote is
plain text, and JetBrains Mono links to jetbrains.com.

First screen:

* Three badge rows became two, with seven badges. The live CI badge moved to the end of its row; it
  stays, because hiding a red build would be dishonest and the author may not change the source.
* The defining paragraph was split in two.

Time to first success: Quick start states the measured clean build time (17 s on an Apple M4) and
when the demo's compile storms happen (about 30 s in, then every 75 s, 22 s long).

Depth:

* Cost paragraphs were added to Time travel, Signals, the Process table and the Synthetic workstation.
  They come from code reading, the benchmarks and a timed `synth` run (about 20 ms per hour of samples).
* A worked tree-guide example matches the exact strings `tree_layout_and_guides` asserts.

Diagrams:

* The quadrant chart (invented coordinates) and the duplicate test pie were replaced by a block-beta
  test pyramid with real counts (94 unit, 11 doctests, 17 property, 6 end to end, 3 fuzz targets).
* The anomaly, event-loop, thread and sqrt flowcharts are now top-to-bottom, and the anomaly timeline
  is grouped by minute.
* The CI flowchart was rebuilt as one node per job. The equivalence flowchart has one result node.
* The requirement labels were shortened.
* Flowchart text now wraps at 360 px instead of 200 px.
* The mindmap's companion table no longer repeats it: it maps each branch to a command, a section and a
  source file.

Accessibility: 29 of 35 diagrams carry `accTitle` and `accDescr`, generated from the heading and the
lead sentence. Mindmap, block-beta and sankey have no acc grammar, so they rely on the lead sentence
and the alt text of their static images. The EWMA and OKLab charts use bars and a line, not two
colours, and the benchmark chart is a single series.

Repetition: the following now appear once, with links elsewhere:

* 600 samples, 6.1×, 1.5 MB, the 96 ms collection time and "bounded 2";
* the Apple Terminal and Windows notes;
* the refusal of signals in demo, replay and time travel;
* the warm-up explanation;
* recording sizes.

Not changed, with reasons:

* The CI badge stays red until the lint at recording.rs:256 is fixed in code.
* The packet diagram uses the dark theme because packet-beta ignores `themeVariables.packet`. Its
  colours were set to match the shared palette.
* Edge labels keep their dark chip on white, because they share the node-tile design.
* The gallery is dark because the screenshots are real terminal frames; a light-theme screenshot
  (`paper`) is included.

## Round 2

Reviewer B, a fresh agent, checked these against the source or by running the shipped binaries, and
all of them matched:

* detectors (events.rs:73-137);
* the fuzzy bonuses and gaps;
* runtime constants;
* layout limits and the "omni needs" string;
* seek semantics and the replay clamp;
* the Windows signal fallback and the synthetic constants;
* the σ² and sqrt scaling;
* the header hexdump (re-generated);
* the `synth` output;
* the `--inspect` timeline;
* the bad-file error and exit code;
* binary and demo sizes;
* Quick start (default member). The hard-rule audit passed.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 8 | strong opening; tagline repeated, red CI badge most saturated |
| 2 | Overwhelm | 9 | 15 deep dives, 35 diagrams of 14 types, an independent decoder, fuzzing, a bug story |
| 3 | 10-second comprehension | 8 | clear first paragraph; sub-tagline repeats it; dense mindmap |
| 4 | Time to first success | 8 | Usage assumes `omni` on PATH; one output block mislabelled; build time not in FACTS |
| 5 | Depth | 9 | template applied consistently; LiveSource has no explanation of its own |
| 6 | Diagrams | 8 | several tall flowcharts slower than prose; small ER; bench chart one colour |
| 7 | Visual consistency | 7 | packet diagram renders as a foreign grey slab |
| 8 | Accuracy | 8 | History says the lint was fixed; stale commit count; timeline title over-promises; 272 is a payload |
| 9 | Navigation | 8 | nav bar lacks Installation, Usage, Roadmap; Reference not broken down |
| 10 | Light/dark | 7 | heavy dark nodes on white; packet block; faint sankey labels |
| 11 | Accessibility | 6 | auto-generated accDescr truncated, garbled or describing the wrong thing |
| 12 | No repetition | 5 | tagline ×3, quantise-for-lossless ×5, demo spec ×3, benchmarks ×3, sankey = table |
| | **Mean** | **7.58** | |

### Changes made after round 2

Accessibility: every accTitle and accDescr is now hand-written from what its diagram shows (acc.py
in the template, matched to each block by a unique key; the build fails if a block has none or two).

Accuracy:

* History says that most of the newer Clippy lints were fixed and one remains, in the timeline, the
  commit table and the acc text.
* The commit total was removed, because the owner keeps committing work in progress; the reason is
  recorded in FACTS §12.
* The timeline is titled "the first six minutes".
* The header walk-through says "a 1 043-byte payload" and "a payload of only 272 bytes".
* The build time (17.3 s) and the synthetic-hour time (about 20 ms) are now in FACTS §12a with their
  commands.
* The demo's bytes per process were measured: 6.4 B (36.1 processes on average), not the reviewer's
  estimate of 5.8.
* The stat-card alt text and SVG title say "eight numbers", not "measured".

Time to first success:

* Usage now opens by saying it assumes an installed `omni`, and that `cargo run --release --` works in
  its place.
* The `synth` output line sits under the command that prints it.

Depth: the sampler deep dive gained "Where a live sample comes from" (fast and 900 ms slow refresh,
Linux thread filter, the macOS `/System/Volumes` filter, quantisation on read).

Diagrams:

* P², anomaly and sqrt are compact LR flows of 5–6 nodes.
* The benchmark chart shows run 1 as bars and run 2 as a line.
* The packet diagram uses the base theme, with the shared tile, ink and grey colours applied to its
  classes through themeCSS, and its title no longer shows quotes.

Navigation: the top bar adds Install, Usage and Roadmap, and Contents lists Reference's command-line
and keys subsections.

Repetition:

* The sub-tagline was removed.
* The storm cadence and the demo machine's spec appear only in the synthetic deep dive.
* "Quantised, therefore lossless" is stated in Why, the format section and the design-decision table.
* The Linux thread note moved from Installation to the sampler deep dive.
* The size table no longer repeats the sankey: it gives the ratios, bytes per process and the demo's
  sections.
* The benchmark table no longer repeats the chart: it lists the codec and whole-frame benchmarks and
  the chart's units.

## Round 3

Reviewer C, a fresh agent, checked about 30 claims against the source and found them accurate:

* the detector table and fuzzy constants;
* anomaly warm-up and refractory logic;
* runtime constants;
* LiveSource filters and interval presets;
* replay clamps;
* the SVG cell grid;
* `Row` at 24 bytes, measured;
* the header offsets;
* the ring mapping;
* EWMA values;
* Gantt durations;
* benchmark acc text;
* the anomaly timeline, by re-running `synth` and `--inspect`;
* the demo's 63 frames and 32.8 s.

No hard-rule violations.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 8 | name and tagline three times in a row; red CI badge; stat captions about 7 px |
| 2 | Overwhelm | 9 | fifteen deep dives, byte-level spec, independent decoder, reproducible gallery |
| 3 | 10-second comprehension | 8 | excellent first paragraph; mindmap cramped |
| 4 | Time to first success | 8 | build time leaves out the dependency download; storm timing not given in the tour |
| 5 | Depth | 9 | Sampler and Rendering lack a Cost line |
| 6 | Diagrams | 8 | tall event-loop and sampler diagrams; illegible requirement diagram; pie repeats its table; ambiguous ring arrows |
| 7 | Visual consistency | 7 | pie colours break the crate colour code; black edge-label chips on white |
| 8 | Accuracy | 8 | "every crate forbids unsafe"; 31- vs 32-frame recording; "three theme colours"; "indistinguishable"; Help/quit keys; "up to 256" |
| 9 | Navigation | 9 | keyboard table clipped in its third column |
| 10 | Light/dark | 7 | edge labels as black chips; faint sankey labels |
| 11 | Accessibility | 7 | the claim that every diagram has acc text is false for six; tiny stat captions |
| 12 | No repetition | 6 | noisy-or-blind ×2; lint failure ×4; write_all ×3; refused signals ×4; `--color 256` ×5; tagline ×4 |
| | **Mean** | **7.83** | |

### Changes made after round 3

Accuracy:

* "the three omni crates forbid `unsafe`" in the CI section and on the stat card. The fuzz crate has
  no `forbid`, although it contains no `unsafe`.
* "one 32-frame recording (31 steady-state frames)".
* The OKLab test now reads "black, white, mid-grey, two theme colours and one arbitrary colour"
  (`theme.rs:401`).
* Replay equivalence is said to compare "over the frames both have", because the replay may stop one
  frame short (`replay_equivalence.rs:75-77`).
* The Help state reads "any key (q also quits)". The state-machine invariant is stated with its scope:
  "among its actions, which leave out Ctrl+C, only q quits".
* The event loop reads "≤ 256 messages per draw", in the sequence, flowchart and acc text
  (`runtime.rs:79`).

Accessibility: the page now says that 29 of 35 diagrams carry acc text, and why the other six cannot.
Stat-card captions are 14 px, up from 11, and their lines 16.5 px.

Diagrams:

* The event loop is a 7-node LR flow.
* The sampler is a composite `Running` state with a single Shutdown edge, in LR.
* The ring has no floating nodes: the cursor slot is highlighted and the evictions are in the title.
* The requirement diagram is LR, so its text is legible.
* The codebase pie shows lines by kind (code, tests, comments, blank, other), which the table does not
  show directly.
* Edge-label chips use the slate `#4A526E`, not the near-black tile.
* Sankey links are lighter (opacity .35).

Navigation: the keyboard reference has two columns, not three.

Time to first success: Quick start says that the first build downloads dependencies, and that the
demo's first storm runs from about 28 to 50 s.

Depth: Cost lines were added to Sampler and Rendering.

Repetition:

* The bold tagline under the H1 was removed; the banner carries it.
* "Noisy or blind" is kept only in Why.
* The `write_all` sentence is kept only in Design decisions.
* The History timeline names the lint commit without restating its outcome.
* The `--color 256` notes in the Windows install and Accessibility rows were removed.
* The commit table's lint note now links to CI.
* The filler intros in Quality and FAQ were removed.

## Round 4

Reviewer D, a fresh agent, checked 30 claims. These all matched:

* runtime and LiveSource constants;
* storm timing and the load-decay constants (e^{-1/60}, e^{-1/300}, e^{-1/900});
* every detector parameter;
* fzy constants;
* the redmean and ansi256 test values;
* layout thresholds and error strings;
* the anomaly timeline, by re-running `--inspect`;
* the hexdump and payloads;
* EWMA values;
* line counts;
* the test arithmetic;
* `recording.rs:256`;
* the demo's frame count, duration and size.

No hard-rule violations.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 8 | duplicate "omni" H1 under the wordmark banner; red CI badge |
| 2 | Overwhelm | 9 | 15 deep dives, byte-level spec, independent decoder, fuzzing, state machine |
| 3 | 10-second comprehension | 8 | jargon-heavy stat cards come before the description |
| 4 | Time to first success | 9 | toolchain only linked; "type rustc during a storm" depends on timing |
| 5 | Depth | 9 | no worked Braille example; inconsistent "Source:" placement |
| 6 | Diagrams | 8 | run-2 line joins unrelated benchmarks; tall requirement diagram; wide ER with invented type names |
| 7 | Visual consistency | 8 | badges use unrelated colours; dark Mermaid nodes heavy on the light page |
| 8 | Accuracy | 8 | "three of them" should be five; the prototype is 32 commits plus the initial one; $D_{ij}$ undefined on a mismatch; exact match is case-insensitive |
| 9 | Navigation | 9 | link bar and Contents overlap; no deep-dive sub-links |
| 10 | Light/dark | 7 | navy blocks and grey chips in light mode; tiny Gantt and xychart text |
| 11 | Accessibility | 7 | pie labels about 3.3:1; fuzzy matches colour-only |
| 12 | No repetition | 5 | frame time ×4, reducer time ×3, layout thresholds ×4, Apple Terminal ×3, warm-up ×3, three stacked overviews |
| | **Mean** | **7.92** | |

### Changes made after round 4

Palette: Mermaid fills moved from near-black tiles to mid-tones that read on both #ffffff and
#0d1117 (slate `#3A4260`, emerald `#047857`, cyan `#0E7490`, violet `#6D28D9`, orange `#C2410C`, rose
`#BE123C`). All node and slice text is white at 5.0:1 or better. The chart palette uses the 700
shades, so white pie labels reach 5.0:1 or better, and the badges use the same hexes.

First screen:

* The banner is the H1. A named anchor keeps every back-to-top link working.
* The CI badge moved into the CI section's warning.
* The two-paragraph pitch now comes before the stat cards.
* The duplicate link bar was removed, and Contents gained the 15 deep-dive links.

Accuracy:

* "five of them have a static image".
* "Initial commit : 32 more commits".
* $D_{ij}$ is $-\infty$ on a mismatch, ignoring case.
* "equal to the haystack, ignoring case".
* The ER types are explained as identifier spellings of `Option<u32>`, `Vec<f32>` and `[f32; 3]`.
* The packet title has no quotes.

Diagrams:

* The benchmark chart is range bars: purple to the faster run, blue on to the slower. There is no line
  across unrelated benchmarks.
* The requirement diagram was removed. The Design decisions table already maps each guarantee to
  its test. The page now has 34 diagrams of 13 types.

Accessibility: the fuzzy diagram marks matched letters with ✓.

Time to first success: Quick start links rustup and the MSVC note. The tour searches `rust`, which
always matches rust-analyzer, so it no longer depends on storm timing.

Repetition:

* Frame and reducer times appear only in the benchmark table.
* Layout thresholds appear only in Rendering.
* The 256-colour row links to the Colour dive.
* The FAQ warm-up answer and the Glossary EWMA entry now link instead of restating.
* The Why table, which overlapped the glance table, was removed.
* The event loop's "Source:" line was folded into its Principle.

## Round 5

Reviewer E, a fresh agent, was asked to calibrate against ripgrep, bottom, zellij and helix. It
checked 30+ claims and found these matching:

* the inspect timeline and the hexdump with its CRC, re-generated;
* test, line and pie arithmetic;
* EWMA values;
* contrast ratios;
* Gantt durations;
* the acc count;
* code constants, fuzzy constants, Braille bits, P² increments, `MAX_GUIDE_DEPTH` and the 24-byte `Row`;
* CLI defaults and conflicts.

No hard-rule violations.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 8 | dim, tiny third-line labels on the dark stat cards; demo below the fold |
| 2 | Overwhelm | 9 | reads as a team's documentation |
| 3 | 10-second comprehension | 9 | the mindmap is dense at its rendered size |
| 4 | Time to first success | 9 | gives the clean-rebuild time, not the first build with downloads |
| 5 | Depth | 9 | fuzzy bonus and PID-prefix details missing |
| 6 | Diagrams | 8 | wide LR flows, timeline and ER shrink to unreadable text; clipped xychart title; packet rows wrap mid-field; Gantt axis vs title |
| 7 | Visual consistency | 8 | the banner and cards are airier than the dense Mermaid nodes |
| 8 | Accuracy | 7 | "every channel is bounded" is false (control is `unbounded`); "latest CI run" is stale; the tree-guide bit is the parent's depth |
| 9 | Navigation | 9 | no mini-TOC inside Deep dives |
| 10 | Light/dark | 8 | #707893 page text dim on dark |
| 11 | Accessibility | 8 | mindmap has no fallback; one muddled alt text |
| 12 | No repetition | 7 | lint failure ×5; benchmark ranges in each Cost line and the chart; quantise ×4; refused signals ×4; formulaic intros |
| | **Mean** | **8.25** | |

### Changes made after round 5

Accuracy:

* The Architecture lead says "three threads joined by channels". Threads and channels says that both
  data channels are bounded and that the control channel is unbounded but carries only operator
  commands (`sampler.rs:80-81`).
* The CI Gantt is introduced as run 50771616667 at `5add7fa`, and the text says that the three later
  runs on `main` up to `574c800` ended the same way (checked with `gh run view`; in FACTS §12a).
* Tree guides read "plus bit d − 1 when the parent, at depth d > 0, has a later sibling"
  (`procs.rs:328`).
* Fuzzy matching: the bonus is 0 unless the matched character is a letter or digit (`fuzzy.rs:47`).
  The PID prefix is a fallback with a fixed score of 0.5 (`procs.rs:210`).
* The Architecture diagram gained the `terminal` module and the `clap · anyhow` dependency.
* "Four levels of tests, from unit tests up to fuzzing."
* The Welford and P² Cost lines name their real state.

Time to first success: the first build from a fresh clone (69 crates downloaded) was measured at
20.8 s and is the only build time given.

Diagrams:

* Every flowchart wider than GitHub's content column now runs TB. The widest went from 1 800 to
  598 px: the event loop, P², anomaly, sqrt, rendering, process encoding and replay equivalence.
* Flowchart spacing was tightened and sequence messages wrap.
* The ER is LR without comment columns, 990 px wide.
* The anomaly timeline has three periods, 1 008 px; history has four.
* The packet uses 56 bytes per row, so every field sits in one row.
* The xychart title was shortened, with its colour key moved into the sentence above.
* The Gantt title says "UTC, mm:ss past 09:00".

Accessibility:

* The mindmap gained a static image whose alt text lists every branch and leaf, so all six
  grammar-limited diagrams have one.
* The benchmark alt text lists each range as faster to slower.
* The dark stat-card captions use the brighter dim colour.

Repetition:

* Per-algorithm Cost lines give complexity and link to the measurements; nanosecond figures appear
  only in Performance.
* The commit table names the lint commit without restating its outcome.
* The format section's intro drops the quantisation clause.
* The FAQ signal answer is one line with a link.
* The Performance and Design decisions intros were removed.

## Round 6

Reviewer F, a fresh agent, checked these and found them all matching:

* constants, detectors, fuzzy constants and the DP recurrence;
* EWMA values;
* the header bytes and the synthetic hour, both re-generated;
* three screenshots, byte-identical on re-export;
* keys, limits and error strings;
* all 11 named tests;
* acc counts;
* line counts.

No hard-rule violations.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 8 | demo below the fold behind the cards and a NOTE |
| 2 | Overwhelm | 9 | plainly one person's tour de force |
| 3 | 10-second comprehension | 9 | the pitch lands immediately |
| 4 | Time to first success | 9 | commands and tour keys verified |
| 5 | Depth | 9 | Colour and sqrt skip Cost; Sampler puts Cost before its diagram |
| 6 | Diagrams | 8 | time-travel state labels clipped; timeline axes invisible in light mode; tiny Gantt |
| 7 | Visual consistency | 8 | mindmap and shields colours drift a little |
| 8 | Accuracy | 8 | "up to 2×" is really 2.2×; "five numbers" for P²; "cannot hit the wrong process" overclaims; one mis-pointed link; "names the top process" is only for CPU events; COLORTERM precedence |
| 9 | Navigation | 9 | Architecture and format subsections missing from Contents |
| 10 | Light/dark | 8 | timeline lines invisible on white; pale sankey |
| 11 | Accessibility | 8 | the failing lint job is drawn green; "every image has alt text" with decorative `alt=""` |
| 12 | No repetition | 7 | history timeline vs table, pie vs table, three install blocks, "real output" ×4, 4 B ×3, 96 ms ×2 |
| | **Mean** | **8.33** | |

### Changes made after round 6

Accuracy:

* "differ by up to 2.2×".
* P²'s Why says "a fixed state per metric".
* The signals dive is renamed "Signals that guard against PID reuse" (all links updated). It gained a
  Limit line: start times have one-second resolution, and the check and the kill are two system calls
  apart.
* The intro and mindmap say that only CPU events name a process.
* The Apple Terminal rule applies "unless `COLORTERM` says truecolor" (`theme.rs:338-348`).
* The Rendering Cost links to Performance.
* "Every informative image has alt text; decorative icons and dividers have an empty one."

Diagrams:

* The time-travel state labels are shortened, so none is clipped.
* Timeline axis, connector and arrow lines take the shared line colour through themeCSS.
* The Gantt uses 15 px text and 26 px bars.
* Sankey links are back to opacity .5.
* The CI flowchart draws `lint` with the `bad` class, and its acc text says so.

Depth: Colour and sqrt gained Cost lines (checked: the 256-colour pass compares two candidates;
`math::sqrt` runs from `std_dev`, once per detector per sample). The Sampler's Cost moved after its
diagram.

First screen: the order is banner, badges, pitch, demo, stat cards, NOTE.

Usage: step 6 shows a real `--inspect` excerpt from the synthetic hour.

Repetition:

* macOS and Linux share one install block. The MSVC note is only under Windows.
* "Real output" is stated only in the top NOTE. The Rendering Why now gives the drawing reason.
* The FAQ size answer and the sampler Why no longer repeat the 4 B and 96 ms figures.
* The history timeline keeps one line per period; the commit table holds the details.
* The codebase table shows code lines only; the pie gives the split by kind.

The 13 Lineage footnotes became an in-page reference list with named anchors, so nothing renders
after the footer.

## Round 7

Reviewer G, a fresh agent, checked 22 claims and found them all matching:

* channels and their capacities;
* detector configurations;
* fuzzy constants and the DP;
* CLI defaults and ranges;
* the key map;
* layout thresholds;
* the synthetic epoch and storm timing;
* the `Row` layout;
* the hexdump, re-generated;
* the `--inspect` excerpt, re-run;
* EWMA values;
* the diagram and acc counts;
* line counts.

No hard-rule violations.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 9 | banner, restrained badges, pitch and the real demo all above the fold |
| 2 | Overwhelm | 9 | plainly one person's serious systems work |
| 3 | 10-second comprehension | 9 | hard to improve |
| 4 | Time to first success | 9 | measured build time, checklist, three OSes |
| 5 | Depth | 9 | history composition and `--inspect` have no dive |
| 6 | Diagrams | 8 | tall TB flows; class and ER scaled down; P², sqrt and equivalence restate their prose |
| 7 | Visual consistency | 8 | sankey on Mermaid's default palette; shields colours separate |
| 8 | Accuracy | 9 | "constant memory" vs the limitation; the Mac recording is not in the repo; two files missing from the tree; `Row` fields; "below 120 × 34" |
| 9 | Navigation | 9 | no way back to the deep-dive grid; Architecture subsections missing from Contents |
| 10 | Light/dark | 8 | heavy on white; faint sankey labels |
| 11 | Accessibility | 8 | sankey labels about 2–2.5:1, which the contrast note did not cover; one 120-word cell |
| 12 | No repetition | 7 | 2-slot channel ×3; quantise ×3; Apple Terminal ×2; refused signals; "([measured])" ×7; meta sentences |
| | **Mean** | **8.5** | |

### Changes made after round 7

Sankey: grey bands at opacity .15, slate nodes and bold 19 px labels. Computed contrast is 3.67:1 on
white and 3.72:1 on #0d1117, which meets AA for large text, and the accessibility table now says so.

Diagrams:

* The P² and sqrt flows were removed, because they repeated the formula prose; 32 diagrams remain.
* The packet hides its in-cell byte numbers, which collided at 103/104. The hexdump below it carries
  the offsets.
* The Gantt has a fainter grid and 14 px axis ticks.

Accuracy:

* Under the `--inspect` excerpt: "Constant memory is the statistics: the file itself is read whole".
* The macOS recording is stated as not distributed, because it lists a private machine's processes.
* The tree gained the two `lib.rs` files (31 and 19 lines).
* `Row` lists all its fields.
* Compact layout: "narrower than 120 columns or shorter than 34 rows".
* The Real Mac size cell gives its four numbers.

Navigation:

* Each of the 15 deep dives ends with "↑ Deep dives · ↑ Top".
* Contents lists the Architecture, format and quality subsections.

Accessibility: the "This page" row is split into Images, Diagrams and Contrast.

Repetition:

* The seven "([measured])" links became one sentence in the Deep dives intro.
* The Sampler Cost no longer repeats the channel size, and LiveSource no longer repeats the
  quantisation point.
* The install note links to Environment instead of restating the Apple Terminal rule.
* The signals FAQ entry was removed.
* The meta lead sentences were rewritten as content: the seven verbs, the test-layer shape, and
  "Mean steady-state frames".

## Round 8

Reviewer H, a fresh agent, checked about 30 claims; all but two matched the source. They also
regenerated `two.omni` and the `--inspect` output, which matched byte for byte.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 9 | banner, restrained badges, pitch with an audience, real demo; stat cards just below the fold |
| 2 | Overwhelm | 9 | 15 dives, byte-level spec, independent decoder, fuzzing, state-machine bug story, CI timing |
| 3 | 10-second comprehension | 9 | tagline, demo and the mind-map table land fast |
| 4 | Time to first success | 9 | three commands, verified in facts §12a |
| 5 | Depth | 9 | why → principle → cost → tests → source throughout; Braille and sampler thinner |
| 6 | Diagrams | 8 | clipped sequence note; tangled mind map; unreadable packet cells; faint sankey; tiny class text |
| 7 | Visual consistency | 9 | one palette and class set; gantt and packet drift slightly |
| 8 | Accuracy | 8 | "select an event" is impossible; the banner's 120-sample window does not show the first storm |
| 9 | Navigation | 9 | several H3s missing from Contents |
| 10 | Light/dark | 9 | faint sankey links in dark mode |
| 11 | Accessibility | 8 | tiny rendered text in some diagrams |
| 12 | No repetition | 8 | `MAX_BATCH` ×4, Mac recording ×3, 2-slot channel ×3, replay clamp ×2 |
| | **Mean** | **8.67** | |

### Changes made after round 8

Accuracy:

* "Explains / Try it" is now "watch the CPU events in the journal".
* The anomaly-detection callout no longer points at the banner, and the banner alt text says "an
  anomaly marker" (the window shows sample 181 only; `series.json` marks are [106, 181]).
* The `COLORTERM` and Apple Terminal rows say which rule wins.
* The test pyramid names the state machine as the 18th property test, which reconciles it with the
  badge.

Diagrams:

* The threads flow draws the three channels as their own nodes, with capacities, instead of edge
  labels.
* The life-of-a-sample sequence has short note lines, a `Recorder` participant, and no bound restated
  from the text.
* The Model class diagram runs LR at a readable size.
* The packet merges each length byte into its string and drops the cell numbers; every label fits.
* The mind map has two leaves per branch, and its alt text is regenerated from the same tree.
* Sankey bands are at opacity .25; label contrast is 3.2:1 or better on both backgrounds.
* The Gantt's failed job is "lint ✗", so the bar no longer covers its label.
* `<b>` was removed from Mermaid labels.

Navigation: Contents gained snapshot, damage, environment, equivalence, regenerating images and
references.

Repetition: `MAX_BATCH` is stated once in prose, once in the event-loop diagram. The size note no
longer restates that the Mac recording is not distributed, and the replay clamp lives only in Usage.

## Round 9

Reviewer I, a fresh agent, checked about 25 claims against the source, re-ran `synth` and
`--inspect` (byte-identical), and recomputed the header offsets and the EWMA half-lives by hand. They
found no numeric mismatch and no hard-rule violation.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 9 | banner with real-data chart, badges, pitch, top of the demo |
| 2 | Overwhelm | 10 | three crates, 15 dives, own decoder, fuzzing, state machine, byte budgets |
| 3 | 10-second comprehension | 9 | what, who and why in lines 21–27 |
| 4 | Time to first success | 9 | verified through a pty; Linux C linker not mentioned |
| 5 | Depth | 9 | P² explained by formula only |
| 6 | Diagrams | 8 | threads layout, participant wrapping, pipeline label collision, clipped ER labels |
| 7 | Visual consistency | 9 | failure red reused for neutral things |
| 8 | Accuracy | 9 | "every image is real output" overclaims |
| 9 | Navigation | 9 | deep-dive links in `<sub>`; keys not under Start |
| 10 | Light/dark | 9 | mind-map root vanishes on dark |
| 11 | Accessibility | 9 | the h1's accessible name is a paragraph |
| 12 | No repetition | 8 | binary size ×3, clone ×2, Notices/Explains rows, pointer-only Cost lines |
| | **Mean** | **8.92** | |

### Changes made after round 9

Diagrams:

* Threads: the producer threads sit on top, the three channels in the middle rank, and the main
  thread below them; the control channel is dashed.
* Sequence: actor width 150, so no participant wraps, and `signal` is used as the alias.
* Rendering pipeline: the empty join node became an explicit "post-pass" node and a "finished
  Buffer" node.
* ER relationship labels are pinned at 12 px white, so they fit their boxes in both themes.
* Colour semantics: the mind map's Explains branch and the timeline's fifth colour are amber
  (#854D0E, 6.85:1 with white) instead of failure red. The fuzz tier uses the neutral slate class.
* The mind-map root is slate (#4B5580).

Accuracy: the NOTE says the demo and screenshots are real output; the generated assets are covered
under Regenerating the images. The sqrt property test is called "exact", not "bit for bit". The
`--inspect` excerpt ends with the real "… and 89 more" line.

Time to first success: Quick start names `git` and, on Linux, a C linker (`build-essential`).

Accessibility: the banner alt is the one-line tagline, so the h1 reads as a heading.

Navigation: Keys are listed under Start; the deep-dive links are full size.

Repetition:

* The prose line on the binary size was removed; the stat card and the profile table remain.
* The local-clone install block starts from the Quick start clone.
* Explains points at the chart-marker code.
* The Sampler and Rendering Cost lines state their cost instead of pointing at Performance.

## Round 10

Reviewer J, a fresh agent, checked more than 30 claims. They re-ran `synth two.omni 2 42` and the
hour plus `--inspect` (both identical), recomputed the `wsr` match positions and the EWMA half-lives,
and measured `demo.webp` (63 frames, 32.8 s, 3.06 MB). Two mismatches: the tour and the demo caption.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 9 | demo starts just below a laptop fold |
| 2 | Overwhelm | 10 | — |
| 3 | 10-second comprehension | 9 | the radial mind map is slower than its table |
| 4 | Time to first success | 8 | **the tour gets stuck**: after typing `rust` in search, `T`, `?` and `q` are appended to the query |
| 5 | Depth | 9 | P² has no visual |
| 6 | Diagrams | 9 | the event loop is tall; ambiguous "no" labels |
| 7 | Visual consistency | 9 | navy composites next to light cards, largely forced |
| 8 | Accuracy | 8 | the demo caption omitted Enter and Esc (`capture/src/main.rs:161–175`) |
| 9 | Navigation | 9 | Keys listed twice in Contents |
| 10 | Light/dark | 9 | gantt outside labels and sequence text faint on dark |
| 11 | Accessibility | 9 | the autoplaying webp has no pause control and the Motion row does not say so |
| 12 | No repetition | 8 | panel list ×2, lossless ×3, whole-file read ×3, Apple Terminal ×2 |
| | **Mean** | **8.83** | |

### Changes made after round 10

Tour and caption (a real failure of the README, not of omni):

* The tour now says that <kbd>Enter</kbd> keeps the filter and leaves the search box, and that
  <kbd>Esc</kbd> then clears it.
* The caption gives the capture's real key sequence: `/ rust → Enter → End → Esc → T ×4 → t`.

Depth: a new xychart (with fallback) shows P²'s lag after a sudden jump. The data comes from the
real `P2Quantile::new(0.95)` fed the demo CPU series, run in a scratch crate outside the repository:

* the exact (nearest-rank) p95 reaches 92 % within three samples;
* the estimate takes ten;
* afterwards it stays within 0.81 points of the exact value (mean error 0.16) over 200 samples.

This makes 33 diagrams, 27 with accTitle.

Diagrams and state:

* The event-loop flow has one "anything else" Effect edge and explicit labels ("queue empty",
  "nothing changed").
* The time-cursor state and its accDescr list every pause trigger (space ← H Home click wheel),
  checked against `step_cursor` and `hit_test`.

Reference: the clippy command carries "fails today: see the CI warning"; the no_std build has
`--locked`, as in CI.

Accessibility: the Motion row says the demo animation cannot be paused on GitHub and points to the
stills.

Navigation: Keys appear once in Contents.

Repetition: the Why list no longer repeats the panel list or the word "lossless". The install note
links to Environment without restating the rule, and the `--inspect` note points at Known limitations
without restating it.

## Round 11

Reviewer K, a fresh agent, checked more than 25 claims, including every key handler behind the Quick
start tour; the tour works as written. They re-ran the P² lag figures independently from
`SyntheticSource(42)`, and max error 0.81 and mean error 0.16 matched exactly. No factual mismatch.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 9 | every image is synthetic |
| 2 | Overwhelm | 9 | no real-machine screenshot |
| 3 | 10-second comprehension | 9 | a sentence repeating the seven verbs |
| 4 | Time to first success | 9 | Quick start lacked `--locked` |
| 5 | Depth | 9 | `hit_test` and the input thread are not explained |
| 6 | Diagrams | 8 | sampler composite labels straddle its border; threads edges cross cluster titles |
| 7 | Visual consistency | 9 | the stat cards' warm cream against the cool slate elsewhere |
| 8 | Accuracy | 9 | Confirm and wheel edges simplified |
| 9 | Navigation | 9 | Keys under Start, Reference under Understand |
| 10 | Light/dark | 9 | heavy state composites on white |
| 11 | Accessibility | 8 | stat-card captions about 10 px; the "length, not colour" claim is half true for the benchmark chart |
| 12 | No repetition | 8 | `deep` profile instead of Miri ×3; "synthetic never signalled" ×2; live-only restated |
| | **Mean** | **8.75** | |

### Changes made after round 11

Diagrams:

* The sampler state diagram is flat, with no composite, and uses one-word labels. The re-pacing,
  `RecorderFailed` and `Shutdown` details moved into the Principle paragraph.
* The threads diagram has no subgraph boxes; each node names its thread, and colour groups them.

Stat cards: redrawn at 880 px, GitHub's column width, in two columns, so no text is scaled down.
The captions render at 15 px, and the light variant uses a cool neutral (#F7F8FB / #CDD1DE).

Accuracy:

* The Confirm exit lists y Y Enter K and Esc n N q (`app/mod.rs:449–451`).
* The wheel pause is "wheel back" (`ui/mod.rs:75`).
* The accessibility row says two-run charts have a table with both numbers, instead of claiming
  that length alone carries them.

Verifiability: Regenerating the images now states how each chart's numbers are computed (EWMA
weights, OKLab mixes, `series`, P² against nearest-rank, Criterion medians) and that samples count
from 0. The P² chart was relabelled to samples 25–49 to match.

Repetition:

* The Miri sentence appears once; the design-decision row links to the state machine.
* The signal sequence dropped its "only in live mode" note.
* The Tests line dropped the synthetic-machine restatement.
* The At-a-glance lead is no longer the verb list.
* The Explains row says how to try it distinctly.

Also:

* Quick start uses `--locked`.
* The packet lead points at `docs/omni-format.md` as a byte-by-byte walk-through, ending the
  circular "full table" pointer.

Not done:

* A real-machine screenshot, because it would publish a private machine's process list.
* Packet cell labels: the cells are 2 bytes wide, and the lead sentence decodes `1·95` and `12·7`.

## Round 12

Reviewer L, a fresh agent, checked about 30 claims:

* every Quick start step against the key handlers;
* the demo caption's 63-frame key sequence and `demo.webp`'s size;
* the detector, fuzzy and storm constants;
* a byte-for-byte re-run of `--inspect`;
* the packet ranges and LEB128 values;
* the diagram, accTitle and test counts;
* the 20 GitHub URLs.

They found one false statement, which round 11 had introduced.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 9 | stat cards about 1.2 screens tall |
| 2 | Overwhelm | 10 | — |
| 3 | 10-second comprehension | 9 | no labelled still of the panels |
| 4 | Time to first success | 9 | Quick start names the Linux linker but not the Windows MSVC tools |
| 5 | Depth | 9 | Cost lines approximate measured values |
| 6 | Diagrams | 9 | small packet labels; tall ER; thin OKLab line |
| 7 | Visual consistency | 9 | grey sankey; saturated mind map |
| 8 | Accuracy | 9 | "every two-run chart has a table beside it" was false for the benchmark chart |
| 9 | Navigation | 9 | Contents starts 1.5 screens down |
| 10 | Light/dark | 9 | light sankey labels weakest |
| 11 | Accessibility | 8 | faster vs slower run told apart only by purple vs blue, close hues |
| 12 | No repetition | 8 | `NO_COLOR` ×3; whole-file read ×3; Mac note; the limitations table and Roadmap repeat each other |
| | **Mean** | **8.92** | |

### Changes made after round 12

Accuracy and accessibility:

* The benchmark table now lists all nine stream, Braille and fuzzy items with both runs and per-item
  ranges, so the accessibility row's claim is true.
* The second chart colour is #E07A06 orange against #2563EB blue. That pair differs in hue and in
  luminance (0.30 against 0.15), and each has at least 3:1 on both backgrounds.
* xychart lines are 4 px.

Repetition: the limitations table and the Roadmap are one table, with a "Planned fix (not
implemented)" column. It gains the Truncated/Corrupt row, which also repairs the broken "see Known
limitations" reference, and states `NO_COLOR` and the whole-file read once each. The Mac note keeps
only its new sentence.

First screen: the stat cards are 104 px tall, with value, two-line label and source side by side,
about half their previous height.

Prose:

* The "Shutdown is drawn below" seam and the "warm-up doing its job" filler are removed.
* The state-machine sentence is reworded.
* The tree example is labelled illustrative and uses `zsh` as its root.

Quick start names the MSVC build tools; the Braille Cost line quotes the measured 15.7–34.4 ns per
cell.

## Round 13

Reviewer M, a fresh agent, checked about 25 claims:

* every tour step against the handlers;
* the channel bounds;
* the detector table;
* the fuzzy constants and bonus order;
* the storm timing and the epoch (1767603600000);
* the replay clamp;
* the Windows signal fallback;
* the CLI ranges;
* `ColorDepth::detect`;
* the lint site;
* `Row`;
* the demo frames;
* the diagram counts;
* the error strings and test names;
* the replay assertions;
* the EWMA values.

Two diagrams simplified the code's control flow.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 9 | stat cards and NOTE push Contents down a screen |
| 2 | Overwhelm | 10 | — |
| 3 | 10-second comprehension | 9 | the mind map is slower than its table |
| 4 | Time to first success | 9 | no layout size before the tour |
| 5 | Depth | 9 | two control-flow simplifications |
| 6 | Diagrams | 8 | the parallel-region time-travel state diagram is illegible; the sampler diagram contradicts its prose |
| 7 | Visual consistency | 9 | slate fuzz tier |
| 8 | Accuracy | 8 | `Shutdown` drawn only from Waiting (`sampler.rs` returns from warm-up, send and the Finished idle) |
| 9 | Navigation | 9 | the design-decision link landed at the section top |
| 10 | Light/dark | 9 | grey-on-grey sankey in dark |
| 11 | Accessibility | 9 | the time-travel diagram's label-to-edge mapping |
| 12 | No repetition | 8 | "unsafe is forbidden" about ×6; the failing lint ×5 |
| | **Mean** | **8.83** | |

### Changes made after round 13

Diagrams and accuracy:

* The sampler state diagram adds `Shutdown` from WarmingUp, Sending, Waiting and Finished, and the
  "recorder dropped" path from Recording, matching `sampler.rs:122–210`.
* The event-loop decision is "redraw? any non-tick message, a resize, or a tick with a footer
  message", which is `runtime.rs:85,96,102`.
* The parallel-region state diagram became two small LR state diagrams, input modes and time
  cursor, each with its own accTitle. That makes 34 diagrams, 28 with accTitle. The confirm keys
  and the step keys moved into the sentences above them.

Repetition:

* The `forbid(unsafe_code)` mention in the crate list and in the lint line are gone, and the
  design-decision row links to the state machine and CI instead of restating them.
* The "fails today" comment on the clippy command is gone.

Navigation: a named anchor on "The reducer under random abuse".

Prose:

* The tree-guide sentence says two columns, a bar and a space or two spaces (`procs.rs:352`).
* The FAQ says the footer reads "permission denied" (`app/mod.rs:355`).
* The proptest seed "is then committed".
* Quick start names the 120 × 34 full layout and the 60 × 16 minimum before the tour.

Colour:

* The sankey bands are #5B6CC9 at .25 opacity; MID labels keep 3.17:1 on white and 3.32:1 on dark.
* The fuzz tier uses the teal class.

Note for the user: the fallback SVGs `feature-map`, `p2-lag` and `test-pyramid` (light and dark) are
new, untracked files that the README links. Commit them together with the README.

## Round 14

Reviewer N, a fresh agent, checked about 30 claims, including all 30 named test functions, the tour
against the handlers, `Row`'s size, the EWMA values and commits per day (33/5/2/20/8). One real
mismatch: a contrast claim that round 12's new chart colour had broken for one pie slice.

| # | Criterion | Score | Reviewer's reason (abridged) |
|---|---|---:|---|
| 1 | First-screen impact | 9 | the banner's chart restates the demo |
| 2 | Overwhelm | 10 | — |
| 3 | 10-second comprehension | 9 | Contents sits between the pitch and At a glance |
| 4 | Time to first success | 9 | one tour command lacked `--locked` |
| 5 | Depth | 9 | `--inspect` and quantisation have paragraphs, not dives |
| 6 | Diagrams | 9 | the input-modes state diagram's paired edges float their labels |
| 7 | Visual consistency | 9 | timeline period hues reuse crate hues |
| 8 | Accuracy | 8 | "white on fills of 5.0:1 or better" false for the pie's #E07A06 slice (3.02:1) |
| 9 | Navigation | 9 | deep-dive icons linked to the raw SVG, not the section |
| 10 | Light/dark | 9 | nothing actionable under the 4.32:1 ceiling |
| 11 | Accessibility | 8 | the same 3.0:1 pie label; two neighbouring orange slices |
| 12 | No repetition | 8 | each property test described in its dive and again in the oracle table |
| | **Mean** | **8.83** | |

### Changes made after round 14

Accuracy and accessibility: the pie has its own palette (#2563EB, #7C3AED, #C2410C, #15803D,
#0E7490), every slice 5.0:1 or better with white and no two neighbours alike. The xychart palette
keeps the orange, which carries no text.

Diagrams:

* Input modes and the time cursor are LR flowcharts. Each pair of modes has one two-way edge with
  an "opens · closes" label, so no label floats.
* The time cursor notes that stepping past the newest sample does not resume live once the source
  has finished (`app/mod.rs:268`).
* That makes 34 diagrams: flowchart 12, state 1.

Navigation: all 16 deep-dive icons are wrapped in the same link as their title.

Repetition:

* The oracle column of the property-test table links to the dive that explains each oracle,
  instead of restating it.
* The 120 × 34 / 60 × 16 thresholds are gone from Quick start, which links to the compact layout.
* The events-channel callout keeps only its consequence.
* The demo hour's 1.2 MiB is stated once.

Also: the `--inspect` lead-in says ⋮ marks nine event lines left out; the tour's last command uses
`--locked`.

## Where this stands

| Round | Reviewer | Mean | Lowest |
|---|---|---:|---:|
| 1 | A | 7.10 | |
| 2 | B | 7.58 | |
| 3 | C | 7.83 | |
| 4 | D | 7.92 | |
| 5 | E | 8.25 | |
| 6 | F | 8.33 | |
| 7 | G | 8.50 | 7 |
| 8 | H | 8.67 | 8 |
| 9 | I | 8.92 | 8 |
| 10 | J | 8.83 | 8 |
| 11 | K | 8.75 | 8 |
| 12 | L | 8.92 | 8 |
| 13 | M | 8.83 | 8 |
| 14 | N | 8.83 | 8 |

The target, every criterion ≥ 9 and a mean ≥ 9.5, was **not reached**. Each fresh reviewer has
found new, real defects, all of them fixed after their round, but the scores have held at 8.75–8.92
for the last six rounds. The criteria still drawing 8s differ from round to round: diagrams,
accuracy, accessibility and repetition. Round 14's fixes have not been scored by a fresh reviewer.
