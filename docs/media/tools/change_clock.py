"""Gives a synthetic series another period, for forecast_rivals.py.

    python3 change_clock.py PREFIX.csv PERIOD > other.csv

The demo starts a build every 75 samples. A shorter period drops the end of every cycle's idle part, a
longer one fills it up with idle samples of other cycles, so the period stays exact and the noise real."""
import sys
import numpy as np
x = np.loadtxt(sys.argv[1])[20:]; period = int(sys.argv[2])  # each cycle now starts eight samples before its build
cycles = [x[i:i + 75] for i in range(0, len(x) - 74, 75)]; out = []
for i, c in enumerate(cycles):
    spare = np.concatenate([cycles[(i + k) % len(cycles)][38:] for k in (5, 11, 17, 23, 29, 31)])
    out.append(np.concatenate([c, spare])[:period] if period > 75 else c[:period])
np.savetxt(sys.stdout, np.concatenate(out), fmt="%d")
