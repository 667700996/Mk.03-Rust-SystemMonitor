# How the past becomes land

This page is the long version of [The past as land](../README.md#the-past-as-land) in the README: what is computed for one picture, why it is right, how that was checked, what it costs and where it ends.

Nothing here is a library or a picture file. The numerical functions are in `omni-maths`, light, land and character cells in `omni-lumen`, and the view itself in `omni-tui` (`app/overlook.rs`, `ui/overlook.rs`).

## From samples to a landscape

The samples lie on a strip as long as the past. omni folds the strip at regular lengths, as a road map is folded. Along a row time runs from left to right, and the rows stand one behind the other, the newest in front.

What a machine does once in every row then stands behind itself again and again, and a habit becomes a mountain range. Folded at any other length the same range runs aslant. So the first length that is tried is one turn of the rhythm which that reading has: the lag after which its latest samples come closest to repeating: as many as are kept, 600 unless `--history` says otherwise, and at most 1,200. CPU, memory and network are asked separately, because a machine that builds every 75&nbsp;seconds need not download every 75&nbsp;seconds. A reading without a rhythm gets a length that suits the screen, and the label does not claim one.

The label gives the length of a row, and how alike neighbouring rows are: their mean correlation. On the demo machine rows of 75&nbsp;s are 96% alike. Rows of 83&nbsp;s are 47% alike, and the range visibly leans.

A height is the mean of the samples it stands for; no sample is skipped. The history keeps old samples as sums over powers of two, and the mean of any range is put together from the largest of those pieces. A summit bears the name of the program that did the most at its busiest sample, all processes of the same name added up. For the network, where the system does not tell who it was, it bears only the time.

## The surface

Between four neighbouring heights lies a bicubic patch. Its slope at a sample is the mean of the differences on both sides, at most one and a half times the smaller, and zero where they disagree in sign (the generalised minmod limiter). Three things follow, and tests hold them:

- the surface never leaves the range of the four corners;
- a peak is exactly where it was measured, and exactly as high;
- the surface has no kinks, and its normal is known in closed form.

## Where a ray meets the land

Along a ray a patch is a polynomial of degree six. Its Bernstein coefficients come from cutting the patch to size, and by Descartes' rule of signs they tell whether there is no root, one root, or a need to look closer. So no ridge is too thin to be hit, however flat the ray.

Most patches are never looked at. The highest corner bounds a patch, four patches are bounded by the highest of theirs, and so on: a ray passes over everything in this pyramid that it cannot touch.

## Light

- **Sky.** Rayleigh scattering by air, Mie scattering by haze and absorption by ozone, summed up along the line of sight through a round shell of air. A low sun is red because its light has come through some forty times as much air; nobody chose that colour. Each theme has its own hour: *nebula* is dusk, *aurora* night, *ember* sunset, *paper* noon.
- **Shade.** From every sample the horizon is found in sixteen directions by a sweep over an upper hull, which takes time in proportion to the samples. The light that arrives over it is added up as a vector, and its scalar product with a normal is what falls on the surface.
- **Sun.** The land hides a part of the sun's disc, so shadows have the right soft edge.
- **Water.** The mirror image is a second ray, weighed by Fresnel's formula. Small waves draw the path of the sun on it. That path is a thousand times as bright as what is around it, so its brightness is squeezed; this is a choice, not physics.
- **Air.** What is far away takes on the colour of the sky at the horizon, by exactly as much as the air in between takes away. Air in front of land that hides the sun lies in shadow. It is given the brightness of the air at right angles to the sun, which is a guess and not a computed shadow.

## The sea is a law

A law such as `mem < 47` draws a line through the reading, and on land a line of one height is a shore. So the sea may stand at a law's number: <kbd>s</kbd> goes through the laws in force, `--sea 1` begins with the first, and while a law is being written the sea follows every key. A law about something else than CPU or memory has no shore. Neither has the network, where the land is as high as what was received and sent together, and laws tell the two apart.

What stands out of the water are the times at which the number was passed. The label counts the islands, and says how often the law was broken and for what part of the time, or of the last stretch of it if the law came later. That part is counted from the verdicts and is not the area of the islands. For a law such as `a -> b` it is a part of all samples, while `omni check` also says how many it was tested at. Two heights belong to one island if they lie side by side in a row or in neighbouring rows. One island that runs from front to back is a habit; many small ones are chance. Nothing in a list of breaks says that, because in a list the breaks have only times and no neighbours.

An island is not the same as a break. `cpu < 60 for 5s` forgives a peak of three seconds, and `cpu > 20` is broken by what lies under water. So what glows is not decided by the height: it is every sample at which the law was judged to be broken, as far as the breaks are remembered and the law was tried ([Limits](#limits)). If the sea stands for no law, the samples that broke any of them glow.

- **Into the water.** A ray that meets the surface is split: a part is mirrored, by Fresnel's formula, and the rest goes on, bent by Snell's law with an index of 1.333. What it meets there is lit and drawn as the dry land is. Its colour is then weakened by the law of Beer and Lambert, over the way that the light has come down and the way that it goes up. By how much, are the coefficients of clear sea water, if a unit of the land is taken to be 30&nbsp;cm. That scale is chosen so that drowned land can be seen.
- **Out of it again.** To put a label on a drowned moment, or to ask whether it is in sight, the way has to be found from the eye to a given place. There is one, because light takes the quickest way, and it is found by halving.
- **What is left out.** The sun is not bent on its way down, and does not dance on the ground. The surface has the ripples of the sun's path and no waves that would bend the view.
- **Heat.** The crust of what glows is dark, and the light comes from cracks in it. They are noise, and mean nothing.

The eye rises to look into the water, and goes back when the sea does, unless somebody has moved it in the meantime.

## Beyond the present

<kbd>→</kbd> at the live edge steps into [the forecast](forecast.md), and on the land the ground goes on: as many rows as the next 60 samples need, as high as the median of what is expected. They are dark glass, blue or green and never the colour of the land, with lines on it, twelve parts to a row and ten to the height. The narrower the range that nine out of ten samples will lie in, the brighter the lines; a forecast that promises nothing is hardly there. A click on it leads to that many seconds from now, and the label gives the median and the range.

It takes no part in anything that is said about the past: not in how alike rows are, not in the summits, and not in the islands. For the network there is no forecast, so there is no land either, and the label says that nobody knows.

## From light to characters

A cell shows one character in two colours. With octants it has eight subpixels in two groups, and there are 128 ways to group them. The best colour of a group is its mean in OKLab, and grouping saves `|S|² · n / (k (n − k))`, where `S` is the sum of the `k` subpixels in a group less the mean of all. So the best of all groupings is found from sums alone, and no pattern is left out.

| Terminal | What a cell can be | How it is chosen |
|---|---|---|
| Truecolour | halves, quadrants, sextants, octants, braille dots or letters, in any two colours | the best of all groupings; for letters, the best of all printable ones |
| 256 colours | the same, in two of 240 colours | the best pair that goes together; missing colours are mixed from dots |
| No colour | lines | an engraving: every row is a line, and hidden lines are left out |
| No colour, letters alone | shades | the land as it is lit, in letters with more or less ink; sky and water stay empty |

With 256 colours the two colours of a cell may differ by at most 0.11 in OKLab more than the picture itself does. Without that limit a dark blue is best made of violet and green, which is right from a distance and restless from nearby. These palettes have little between grey and a strong dark colour. So every theme is drawn brighter there than in truecolour, by a factor of 1.7 to 3.4, and all but *nebula* with more vivid colours than they have. With letters alone the shades are shared out evenly: each gets as much of the land as every other, or most of it would be one letter.

A cell changes its character only if that brings it closer by more than can be seen. Noise therefore never flickers.

## Motion

The eye follows as a critically damped spring does, computed in closed form. It arrives after about half a second, never swings past, and may be sent elsewhere at any time without a jolt. However time is cut into frames, it takes the same way. If the rays of a picture take longer than 40&nbsp;ms, the next ones get one ray for every four pixels until the eye rests; then the full picture returns. With `--still` the eye is there at once. Every picture is sent as one synchronised update, so a terminal that knows the sequence never shows half of one.

## What was measured

Apple M4 MacBook Air, 10 cores, rustc 1.87.0, `bench` profile, on 2026-12-31, while other programs kept the machine busy (load average 9 to 30). Read them as an order of magnitude.

| Work | Plain way | omni | Quicker by |
|---|---:|---:|---:|
| 12,000 octant cells, best grouping, one core | 51.8&nbsp;ms, every grouping by definition | 3.4&nbsp;ms, colours and characters included | 15× |
| the same against Gray's code, one step at a time | 6.6&nbsp;ms, the groups alone | 3.4&nbsp;ms | 2× |
| 1,000 rays over 60 × 144 samples | 25.9&nbsp;ms, steps of a tenth of a cell | 0.66&nbsp;ms, and no ridge missed | 39× |

A whole picture of 400 × 240 pixels, the size of 200 × 60 characters, takes 66&nbsp;ms on one core and 19&nbsp;ms on ten by day, 97 and 45&nbsp;ms at dusk. With 256 colours the search for pairs is the slowest part: 206&nbsp;ms on one core for a grainy test picture without the limit above.

In the program itself a moving picture costs 78 to 167&nbsp;ms of processor time in truecolour, all cores together, 109 to 215&nbsp;ms with 256 colours, and an engraving 10 to 56&nbsp;ms. The light on the land is worked out once per survey and kept, and to turn the eye costs only the rays. A land that nobody turns is drawn once per sample. While the view is closed nothing of it runs: start-up, 150 and 3,000 samples took between 5% less and no more processor time than before it was added, and 0 to 2% more memory. Open, it takes 3 to 7&nbsp;MB more.

```sh
cargo bench --locked -p omni-lumen --bench cells
cargo bench --locked -p omni-lumen --bench land
```

## How it was checked

Each part is judged by another method that shares nothing with it:

| Claim | Judge |
|---|---|
| no grouping of a cell is better | all groupings, by the definition of the error |
| no pair and pattern of a palette is better | all pairs and all patterns of small palettes |
| a ray hits where it should | a dense march along the ray |
| horizons are the steepest look | every other sample, one by one |
| the sky | published scattering coefficients, closed forms of the air's thickness, and energy: a sky gives no more than the sun lost |
| elementary functions, at most 0.511 units in the last place off | numbers of 320 bits from other algorithms, 200,000 arguments each |
| the whole land is just in the picture | random boxes: inside, and outside once the eye is one per cent closer |
| every place leads to its sample | there and back for random lengths and folds |
| the way into the water | Fermat: no way beside it is quicker, and Snell's law goes on along it |
| what water swallows | the closed form, for one unit more and two |
| islands | numbers that spread to their neighbours until none changes |
| what glows | the verdict of every single sample |
| land beyond the present | the forecast's own bands, and a past that is the same to the bit |
| the name on a summit | the sums of all programs at that moment, and a single spike among others at every length of a row |

In the tests, a click on the land leads to the sample that lies there, and its label then stands at that place. Far back only the busiest of up to 32 samples is kept whole; a click there leads to that one. If it lies behind a ridge, the mark stands at the nearest place in sight of the stretch that it stands for. What is written on the land has a contrast of at least 3 to 1, with truecolour and with 256 colours; only what the theme itself makes faint is left out.

With the sea at a law most of the land is seen through water, and a picture takes about a third longer: 27.7 instead of 20.8&nbsp;ms at 120 × 36 and 58.0 instead of 42.0&nbsp;ms at 200 × 60, measured one after the other on 2027-01-01 at a load average of 48.

## Limits

- The land has at most 144 heights in a row and 48 rows. In longer rows a height is the mean of several samples, so a spike of one sample stands lower than it was.
- What is long ago is known only as a mean of several samples, so the edges of old rows are blurred.
- A rhythm of 20 to 300 samples is found, at the usual pace 20&nbsp;seconds to five minutes. For a longer one, <kbd>.</kbd> and <kbd>z</kbd> fold the past at any other length.
- With 256 colours there are few dark ones, so the land is brighter and more vivid than in truecolour and the sky shows its dots. In *aurora* and *paper* the shaded side of the land has nearly the colour of the water.
- Letters alone show the shape and the light of the land, but no fine ridges, and as their shades are shared out evenly, not how light it is as a whole.
- Breaks are remembered up to a number, so of an old law with very many of them the oldest no longer glow.
- A law that is laid down in a running omni is tried on the samples that are still kept one by one, the last 600 unless `--history` says otherwise. What is older neither glows nor counts, and the label never gives a number without the time that it is about; where there is no room for both, it leaves both out. A law given with `-l` is there from the first sample.
- A height far back is a mean, so a short peak above the number may be broken law and yet no island: in a day of the demo `cpu < 94` was broken for 1.2 % of the samples, and there was no island. The label then says both.
- Without colours the water is empty: only what stands out of it is drawn, and nothing glows. The label says how often the law was broken. What is only expected is drawn in dotted lines, and the marked moment is a ◆.
- With 256 colours drowned land is faint, in *nebula* most of all, and the line of the present has gaps where the palette has no colour between it and the water.
- A row is at most half as long as the past, or there would be nothing behind it.
- Whoever cannot see the picture gets no land. The same numbers are in the panels and in `--inspect`.
