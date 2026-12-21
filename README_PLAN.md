# README plan

This is the design brief for `README.md`. Facts it relies on are in [README_FACTS.md](README_FACTS.md);
problems found in the previous README are in [README_AUDIT.md](README_AUDIT.md); the critique rounds
are in [README_REVIEW.md](README_REVIEW.md).

## 1. Readers and their journeys

| Reader | Arrives wanting | Must leave with | Path through the page |
|---|---|---|---|
| **Visitor** (recruiter, curious engineer) | "What is this, and is it good?" in one screen | One sentence they can repeat; the feeling that the depth is real | Banner → tagline → stat wall → demo → gallery → mindmap |
| **User** | omni running in five minutes | A working binary, the demo, a recording, a replay | Quick start → Installation (`<details>` per OS) → Usage (easy → advanced) → Keyboard reference |
| **Engineer** | How it works, and whether to believe it | Every subsystem from motivation to test | Architecture → Deep dives → Data model and `.omni` format → Performance → Quality → Design decisions → Lineage |

Rules that follow from this:

- The first screen answers *what*, *for whom* and *why it is impressive* within three sentences.
- Every deep dive has the same six beats: **motivation → principle (with the formula the code
  implements) → structure (a diagram) → cost → how it is tested → where the source is**.
- Long reference material (the full byte specification, the full flag table, derivations) is folded
  into `<details>` so the narrative stays scannable.
- Each H2 section opens with a one-sentence lead and ends with a "↑ Back to top" link.

## 2. First screen

1. `<picture>` banner, dark and light variants, 1280 × 400, animated with CSS inside the SVG and
   complete as a still frame. Every glyph is a shape: the wordmark and every label are JetBrains
   Mono (SIL OFL 1.1) outlines converted to SVG paths by the generator with fontTools, so no font is
   needed or embedded. *(Revised during the build: an earlier draft of this plan used a hand-made
   5 × 7 dot-matrix alphabet, which read poorly at small sizes.)* The illustration is the product itself: a Braille
   area chart with an anomaly marker, a per-core heat strip and a sweeping time-travel cursor.
2. Tagline (one line) and subtitle (one line).
3. Three rows of badges: *build and quality* (live CI badge, tests, fuzz targets, unsafe forbidden),
   *platform* (Rust edition, MSRV, `no_std` core, OSes), *meta* (licence, lines of Rust,
   dependencies). Every value is in README_FACTS.md.
4. A stat wall of eight measured numbers, as a designed SVG card in two variants.
5. Quick links to the nine most visited sections.

## 3. Visual identity

The project already has a palette: the terminal themes in
[`crates/omni-tui/src/ui/theme.rs`](crates/omni-tui/src/ui/theme.rs). The README borrows them
rather than inventing one.

| Role | Dark (theme `nebula`) | Light (theme `paper`) | Used for |
|---|---|---|---|
| Background | `#0B0D17` | `#F6F4EF` | banner, cards |
| Surface | `#0F121F` | `#FBFAF7` | card tiles, diagram clusters |
| Raised surface | `#141829` | `#F0EDE6` | diagram nodes, edge labels |
| Border | `#2A304A` | `#CFC9BC` | tiles, dividers |
| Text | `#E4E9F5` | `#1F232B` | |
| Secondary text | `#939CB8` | `#5B616E` | captions |
| **Primary accent** | `#5EE7FF` (cyan) | `#2563EB` (blue) | CPU, links in art, headline numbers |
| **Secondary** | `#8B5CF6` (violet) | `#7C3AED` | memory, `omni-core` |
| Highlight | `#F97316` (orange) | `#C2410C` | network transmit, I/O |
| OK / warn / crit | `#4ADE80` / `#FBBF24` / `#FF4D6D` | `#15803D` / `#B45309` / `#DC2626` | severities |

Mermaid diagrams cannot switch palette with the reader's theme, so they use **dark tiles that read
on both backgrounds**: nodes filled with the nebula surfaces and light text, lines in `#8B93B0` (a
mid grey that clears 3:1 on both `#ffffff` and `#0d1117`), and edge labels on their own dark chip.
Every diagram of a given type starts with the same `%%{init}%%` line; node roles share one set of
`classDef`s:

| `classDef` | Fill / stroke | Meaning |
|---|---|---|
| `tui` | `#064E3B` / `#4ADE80` | `omni-tui`, success, outputs |
| `collect` | `#0E3A4A` / `#5EE7FF` | `omni-collect`, data paths |
| `core` | `#3B0F6B` / `#D8B4FE` | `omni-core`, algorithms |
| `io` | `#7C2D12` / `#F97316` | OS, files, the outside world |
| `bad` | `#4A0F1D` / `#FF4D6D` | failure, rejection |
| `ext` | `#141829` / `#4A526E`, dashed | third-party crates |

## 4. Section symbol system

- Every H2 begins with **◆** and a title that tells the story on its own.
- Deep-dive H3s begin with an icon from `docs/media/icons/` (same 24-px grid, 1.75-px stroke, rounded
  tile), so the deep dives read as a set.
- Other H3s have no symbol.
- GitHub Alerts carry asides: `[!NOTE]` for context, `[!TIP]` for shortcuts, `[!IMPORTANT]` for
  invariants the code relies on, `[!WARNING]` for sharp edges, `[!CAUTION]` for destructive keys.

## 5. Contents and what each section carries

| § | Section | Diagrams | Other devices |
|---|---|---|---|
| 0 | Hero | | banner, badges, stat cards |
| 1 | Demo | | animated WebP from real frames |
| 2 | Contents | | 3-column table |
| 3 | At a glance | mindmap | one-line feature table |
| 4 | Why omni | | three principles, five differentiators |
| 5 | Quick start | | copy-paste block, task list "five-minute tour" |
| 6 | Installation | | `<details>` per platform |
| 7 | Usage | | eight worked examples |
| 8 | Gallery | | 2-column screenshot table, captions |
| 9 | Architecture | flowchart (crates), flowchart (threads and channels), sequence (life of a sample), class (sources), class (model composition) | |
| 10 | Deep dives (14) | flowchart (event loop), state (sampler), state (input modes ∥ time cursor), flowchart (ring), xychart (EWMA weights), flowchart (P²), flowchart (spike detector), timeline (anomalies), block-beta (fuzzy scoring), block-beta (Braille bits), xychart (OKLab vs sRGB lightness), flowchart (render pipeline), sequence (PID-safe signalling), xychart (demo CPU), flowchart (sqrt) | formulas for every algorithm |
| 11 | Data model and `.omni` format | ER (snapshot), packet-beta (file header), block-beta (frame payload), flowchart (process record), flowchart (decoder tail), sankey (bytes) | full byte specification in `<details>`; byte-by-byte walk-through in `docs/omni-format.md`; an independent decoder (`docs/media/tools/omni_decode.py`) |
| 12 | Reference | | CLI table, environment variables, `<kbd>` key map, mouse |
| 13 | Performance | xychart (benchmarks) | benchmark table with environment |
| 14 | Quality | quadrant (test kinds), pie (tests), flowchart (CI), gantt (a real CI run), requirement (decisions ↔ tests), flowchart (replay equivalence) | property and fuzz tables |
| 15 | Accessibility | | |
| 16 | Design decisions | | decision → guard table |
| 17 | Lineage | | footnotes |
| 18 | Codebase | pie (lines by crate) | annotated tree, line table |
| 19 | Development | | commands, screenshot regeneration |
| 20 | History | timeline (git) | |
| 21 | Known limitations | | |
| 22 | FAQ and troubleshooting | | `<details>` |
| 23 | Glossary | | |
| 24 | The Mk series | | three cards |
| 25 | License and credits | | |

In total, after the review rounds: 34 Mermaid blocks of 13 types (flowchart 12, xychart 5, block 4,
sequence 2, class 2, state 1, timeline 2, and one each of mindmap, ER, packet, sankey, Gantt and pie).
The planned size xychart became a table. The quadrant chart and the requirement diagram were
dropped: their tables said the same thing faster. The P² and sqrt flows were dropped because they
repeated the formula prose (README_REVIEW.md, rounds 2–7).

Diagram types deliberately left out, and why:

- `journey` would need satisfaction scores, which would be invented.
- `gitGraph` would show one straight line: the history has no branches.
- `kanban` and `radar-beta`: no roadmap document or comparable scores exist to fill them.
- `architecture-beta`: the crate flowchart already shows the structure, and GitHub support is
  unverified.

## 6. Assets

All new assets go in `docs/media/`, next to the three screenshots already in `docs/`.

| Asset | File | How it is made |
|---|---|---|
| Banner | `docs/media/banner-{dark,light}.svg` | generator script, geometric glyphs |
| Stat cards | `docs/media/stats-{dark,light}.svg` | generator script, numbers from FACTS |
| Divider | `docs/media/divider-{dark,light}.svg` | generator script |
| Icons | `docs/media/icons/*.svg` | generator script, tile style (works on both backgrounds) |
| Screenshots | `docs/media/screens/*.svg` | `omni --demo --export-svg …` (every theme, tree, time travel, compact) and the capture tool for overlays the CLI cannot reach (search, help) |
| Demo | `docs/media/demo.webp` | capture tool renders real frames, Chrome rasterises them, Pillow assembles them |
| Social preview | `docs/media/social-preview.png` | 1280 × 640, rendered from SVG by Chrome |
| Diagram fallbacks | `docs/media/diagrams/*-{dark,light}.svg` | `mmdc` export of every beta-syntax diagram |

The generators and the capture tool live in `docs/media/tools/`, outside the Cargo workspace, so
anyone can regenerate every image.

## 7. The Mk series block

The block is identical in all three repositories apart from the "you are here" marker. It is a
three-column table; each cell holds the series number, the repository name as a link, the one-line
description quoted from that repository's own README, and the marker `◆ you are here` on the
current project. The heading is `◆ The Mk series`, and a lead sentence names the series. The series
elements (heading, table shape, wording, marker) are shared; the palette and everything else stay
per project.
