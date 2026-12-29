# How the forecasts were tested

This page is the evidence behind [The forecast](../README.md#the-forecast) in the README: the rule, the recordings, every method compared, the results that went against omni, and the commands.

## The rule

- **What is scored.** The 90% band for total CPU, 1 to 60 samples ahead, for every forecast made after the first 120 samples. Methods learn from at most the last 600 samples.
- **Held.** The share of outcomes inside the band. The promise is 90%.
- **Score.** The width of the band in points of CPU, plus 20 times the distance of any miss from the nearer edge (Winkler's interval score for a 90% band). Lower is better. A band can only do well by being both narrow and right.
- **Guarded.** The method gets omni's own guard, so it keeps the same proved limit. "Plain" methods have no such limit.
- **Interval.** The score relative to omni's, with a 95% block-bootstrap interval over blocks of 300 forecasts. Above 1, omni is better.

The target was written down before any test recording was opened: a score at least 25% below that of the usual ±1.645σ band around a smoothed mean, on every recording. **On the first real recording omni missed it** (4.7% better at the first look, 10.7% after one revision which that recording prompted). On the second, scored once after that revision, it missed again: 7.0% better. The third, recorded for a later version, gave 8.1%.

## The methods

| Method | Its band |
|---|---|
| Usual range | the 5th to 95th percentile of the remembered values |
| Usual change | the same percentiles of the changes over the same number of samples, added to the present value |
| Smoothed ±1.645σ | an EWMA of span 45 and its variance; in `omni --backtest` only |
| Smoothed + own errors | the same mean, with percentiles of its own past errors |
| AR(5) | a fifth-order autoregression refitted every 5 samples, with percentiles of its own past errors |
| Seasonal, last cycle | the period with the highest autocorrelation; repeats the last cycle, with percentiles of its own past errors |
| Seasonal, median of 8 | the same period; the median of the last eight cycles |

## Synthetic load, by how strict its clock is

The demo machine starts a build every 75&nbsp;s. Seeds change its noise, not its timetable, so three seeds are a check for bugs rather than three kinds of machine. To test something new, the clock was changed. For other strict periods, idle samples were cut or added. For a loose clock, they were removed at random. All methods here are guarded; each cell has the results for seeds 201, 202 and 203, which were scored once, after the engine was frozen.

| Time between builds | omni | omni without its rhythm expert | Usual range | AR(5) | Seasonal, better of the two |
|---|---:|---:|---:|---:|---:|
| exactly 45&nbsp;s | **12.8 · 12.4 · 12.5** | 16.8 · 18.7 · 17.9 | 85.8 · 85.6 · 85.8 | 86.0 · 86.1 · 86.2 | 15.4 · 15.8 · 14.4 |
| exactly 75&nbsp;s | **14.7 · 15.1 · 14.7** | 30.4 · 32.1 · 32.1 | 86.0 · 85.6 · 86.1 | 86.6 · 86.7 · 86.6 | 17.0 · 15.9 · 15.7 |
| exactly 130&nbsp;s | **19.2 · 20.1 · 18.7** | 83.6 · 86.4 · 84.9 | 85.7 · 85.6 · 85.9 | 89.2 · 89.4 · 88.9 | 21.3 · 22.6 · 22.6 |
| 65–75&nbsp;s | 56.8 · 61.9 · 55.9 | **55.9 · 59.4 · 55.2** | 85.9 · 85.6 · 86.0 | 87.5 · 88.0 · 87.7 | 90.5 · 96.4 · 89.1 |
| 22–75&nbsp;s | 93.9 · 93.2 · 93.1 | 91.8 · 91.2 · 92.8 | **85.7 · 85.5 · 85.8** | 93.2 · 90.0 · 91.2 | 110.7 · 113.9 · 109.1 |

Four criteria were written down before these series were opened:

- **Strict clocks: better than the better seasonal forecast on all nine. Met.** The seasonal score is 5 to 27% higher. On six of the nine the 95% interval still includes no lead at all.
- **Loose clocks: at most 4% worse than without the new expert. Missed on one of six.** The six are 0.3 to 4.2% worse. An expert that is wrong costs a little belief each time it speaks.
- **Real load: at most 1% worse. Met, but nothing gained.** On a new recording of 1½ hours the score is 58.9 with and without the new expert. The two older recordings did not change either: on real load it has found nothing to repeat so far.
- **Held between 88 and 92%. Missed on the safe side.** With a build every 45&nbsp;s it held 92.1, 92.4 and 92.6%, so those bands could have been narrower. Everywhere else it held 90.1 to 91.8%.

Where nothing repeats, the usual range is still 8–10% better than omni.

## Real load

Three recordings of the same Mac at work, made with `omni -r`. They contain host and process names, so they are not in the repository; only their scores are here.

| Method | 2½ hours at 1&nbsp;Hz: held, score, relative | 51 minutes at 4&nbsp;Hz: held, score, relative | 1½ hours at 1&nbsp;Hz: held, score, relative |
|---|---|---|---|
| **omni** | 90.0% · **46.5** · 1 | 90.3% · **47.7** · 1 | 90.1% · **58.9** · 1 |
| Usual range, guarded | 90.1% · 50.9 · 1.09 [1.00, 1.20] | 90.5% · 51.9 · 1.09 [1.00, 1.20] | 90.1% · 67.9 · 1.15 [1.06, 1.28] |
| Usual change, guarded | 90.0% · 60.5 · 1.30 [1.21, 1.41] | 90.3% · 57.8 · 1.21 [1.15, 1.29] | 90.3% · 65.7 · 1.11 [1.01, 1.21] |
| Smoothed + own errors, guarded | 89.9% · 61.2 · 1.32 [1.23, 1.43] | 90.3% · 58.2 · 1.22 [1.14, 1.31] | 90.2% · 67.8 · 1.15 [1.03, 1.29] |
| AR(5), guarded | 90.0% · 56.6 · 1.22 [1.11, 1.35] | 90.2% · 53.0 · 1.11 [1.03, 1.20] | 90.2% · 65.2 · 1.11 [1.00, 1.24] |
| Seasonal, last cycle, guarded | 89.8% · 64.5 · 1.39 [1.29, 1.51] | 90.3% · 63.4 · 1.33 [1.25, 1.41] | 90.0% · 75.7 · 1.29 [1.09, 1.53] |
| Seasonal, median of 8, guarded | 89.6% · 64.5 · 1.39 [1.27, 1.53] | 90.2% · 65.3 · 1.37 [1.27, 1.49] | 89.9% · 78.6 · 1.33 [1.18, 1.53] |
| Usual range, plain | 85.3% · 46.9 · 1.01 [0.92, 1.10] | 85.9% · 47.2 · 0.99 [0.91, 1.07] | 78.8% · 63.0 · 1.07 [0.95, 1.22] |
| Usual change, plain | 86.3% · 56.2 · 1.21 [1.12, 1.30] | 87.6% · 57.0 · 1.19 [1.11, 1.28] | 85.3% · 69.5 · 1.18 [1.02, 1.34] |
| AR(5), plain | 85.2% · 46.4 · 1.00 [0.93, 1.08] | 85.4% · 48.2 · 1.01 [0.93, 1.10] | 83.6% · 60.0 · 1.02 [0.89, 1.17] |
| Smoothed ±1.645σ, plain | 78.6% · 50.0 | 79.9% · 53.4 | 76.4% · 64.1 |

- **What omni wins.** Among the methods that keep the 90% promise it has the lowest score on all three. The usual range scores 9 to 15% higher and AR(5) 11 to 22%. On the first two the interval against the usual range reaches down to 1.00, so that lead could be nothing.
- **What it does not win.** Two plain methods score the same as omni on the first two and 2–7% higher on the third, which is within the interval. They pay with the promise: they hold 79–86%.
- **Fewer empty answers.** Whole-scale bands, which are true and say nothing, are 3–5% of omni's and 13–26% of the other guarded methods'.
- **Memory.** omni's memory bands score 10.1, 8.6 and 9.2. On the first two the plain usual change (8.7 and 6.9) and the smoothed band (9.6 and 7.5) are better, on the third the plain usual range (8.8), though all of them hold less than 90%.
- **The order of events.** The 4&nbsp;Hz recording was opened first and led to one change, a guard that remembers more hits. Its figures above are therefore a second look; the first was 50.9. The engine was then frozen, and the 2½ hours were scored once. The 1½ hours came last and were scored once, with the version that has the rhythm expert.
- **One machine.** All three recordings come from one Mac. Nothing here says how the bands do on a server.

## What the program list is worth

The list of likely programs is judged by the CPU percentage it puts on the wrong program, against "the same as now". On the three seeds its error is 0.95–0.99 times that at 5 samples ahead, 0.24–0.29 at 15 and 30, and 0.13–0.14 at 60. On the Mac recordings the ratio is 1.00: the twins never earned the right to be shown there, so omni kept showing the present list.

## Checks on the engine

- **The bound.** In every run above, misses stayed under a tenth of the outcomes + 20 + 0.9&nbsp;h at each horizon h. A test plays an adversary who sees each band first and then moves outside it.
- **A second implementation.** The engine was written a second time, in Python, from its description. On 518,160 bands of two development recordings the two agree on every edge. On the 517,800 of the 2½ hours, two bands differ, by 0.01 points, and the count of misses is the same. That program is not in the repository.

## Run it yourself

`omni --backtest FILE` needs nothing else and scores any recording against five of the methods. The other methods and the intervals need Python and NumPy:

```sh
cargo run -r -p omni-collect --example synth -- s101.omni 3000 101
cd docs/media/tools/capture
cargo run -r -- bands ../../../../s101.omni /tmp/s101
cd ..
python3 forecast_rivals.py /tmp/s101.csv /tmp/s101.bands.csv
# the loosened clock: at most 10 or 53 samples removed per cycle
python3 loosen_clock.py /tmp/s101.csv 10 101 > /tmp/loose.csv
(cd capture && cargo run -r -- bands /tmp/loose.csv /tmp/loose)
python3 forecast_rivals.py /tmp/loose.csv /tmp/loose.bands.csv
# another strict clock: a build every 130 samples
python3 change_clock.py /tmp/s101.csv 130 > /tmp/slow.csv
(cd capture && cargo run -r -- bands /tmp/slow.csv /tmp/slow)
python3 forecast_rivals.py /tmp/slow.csv /tmp/slow.bands.csv
```
