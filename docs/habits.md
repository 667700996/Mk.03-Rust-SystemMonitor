# What a machine usually does

This page is the long version of four sections of the README. Each learns from the past of one machine what is usual there: to notice what is not, to divide the past, to say what belongs together, and to choose a good moment for a job.

- [Anomaly detection](#anomaly-detection)
- [Chapters](#chapters)
- [The atlas](#the-atlas)
- [Lulls](#lulls)

## Anomaly detection

<sub>In short, with the figure: [README](../README.md#anomaly-detection)</sub>

**Why.** A statistic that learns from a spike before judging it will call the spike normal.

**Principle.** [`SpikeDetector`](../crates/omni-core/src/anomaly.rs) scores each value against an
EWMA baseline ($`\mu`$, $`\sigma`$ from `EwmStats`) **before** learning from it:

```math
\begin{aligned}
z &= \frac{x - \mu}{\max(\sigma,\ \sigma_{\text{floor}})} \\
\text{alert} &\iff z > \tau \\
&\quad\ \wedge\ n \ge \max(\text{span}, 2) \\
&\quad\ \wedge\ \text{not refractory}
\end{aligned}
```

The σ floor stops the detector from calling a 0.3% blip on an idle machine (σ ≈ 0) a "40σ event";
the warm-up keeps it silent until the baseline has settled; the refractory period turns one sustained
burst into one event. Every value except NaN is learned, whether it was flagged or not. Detection is upward-only by
default: for load metrics a sudden drop is rarely actionable.

**Structure.** Each metric gets its own shape ([`events.rs`](../crates/omni-tui/src/app/events.rs)); spans and refractory
periods count samples:

| Detector | Signal and parameters · why it is shaped this way |
|---|---|
| **CPU surge** | total % · span&nbsp;45 · τ&nbsp;3.5 · σ&nbsp;floor&nbsp;4.0 · refractory&nbsp;20<br>Critical above 90%, warning otherwise; the event names the program that rose the most and gives the baseline |
| **Runaway core** | each core % · span&nbsp;30 · τ&nbsp;4.5 · σ&nbsp;floor&nbsp;9.0 · refractory&nbsp;25<br>Reported only while the total is under 60%: one pegged core behind a calm average is a runaway thread. It names the busiest process machine-wide, which is only a guess: omni does not see core affinity |
| **Download burst** | $`\ln(1 + \text{rx B/s})`$ · span&nbsp;45 · τ&nbsp;4.0 · σ&nbsp;floor&nbsp;0.9 · refractory&nbsp;15<br>Network spans orders of magnitude, so it is scored in log space and reported as a multiple of $`e^{\mu} - 1`$ |
| **Thermal rise** | hottest sensor °C · span&nbsp;60 · τ&nbsp;4.0 · σ&nbsp;floor&nbsp;1.5 · refractory&nbsp;30<br>Slow-moving: a long baseline and a long silence |
| **Memory pressure** | used %<br>Not a z-score: a hysteresis band raises the alarm at 90% and clears it at 85%, one alarm per episode |

**Who did it.** The busiest process is often not the cause: an editor that always takes a core and a half still tops the table when twelve compilers start. So [`cause.rs`](../crates/omni-tui/src/app/cause.rs) keeps every program's usual CPU, with processes of one name added up, and names the program that _rose_ the most. The programs' rises add up to the machine's, so the event can say how much it explains: "rustc ×12, 2nd time · 82% of the rise". Under half it says "partly", and under a tenth "no visible cause", because omni cannot read every process. Process lists lag behind the CPU total, so the verdict stays open for five samples and the best explanation wins.

**The first six minutes of a synthetic hour.** The inspect
summary of the `synth` recording under [Usage](../README.md#-usage) lists the anomalies of seed 1; the severity marks (•&nbsp;info, ▲&nbsp;warning, ◆&nbsp;critical) come from the live
journal, since that summary leaves them out. The anomalies in two-minute bands:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","cScale0":"#4B5580","cScaleLabel0":"#FFFFFF","cScalePeer0":"#8088A6","cScale1":"#4B5580","cScaleLabel1":"#FFFFFF","cScalePeer1":"#8088A6","cScale2":"#4B5580","cScaleLabel2":"#FFFFFF","cScalePeer2":"#8088A6","cScale3":"#4B5580","cScaleLabel3":"#FFFFFF","cScalePeer3":"#8088A6","cScale4":"#4B5580","cScaleLabel4":"#FFFFFF","cScalePeer4":"#8088A6","cScale5":"#4B5580","cScaleLabel5":"#FFFFFF","cScalePeer5":"#8088A6","cScale6":"#4B5580","cScaleLabel6":"#FFFFFF","cScalePeer6":"#8088A6","cScale7":"#4B5580","cScaleLabel7":"#FFFFFF","cScalePeer7":"#8088A6","cScale8":"#4B5580","cScaleLabel8":"#FFFFFF","cScalePeer8":"#8088A6","cScale9":"#4B5580","cScaleLabel9":"#FFFFFF","cScalePeer9":"#8088A6","cScale10":"#4B5580","cScaleLabel10":"#FFFFFF","cScalePeer10":"#8088A6","cScale11":"#4B5580","cScaleLabel11":"#FFFFFF","cScalePeer11":"#8088A6","cScale12":"#4B5580","cScaleLabel12":"#FFFFFF","cScalePeer12":"#8088A6","cScale13":"#4B5580","cScaleLabel13":"#FFFFFF","cScalePeer13":"#8088A6","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}[class*=node-line]{display:none !important}.eventWrapper{filter:none !important}.eventWrapper text{font-size:16px !important}text[font-size=\"4ex\"]{fill:#707893 !important;stroke:none !important;font-size:20px !important;font-weight:700 !important}text[font-size=\"4ex\"]{text-anchor:middle !important}.lineWrapper line{stroke:#8088A6 !important}line[stroke-dasharray]{stroke:#8088A6 !important}marker path{fill:#8088A6 !important;stroke:#8088A6 !important}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
timeline
    accTitle: Anomalies in a synthetic hour
    accDescr: Minutes 0 to 1, a download burst at +57s and a CPU surge at +1m 46s. Minutes 2 to 3, a download burst and a CPU surge. Minutes 4 to 5, a download burst, a CPU surge, core 8 pinned at 100 per cent, another CPU surge and another download burst. Every CPU surge in these six minutes names the rustc jobs as its cause.
    minutes 0–1 : +57s • Download burst 11.8 MiB/s, 628× baseline : +1m 46s ◆ CPU surge 92% (+4.0σ), rustc ×12
    minutes 2–3 : +2m 34s • Download burst 12.6 MiB/s, 675× baseline : +3m 01s ◆ CPU surge 92% (+3.9σ), rustc ×12
    minutes 4–5 : +4m 11s • Download burst 13.2 MiB/s, 747× baseline : +4m 16s ◆ CPU surge 92% (+3.9σ), rustc ×12 : +5m 29s ▲ Core 8 pinned at 100%, likely rustc : +5m 31s ◆ CPU surge 97% (+4.0σ), rustc ×12 : +5m 48s • Download burst 12.8 MiB/s, 731× baseline
```

<details>
<summary><b>The anomaly timeline as text</b></summary>

<br>

Every CPU surge in these six minutes names the `rustc` jobs as its cause.

- +57s • Download burst 11.8&nbsp;MiB/s, 628× baseline
- +1m 46s ◆ CPU surge 92% (+4.0σ), rustc ×12
- +2m 34s • Download burst 12.6&nbsp;MiB/s, 675× baseline
- +3m 01s ◆ CPU surge 92% (+3.9σ), rustc ×12
- +4m 11s • Download burst 13.2&nbsp;MiB/s, 747× baseline
- +4m 16s ◆ CPU surge 92% (+3.9σ), rustc ×12
- +5m 29s ▲ Core 8 pinned at 100%, likely rustc
- +5m 31s ◆ CPU surge 97% (+4.0σ), rustc ×12
- +5m 48s • Download burst 12.8&nbsp;MiB/s, 731× baseline

</details>

> [!NOTE]
> The demo's first compile storm (around sample 30 with seed 42) is never flagged: the CPU detector
> is still inside its 45-sample warm-up. The next two are flagged at samples 106 and 181, the first samples of
> their plateaus; the climb begins two samples earlier, at 104 and 179.

**Cost.** One update of the weighted mean and variance (`EwmStats`), one square root and one
comparison per sample.

**Tests.** Four unit tests check that the detector is silent on the first two samples of a 20-sample warm-up, reports a sustained burst once, flags drops
only in bidirectional mode and ignores noise. (Without a warm-up the second sample could already fire; the first never can.) The `SpikeDetector` doctest flags a 50-point jump that learning it first would hide. In `events.rs` every detector has a test of its own: what it raises and how severe that is, that it says so once, what it leaves alone, and that it learns a new level. Sudden heat of 58&nbsp;°C is told, and the same rise over ten minutes is not. The replay test's
180-sample session raises only two download bursts and one CPU surge, and the test checks that a
replayed session produces the same event titles, not that they are right. The synthetic hours here and in the README never raise a thermal rise. The recall of the runaway-core detector, 17 of 51 and 17 of 56, is held too, so whoever changes a detector learns what that does to the cases that are hard to see. The exact noise floors and refractory periods are held by no test.

**Limits.** Every constant in the detector table was set by hand, and every detector result here and in the README
comes from the synthetic source; on real telemetry only the cause of a surge has been looked at, on one Mac
([Known limits](../README.md#limit-detector-constants)).

**Against a fixed alarm.** On this source the CPU-surge detector does no better than an alarm that
fires each time total CPU rises through 90%. Feeding the seed-1 hour through omni's own event journal
(`events` in the capture tool, under [`regenerating-images.md`](regenerating-images.md)) gives 47
surges, each on the first sample above 90% (z 3.75–4.03, also printed by `events`, just over the 3.5
threshold). The alarm would fire 51 times: on every sample the detector flags and on four more. The
hour has 48 storms: the first falls inside the warm-up and every later one is reported, never before
its climb begins. (The 47 surges and the 17 runaway-core warnings are the "64 warnings or worse" in the
inspect summary of `hour.omni`.)

## Chapters

<sub>In short, with the figure: [README](../README.md#chapters)</sub>

**Why.** Somebody who comes back after an hour does not ask what the CPU was at 14:07. They ask what went on. A list of samples does not say it, and neither do alarms, which are about moments. People tell the past in chapters, "it was building, then quiet, then a download", and that is a well-posed problem.

**Principle.** A sample is a point $`x_t`$ with a coordinate for each program, $`\ln(1 + \text{cores used})`$, and one for the network. In a good chapter the points lie close to one centre. A division of the past is as good as the sum of the squared distances to these centres is small, each weighed by the seconds $`w_t`$ the sample stands for, with a price $`\beta`$ on every chapter so that a new one has to be worth it. The cheapest division up to sample $`e`$ follows from the cheapest ones before:

```math
F(e) = \min_{s} \Bigl( F(s) + \sum_{s \le t < e} w_t \, \lVert x_t - \bar{x}_{s,e} \rVert^2 + \beta \Bigr)
```

**Structure.** Tried naively, every sample would have to look at all earlier ones. But a beginning $`s`$ that is already as expensive as starting anew can never win again, and is struck off.[^pelt] Usually a few dozen are left. When all of them agree on an earlier cut, no future can change it: that cut is _certain_, the chapter before it is handed out, and its samples are forgotten. So the division is the best one of the whole past, not of a window, and still takes little memory. Only where nothing changes for long can nothing be struck off; beyond 512 beginnings every other of the older ones goes, and the division is the best one with those that are left.

**What a chapter needs.** At least 6 seconds, and to be worth the price. Work that interrupts a quiet time makes two cuts, so it must go on for about $`20 / \ln^2(1 + \text{cores})`$ seconds: 42 for one busy core, 10 for three. Shorter work belongs to the chapter around it. After a silence, such as a laptop asleep, a new chapter begins in any case.

**What comes back.** A chapter whose centre lies near that of an activity seen before is that activity, and gets its letter; two of the same in a row are one. The name is that of the one or two programs that set it apart from the average of all time, so what always runs names nothing. The hash that `cargo` appends to test programs is left out, or every build would be new. Only a chapter that was seen from beginning to end has a length that counts, and after four of them an activity has a usual one, the median.

**In the journal.** If a chapter has gone on for a quarter longer than those programs ever took, a line says so while it still goes on: a build that hangs is news, a long quiet time is not. A day of the demo makes no such line, and 5&nbsp;hours of recordings of a busy Mac made ten.

**Accuracy.** In the demo it is known when builds run. In twenty hours of it, with twenty seeds, the one activity named after the compiler takes up more than half of 922 of the 960 builds. The other 38 coincide with a download, which takes the larger part of their chapters. Half of all beginnings and ends are exact to the sample and the worst is 4&nbsp;s off. On a real machine nobody knows the truth; five recordings of a Mac at work come out at 29 to 52 chapters an hour.

**Cost.** Around 50&nbsp;µs a sample with 900 processes. The memory is bounded: 256 programs and 128 activities at a time, where a new one takes the place of whoever was idle for longest, and the last 4,096 chapters.

**Tests.** A property test compares the division after every sample with an exhaustive search over random streams, and checks that chapters are seamless and long enough. Others hold that certain chapters stay as they are, that builds of the demo are found on time, that work is a chapter from the length given above and not before, that a drifting load is one chapter, and that the 300th program is still told from the 301st. On the screen, every chapter in view must begin where the chart's axis says.

**Limits.** It sees which programs use the CPU and that the network is busy, and nothing else ([Known limits](../README.md#limit-chapters)).

## The atlas

<sub>In short, with the figure: [README](../README.md#the-atlas)</sub>

**Why.** A browser is five programs, a build is three, and a mail client that wakes a scanner is two that nobody would name together. The process table has no place for that. What belongs together shows in time: it rises and falls at once. But so do two strangers now and then, and among 24 programs there are 276 pairs, so the work lies in telling the two apart.

**What is compared.** The CPU of each program is averaged over up to 1,024 pieces of time, taken on a scale on which twice as much is one step, and freed from its moving mean over an eighth of the past. That two programs share a busy hour makes them no friends. A piece is never shorter than 0.9&nbsp;s, for so often the CPU of a live process is measured: a value repeated ten times is not ten times the evidence.

**Every shift at once.** For each pair omni needs the correlation as it is and at every shift $`s`$ in time, up to half of the past. By the convolution theorem one Fourier transform per series[^fft] and half a one back per pair give them all:

```math
c(s) = \frac{\sum_t a_t\, b_{t+s}}{\sqrt{\sum_t a_t^2 \sum_t b_{t+s}^2}}
```

The sums run over the part where the two overlap. Wrapping the end around to the beginning would be simpler, but it puts whatever keeps to a clock out of step, and then two strangers on one clock look like a pair.

**Could it be luck?** One program may follow the other by a little, so what counts is the best correlation within ten pieces of no shift, or fewer if the past is short. It is held against the best around every other place, where whatever the two have to do with each other is gone and all accidents are still there. If some of those are better, their share is the chance $`p`$. If none is, counting says only "rarer than one in forty", and among hundreds of pairs that is worth nothing. So the tail is continued: with $`k`$ of $`m`$ places above the median $`u`$, by $`\beta`$ on average, and with $`x`$ on the scale $`c/\sqrt{1-c^2}`$,

```math
p = \frac{k}{m}\left(1 + \frac{x - u}{k\,\beta}\right)^{-k}
```

That is the exponential tail of peaks over a threshold,[^pot] made fatter for a $`\beta`$ that is itself only guessed from $`k`$ of them. Among 3,900 pairs of strangers of every temper 2.8% had a chance below 0.1, and 0.08% one below 0.01. That is an average, and some tempers fare worse: of series with about four bursts in the whole past, 0.8% claimed a chance below 0.001. The next rule is there for them.

**Who is tied.** Of all pairs of strangers those are kept of which at most a tenth can be expected to be flukes.[^bh] They must also correlate by 0.3 or more, and still agree when the three moments at which they agree the best, each an eighth of the past long, are taken out. Two programs that were started and stopped together have only met twice, and the jobs of a half-hourly timer have met no more than four times in two hours. One that starts the other needs no second reason to work at the same time; there it is enough that most other places do worse.

**The layout.** Tied programs should lie as near as they agree. For all others there is no right distance, only a least one, so they add to the stress only when they are too close. Each point in turn is moved to where the others would have it,[^smacof] and a little further, by a factor of 1.8. The stress is a sum of parabolas along the way, so that no step below twice the way can raise it, and staying inside the frame cannot either. The best of six beginnings is taken; a map that is drawn again begins where the last one ended, so that nobody loses their way. What is left of the stress stands in the title as `off by`: how much the flat map lies.

**The land.** A program is a hill with the height of its CPU on a logarithmic scale; two that are tied share a ridge. The contour lines run at 2, 5, 10, 25, 50, 100, 200 … percent of a core. Marching squares[^mc] finds them cell by cell, and Braille dots draw them, so the map can be read without any colour. Colour adds a tint for each range, and light from the upper left.

**Accuracy.** In 20 synthetic worlds with 21 programs each, 14 pairs among them that belong together and 196 that do not, some of those slow, some with the same busy half hour:

| Past | Pairs found, of 280 | False ones |
|---|---:|---:|
| 5 minutes | 94 | 0 |
| 10 minutes | 192 | 0 |
| 30 minutes | 279 | 0 |
| 1 hour | 280 | 0 |
| 2 hours | 280 | 0 |

These worlds were not looked at while the rules were made. The plan had asked for 95% of them in ten minutes; it is 69%. On seven recordings of a Mac at work nobody knows the truth, but it can be asked whether the first half of a recording says the same as the second: of 21 pairs from first halves whose programs were on both maps, 16 were found again.

**Cost.** Nothing while the map is closed, but for the names of the parents of programs at work. A map of the demo from 600 samples takes 3.4&nbsp;ms, one of 24 programs and two hours 16&nbsp;ms, measured on a busy machine; it is made when the map is opened and once in a while after that. A frame of 120&nbsp;×&nbsp;36 with the map takes 0.67&nbsp;ms, and 0.29&nbsp;ms without.

**Tests.** Property tests hold every correlation at every shift against its definition, and every step of the layout against the stress before it. Others hold that chances are as rare as they say, that a single pair is found among 276, that clocks and busy hours tie nobody, that the jobs of a slow timer tie at most one map in forty, that the map stays where it was, that contour lines run at their height, and that writing on the land can be read, in 24-bit colour and in 256.

**Limits.** To move together is not to cause ([Known limits](../README.md#limit-atlas)). To find out who is behind it, [make an experiment](../README.md#experiments).

## Lulls

<sub>In short, with the figure: [README](../README.md#lulls)</sub>

**Why.** Backups, test suites and indexing have to be done today, but not now. `nice` lets others go first, but the job still runs beside them; `at` waits for an hour that somebody guessed. Neither knows what the machine will be doing. omni has watched it.

**Principle.** The job needs some steps of work, and there are more steps than that until the deadline. In each one it runs, and is in the way of what the others use, or it rests. Whether this lull is good enough depends on those to come. Under habits $`P`$, the chance that a load of level $`\ell'`$ follows one of level $`\ell`$, the question has an exact answer, worked out from the last step to the first:[^bellman]

```math
V_n(w, \ell) = \min \begin{cases}
\sum_{\ell'} P(\ell' \mid \ell)\,\big[\,c(\ell') + V_{n-1}(w-1, \ell')\,\big] & \text{run} \\[4pt]
\rho + \sum_{\ell'} P(\ell' \mid \ell)\, V_{n-1}(w, \ell') & \text{rest}
\end{cases}
```

Here $`n`$ steps and $`w`$ of work are left, and $`c`$ is what the others use at that level. With $`w = n`$ there is no choice, so the deadline is kept whatever the habits say. Beginning and interrupting cost half a second of a whole machine each, which the formula leaves out. $`\rho`$ is the price of waiting: to put the job off to the last moment has to save at least two hundredths of the machine. Loads below 5% count as 5%, for nobody notices the job there.

**Habits and the next minute.** Up to 256 steps, twelve levels, and before anything was seen the belief that things most likely stay as they are. The habits know how often a lull comes, but not that this one ends in ten seconds. The [forecast](../README.md#the-forecast) does. So omni weighs every way through its 60 samples, and values what is left at the end of them by the plan. The plan is solved anew after every thirty-second part of the time, with what was learned since. `--learn` begins with the habits of a recording.

**What counts as others.** The job must not get in its own way: a build that takes the whole machine would pause itself. Its processes are followed from parent to child and taken out of the load. A build is mostly made of processes that live for less than a sample and are in no list. What they use shows in the total, though, as a part that no process accounts for. Whatever goes beyond the usual size of that part is shared out as the newly begun processes in the list are, between the job and the rest.

**Who keeps the promise.** Not the screen. A terminal that nobody reads makes any program wait, and then nobody would decide any more. So with every decision to rest goes the time at which that has to end, to a thread that does nothing but look after the job. If it hears no more until then, it runs the job by itself. And should omni be killed, the [warden](../README.md#experiments) wakes whoever it holds.

**The job.** In a script it is as if omni were not there: input, output and exit status are the job's own, and omni's remarks go to standard error. With a screen the job writes into files without a name, readable by nobody else, until <kbd>q</kbd> leaves the screen; from then on all of it goes to the terminal, and the job goes on finding its lulls. Ctrl-C there, or a signal, ends the job and everything it began, awake.

**Accuracy.** `--rehearse` begins the job at twelve moments of a recording and asks what others used while it ran. Every line but the last decides without knowing what comes; the last one knew everything. In 80 made-up days of six hours, a job of ten minutes had an hour. In three groups of 20, others come and go at random, every 30&nbsp;s, 2 or 10 minutes on average; the fourth is the demo with 20 seeds:

| Others then used | 30&nbsp;s | 2&nbsp;min | 10&nbsp;min | demo |
|---|---:|---:|---:|---:|
| At once | 39.3% | 38.3% | 41.3% | 30.1% |
| At the last moment | 39.5% | 39.0% | 39.9% | 30.1% |
| Whenever below 20% | 12.0% | 10.3% | 12.8% | 11.6% |
| **omni** | 11.9% | 9.1% | 13.3% | 11.5% |
| The best there was | 5.8% | 5.4% | 9.4% | 10.0% |
| Interruptions, 20% rule | 39.7 | 25.1 | 18.2 | 11.8 |
| Interruptions, omni | 20.2 | 7.4 | 8.5 | 10.8 |

So the simple rule is hard to beat where 20% happens to be the right number: omni meets about the same load, a little less in three groups and a little more in one, with fewer interruptions. On seven recordings of a Mac at work it was like this:

| Work, time for it | At once | Below 20% | omni | The best |
|---|---:|---:|---:|---:|
| 10&nbsp;min in 1&nbsp;h | 60.7% | 61.8% | **54.4%** | 46.8% |
| 5&nbsp;min in 30&nbsp;min | **53.1%** | 63.1% | 61.8% | 42.1% |
| 10&nbsp;min in 45&nbsp;min | 74.1% | 60.9% | **52.1%** | 43.5% |
| 1&nbsp;min in 5&nbsp;min | 41.3% | **21.1%** | 24.3% | 18.1% |
| 1&nbsp;min in 5&nbsp;min | 32.3% | **21.5%** | 23.0% | 18.6% |
| 1&nbsp;min in 5&nbsp;min | 49.6% | **16.6%** | 20.4% | 15.2% |
| 1&nbsp;min in 4&nbsp;min | 33.7% | **15.5%** | 18.1% | 15.1% |

Where the machine is seldom below 20% the rule finds nothing and ends at the last moment, and omni wins by 7 and 9 points. On the four short recordings the rule wins by 2 to 4, with two to ten times as many interruptions. On the second one everybody who waited lost: it got busier. The recordings were looked at while the prices above were chosen; the 80 days were not.

**Cost.** The largest plan, 256 steps of which half are work, took 11–20&nbsp;ms and is made 32 times at most; one decision takes 13–27&nbsp;µs. A frame of 200&nbsp;×&nbsp;60 with the panel took 2.0&nbsp;ms, and 1.4&nbsp;ms without, on a Mac under a load average of 20–50. Without `--lull` none of this runs.

**Tests.** In small problems the plan is worth exactly what it says, and no rule drawn at random does better. No deadline is missed, whatever the load does, whatever the habits say and however unevenly the samples come. Real processes are paused, woken, killed and left alone, with `ps` as the witness: a job sleeps while it is told to, wakes when omni goes, runs on its own when nobody says anything, and takes its children along when it ends.

**Limits.** The promise is about starting in time: if the job takes longer than you said, it ends later than you wanted ([Known limits](../README.md#limit-lull)).

[^bh]: Y. Benjamini and Y. Hochberg, "Controlling the False Discovery Rate: A Practical and Powerful Approach to Multiple Testing", _Journal of the Royal Statistical Society, Series B_ 57(1), 1995.
[^fft]: J. W. Cooley and J. W. Tukey, "An Algorithm for the Machine Calculation of Complex Fourier Series", _Mathematics of Computation_ 19(90), 1965.
[^pot]: A. C. Davison and R. L. Smith, "Models for Exceedances over High Thresholds", _Journal of the Royal Statistical Society, Series B_ 52(3), 1990.
[^smacof]: J. de Leeuw, "Applications of Convex Analysis to Multidimensional Scaling", in _Recent Developments in Statistics_, North-Holland, 1977.
[^mc]: W. E. Lorensen and H. E. Cline, "Marching Cubes: A High Resolution 3D Surface Construction Algorithm", _Computer Graphics_ 21(4), 1987. In two dimensions the cubes are squares.
[^pelt]: R. Killick, P. Fearnhead and I. A. Eckley, "Optimal Detection of Changepoints With a Linear Computational Cost", _Journal of the American Statistical Association_ 107(500), 2012.
[^bellman]: R. Bellman, _Dynamic Programming_, Princeton University Press, 1957.
