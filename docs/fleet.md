# Several machines, in one order

This page is the long version of [Several machines](../README.md#several-machines) in the README: how the others are asked, what can be said about which event came first, and what a far machine can and cannot do.

**Why.** What goes wrong between machines is a question of order. Did the database slow down because of the web server, or the web server because of the database? Two curves side by side invite an answer, but it is only as good as two clocks and two lines.

**The line.** There is no server, no port and no protocol of omni's own. omni starts `omni --pipe` through ssh, or whatever a `!` stands before, and that writes [a recording](../README.md#-the-omni-session-format) to its standard output, as it would into a file. The model that makes recordings small makes the line cheap. Every byte that goes the other way asks for one sample, so whoever watches sets the pace, and nobody who owes an answer is asked again. When the pipe closes, the far omni is done.

**Rounds.** Everybody is asked at the same moment, and that round is one place on all the charts. Whoever is slow, silent or gone leaves a gap there and holds nobody up; the reason, in the words of ssh, stands in its card, with the time of the next attempt.

**The order.** What a far clock says is not used for it. A sample was taken after its question left and before its answer came, and both of these times are read from this machine's clock. An event found in it began before the answer. How long before? CPU load is the mean since the sample before, and that one may have hidden the beginning; so it began after the question for the one _before that_ was sent. A detector that kept quiet for a while, because it had just spoken, says for how many samples it did, and the range begins that much earlier. If two such ranges do not overlap, one came first and the distance is known within limits, as in Marzullo's way of keeping time.[^marzullo] If they do, the journal says "too close to tell". If a machine was busy from the first sample on, nobody knows since when, and nothing is said.

**The clocks.** One exchange also tells how far the other clock is off, to within the time that question and answer took. The card shows it, and it is true whatever was done to that clock before. What all exchanges have in common is much narrower. It is kept only to be contradicted: if one day nothing is left of it, somebody has set the clock, and the journal says when. omni's own clock never goes back. If this machine slept in between, no distance is claimed across that time.

**Laws between machines.** Round by round, each reading comes from the machine it names. An answer that comes after the next round has begun does not belong to its round any more; it is drawn, but it counts for no law. A machine that gave no answer has no reading, and what was not measured neither breaks a law nor proves it. So no law is ever broken by two things that did not happen together.

**What a far machine can do to yours.** It is asked, and it answers; no key of omni sends it anything else, so signals and experiments are refused there. What it says is not trusted: control characters never reach the terminal, times from the far future are cut off, and of more than 4,096 programs the busiest are kept. A line that is lost is tried again after 1 to 30 seconds. When omni ends, it asks what it has started to end, and makes it end if it does not.

**Cost.** Watching a Mac with `--pipe` at one sample a second took 7&nbsp;KB for the first answer and 118&nbsp;bytes on average for each after that, before ssh adds its own. The far omni used 4.3% of a core for it. The near one, watching 16 fictional machines, used 1.1% of a core and 40&nbsp;MB; one frame of that view took 0.21&nbsp;ms, and taking in a whole round 9.4&nbsp;ms, with a load average of 27.

**Tests.** Property tests let machines with wrong clocks, crooked lines, gaps and hidden beginnings do work whose true start is known to the millisecond; no range may miss it and no order may be wrong. Another sets a far clock again and again and checks everything said about it. The tests of the line start real processes that hang, die, talk too much, do not read, or leave children behind. A third kind of random session drives the view.

**Limits.** An order can only be as fine as the interval, and omni has to be installed on both ends ([Known limits](../README.md#limit-machines)).

[^marzullo]: K. Marzullo, _Maintaining the Time in a Distributed System_, PhD thesis, Stanford University, 1984.
