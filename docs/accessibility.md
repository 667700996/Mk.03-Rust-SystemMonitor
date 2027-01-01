# Accessibility in detail

This page holds the full record behind the [Accessibility section of the README](../README.md#-accessibility): what omni does for each need, where it falls short, the contrast figures and how the README itself is made readable.

## Need by need

| Need | What omni, or the README, does |
|---|---|
| Colour-independent meaning | Event severity has a glyph as well as a colour (`•` info, `▲` warning, `◆` critical). CPU surges are marked on the CPU chart with `▾`; the selected row has a bar in the left margin; sort direction is an arrow (`↓CPU%`). |
| Colour-only cues | The per-core heatmap and the time cursor. The heatmap shows load by colour, and only in `ember` does a busier core always look lighter; its title's "hottest" readout names the busiest core and its load in text, in the low-contrast secondary grey, when the title has room. The time cursor is only faint: a background tint on the area charts and a line through the core heatmap. Figures are in the section [Text below 4.5:1](#text-below-451). |
| Search in tree view | The ancestor rows kept for context differ from matching rows only by a dimmer name, and a row that matches by PID prefix has no highlighted letters. Each keystroke in the search box selects the top row, which in tree view is the topmost kept ancestor rather than a match (after `rust` in the demo, `systemd`, PID 1). The title still says "ranked by match" though the rows stay in tree order. |
| Light backgrounds | The `paper` theme is meant for light terminals, though its CPU% and temperature colours are low-contrast and its coloured state letters (R, T, Z) and search highlights reach only 3.9–4.4:1 on striped and selected rows; <kbd>Shift</kbd>+<kbd>T</kbd> switches theme live. omni sets its own background and colours, so no terminal colour scheme, not even a high-contrast one, changes them. |
| Limited colour | A [256-colour mode](../README.md#colour-oklab-gradients-and-256-colour-fallback); every RGB value is quantised in one post-pass. With [`NO_COLOR`](../README.md#environment) set to anything non-empty, omni sends no colour at all: the header badge and the time cursor turn to reverse video, the heatmap uses the shades `·░▒▓█` (a cell shared by two rows shows the busier one) and a gauge leaves its empty part blank. `--color none` does the same without the variable, and `--color truecolor` and `--color 256` outrank it. There is no 16-colour mode. |
| The atlas | The land is told by contour lines in Braille dots and by numbers beside the names; colour only repeats it. Names on it keep a contrast of 4.5 to the ground at every height, in 24-bit and in 256 colours. The panel beside the map says who moves with whom, and `--atlas` says all of it as text, for a screen reader. |
| The hidden clocks | The picture says nothing that is not beside it in words: the list has every clock with the time until its next beat and, where the panel is wide enough, its period. The one that is asked about gets a sentence with its period on every size. Beside a planet stands its name, or where there is no room a letter that the list has as well, so no colour has to be told from another. Without colour the picture is an engraving. `omni hear` says all of it without a picture. With `--still` nothing moves between two samples, and the eye does not glide. |
| The past as land | Every name and time on it lies on a ground that gives it a contrast of at least 3:1, in 24-bit and in 256 colours. Without colour it is an engraving of lines, or with `--cells letters` shaded with plain letters. `--still` takes the motion out. How high the sea stands, whose law that is, how often it was broken and in how many islands is written out as well, as are the time and the range of what is only expected; without colour the engraving shows only what stands above the water. A screen reader gets the clock, the length of a row and the names, but not the shape: the numbers are in the panels, and `--inspect` says them in words. |
| Lulls | What the job does is a word beside its glyph ("runs", "rests", "waits"), and so are the time to spare and the load of the others. On the map the past is told by shape, columns against dotted lines, and the future by shading. Without a terminal, or after <kbd>q</kbd>, every change is a line of text on standard error, which a screen reader can follow. |
| The forecast | Bands are told apart by the density of their dots, not by hue, and the headline, the promise and the verdict ("kept 57 of 60") are text. Misses on the chart are red: without colour, only the count and the curve outside the band show them. Everything has a key: the arrows, <kbd>d</kbd> and <kbd>f</kbd>. It adds no animation, and `--no-forecast` removes it. The likely programs carry `▲` or `▽` when they rise or fall. |
| Two recordings | The earlier run is a thin line of dots over the solid chart, so shape tells them apart, not only colour. Its value stands in the title as "was", and the `VERSUS` panel is text, with `▲` and `▽` for more and less. <kbd>v</kbd> switches the panel. It adds no animation. |
| No mouse | Every action has a key; the mouse is optional. <kbd>?</kbd> shows the main keys, and [Keyboard and mouse](../README.md#keyboard-and-mouse) lists all of them, with a warning: a repeated or held <kbd>Shift</kbd>+<kbd>K</kbd>, or <kbd>k</kbd> with Caps Lock or a locked Shift, can send SIGKILL. omni always captures the mouse, and no flag turns that off, so the terminal's own click-and-drag text selection needs its bypass key, or mouse reporting turned off (in Apple Terminal, View ▸ Allow Mouse Reporting). |
| Small terminals | A [compact layout](../README.md#compact-layout) below 120&nbsp;×&nbsp;34; below 60&nbsp;×&nbsp;16, a one-line message giving the minimum and the current size instead of a garbled screen. The line is centred and cut at the window's edge, so below about 41 columns its end is lost, and at 30 the current size is gone entirely. The compact layout drops the core heatmap, the storage and sensors panel, the inspector and the event journal, so a reader who enlarges the font also loses the journal's severity glyphs. |
| Narrow footer and header | Footer hints drop with width, the most useful last. "space pause", or paused "space live", and "? help" stay at every width; "q quit" comes last and needs about 167 columns, and paused it is not shown. The search, prompt and help footers show neither. The header's right-hand readouts are not width-checked: at 80 columns while recording they cover the title and host name, and at 60 the REC indicator is gone. |
| Help overlay | It lists every key at 60&nbsp;×&nbsp;16 too, there with shorter descriptions ("signal" for "signal (TERM / KILL)"). It does not list <kbd>Ctrl</kbd>+<kbd>C</kbd>, which quits from any mode. |
| Timing | Footer messages disappear after about 4&nbsp;s (8 ticks of the 500&nbsp;ms ticker). The footer's sample counter is drawn over the end of a long message (at 80 columns, for a process whose name and PID take about 31 characters, "permission denied" ends at "permission"). |
| Footer-only messages | The result of a refused or late signal ("permission denied", "had already exited") and a recording stopped by a write error ("recording stopped: …") appear only in the footer. Neither is written to the event journal, whose only entry about the recording stays "Recording session". In the compact layout, which has no journal, even a delivered signal is reported only in the footer. |
| Motion in omni | The terminal UI changes with each new sample and, while a footer message is shown, every 500&nbsp;ms (the header's frame-time readout). Pausing (<kbd>Space</kbd>) holds the panels, the charts and the heatmap still; the forecast at their edge fills in with what then happens, and an event new to the journal still appears there. A longer interval (<kbd>+</kbd> up to 10&nbsp;s, or `-i` up to 60,000&nbsp;ms) slows the live view. While recording, the header's REC dot alternates on every sample (it changes once a second at the default 1&nbsp;s interval and ten times a second at the fastest, 100&nbsp;ms) and cannot be turned off. |
| Motion on the README | `prefers-reduced-motion` stops the README banner and replaces the demo animation with a still of the same screen; the demo's key moments (the forecast and its verdict, time travel, search, every theme, the tree) are also stills in the [Gallery](../README.md#-gallery). Without that setting, the demo animation and the banner's sweep repeat endlessly, with no pause control on GitHub. |
| Reading the README | Every informative image has alt text or a text description. Every diagram label has a contrast of at least 4.5:1 on both GitHub themes, though labels are very small on a phone; [How the README is made accessible](#how-the-readme-is-made-accessible) has the details. |

## What is not supported

Not supported: screen readers (not planned for the live
view). A full-screen terminal UI redraws cells rather than emitting text a screen reader
can follow. Some of omni's own text is below WCAG's
4.5:1: its grey secondary text everywhere, its CPU% and temperature colours in places and,
after the time cursor, the faded events (their times as low as 1.1:1). The section [Text below 4.5:1](#text-below-451) lists each
case, 256-colour mode included.

`omni --inspect` prints plain text and is the accessible way to read a recording. `--excerpt` and `--imagine` print words above a picture made of characters; the words alone give each reading, its values and how long it all took, and the picture adds when. Its event list shows 12 events without their severity (12 of 101 for the synthetic hour); the
summary gives severity only as a count of warnings or worse. The 12 are the first of the
recording; the counts are of all.

## Text below 4.5:1

The figures cover the text, the heatmap and the time cursor.

| Text | Contrast |
|---|---|
| Secondary text, in each theme's muted colour | 2.1–2.5:1 on the panels; 1.7–2.0:1 on the selected row |
| CPU% in `paper` | 1.7–4.1:1 on striped and selected rows at any value; 4.5:1 on plain rows only from about 98% |
| CPU% on the selected row, dark themes | below 4.5:1 from 94% (`nebula`) or 95% (`ember`), down to 4.1:1 at 100%, and just under 4.5:1 at 100% in `aurora`; the same red as a zombie's Z there |
| Temperatures (drawn only on the storage and sensors panel) | `paper` 2.1–4.6:1, passing from about 99&nbsp;°C; at or below 25&nbsp;°C, 2.8:1 in `nebula`, 3.4:1 in `aurora` and 3.8:1 in `ember`, passing from about 36, 32 or 44&nbsp;°C |
| State letters and the search's highlighted letters in `paper` | 3.9–4.4:1 on striped and selected rows |
| Events after the time cursor, dark themes | titles 3.3–3.4:1, details 1.9–2.0:1, times 1.1:1, the severity glyph 1.7–3.2:1 (`◆` 1.7–1.8:1) |
| The time cursor's line through the core heatmap (a `┃` in the text colour on a cell shaded towards it: a non-text mark; figures for 24-bit colour) | Below 3:1 against its cell (the minimum for a non-text mark) on any core above about a quarter load in the dark themes (23% in `nebula` and `aurora`, 29% in `ember`). In `paper` it is below 3:1 from 36% to about 53% and again from about 82%. In between, the cell passes through the gradient's bright amber stop and the line reaches 3.0–3.7:1. Above half load: 1.2–1.8:1 in `nebula`, 1.7:1 in `aurora`, 1.0–1.7:1 in `ember` and 2.1–3.7:1 in `paper`. With more cores than the panel has rows there is no line, only the shaded column: above half load 1.0–1.5:1 against its neighbours in the dark themes and 1.6–2.0:1 in `paper`, and up to about 2.7:1 on idle cores |
| `--color 256`, the 256-colour mode `auto` also picks in Apple Terminal | The colours snap to the xterm palette. Secondary text falls to 1.55:1 on the selected row, `paper` CPU% to 1.3:1 and its state letters to 3.25:1, `paper` PID and memory on the selected row to 4.37:1. `nebula`'s selected-row CPU% fails from 88%; the heatmap's cursor line falls below 3:1 from 16% load in `nebula`; `ember`'s row striping disappears. `paper`'s ● LIVE badge (4.56:1 in 24-bit colour) falls to 3.91:1 and its ⏸︎ paused badge (4.57:1) to 4.06:1, so they pass only in 24-bit colour. Text that already fails falls further: `ember`'s secondary text on the panels to 1.92:1, `aurora`'s on striped rows to 2.05:1 and `paper` temperatures to 1.82:1 |

The secondary text, by place:

- **Header.** omni's own CPU, memory and frame time.
- **Panels.** The storage and sensors panel's `collect` line, network and chart scales, the stat
  keys under the CPU chart, the window length, core numbers, the heatmap's legend and its "hottest"
  readout, the network p95.
- **Process table.** Unsorted column headers, tree guides, the state letter of sleeping and idle
  processes, process ages, idle CPU%, the truncation mark "…".
- **Elsewhere.** The help overlay's notes, inspector field names and its "peak" label, the search's
  match count, event times, the footer's sample counter, the empty-state messages.

**Heatmap and time cursor.** The "hottest" readout needs a terminal at least 131–136 columns wide in
the demo (the exact minimum depends on the core number and load). With more cores than heatmap rows, the rows carry no core
numbers to match the readout against. The time cursor's tint on the area charts is 1.2–1.6:1 against
the panel and is hidden under the charts' filled blocks; its line through the heatmap is in the contrast table.

**Heatmap lightness by theme.** In `nebula` a pegged core is darker than a half-loaded one, in `aurora`
lightness barely changes above half load and in `paper` a core darkens up to about 40% load, lightens
up to about 70% and darkens again.

## How the README is made accessible

| Item | What the README does |
|---|---|
| Images | Every informative image has alt text; the decorative divider has an empty one. The banner, stat cards, divider and diagram fallbacks come in light and dark variants, and the banner, stat cards and demo also in a narrow one for phones; screenshots show the terminal as it is. |
| Diagrams | 48 of the 52 carry an accessible title and description that reaches screen readers. Mermaid has no syntax for them in block diagrams, and its timeline renderer drops them, so each of those four has a text-description fold under it. The three with a static image use the description as their alt text. Matched letters in the fuzzy-search diagram carry a ✓, and the benchmark chart has a table under it with both numbers. |
| Contrast: in diagrams | Text inside diagram nodes is white on fills of 5.0:1 or better. No one text colour reaches 4.5:1 on both white and GitHub's dark background (the best grey manages about 4.3:1). So every chart and the messages of both sequence diagrams sit on a card of their own, pale with dark text or, where the viewer prefers a dark scheme, dark with white text, at 13:1 or better. |
| Contrast: labels and lifelines | Subgraph titles are white on a `#4B5580` label (7.2:1). Message labels in the sequence diagrams carry an outline in the card's own colour, so a lifeline drawn beneath a label stops short of it. The `alt` branch labels of the signal diagram are drawn beneath their lifelines, which still cross them. |
| Contrast: on a phone | On a phone the diagrams scale down with the column. At a width of 390&nbsp;px the node text of the widest diagrams falls below 5&nbsp;px. Screen readers still get each diagram's description. Sighted readers find much of that content elsewhere (the list _Where the diagrams' content appears in text_), and the static images in the folds shrink like the diagrams. Zoom in, or open a diagram full screen, to read them. |

**Where the diagrams' content appears in text.**

- the crate diagram: the list under it and the [codebase map](codebase-map.md); its outside crates: [Licence and credits](../README.md#-licence-and-credits);
- the ring, the model and the damaged-file flow: their captions;
- the timeline: the fold under it;
- the header: the hexdump in [`omni-format.md`](omni-format.md#signature-and-header);
- the snapshot diagram: the [field reference](omni-format.md#field-reference);
- the numbers in the chart of a frame's bytes: the table under it;
- the two sequence diagrams: the prose around them.
