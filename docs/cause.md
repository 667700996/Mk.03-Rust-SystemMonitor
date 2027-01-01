# What a program causes

This page is the long version of two sections of the README. One finds out what a program does to others, by pausing it at moments that coins decide. The other takes a program out of the past, and says how far the samples go in telling what would have been.

- [Experiments](#experiments)
- [Without a program](#without-a-program)

## Experiments

<sub>In short, with the figure: [README](../README.md#experiments)</sub>

**Why.** Two programs that are busy together may have nothing to do with each other: perhaps a third drives both, or the clock does. No amount of watching settles that. Pausing one of them does, if the moment of the pause was not chosen for a reason.

**Principle.** An experiment has ten pairs of stretches, one with the program and one without. A coin decides which half comes first.[^fisher] If the program does nothing to the others, the coin alone gave every difference its sign, so all 2¹⁰ patterns of signs were equally likely, whatever else the machine was busy with. omni applies every one of them and counts:

```math
p = \frac{1}{2^{10}} \sum_{\varepsilon \in \{-1,1\}^{10}} \Big[\, \max_{k} T_k(\varepsilon d_k) \ge T_j(d_j) \Big]
\qquad
T(d) = \frac{|\sum_i d_i|}{\sqrt{\sum_i d_i^2}}
```

Here $`d_j`$ holds the ten differences of program $`j`$. Taking the largest of all programs in every pattern holds the chance of _any_ false alarm at 5%, however many are watched and however they hang together.[^maxt] The interval comes from the same coins: the means of all 1,023 groups of pairs, sorted, divide the line into parts that a steady effect falls into equally often,[^hartigan] so leaving out the outer ones misses it in at most 5% of trials.

Three rules keep the measurement honest:

- **No peeking.** While it runs, the card shows a dot per pair and no verdict. Whoever stops when it looks good finds what they hoped for.
- **Nothing leaks from one stretch into the next.** The first second after a change is thrown away. A list of processes covers the time since the one before, so it only counts if that whole time lay inside the stretch.
- **What is disturbed has no verdict.** If the program ends, the laptop sleeps or a pause fails, the experiment is given up and says why.

**Structure.** A process stopped with `SIGSTOP` stays stopped until somebody sends `SIGCONT`, so omni never stops anything itself. A second, small omni does, the _warden_: it holds whom it is told to, with every descendant, and lets go when it is told to, when its time is up and when the pipe from omni closes, which the kernel sees to however omni ends. If the warden is killed, omni lets go in its place. If both are killed at once, a note in the temporary folder tells the next omni whom to release.

What happens while omni keeps a program paused is its own doing. The journal says "while omni paused …" beside every surge and every broken law of such a stretch, and the lane of a law counts those breaks apart: `3× +2 by pause`. This covers what is measured during a pause. What follows one, such as a program catching up, is not told from the machine's own.

**Cost.** Judging 25 outcomes took about 0.5&nbsp;ms and 105 about 6&nbsp;ms, once per experiment, on a Mac under a load average of 60–95. The warden sleeps unless it is spoken to.

**Tests.** Property tests go through every way the coins could fall, not a sample of them: false alarms and missed intervals are never more frequent than promised, on any data. Others find a planted effect under noise more than twenty times its size, and fail when one of the rules above is taken out. Tests on real processes kill omni's side, the warden and both, and check with `ps` that the paused process runs again.

**Limits.** Ten pairs show large effects, not small ones: "not shown" is not "none". The interval assumes that the effect is the same every time. A program that catches up after a pause does more between the pauses than it usually would; omni says so when it can compare with the time before ([Known limits](../README.md#limit-experiments)).

## Without a program

<sub>In short, with the figure: [README](../README.md#without-a-program)</sub>

**Why.** A list sorted by CPU says who is busy, not who made the difference. "Would this law have been kept without the build?" is a question about a past that never was. It has a right answer only where the samples settle it, and the honest reply elsewhere is how far they go.

**Principle.** Economists call it partial identification:[^manski] do not assume what you cannot see, and report the range that is left. For the CPU of the whole machine, in percent of a core, with $`T`$ measured, $`P`$ used by the program and all it started, $`C`$ caused by it in others, $`U`$ in no row and $`L`$ put off:

```math
T - P - C_{\max} - U - L \;\le\; \text{CPU without it} \;\le\;
\begin{cases} T & \text{if the machine was full} \\ T - P - C_{\min} & \text{otherwise} \end{cases}
```

Each term is a way to be wrong that a plain subtraction hides:

- **Time that is in no row** ($`U`$). Programs that start and end between two lists leave no trace in them, and some may not be looked into. Whatever the machine used beyond the sum of its rows may have been this program.
- **A full machine.** From 95% on, others may have waited for the cores it held. They could have used all of what it left, and would have been done with it sooner, so as much work may be missing from the samples after it ($`L`$).
- **What it causes** ($`C`$). Its row does not show what it made others do. If you have made an [experiment](#experiments) with it, the interval found there is taken away too, in proportion to how busy it was.
- **Memory and what lasts.** How much of its memory it shared is not known, nor what was swapped out for it. Heat, load and swap outlast a program, so from its first sample on they are only known to be no higher than measured; memory has a range, too.

A law is then judged twice by the same machinery as ever. Negations already stand inside the comparisons, so every comparison knows which end of a range is good for the law. One judge reads the worst ends and one the best.[^moore] If even the worst holds, the law would have been kept, whatever the truth was. No sampling, no probabilities.

**Structure.** The program is every process of that name with everything below it, including children that have outlived their parents. The answer begins with the samples that are kept one by one, at most 3,600. It grows with every new one, and old ones are kept in ever coarser steps, as in [deep time](../README.md#deep-time). In the charts, amber hatching is gone for certain, dense hatching in the chart's own colour may be there or not, and solid stays. The two patterns differ without colour as well.

**Cost.** Going back through 600 samples of the demo with four laws took 1.2&nbsp;ms, and drawing a 120×36 frame no measurable time more. The largest case tried, 3,600 samples of 1,000 processes, took 0.2–0.3&nbsp;s, and about 1.1&nbsp;s with ten laws about programs; omni stands still for that long when <kbd>w</kbd> is pressed or a law is added. (On a Mac, under a load average of 13–40.)

**Tests.** A property test draws random laws, random ranges and random readings inside them, and checks at every sample that what holds for certain holds, and that what holds is held possible. Others go through the ways to be wrong one by one: a compiler that is never listed, a worker that catches up, an orphan, a server whose load was caused, a machine that stays warm. Taking any one of these rules out makes a test fail.

**Limits.** The bounds rest on the readings and on a few assumptions, such as that nobody else would have acted differently. A law that multiplies two readings, or divides by one, gets no answer ([Known limits](../README.md#limit-without)).

[^fisher]: R. A. Fisher, _The Design of Experiments_, Oliver and Boyd, 1935, chapter III.
[^hartigan]: J. A. Hartigan, "Using Subsample Values as Typical Values", _Journal of the American Statistical Association_ 64(328), 1969.
[^maxt]: P. H. Westfall and S. S. Young, _Resampling-Based Multiple Testing: Examples and Methods for p-Value Adjustment_, Wiley, 1993.
[^manski]: C. F. Manski, "Nonparametric Bounds on Treatment Effects", _American Economic Review_ 80(2), 1990.
[^moore]: R. E. Moore, _Interval Analysis_, Prentice-Hall, 1966.
