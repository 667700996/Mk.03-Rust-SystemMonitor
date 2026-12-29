"""Loosens the clock of a synthetic series, for forecast_rivals.py.

    python3 loosen_clock.py PREFIX.csv MAX_REMOVED SEED > loose.csv

Each 75-sample cycle loses 0..MAX_REMOVED of its idle samples (CPU under 40 %), chosen at random, so the
bursts keep their shape and noise but no longer come at a fixed interval."""
import sys
import numpy as np
x = np.loadtxt(sys.argv[1]); rng = np.random.default_rng(int(sys.argv[3])); out = []
for i in range(0, len(x), 75):
    c = x[i:i + 75]; idle = np.nonzero(c < 4000)[0]
    k = min(int(rng.integers(0, int(sys.argv[2]) + 1)), len(idle))
    out.append(np.delete(c, rng.choice(idle, k, replace=False)))
np.savetxt(sys.stdout, np.concatenate(out), fmt="%d")
