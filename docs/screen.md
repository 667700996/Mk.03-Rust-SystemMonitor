# From the model to the screen

This page is the long version of five sections of the README: the loop that waits, updates and draws, and what it draws with. The loop, the panels and the colours are in `omni-tui`; the Braille canvas and the matcher are in `omni-core`.

- [The event loop](#the-event-loop)
- [Rendering and SVG export](#rendering-and-svg-export)
- [Braille charts](#braille-charts)
- [Colour: OKLab gradients and 256-colour fallback](#colour-oklab-gradients-and-256-colour-fallback)
- [Fuzzy search](#fuzzy-search)

## The event loop

<sub>In short: [README](../README.md#the-event-loop)</sub>

One wake-up of the loop, from the wait to the draw:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: One wake-up of the event loop
    accDescr: The loop waits in select on input, the sampler, termination signals and the tick. A signal ends the loop. Anything else it maps to a Msg for Model::update. An Effect may quit, change the interval through the control channel or send a signal. While another message is already waiting it keeps updating, at most 256 messages per draw, then draws once if any non-tick message arrived, the terminal was resized or a tick has a footer message to expire.
    wait{{"select! on input · sampler<br/>· signals · tick<br/>→ Msg (mouse via hit_test)"}} --> upd["Model::update"]
    upd -->|"Effect::Quit"| exit(["restore terminal, exit"]):::io
    wait -->|"SIGTERM, SIGHUP<br/>or SIGINT"| exit
    upd -->|"any other effect runs:<br/>SetInterval → control&nbsp;channel,<br/>Signal → signal::terminate"| more
    more{"another message<br/>waiting? ≤ 256"} -->|"yes, try_recv"| upd
    more -->|"queue empty,<br/>or 256 handled"| dirty{"redraw?"}
    dirty -->|"yes: a non-tick message,<br/>a resize or a tick<br/>with a footer message"| draw["draw once<br/>time it → Msg::Rendered"]:::tui
    dirty -->|"only plain ticks, or input<br/>that maps to no message"| wait
    draw --> wait
    class wait,upd tui
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
```

<sub>Blue is `omni-tui`: the wait, `Model::update` and the draw.</sub>

**Why.** A monitor must keep up with a fast replay (up to one sample per 10&nbsp;ms) or a flood of mouse
events, and react to a keystroke within one frame without ever spinning.

**Principle.** The main thread ([`runtime.rs`](../crates/omni-tui/src/runtime.rs)) blocks in a single
`crossbeam_channel::select!` over four receivers. When input or a sample
fires it drains everything already waiting (up to `MAX_BATCH` = 256 messages), applies each to the
reducer, executes the returned effects and then draws **once**. A tick that changes nothing does not
redraw: only a visible footer message makes the 500&nbsp;ms ticker dirty the frame.

**Structure.** Terminal state is RAII: [`TerminalGuard`](../crates/omni-tui/src/terminal.rs) enters raw mode, the
alternate screen and mouse capture, and restores all three on drop _and_ from a chained panic hook,
so a panic prints a readable message on a restored terminal. On macOS and Linux, SIGTERM, SIGHUP and SIGINT
arrive as messages ([`signals.rs`](../crates/omni-tui/src/signals.rs)): the loop returns, the terminal is restored, and only then does the signal end the process.

**Cost.** Between samples, the thread sleeps in `select!` except for the ticker's two wake-ups a
second; each sample wakes it for one reducer call and one full redraw. A batch of _k_ ≤ 256 messages costs _k_ reducer calls and one frame.

**Tests.** `a_full_batch_loses_no_message` queues more than two full batches and requires every message to arrive once and in order. `signals_become_messages_instead_of_killing_the_process` raises SIGTERM and SIGHUP. The
[state-machine test](../crates/omni-tui/tests/state_machine.rs) drives the same `Model::update`, hit map and
`view` the loop calls, one message per render.

**Limits.** The loop around the batch has no test of its own. The restored terminal after a signal was checked by hand, in a pseudo-terminal on macOS ([Known limits](../README.md#known-limits)).

## Rendering and SVG export

<sub>In short: [README](../README.md#rendering-and-svg-export)</sub>

The pipeline from the model to the three outputs:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: The rendering pipeline
    accDescr: The model goes through ui::view into a ratatui buffer of cells. ColorDepth passes 24-bit colour through, quantises to 256 colours or removes colour. The buffer then goes to the terminal (which receives only changed cells), to a TestBackend for tests and benchmarks or to the SVG exporter.
    model["&Model"] --> view["ui::view<br/>layout · widgets · theme"]
    view --> buf["ratatui Buffer<br/>cells of glyph + fg + bg"]
    buf --> depth{"ColorDepth?"}
    depth -->|"Ansi256"| post["post-pass<br/>every cell → one of 256"]
    depth -->|"TrueColor"| done["finished Buffer"]
    post --> done
    done --> term["terminal<br/>diffed, only changed cells"]:::io
    done --> test["TestBackend<br/>unit tests, benches"]:::ext
    done -->|"24-bit only"| svg["svg::to_svg<br/>runs merged into text spans<br/>block glyphs → exact rects"]:::io
    class model,view,post tui
    class buf,done ext
    classDef tui fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
    classDef ext fill:#2E3550,stroke:#8B93B0,color:#E6E9F2,stroke-width:1.5px,stroke-dasharray:5 4
```

<sub>Blue is `omni-tui` (the model, the view and the post-pass); a dashed grey outline is ratatui (its `Buffer`
and `TestBackend`); a cyan outline is output.</sub>

**Why.** The panels need things chart libraries do not draw: ratatui's own `Chart` and `Canvas` draw
Braille lines and its `Sparkline` block bars, but not a crest over a shaded body or a heatmap that never
averages away a pegged core. And the screenshots in the README should
come from the drawing code itself.

**Principle.** No chart widget comes from a library. ratatui's `Layout` splits the screen and its
`Block` frames each panel; everything inside a panel is drawn cell by cell into the `Buffer`
by omni's own code ([`widgets.rs`](../crates/omni-tui/src/ui/widgets.rs) and the `draw_*` functions in
[`ui/mod.rs`](../crates/omni-tui/src/ui/mod.rs)). The finished
buffer then goes to the terminal, a test buffer or the SVG exporter, as the pipeline diagram shows.

**Structure.** Three parts of that code shape what the screen shows:

- **Per-core heatmap.** Each core gets a labelled row while there are enough rows. With more
  cores than rows, it packs two cores into each character row with `▀` (independent foreground and
  background colours). With more cores than half-rows, neighbours merge by their _maximum_, so one
  pegged core is never averaged away.
- **Layouts that degrade in whole pieces.** The header drops whole fields (the CPU model goes first)
  rather than cut one mid-word. Below 60&nbsp;×&nbsp;16 a message asks for a larger terminal; in a terminal
  narrower than 120 columns or shorter than 34 rows, the compact layout keeps CPU, memory, network and
  processes. A panel drops its right-hand title rather than let it overlap the left one.
- **SVG export.** It places every run with an explicit `textLength` on an 8.4&nbsp;×&nbsp;18&nbsp;px cell grid and draws
  full, half and eighth blocks, and the `▖` quadrant, as `<rect>`s, so fills tile without seams at any zoom.

**Cost.** Hand-drawn panels to maintain instead of a library's charts: about 341 lines of widget code
([`widgets.rs`](../crates/omni-tui/src/ui/widgets.rs) without its tests, comments and blank lines) and about 920 lines of panel drawing and layout (`view` and the `draw_*` functions) in
[`ui/mod.rs`](../crates/omni-tui/src/ui/mod.rs) and the files beside it, one per kind of panel.

**Tests.** `exports_a_deterministic_svg` in [`tests/cli.rs`](../crates/omni-tui/tests/cli.rs) renders the
same SVG twice and compares bytes. Two tests in [`svg.rs`](../crates/omni-tui/src/ui/svg.rs) check escaping, `textLength` and the
rectangles of the full and eighth blocks. They do not check the half blocks or `▖`: an export that put `▀`, the heatmap's glyph for two packed cores,
in the lower half of its cell would still pass. Widget tests read cells back out of a `Buffer` and layout tests out of a `TestBackend`.

## Braille charts

<sub>In short: [README](../README.md#braille-charts)</sub>

A rising line across two cells, with the bit each dot adds:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#FFFFFF","titleColor":"#FFFFFF","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace","themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}"}}%%
block-beta
    columns 2
    block:c1:1
        columns 2
        a0(("0x01")) a1(("0x08"))
        a2(("0x02")) a3(("0x10"))
        a4(("0x04")) a5(("0x20"))
        a6(("0x40")) a7(("0x80"))
    end
    block:c2:1
        columns 2
        b0(("0x01")) b1(("0x08"))
        b2(("0x02")) b3(("0x10"))
        b4(("0x04")) b5(("0x20"))
        b6(("0x40")) b7(("0x80"))
    end
    classDef lit fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    classDef off fill:#252C4A,stroke:#5B6482,color:#FFFFFF
    class a6,a5,b2,b1 lit
    class a0,a1,a2,a3,a4,a7,b0,b3,b4,b5,b6,b7 off
```

<sub>Purple dots are lit. Their bits add up to 0x60 on the left and 0x0A on the right, so the two characters are U+2860 and U+280A, ⡠⠊.</sub>

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/braille-bits-dark.svg">
  <img src="media/diagrams/braille-bits-light.svg" alt="Two cells of 2 by 4 dots, bits 0x01, 0x02, 0x04, 0x40 down the left and 0x08, 0x10, 0x20, 0x80 down the right. A rising line lights 0x40 and 0x20 in the first cell, 0x02 and 0x08 in the second.">
</picture>

</details>

**Why.** Drawn with block characters, a chart gets one sample per cell across and can only fill bars
up from the bottom. Braille gives two samples per cell across and a drawn line along the crest.

**Principle.** [`BrailleCanvas`](../crates/omni-core/src/braille.rs) treats each cell as a 2&nbsp;×&nbsp;4 grid of
dots. Unicode encodes the dots as bits above U+2800, so a cell's character is
`U+2800 + (OR of its dot bits)`. The canvas rasterises lines with Bresenham's
algorithm[^bresenham] and fills areas column by column. omni's
[`area_chart`](../crates/omni-tui/src/ui/widgets.rs) shows 200 samples on a 100-column chart and combines a solid body, shaded bottom-up through a gradient,
with a Braille crest that has 4× the vertical resolution of the cell grid.

**Cost.** One pass over the cells: rasterising a canvas of lines and encoding its rows takes 15.7–34.4&nbsp;ns per cell on an
Apple M4 (two runs, [Performance](../README.md#-performance)).

**Tests.** A property test checks that every Bresenham line lights both endpoints and exactly
$`\max(\lvert dx\rvert, \lvert dy\rvert) + 1`$ dots; unit tests and the `BrailleCanvas` doctest check the dot-bit layout in the diagram, and one unit test checks
a full-height column.

## Colour: OKLab gradients and 256-colour fallback

<sub>In short: [README](../README.md#colour-oklab-gradients-and-256-colour-fallback)</sub>

Blue to yellow, mixed in sRGB (top) and in OKLab (bottom), drawn by [`gradient_strip.py`](media/tools/gradient_strip.py):

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/oklab-strip-dark.svg">
  <img src="media/diagrams/oklab-strip-light.svg" width="520" height="140" alt="Two gradient strips from pure blue to pure yellow. Mixed in sRGB, the middle is a flat grey. Mixed in OKLab, the middle is a light sky blue (#6CABC7) and the strip brightens evenly.">
</picture>
</p>

**Why.** Interpolating sRGB values makes the middle of a gradient dull: halfway from blue to yellow,
sRGB gives neutral grey.

**Principle.** Gradients are interpolated in OKLab[^oklab], a perceptual space in which lightness $`L`$
is a coordinate, so it changes linearly between stops. Each gradient is baked once into a 256-entry
lookup table.

The lightness $`L`$ along the gradient of the two strips, with the sRGB mix as bars and the OKLab mix as the line:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","xyChart":{"backgroundColor":"#FBFAF7","titleColor":"#1C2333","xAxisLabelColor":"#1C2333","xAxisTitleColor":"#1C2333","xAxisTickColor":"#8088A6","xAxisLineColor":"#8088A6","yAxisLabelColor":"#1C2333","yAxisTitleColor":"#1C2333","yAxisTickColor":"#8088A6","yAxisLineColor":"#8088A6","plotColorPalette":"#A9C1F7, #6D28D9"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":"[class^=line-plot] path{stroke-width:4px !important}.background{stroke:#D5D9E6 !important;rx:12px}@media (prefers-color-scheme:dark){.background{fill:#0F121F !important;stroke:#2E3550 !important}text{fill:#FFFFFF !important}.bar-plot-0 rect{fill:#3B4A7A !important;stroke:#3B4A7A !important}.line-plot-1 path{stroke:#5EE7FF !important}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
xychart-beta
    accTitle: Lightness of a blue-to-yellow gradient
    accDescr: Mixed in sRGB, lightness dips from 0.45 to 0.44 and reaches only 0.60 at the midpoint. Mixed in OKLab it rises in a straight line from 0.45 to 0.97, 0.71 at the midpoint.
    title "OKLab lightness (bars: sRGB mix, line: OKLab mix)"
    x-axis "position along the gradient" [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]
    y-axis "L" 0 --> 1.0
    bar [0.452, 0.436, 0.442, 0.475, 0.532, 0.600, 0.670, 0.743, 0.820, 0.896, 0.968]
    line [0.452, 0.504, 0.555, 0.607, 0.658, 0.710, 0.762, 0.813, 0.865, 0.916, 0.968]
```

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/oklab-lightness-dark.svg">
  <img src="media/diagrams/oklab-lightness-light.svg" alt="Bars and a line of OKLab lightness from blue to yellow: the sRGB mix (bars) first dips from 0.45 to 0.44 and reaches only 0.60 at the midpoint; the OKLab mix (line) rises linearly from 0.45 to 0.97, reaching 0.71 at the midpoint.">
</picture>

</details>

When the terminal cannot show 24-bit colour, a single post-pass ([`ColorDepth::apply`](../crates/omni-tui/src/ui/theme.rs))
maps every RGB value in the finished buffer to an entry of the xterm 256-colour palette. It compares two candidates, the
nearest colour of the 6&nbsp;×&nbsp;6&nbsp;×&nbsp;6 cube and a step of the 24-step grey ramp, under the redmean distance[^redmean], with $`\bar{r} = (r_1 + r_2)/2`$:

```math
\begin{aligned}
\Delta^2 = {} &\frac{(512 + \bar{r})\,\Delta R^2}{256} + 4\,\Delta G^2 \\
{}+{} &\frac{(767 - \bar{r})\,\Delta B^2}{256}
\end{aligned}
```

With `NO_COLOR` set, the same pass removes every colour instead and turns the header badge and the time cursor to reverse video. Only then do widgets draw differently: the heatmap uses shades from `·` to `█`, and a gauge leaves its empty part blank.

**Cost.** Looking up a gradient colour is one index into its 256-entry table. The 256-colour pass rounds each channel to
the nearest cube level, picks the grey step at or below the channel mean (the darkest, 8, for a lower mean) and compares only those two candidates: a few integer
operations per colour.

**Tests.** Sample colours (black, white, mid-grey, two theme colours and one arbitrary colour) round-trip through OKLab
exactly, which shows only that the two conversions undo each other. With the cube root removed from
both they still do: the blue–yellow midpoint turns neutral grey, and every test passes. `oklab_midpoint_is_not_muddy` requires the OKLab midpoint of blue and yellow from `Rgb::mix`
to be lighter than grey (127, 127, 127), a low threshold that the rounded sRGB midpoint (128, 128, 128)
also clears. Gradients hit their stops, and `a_gradient_is_even_to_the_eye` holds that OKLab's lightness rises evenly between them. Black, white, red, mid-grey, one colour inside the cube, both ends of the grey ramp and what lies beyond it map to the expected xterm entries. `without_colour_the_screen_still_tells_things_apart` draws every theme without colour and checks the badge, the cursor, the heatmap and a gauge.

## Fuzzy search

<sub>In short: [README](../README.md#fuzzy-search)</sub>

The query `wsr` matched against `WindowServer`, with the bonus each matched letter collects:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#FFFFFF","titleColor":"#FFFFFF","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace","themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}"}}%%
block-beta
    columns 12
    h0["W ✓"]:1 h1["i"]:1 h2["n"]:1 h3["d"]:1 h4["o"]:1 h5["w"]:1 h6["S ✓"]:1 h7["e"]:1 h8["r ✓"]:1 h9["v"]:1 h10["e"]:1 h11["r"]:1
    b0["0.9"]:1 b1[" "]:1 b2[" "]:1 b3[" "]:1 b4[" "]:1 b5[" "]:1 b6["0.7"]:1 b7[" "]:1 b8[" "]:1 b9[" "]:1 b10[" "]:1 b11[" "]:1
    classDef hit fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
    classDef bonus fill:#6D28D9,stroke:#8B5CF6,color:#FFFFFF
    class h0,h6,h8 hit
    class b0,b6 bonus
```

<sub>Here the hues are cell kinds, not crates. Blue cells are the matched letters (also marked ✓); purple cells under them are the bonuses they
collect.</sub>

<details>
<summary><b>Static image of this diagram</b></summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/diagrams/fuzzy-wsr-dark.svg">
  <img src="media/diagrams/fuzzy-wsr-light.svg" alt="The letters of WindowServer in a row, with W, S and the first r highlighted as the match for the needle wsr; W has a 0.9 start bonus and S a 0.7 capital bonus.">
</picture>

</details>

<sub>The doctest's example: `wsr` matches positions 0, 6 and 8. The start bonus (the string is treated as if it followed `/`) and the capital bonus on `S` make it outscore a scattered match in `browsertools`.</sub>

**Why.** Typing `gchrnd` should find `Google Chrome Helper (Renderer)`, and the best-looking match
should win, not the first one found.

**Principle.** [`FuzzyMatcher`](../crates/omni-core/src/fuzzy.rs) implements fzy's[^fzy] optimal
dynamic-programming match. For needle position $`i`$ and haystack position $`j`$, $`D_{ij}`$ is the best score of an
alignment that _ends with a match_ at $`j`$ (it is $`-\infty`$ where the two characters differ, ignoring
case), and $`M_{ij}`$ the best score so far:

```math
\begin{aligned}
D_{0j} &= j\,g_{\text{lead}} + B_j \\
D_{ij} &= \max\big(M_{i-1,j-1} + B_j, \\
&\qquad\quad D_{i-1,j-1} + 1.0\big) \quad (i > 0) \\
M_{ij} &= \max\left(D_{ij},\ M_{i,j-1} + g\right)
\end{aligned}
```

where $`g`$ is the trailing-gap penalty (−0.005) on the last needle row and the inner-gap penalty
(−0.01) elsewhere, and $`g_{\text{lead}} = -0.005`$. The bonus $`B_j`$ is 0 unless the matched character
is a letter or digit. Then it depends on the character before it:
0.9 after `/` or `\`; 0.6 after `.`; 0.8 after `-`, `_`, a space, `:` or any other non-alphanumeric; 0.7 on a lower-to-upper case change. A needle equal to the haystack, ignoring case, scores $`+\infty`$ (the needle drops whitespace, so never for a name with a space in it). Backtracking recovers the
matched positions for highlighting. A row whose name does not match can still match by PID
prefix, with a fixed score of 0.5.

**Cost.** A linear subsequence check first rejects names that cannot match; the rest cost O(n·m)
for an n-character needle and an m-character name; scoring 1,000 names
takes 59.0–86.8&nbsp;µs across the three benchmarked needles ([Performance](../README.md#-performance)). Haystacks are capped at `MAX_LEN` = 256
characters, and the matcher reuses its matrices, so once they have grown, scoring allocates nothing.

**Tests.** Unit tests and the doctest check that an exact match wins and that consecutive letters
and word starts score higher. Property tests check that matched
positions spell the needle and that non-subsequences never match. The `fuzzy_match` fuzz target
compares the matcher with a naive oracle. Setting the leading or trailing gap penalty or the bonus after a
`.` to 0 passes the suite; only the doctest holds the inner gap penalty.

**Limits.** The letters must appear in order, so a swapped or mistyped letter finds nothing. Only the first 256 characters
of a name are scored. A longer name still matches, but if the match needs a later letter its score is −∞: the row ranks
below every other match and shows no highlighted letters.

[^fzy]: John Hawthorn, fzy, a fuzzy finder for the terminal, written in C.
[^bresenham]: J. E. Bresenham, "Algorithm for computer control of a digital plotter", _IBM Systems Journal_ 4(1), 1965.
[^oklab]: Björn Ottosson, "A perceptual color space for image processing", 2020, <https://bottosson.github.io/posts/oklab/>.
[^redmean]: Thiadmer Riemersma, "Colour metric", CompuPhase, <https://www.compuphase.com/cmetric.htm>.
