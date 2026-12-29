"""Scores omni's CPU forecasts against six simpler methods, with and without omni's guard.

    python3 forecast_rivals.py PREFIX.csv PREFIX.bands.csv

The two files come from the capture tool (cargo run -r -- bands FILE.omni PREFIX). Same rule as
omni --backtest: horizons 1-60, forecasts from sample 120, memory 600, score = width + 20 x miss.
"guarded" gives a method omni's own guard (balance 200, +1 per hit, -9 per miss, cap 1800).
Seasonal: the period is the lag of 20-300 with the highest autocorrelation in the last 600 samples;
the forecast repeats the last cycle, or the median of the last eight. Needs NumPy; a run takes minutes.
"""
import sys
import numpy as np

H, FULL, MEM = 60, 10_000.0, 600
x = np.loadtxt(sys.argv[1]); n = len(x)
hs = np.arange(1, H + 1)


def period(y):
    y = y - y.mean(); m = len(y); f = np.fft.rfft(y, 2 * m); ac = np.fft.irfft(f * np.conj(f))[:m]
    top = min(300, m // 2)
    return None if top <= 21 or ac[0] <= 0 else 20 + int(np.argmax(ac[20:top] / (m - np.arange(20, top))))


def seasonal(cycles):
    def f(t):
        if t < 119: return None
        y = x[max(0, t + 1 - MEM): t + 1]; p = period(y); m = len(y)
        if p is None: return None
        i = m - 1 + hs - p * np.ceil(hs / p).astype(int)
        idx = i[None, :] - p * np.arange(cycles)[:, None]
        v = np.where(idx >= 0, y[np.maximum(idx, 0)], np.nan)
        return np.nanmedian(v, axis=0)
    return f


def smoothed():
    a = 2 / 46; s = [x[0]]
    for v in x[1:]: s.append(s[-1] + a * (v - s[-1]))
    return lambda t: np.full(H, s[t]) if t >= 29 else None


def ar(p=5):
    state = {}
    def f(t):
        if t < 29: return None
        if "c" not in state or t % 5 == 0:
            y = x[max(0, t - 599): t + 1]
            a = np.column_stack([np.ones(len(y) - p)] + [y[p - 1 - k: len(y) - 1 - k] for k in range(p)])
            state["c"] = np.linalg.lstsq(a, y[p:], rcond=1e-8)[0]
        c, past, out = state["c"], list(x[t - p + 1: t + 1]), []
        for _ in range(H):
            v = min(max(c[0] + sum(c[1 + k] * past[-1 - k] for k in range(p)), 0.0), FULL); past.append(v); out.append(v)
        return np.array(out)
    return f


def constant(t): return np.zeros(H) if t >= 29 else None
def now(t): return np.full(H, x[t]) if t >= 29 else None


def run(points, guarded, sample):
    """sample(t) -> list of H arrays a band is cut from, or None for the method's own errors."""
    err = np.full((MEM - H, H), np.nan); bal = np.full(H, 200); cnt = np.zeros(H, int)
    lo_, hi_ = np.zeros((n, H)), np.full((n, H), FULL); pts = [None] * n
    for t in range(n):
        o = t - hs; ok = o >= 0
        for j in np.nonzero(ok)[0]:
            if pts[o[j]] is None: continue
            hit = lo_[o[j], j] <= x[t] <= hi_[o[j], j]
            if guarded: bal[j] = min(1800, bal[j] + (1 if hit else -9))
            err[cnt[j] % (MEM - H), j] = x[t] - pts[o[j]][j]; cnt[j] += 1
        m = points(t); pts[t] = m
        if m is None: continue
        src = np.sort(err, axis=0) if sample is None else None
        for j in range(H):
            if bal[j] <= 0: continue
            if sample is None: c = min(cnt[j], MEM - H); s = src[:c, j]
            else: s = np.sort(sample(t, j + 1)); c = len(s)
            if c < 12: continue
            q = np.array([bal[j] / 4000, 1 - bal[j] / 4000]) * (c - 1)
            i = np.minimum(q.astype(int), max(c - 2, 0)); lo, hi = s[i] + (q - i) * (s[i + 1] - s[i])
            lo_[t, j], hi_[t, j] = min(max(m[j] + lo, 0), FULL), min(max(m[j] + hi, 0), FULL)
    return lo_, hi_


def score(lo, hi):
    out = np.full((n, H), np.nan); held = out.copy(); full = out.copy()
    for h in hs:
        o = np.arange(120, n - h); y = x[o + h]; a, b = lo[o, h - 1], hi[o, h - 1]
        out[o, h - 1] = (b - a + 20 * (np.maximum(a - y, 0) + np.maximum(y - b, 0))) / 100
        held[o, h - 1] = (a <= y) & (y <= b); full[o, h - 1] = (a <= 0) & (b >= FULL)
    return out, held, full


values = lambda t, h: x[max(0, t + 1 - MEM): t + 1]
def changes(t, h):
    y = values(t, h); return y[h:] - y[:-h] if len(y) > h else y[:0]

lo, hi = np.zeros((n, H)), np.full((n, H), FULL)
b = np.loadtxt(sys.argv[2], delimiter=",", dtype=np.int64)
lo[b[:, 0], b[:, 1] - 1], hi[b[:, 0], b[:, 1] - 1] = b[:, 2], b[:, 6]
systems = {"omni": (lo, hi)}
for g in (True, False):
    tag = "guarded" if g else "plain"
    systems[f"usual range, {tag}"] = run(constant, g, values)
    systems[f"usual change, {tag}"] = run(now, g, changes)
    systems[f"smoothed + own errors, {tag}"] = run(smoothed(), g, None)
    systems[f"AR(5), {tag}"] = run(ar(), g, None)
    systems[f"seasonal, last cycle, {tag}"] = run(seasonal(1), g, None)
    systems[f"seasonal, median of 8, {tag}"] = run(seasonal(8), g, None)

rng = np.random.default_rng(1); base = None
print(f"{n} samples · held · score · score relative to omni with a 95 % block-bootstrap interval (blocks of 300 origins) · share of bands that are the whole scale")
for name, (a, c) in systems.items():
    s, held, full = score(a, c)
    if base is None: base = s
    w = np.nansum(s, 1), np.nansum(base, 1); blocks = [np.arange(i, min(i + 300, n)) for i in range(120, n, 300)]
    sums = np.array([[w[0][k].sum(), w[1][k].sum()] for k in blocks])
    pick = rng.integers(0, len(blocks), (4000, len(blocks))); r = sums[pick].sum(1); r = r[:, 0] / r[:, 1]
    lo95, hi95 = np.quantile(r, [0.025, 0.975])
    print(f"{name:34} {100 * np.nanmean(held):5.1f}% {np.nanmean(s):6.1f}  {np.nanmean(s) / np.nanmean(base):5.2f} [{lo95:.2f}, {hi95:.2f}]  {100 * np.nanmean(full):4.1f}%")
