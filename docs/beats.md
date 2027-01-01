# How a clock is heard

This page is the long version of [The hidden clocks](../README.md#the-hidden-clocks) in the README: what counts as a sign of life, how one tells a clock from chance, what the picture shows, how all of it was checked, what it costs and where it ends.

The mathematics is in [`omni-oracle`](../crates/omni-oracle/src/pulse.rs) and [`omni-maths`](../crates/omni-maths/src/chance.rs), the picture in [`omni-lumen`](../crates/omni-lumen/src/orrery.rs), what is listened to in [`app/beats.rs`](../crates/omni-tui/src/app/beats.rs) and the view in [`ui/beats.rs`](../crates/omni-tui/src/ui/beats.rs). None of them needs a library for it.

## Three reasons to come back

Work that returns does so for one of three reasons, and whoever wants to change it has to know which.

| Kind | What starts it | What a delay does |
|---|---|---|
| clock | the time of day, as with cron | nothing: the next beat comes when it would have come anyway |
| timer | so long after it last began | is handed on, so in a day the seconds add up |
| rest | so long after it was done | is handed on, and so is a long run |

Seen once, they look the same. Seen often, they differ in how their errors grow, and that is all omni goes by. It reads no crontab and no unit file.

## Signs of life

Listened to is whatever begins and ends:

- a program that begins to work, if it rests for more than half of the time;
- a program that never rests, when it works harder than usual. The level comes from the first quarter of the past, which is then not listened to;
- a program that is started;
- the CPU, the received and the sent data of the whole machine, when they rise above such a level.

Work of less than 2% of a core counts as rest, so a small job that only reads a file now and then is not heard by its CPU. It is heard by its name if it is started anew each time.

Pauses of up to two samples do not end anything. What had begun before the first sample has no beginning, and does not count.

## One model for clock and timer

The beat *n* is due at `θₙ`, and the next one at `θₙ₊₁ = θₙ + P + w`. It is seen at `θₙ + v`. A clock has no `w`, a timer no `v`, and three mixtures lie in between. A rest is a timer that is wound up when the work is over.

Kalman's filter learns `θ` and `P` from beat to beat. How large the errors are is not known either; it is learned from the same beats, and so the next one is foretold by Student's distribution. Its tails are fat after three beats and thin after fifty, which is why the range on the screen narrows as time goes by.

Which starts belong together is not known in advance. So omni follows many stories at once: each begins with two starts, bets on every later one, and may leave out beats or call a start a stray. At most 74 are kept, the best 14 and the youngest 60.

## Chance

Every beat is foretold before it is looked at. What the foretelling gave to what then happened is held against the most that chance could have given it.

*Chance* here is any process whatever that does not favour one length of a gap: the chance that a gap lies between `d` and `d + d/100` is never more than 3 in 100, whatever happened before. Random calls keep to that by a wide margin, and so do gaps drawn from a normal distribution that are spread by a seventh of their length. Nothing else is assumed about it.

The product of these ratios is what a bet against chance would have won. By Ville's inequality chance ever lets such a bet win a factor of 1/α with a probability of at most α. *Ever* is the word that matters: omni looks again with every sample, and a p-value would not survive that.

Many signs of life are listened to at once. Of *K* bets those are told that have won at least `K / (0.01 k)`, where *k* is how many are told. Then at most one in a hundred of the clocks that are told is chance, on average, however the signs hang together.[^ebh] So the more programs there are, the more each of them has to win. Here each sign counts for itself, also those that are told as one afterwards.

[^ebh]: R. Wang and A. Ramdas, [False discovery rate control with e-values](https://doi.org/10.1111/rssb.12489), *Journal of the Royal Statistical Society B* 84 (2022).

## Who it is

Two clocks are one if four in five beats of either come with a beat of the other. A build is seen in `cargo`, in `rustc`, in the CPU and in what is sent. It is told once, under the name of the one that started the others; if none did, of the one that strikes first. The others are its moons.

The sentence on the screen names a kind only if that is at least 90% likely. From 70% on it says of a clock that it is likely one, and otherwise only how often the work comes back. What begins on the minute every time is held for a clock on the wall, because the others do that only by accident. What begins at another second gets no such credit and no blame: a service that looks at the time once a minute may well do it at :17. If it is never late, then clock and timer look alike, and the sentence says just that. `omni hear` always gives the three numbers. Of a program that always takes equally long nobody can say whether it is a timer or a rest, so both get the same number. The three add up to 100.

## The picture

It is a model of a small solar system, seen from above and in front.

<img src="media/screens/beats.svg" alt="Six coloured rings around a bright sun, on each a planet with the name of a program and a shadow behind it; beside it the list of the clocks, a sentence about systemd and two strips of beats.">

| In the picture | On the machine |
|---|---|
| the sun | the CPU as a whole: the busier, the brighter |
| a ring | one clock, the quickest inside |
| its planet | how far it has come since it last struck; one turn is one period, and in front it is due |
| its size | what one beat costs, in seconds of a core; ten times as much looks one step larger |
| it shines | it is at work at that moment, and a little while it is nearly due |
| the bright piece of the ring in front | the time in which nine out of ten beats come |
| a moon | another program that strikes with it |
| a faint ring and a grey planet | a clock that has fallen silent: three beats in a row did not come |

So planets side by side in front are clocks that will strike together. Every body throws a shadow on the dust, away from the sun. That is there for the eye and means nothing.

The rings lie in one plane, so what a ray meets is found by a formula. Of a ring that is thinner than a pixel the pixel gets as much light as the part of it that is covered, whatever the angle.

<img src="media/screens/beats-ink.svg" alt="The same model without colour: a sun with rays, five dotted rings and one drawn as a line, planets that are white on the side of the sun, and the list and the strips beside it.">

Without colour the same model becomes an engraving. Rings are dots at equal distances and the one that is asked about is a line, a planet is white on the side of the sun, and what shines has rays. Where the picture is so small that the dots would run into one another, the outermost ring stands for all. A name that has no room beside its planet is a letter there, and the list has the same letter.

Beside it stand the list, a sentence about the clock that is asked about, and two strips. In the upper one each dot is a beat, early or late against what was foretold, between the borders of the range that was given before it came. The lower one shows the last beats of all clocks, which stand tall, and the next ones, which lie low and are as wide as their range, to half a cell. What is after a rest is not drawn beyond the first beat, because nobody knows how long the work will take. If that beat does not come, the planet waits in front, and the sentence says when it was due.

<kbd>←</kbd> and <kbd>→</kbd> go through the past and up to 60 samples ahead: the planets run back, and what is heard is what could be heard then. <kbd>Enter</kbd> writes a law that breaks when the clock stops, and <kbd>o</kbd> folds the past at its period, so that its beats stand one behind the other. Those of a rest wander, because the work before each rest takes now longer and now shorter; they are folded at the usual distance between two of them. A click on a planet or a name asks about it, and a click on a beat in the lower strip leads to that moment.

## In words

`omni hear FILE` tells the same without a picture, for a recording. This is the first part of what it says about an hour of the demo:

```text
  3600 samples over 59m 59s: 6 hidden clocks in 17 signs of life

  systemd  begins to work every 1m 00.0s by a clock
    58 beats, 54 of 56 as foretold; by chance less than 1 in 10^47
    a clock 99 %, a timer 1 %, a rest 0 %
    next 10:00:01, give or take 0.8s
```

The demo has four chores that were put there to be found: a clock of 60&nbsp;s (`systemd`), one of 300&nbsp;s (`postgres: checkpointer`), a timer of 120&nbsp;s that is up to 4&nbsp;s late (`NetworkManager`), and a rest of 180&nbsp;s (`restic`). The other two are the builds, every 75&nbsp;s, and the downloads, every 97. All six are told, with the right period and, where it is named, the right kind.

```sh
cargo run -r -p omni-collect --example synth -- hour.omni 3600 42 2 chores
omni hear hour.omni
```

## How well it hears

Percent of 200 tries in which a planted pulse is told among 20 signs of life. Periods lie between 30&nbsp;s and 10&nbsp;minutes, work takes 2 to 10&nbsp;s, and samples are one second apart. *Late* is in percent of the period. In the rows with *missed* one beat in ten fails to come, and as often something else starts in between.

| Kind | Late by up to | Missed | 6 beats | 8 | 10 | 15 | 25 | 50 | 100 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| clock | 1% | 0% | 28 | 90 | 100 | 100 | 100 | 100 | 100 |
| clock | 5% | 0% | 0 | 2 | 23 | 100 | 100 | 100 | 100 |
| clock | 10% | 0% | 0 | 0 | 1 | 4 | 90 | 100 | 100 |
| clock | 5% | 10% | 0 | 0 | 2 | 15 | 37 | 70 | 92 |
| clock | 20% | 0% | 0 | 0 | 0 | 0 | 0 | 0 | 6 |
| timer | 1% | 0% | 38 | 88 | 100 | 100 | 100 | 100 | 100 |
| timer | 5% | 0% | 2 | 10 | 64 | 100 | 100 | 100 | 100 |
| timer | 10% | 0% | 0 | 0 | 0 | 33 | 100 | 100 | 100 |
| timer | 5% | 10% | 0 | 2 | 8 | 24 | 50 | 70 | 92 |
| timer | 20% | 0% | 0 | 0 | 0 | 0 | 1 | 25 | 86 |
| rest | 1% | 0% | 23 | 86 | 98 | 100 | 100 | 100 | 100 |
| rest | 5% | 0% | 1 | 6 | 47 | 100 | 100 | 100 | 100 |
| rest | 10% | 0% | 0 | 0 | 2 | 30 | 99 | 100 | 100 |
| rest | 5% | 10% | 0 | 0 | 6 | 18 | 28 | 41 | 52 |
| rest | 20% | 0% | 0 | 0 | 0 | 0 | 0 | 28 | 90 |

So an exact clock is known after eight to ten beats, and one that is a tenth of its period late now and then after 25. A rest suffers most from strays, because each of them winds it up anew.

Chance, 4,000 times 60 starts of each sort, and how often a bet ever won so much:

| Gaps | 20-fold | 100-fold | 1,000-fold |
|---|---:|---:|---:|
| what Ville's inequality allows | 200 | 40 | 4 |
| random calls, 60&nbsp;s apart on average | 0 | 0 | 0 |
| 30 to 90&nbsp;s, all equally likely | 0 | 0 | 0 |
| 50 to 70&nbsp;s, all equally likely | 17 | 2 | 0 |
| one of four gaps: 40, 50, 60 or 70&nbsp;s, and up to 3 more | 35 | 9 | 0 |
| bursts: 5&nbsp;s four times out of five, else up to 5&nbsp;minutes | 116 | 46 | 16 |

The last three favour some lengths by more than the factor of 3, so nothing is promised about them. The first of these is also what a timer of 50&nbsp;s does that is now and then 20&nbsp;s late, so whoever hears a clock there is not wrong. The bursts show what can go wrong: there *is* something regular in them, the five seconds, and in 16 of 4,000 cases it was taken for a pulse at a thousand to one.

How likely a kind is said to be, against how often it was that kind (1,500 pulses for each row, 0.5 to 4.5&nbsp;s late):

| Beats | Said 0 to 25% | 25 to 50% | 50 to 75% | 75 to 100% |
|---:|---:|---:|---:|---:|
| 10 | 1 → 1% | 41 → 35% | 59 → 65% | 97 → 99% |
| 25 | 2 → 0% | 35 → 22% | 65 → 78% | 95 → 99% |
| 80 | 1 → 0% | 34 → 15% | 66 → 85% | 98 → 100% |

It is too modest rather than too bold. This is measured without the credit for the full minute, which needs the time of day.

The usual way to find a period in the times of events is to wind time up at every length that is possible and to see how well the events then point in one direction (Rayleigh's test, here at a step of a quarter turn over the whole past). Both were given the same starts, late by up to 5% of a period, and both had to be as sure: 1 in 2,000. Percent of 100 tries in which a clock was told:

| Starts of | How many | omni | Folding |
|---|---:|---:|---:|
| a clock · a timer · a rest | 10 | 22 · 68 · 58 | 0 · 0 · 0 |
| the same | 15 | 100 · 100 · 98 | 85 · 86 · 83 |
| the same | 25 and 100 | 100 · 100 · 100 | 100 · 100 · 100 |
| random calls | 60 | 0 | 0 |
| gaps of 30 to 90&nbsp;s | 60 | 0 | 0 |
| gaps of 50 to 70&nbsp;s | 60 | 0 | 88 |
| one of four gaps | 60 | 0 | 88 |
| bursts | 60 | 0 | 100 |

Folding needs more beats, because it pays for every length that it tries. Its idea of chance is that events fall anywhere, so whatever keeps some distance looks like a clock to it. It does not say which of the three kinds it is, and for all of these starts it took 16.1&nbsp;s where omni took 1.7.

All four tables come from one command:

```sh
cargo run -r -p omni-oracle --example hearing
```

## How it was checked

| Claim | Judge |
|---|---|
| Student's distribution and the functions under it | closed forms, the area under the density, and there and back |
| each kind is told from the others | 90 planted pulses, 30 of each kind, of three periods |
| the range holds nine beats in ten | thousands of planted beats, counted |
| chance does not win | strangers of several sorts, and for the bar the definition of the share of flukes |
| what is foretold of a clock | a straight line through all beats by least squares, which knows nothing of filters |
| it does not matter when one begins to count, nor in which unit | the same past, moved and stretched |
| the picture | each planet is in front when its clock is due, and a click on it asks about that clock |
| every clock is in the list, and what is said of it is whole | every theme, six sizes, three colour depths; only below 24 rows a long name loses its middle |
| a clock that is set back, a service that is started anew | both are planted, and the clock is still heard |

## What it costs

Apple M4 MacBook Air, 10 cores, rustc 1.87.0, on 2027-01-01, while other programs kept the machine busy (load average 20 to 36). Read them as an order of magnitude.

| Work | Time |
|---|---:|
| to listen to all signs of life in 3,600 samples | 56&nbsp;ms |
| a picture at 120 × 36 | 10&nbsp;ms |
| a picture at 200 × 60 | 19&nbsp;ms |
| `omni hear` for an hour | 0.14&nbsp;s |
| until `omni --demo --beats` shows its first picture, for which it lives through 30 minutes | 0.9 to 2.7&nbsp;s |
| while the view is open, at 120 × 36 and at 200 × 60 | 16% and 28% of one core |
| the same with `--still` | 2% and 6% |

The planets do not stand still between two samples. A picture is drawn when the quickest of them has gone on by about a dot, seven or eight times a second, and that is what the view costs. With `--still` there is one for each sample.

While the view is open, a new sample is only listened to for the clocks that are known, and all signs of life are gone through again after every 400th part of the past. While it is closed nothing of it runs: 3,000 samples of the demo took the same time as before it was added, within 1%, and 2 to 3% more memory.

## Limits

- At least five beats are needed, and mostly eight to ten. Whatever comes once a day is not heard in an hour, and the past that is listened to is at most 7,200 samples: two hours at the usual pace.
- A period is at least four samples long.
- Samples are taken once a second, so nothing is known more exactly than that from one beat, and work that is over between two samples is not seen at all.
- A program with two clocks is a riddle: to each of them the beats of the other are strays. If one is a multiple of the other, as with 60 and 300&nbsp;s, the quicker one is told. If both are multiples of a third, as with 60 and 90, that one is told, with every third beat left out. Two that have nothing to do with each other, such as 60 and 97, were not heard in two hours.
- Strays hide a clock. Within sixty beats of one that is never late three in ten may be joined by a start that is none; if it is up to 3&nbsp;s late, one in ten.
- What is started on the minute, every time, counts for a clock on the wall. A timer that happened to be wound up on the minute and never errs is taken for one.
- A clock that is a fifth of its period late now and then is hardly ever told.
- One in a hundred is an average, and it holds for signs that favour no length of a gap by more than a factor of three when they are left to chance. Bursts can do more ([above](#how-well-it-hears)).
- That two strike together does not say that one is the cause. For that there are [experiments](cause.md).
- The picture shows the nine quickest clocks; the list has them all.
- The times are those of the samples. If the clock of the machine is set back, omni goes on counting at the usual step; if it is set forward, that is time in which nothing was seen. Either way the clock that leaps loses one beat and goes on.
