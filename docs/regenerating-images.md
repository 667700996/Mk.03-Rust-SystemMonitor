# Regenerating the images

This page says how each image in the [README](../README.md) is made. The screenshots, the diagram fallbacks and the chart data have their commands below; the
artwork and the demo are drawn by the scripts named further down, whose headers give their invocation. Run the commands from the
repository root unless a block changes directory.

The SVG screenshots need only omni:

```sh
cargo build --release --locked
O=./target/release/omni
S=docs/media/screens
for t in nebula aurora \
  ember paper; do
  $O --demo --frames 192 \
    --theme $t \
    --export-svg $S/theme-$t.svg
done
$O --demo --frames 192 --tree \
  --export-svg $S/tree.svg
$O --demo --frames 220 \
  --rewind 25 --theme aurora \
  --tree \
  --export-svg $S/time-travel.svg
$O --demo --frames 442 \
  --ahead 42 \
  --export-svg $S/forecast.svg
$O --demo --frames 502 \
  --rewind 60 \
  --export-svg $S/forecast-kept.svg
$O --demo --frames 192 \
  --size 100x30 \
  --export-svg $S/compact.svg
$O --demo --frames 407 \
  -l "cpu > 80 -> cpu < 50 within 25s" \
  -l "mem < 85" \
  -l "temp < 80 for 5s" \
  -l "rustc > 200 -> rustc < 10 within 40s" \
  --export-svg $S/laws.svg
$O --demo --overlook \
  --frames 2400 --size 164x50 \
  --export-svg $S/overlook.svg
$O picture $S/overlook-sea.svg \
  --demo --overlook \
  --theme ember --frames 2400 \
  --size 100x30 \
  -l "mem < 47" --sea 1
$O picture $S/overlook-ahead.svg \
  --demo --overlook \
  --frames 2442 --ahead 25 \
  --size 100x30
$O picture $S/beats.svg \
  --demo --beats --frames 1827
$O picture $S/beats-ahead.svg \
  --demo --beats \
  --theme ember --frames 1827 \
  --ahead 45 --size 100x30
$O picture $S/beats-ink.svg \
  --demo --beats --frames 1827 \
  --color none
```

The search, help and 256-colour shots, two views of the land, the demo frames, the byte measurements and the banner's data
come from the capture tool, which sits outside the workspace. Its `main` shot is byte-identical to the
nebula still the CLI exports (checked with `cmp` on 2026‑12‑22).

```sh
cd docs/media/tools/capture
cargo run -r -- shot \
  ../../screens/search.svg search
cargo run -r -- shot \
  ../../screens/help.svg \
  help nebula 120x36
cargo run -r -- shot \
  ../../screens/ansi256.svg ansi256
# the past as land, in rows of
# 75 and of 83 samples
cargo run -r -- shot \
  ../../screens/overlook-rhythm.svg \
  land ember 100x30
cargo run -r -- shot \
  ../../screens/overlook-aslant.svg \
  aslant ember 100x30
# 125 SVG frames + frames.txt
cargo run -r -- frames \
  /tmp/omni-frames
# the same tour for narrow screens
cargo run -r -- frames \
  /tmp/omni-frames-compact 100x32
# two recordings of one job, for
# versus.svg below
cargo run -r -- runs /tmp/omni-runs
# CPU history and detector marks
cargo run -r -- series \
  /tmp/series.json 240
# the P² chart's data and
# its error bound
cargo run -r -- p2lag 240
# the detector counts: the
# synth example's hour through
# omni's own event journal
# (hour.omni made in the root)
cargo run -r -- events \
  ../../../../hour.omni
```

The comparison still needs the two recordings made by `runs` (from the repository root again). The second is made
from another seed: its pauses are up to ten samples shorter, and every third sample of a build is there twice.

```sh
./target/release/omni \
  --replay /tmp/omni-runs/after.omni \
  --against /tmp/omni-runs/before.omni \
  --frames 340 --export-svg \
  docs/media/screens/versus.svg
```

The static fallbacks of the diagrams are mermaid-cli renders of the blocks in the README and the other documents here, on white and
on GitHub's dark background ([`diagrams.py`](media/tools/diagrams.py), Node.js 22.13 or newer):

```sh
python3 \
  docs/media/tools/diagrams.py
```

The banner, stat cards, divider and social preview are drawn by
[`gen_assets.py`](media/tools/gen_assets.py) (the social-preview PNG is its SVG rasterised by
headless Chrome at 1280 × 640). The colour dive's gradient strip is drawn by
[`gradient_strip.py`](media/tools/gradient_strip.py). Both use glyph outlines from JetBrains
Mono (OFL), so no font is needed to view them. Drawing them needs the JetBrains Mono 2.304 font files, which are not in the repository (`OMNI_FONT_DIR`). The data behind the charts is computed, not typed in:

- The EWMA weights are $`\alpha(1-\alpha)^k`$ with $`\alpha = 2/(N+1)`$, for spans $`N`$ = 45 and 8.
- The OKLab series mixes the gradient's two end colours in sRGB and in OKLab and converts each mix to
  $`L`$ with Ottosson's matrices.
- The demo-CPU chart is the `series` output.
- The P² chart is the `p2lag` output: the same CPU history fed one sample at a time to
  `omni_core::quantile::P2Quantile::new(0.95)` and compared with the nearest-rank p95 of the samples
  so far.
- The benchmark bars are the medians of the two Criterion runs.

Samples are counted from 0 throughout.

The demo is `demo.webp`: 93 frames of the synthetic workstation (`--demo`, seed 42), drawn by the
real model and view through the capture tool, 42&nbsp;seconds and 3.1&nbsp;MiB. Narrow screens get `demo-compact.webp`, the same tour in
the 100&nbsp;×&nbsp;32 compact layout (1.8&nbsp;MiB). The frames of both are rasterised by headless Chrome
([`raster.mjs`](media/tools/raster.mjs)) and assembled with Pillow
([`make_demo.py`](media/tools/make_demo.py)).
