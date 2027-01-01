# Laws, written and unwritten

This page is the long version of two sections of the README: how omni judges a law that you write, and how it finds the ones that nobody has written down. The words of the language are in the README, under [The language](../README.md#the-language).

- [Laws over time](#laws-over-time)
- [Unwritten laws](#unwritten-laws)

## Laws over time

<sub>In short, with the figure: [README](../README.md#laws-over-time)</sub>

**Why.** An alarm at "CPU over 80%" fires during every healthy build. What people mean is a sentence with time in it: busy is fine, as long as it is over within a minute. Such a sentence can be written down, checked against everything omni remembers, and kept.

**Principle.** The language is metric temporal logic.[^mtl] omni does not only say whether a law held but by how much, its _robustness_:[^robust] the distance of the deciding reading from its limit, here as a share of the larger of the two, so that percent and bytes can be compared. "And" takes the smaller margin of its two sides, "or" the larger, `for` the smallest of a span and `within` the largest:

```math
\rho(\varphi \text{ within } w,\ t) = \max_{t \le s \le t+w} \rho(\varphi, s)
\qquad
\rho(\varphi \text{ for } w,\ t) = \min_{t-w \le s \le t} \rho(\varphi, s)
```

Three rules decide the rest:

- **Nothing is guessed.** A verdict about the next minute waits for that minute. For every open one omni works out the best and the worst it can still become. Where the two agree, it is settled early: a broken law is news at the first sample that makes it certain.
- **What was not measured breaks no law, and proves none.** That covers a silent sensor and the time before the first sample. It also covers a laptop that slept: after a gap of more than five times the usual step, or a clock that was set back, the open verdicts are closed as untested and the law starts anew.
- **A law that was never tested says so.** `a -> b` is only tested where a holds. If that never happens, the report says "untested", not "kept".

**Structure.** Every law has a lane that shares the CPU chart's time axis: green where it held, amber where it had less than a tenth to spare, red where it was broken, a thin line where it was untested. Past now, a dotted line runs to the ◇ at which the oldest open verdict is due. A break is an event in the journal, with the reading that caused it and, if a CPU surge came just before, the program behind that ([Anomaly detection](../README.md#anomaly-detection)). <kbd>1</kbd> … <kbd>9</kbd> walk back through the breaks of a law. A law keeps its number when another one is repealed, and up to 9 no number is given twice. Readings are held to their own kind: `mem < 8GiB` is refused, because `mem` is a percentage.

**Cost.** Each time word is a sliding minimum or maximum in a monotonic queue, so its cost per sample does not grow with the span, and its memory is one entry per sample inside it. A law with two spans of a minute costs 0.09–0.19&nbsp;µs per sample. Working out the best and worst case of 60 open verdicts takes 7–12&nbsp;µs. That work does grow with their number, so for long spans it is done less often. A law with more than 50,000 verdicts times parts open is not looked at early at all, and its breaks are told when they are due.

**Tests.** A property test writes down the meaning of a law as plainly as possible, with loops over all samples, and compares it with the monitor on random laws, readings, gaps and clock set-backs: verdict, margin, witness, and that what was once certain never changes. Another reads every law back from its own text. A fuzz target feeds arbitrary text. The suite also checks that a law laid down late judges the past as if it had always been there.

**Limits.** Laws speak about what omni samples, once per sample: a spike between two samples is not seen, and a span shorter than the interval holds only one of them. Names of programs are matched exactly, by the name the system reports ([Known limits](../README.md#limit-laws)).

## Unwritten laws

<sub>In short, with the figure: [README](../README.md#unwritten-laws)</sub>

**Why.** A law is only as good as its numbers, and nobody knows them. How long may a build take here? How much memory does the editor hold on a normal day? The answer lies in what the machine has done so far. Taking the highest value is easy; the hard part is to say which of a thousand such sentences mean something, and how far to trust them.

**The blank.** A `?` may stand for one side of a comparison or for a time span. There a law can only become easier to keep as the value grows, or only harder, whatever surrounds it: `not` and the left of `->` turn the direction around, nothing else does. So all values that the past has kept lie on one side of one value, and halving finds it in some fifteen steps, with the monitor itself as the judge.[^pstl] The values have three digits, as a person would write them, from kilobytes to a day.

**At work or at rest.** For every program omni looks for the level that divides its CPU use into two groups with the least variance within them.[^otsu] If the two groups do not explain four fifths of the variance, it is neither on nor off, and nothing is said about its work. From the times at which it is on follow the sentences: its work is over within so long, comes back within so long, never uses more than so much, and never holds more memory.

**Who is behind it.** `cpu > 47 -> rustc > 380` names the program that is never missing when the CPU is busy. It must use at least twice what it uses at rest, and a tenth of the busy CPU.

**Who works together.** Whether one program brings another along is asked of every pair, and among hundreds of pairs some agree by luck. So one past is moved against the other in time, by every number of samples there is. The share of shifts at which they would agree as well is the chance $`p`$ that it was luck, also for two that keep to a clock. Of the pairs that are left, sorted by that chance, the first $`k`$ count for which

```math
p_{(k)} \le 0.1 \cdot \frac{k}{\text{pairs}}
```

and at most a tenth of what is claimed can be expected to be flukes.[^bh] In addition each half of the past has to agree by itself, because two programs that merely share a busy hour look like friends as well.

**How much room.** The first half of the past writes the laws, and the second one tries them. The unit is the distance between the usual value and the most extreme one. A law that needed more than twice that was not kept but changed, and goes. The others say what limits like these need: the room is the need that nine in ten of them did not exceed, as in conformal prediction.[^conformal] Then every limit is drawn anew around all of the past with that room, and rounded outwards to two digits. The panel says all of it: how many were written, how many stood, and the room.

**The last word.** Every law except those about a program's memory is judged by all of the past once more, by the monitor, and left out if it was broken. Limits of memory lie beyond the highest value seen.

**Accuracy.** Laws found in the first two thirds of a past were judged by its last third. In twenty hours of the demo, with twenty seeds, 11 of 315 were broken. They are not spread evenly: 10 of them are among the 32 about two programs, or a program and the CPU, whose limits have the least to go by. In five recordings of a Mac at work it was 1 of 38, but one of them, cut into shorter overlapping pieces, broke 13 of 80. Among programs that keep to a clock and have nothing to do with each other, 7 of 200 machines showed a false pair at worst.

**Cost.** Taking in a sample takes 13–33&nbsp;µs with 900 to 2,000 processes. Looking for laws in the 7,200 samples that a live omni remembers takes about 10&nbsp;ms if 24 programs are busy, and happens when the panel is opened and once in a while as long as it is open. A `?` takes 2–17&nbsp;ms a key with 7,200 samples.

**Tests.** Property tests compare the halving with every value of the scale, the two groups with every other level, and the count of shifts with a count by hand. Others hold that mined laws are kept by the recording they come from, that strangers and clocks are not called friends, that work which takes ever longer gives no law, that a laptop asleep is nobody's work, and that odd names survive the way into a file.

**Limits.** What was always so need not stay so, and what a law says is not why ([Known limits](../README.md#limit-customs)). To find out why, [make an experiment](../README.md#experiments).

[^pstl]: E. Asarin, A. Donzé, O. Maler and D. Nickovic, "Parametric Identification of Temporal Properties", Runtime Verification 2011, LNCS 7186.
[^otsu]: N. Otsu, "A Threshold Selection Method from Gray-Level Histograms", _IEEE Transactions on Systems, Man, and Cybernetics_ 9(1), 1979.
[^bh]: Y. Benjamini and Y. Hochberg, "Controlling the False Discovery Rate: A Practical and Powerful Approach to Multiple Testing", _Journal of the Royal Statistical Society, Series B_ 57(1), 1995.
[^conformal]: V. Vovk, A. Gammerman and G. Shafer, _Algorithmic Learning in a Random World_, Springer, 2005.
[^mtl]: R. Koymans, "Specifying Real-Time Properties with Metric Temporal Logic", _Real-Time Systems_ 2(4), 1990.
[^robust]: G. E. Fainekos and G. J. Pappas, "Robustness of Temporal Logic Specifications for Continuous-Time Signals", _Theoretical Computer Science_ 410(42), 2009.
