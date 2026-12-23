"""Generates the README artwork in docs/media/.

    OMNI_FONT_DIR=…/JetBrainsMono-2.304/fonts/ttf python3 gen_assets.py <series.json> <out-dir>

`series.json` comes from `cargo run --release -- series series.json 240` in tools/capture: the CPU
history of the deterministic synthetic workstation (seed 42) and the samples its real anomaly detector
flagged. The banner draws those numbers; nothing in it is made up.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

from svgkit import DARK, LIGHT, advance, diamond, svg, text, wordmark

# Every figure on the stat cards, with the measurement it comes from (see .readme-work/FACTS.md).
STATS = [
    ("6.1×", "smaller recorded frames", "than frames encoded alone", "31 Mac frames, ≈790 processes"),
    ("≈4 %", "of one core: omni itself,", "live at 1 Hz, UI included", "11.5 min, ≈850 processes"),
    ("< 1 ms", "to lay out and diff a full", "200 × 60 frame, every widget", "--demo frame, Criterion, M4"),
    ("1.5 MiB", "stripped release binary:", "fat LTO, one codegen unit", "macOS arm64 build"),
    ("128", "tests: unit, property,", "end-to-end and doctests", "cargo test --workspace"),
    ("3", "libFuzzer targets on", "decoder, varints and search", "fuzz/fuzz_targets"),
    ("0", "lines of unsafe Rust:", "forbidden in the omni crates", "#![forbid(unsafe_code)]"),
    ("0", "dependencies in the", "no_std algorithm crate", "crates/omni-core"),
]

CPU = {"dark": ["#1E3A8A", "#06B6D4", "#5EE7FF", "#E0FBFF"], "light": ["#93C5FD", "#3B82F6", "#1E3A8A"]}
HEAT = {"dark": ["#111424", "#1E3A8A", "#06B6D4", "#FACC15", "#FF4D6D"],
        "light": ["#F0EDE6", "#BFDBFE", "#3B82F6", "#F59E0B", "#DC2626"]}

MOTION = (
    "@keyframes sweep{0%{transform:translateX(0)}100%{transform:translateX(var(--sweep))}}"
    "@keyframes pulse{0%,100%{opacity:1}50%{opacity:.35}}"
    "@keyframes breathe{0%,100%{opacity:.55}50%{opacity:1}}"
    ".cursor{animation:sweep 14s ease-in-out infinite alternate}"
    ".mark{animation:pulse 2.4s ease-in-out infinite}"
    ".idot{animation:breathe 3s ease-in-out infinite}"
    ".glow{animation:breathe 9s ease-in-out infinite}"
    "@media (prefers-reduced-motion:reduce){.cursor,.mark,.idot,.glow{animation:none}}"
)


def hex_to_rgb(h: str) -> tuple[int, int, int]:
    return int(h[1:3], 16), int(h[3:5], 16), int(h[5:7], 16)


def lerp_hex(stops: list[str], t: float) -> str:
    t = min(max(t, 0.0), 1.0) * (len(stops) - 1)
    i = min(int(t), len(stops) - 2)
    f = t - i
    a, b = hex_to_rgb(stops[i]), hex_to_rgb(stops[i + 1])
    return "#%02X%02X%02X" % tuple(round(x + (y - x) * f) for x, y in zip(a, b))


def gradient_def(gid: str, stops: list[str], x1=0, y1=1, x2=0, y2=0, units="objectBoundingBox", extra="") -> str:
    s = "".join(f'<stop offset="{i / (len(stops) - 1):.3f}" stop-color="{c}"/>' for i, c in enumerate(stops))
    u = f' gradientUnits="{units}"' if units != "objectBoundingBox" else ""
    return f'<linearGradient id="{gid}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}"{u} {extra}>{s}</linearGradient>'


def chart(p: dict, mode: str, data: dict, x0: float, y0: float, w: float, h: float, cols: int) -> str:
    """A Braille-style area chart of the demo CPU history, the per-core heat strip under it,
    the detector's anomaly marks, and a time-travel cursor that sweeps across both."""
    total = data["total"][-cols:]
    first_seq = len(data["total"]) - cols
    pitch = w / cols
    chart_h = h * 0.62
    heat_y = y0 + chart_h + 24
    cores = data["cores"]
    heat_rows = len(cores)
    cell_h = (h - chart_h - 24) / heat_rows
    out = [gradient_def(f"cpu-{mode}", CPU[mode], 0, y0 + chart_h, 0, y0, "userSpaceOnUse")]
    # Grid: dotted lines at 25 / 50 / 75 %, like the app's.
    for frac in (0.25, 0.5, 0.75):
        gy = y0 + chart_h * (1 - frac)
        out.append(f'<line x1="{x0}" y1="{gy:.1f}" x2="{x0 + w}" y2="{gy:.1f}" stroke="{p["border"]}" '
                   f'stroke-width="1" stroke-dasharray="1 5"/>')
    body, crest = [], []
    for i, v in enumerate(total):
        x = x0 + i * pitch + pitch / 2
        top = y0 + chart_h * (1 - v / 100)
        bottom = y0 + chart_h
        body.append(f"M{x:.1f} {bottom:.1f}V{top:.1f}")
        crest.append((x, top))
    out.append(f'<path d="{"".join(body)}" stroke="url(#cpu-{mode})" stroke-width="2.2" stroke-linecap="round" '
               f'stroke-dasharray="0 4.2" opacity="0.62" fill="none"/>')
    pts = " ".join(f"{x:.1f},{y:.1f}" for x, y in crest)
    out.append(f'<polyline points="{pts}" fill="none" stroke="url(#cpu-{mode})" stroke-width="2" '
               f'stroke-linejoin="round"/>')
    # Heat strip: one row per core, bucketed into a handful of colours so each bucket is one path.
    buckets: dict[str, list[str]] = {}
    hc = 2
    for r, series in enumerate(cores):
        vals = series[-cols:]
        for i in range(0, cols, hc):
            v = max(vals[i:i + hc])
            colour = lerp_hex(HEAT[mode], round(v / 100 * 16) / 16)
            buckets.setdefault(colour, []).append(
                f"M{x0 + i * pitch:.1f} {heat_y + r * cell_h:.1f}h{hc * pitch - 0.8:.1f}v{cell_h - 0.8:.1f}h{-(hc * pitch - 0.8):.1f}z")
    for colour, d in buckets.items():
        out.append(f'<path d="{"".join(d)}" fill="{colour}"/>')
    # Anomaly marks from the real detector, above the samples they flagged.
    for seq in data["cpu_marks"]:
        i = seq - first_seq
        if 0 <= i < cols:
            x, y = crest[i]
            # a downward triangle, as omni draws the mark (ui/widgets.rs: ▾)
            top = max(y - 20, y0 + 2)  # never above the chart, so never into the label row
            out.append(f'<path d="M{x - 6:.1f} {top:.1f}h12l-6 10z" fill="{p["crit"]}" class="mark"/>')
    # The time-travel cursor.
    cx = x0 + w * 0.18
    cursor = (
        f'<g class="cursor" style="--sweep:{w * 0.74:.0f}px">'
        f'<rect x="{cx - 7:.1f}" y="{y0 - 6}" width="14" height="{h + 14:.1f}" fill="{p["accent2"]}" opacity="0.16" rx="3"/>'
        f'<rect x="{cx - 1:.1f}" y="{y0 - 6}" width="2" height="{h + 14:.1f}" fill="{p["accent2"]}"/>'
        f'<rect x="{cx - 26:.1f}" y="{y0 + h + 8:.1f}" width="52" height="20" rx="10" fill="{p["accent2"]}"/>'
        + text("T−n", cx, y0 + h + 22, 12, p["bg"] if mode == "dark" else "#FFFFFF", "Bold", "middle")
        + "</g>"
    )
    out.append(cursor)
    return "".join(out)


def backdrop(p: dict, mode: str, w: int, h: int) -> str:
    dots = "#2A304A" if mode == "dark" else "#D9D3C7"
    return (
        f'<defs><pattern id="dots-{mode}" width="18" height="18" patternUnits="userSpaceOnUse">'
        f'<circle cx="2" cy="2" r="1" fill="{dots}"/></pattern>'
        f'<radialGradient id="g1-{mode}" cx="0.82" cy="0.1" r="0.6"><stop offset="0" stop-color="{p["glow1"]}" '
        f'stop-opacity="{0.28 if mode == "dark" else 0.35}"/><stop offset="1" stop-color="{p["glow1"]}" stop-opacity="0"/></radialGradient>'
        f'<radialGradient id="g2-{mode}" cx="0.12" cy="0.95" r="0.6"><stop offset="0" stop-color="{p["glow2"]}" '
        f'stop-opacity="{0.24 if mode == "dark" else 0.32}"/><stop offset="1" stop-color="{p["glow2"]}" stop-opacity="0"/></radialGradient>'
        f"</defs>"
        f'<rect width="{w}" height="{h}" rx="22" fill="{p["bg"]}"/>'
        f'<rect width="{w}" height="{h}" rx="22" fill="url(#dots-{mode})" opacity="0.7"/>'
        f'<rect class="glow" width="{w}" height="{h}" rx="22" fill="url(#g1-{mode})"/>'
        f'<rect class="glow" width="{w}" height="{h}" rx="22" fill="url(#g2-{mode})" style="animation-delay:-4s"/>'
        f'<rect x="0.5" y="0.5" width="{w - 1}" height="{h - 1}" rx="21.5" fill="none" stroke="{p["border"]}"/>'
    )


def chips(p: dict, labels: list[str], x: float, y: float, size: float = 13, gap: float = 10) -> str:
    out = []
    for label in labels:
        wdt = advance(label, size, "Medium") + 26
        out.append(f'<rect x="{x:.1f}" y="{y - 19:.1f}" width="{wdt:.1f}" height="28" rx="14" fill="{p["surface"]}" '
                   f'stroke="{p["border"]}"/>')
        out.append(text(label, x + 13, y, size, p["dim"], "Medium"))
        x += wdt + gap
    return "".join(out)


def banner(mode: str, data: dict) -> str:
    p = DARK if mode == "dark" else LIGHT
    w, h = 1280, 400
    wm_grad = [p["ice"], p["accent"], p["accent2"]] if mode == "dark" else [p["text"], p["accent"], p["accent2"]]
    mark, mw = wordmark(80, 222, 1.18, f"url(#wm-{mode})", p["accent"], 17)
    body = (
        backdrop(p, mode, w, h)
        + f"<defs>{gradient_def(f'wm-{mode}', wm_grad, 72, 0, 80 + mw, 0, 'userSpaceOnUse')}</defs>"
        + diamond(88, 72, 7, p["accent"])
        + text("MK.03", 104, 78, 16, p["accent"], "Bold", tracking=2.5)
        + text("·", 104 + advance("MK.03", 16, "Bold", 2.5) + 12, 78, 16, p["dim"], "SemiBold", tracking=2.5)
        + text("RUST SYSTEMMONITOR", 104 + advance("MK.03", 16, "Bold", 2.5) + 12 + advance("·", 16, "SemiBold", 2.5) + 12, 78, 16, p["dim"], "SemiBold", tracking=2.5)
        + mark
        + text("A real-time system observatory", 80, 270, 21, p["text"], "Medium")
        + text("for the terminal, with a memory.", 80, 298, 21, p["text"], "Medium")
        + chips(p, ["time travel", "event journal", "session replay"], 80, 342, 17, gap=10)
        + f'<rect x="652" y="48" width="568" height="316" rx="14" fill="{p["surface"]}" stroke="{p["border"]}"/>'
        + text("CPU", 676, 78, 13, p["accent"], "Bold", tracking=1)
        + text("demo seed 42 · last 120 samples", 722, 78, 17, p["dim"])
        + text("12 CORES", 676, 248, 13, p["dim"], "Bold", tracking=1)
        + chart(p, mode, data, 676, 96, 520, 226, 120)
    )
    return svg(w, h, body, "omni · Mk.03 Rust SystemMonitor. A real-time system observatory for the terminal, with a memory.",
               "The kicker MK.03 · RUST SYSTEMMONITOR above the omni wordmark, the tagline and three chips (time travel, "
               "event journal, session replay), beside a Braille-style area chart of the synthetic workstation's CPU "
               "history, per-core heat rows below it, an anomaly marker and a time-travel cursor sweeping across.", MOTION)


def banner_narrow(mode: str) -> str:
    """The banner for phones: kicker, wordmark and tagline only, so the tagline is about 14 px at 324 px."""
    p = DARK if mode == "dark" else LIGHT
    w, h = 640, 330
    wm_grad = [p["ice"], p["accent"], p["accent2"]] if mode == "dark" else [p["text"], p["accent"], p["accent2"]]
    mark, mw = wordmark(48, 204, 1.1, f"url(#wmn-{mode})", p["accent"], 17)
    body = (
        backdrop(p, mode, w, h)
        + f"<defs>{gradient_def(f'wmn-{mode}', wm_grad, 40, 0, 48 + mw, 0, 'userSpaceOnUse')}</defs>"
        + diamond(57, 46, 9, p["accent"])
        + text("MK.03", 76, 54, 22, p["accent"], "Bold", tracking=3)
        + text("·", 76 + advance("MK.03", 22, "Bold", 3) + 14, 54, 22, p["dim"], "SemiBold", tracking=3)
        + text("RUST SYSTEMMONITOR", 76 + advance("MK.03", 22, "Bold", 3) + 14 + advance("·", 22, "SemiBold", 3) + 14, 54, 22, p["dim"], "SemiBold", tracking=3)
        + mark
        + text("A real-time system observatory", 48, 258, 27, p["text"], "Medium")
        + text("for the terminal, with a memory.", 48, 294, 27, p["text"], "Medium")
    )
    return svg(w, h, body, "omni · Mk.03 Rust SystemMonitor. A real-time system observatory for the terminal, with a memory.",
               "The kicker MK.03 · RUST SYSTEMMONITOR above the omni wordmark and the tagline.", MOTION)


def fit(value: str, size: float, room: float) -> float:
    """The largest size up to `size` at which the longest value fits in `room` px (JetBrains Mono:
    0.6 em a glyph), so every card draws its value at one size."""
    return min(size, room / (0.6 * max(len(v) for v, *_ in STATS)))


def stats(mode: str) -> str:
    """Eight stat cards in two columns, drawn at GitHub's column width so no text is scaled down."""
    p = DARK if mode == "dark" else LIGHT
    w, cols, tw, th, gap = 880, 2, 435.5, 104, 8  # cards run edge to edge, like the banner
    surface = p["surface"] if mode == "dark" else "#F7F8FB"
    border = p["border"] if mode == "dark" else "#CDD1DE"
    accents = [p["accent"]] * len(STATS)  # one accent: the cards are results, not outcomes or crates
    out = []
    for i, (value, l1, l2, src) in enumerate(STATS):
        x = (i % cols) * (tw + gap) + 0.5
        y = (i // cols) * (th + gap) + 5
        out.append(f'<rect x="{x}" y="{y}" width="{tw}" height="{th}" rx="14" fill="{surface}" stroke="{border}"/>')
        out.append(f'<rect x="{x + 22}" y="{y + 16}" width="28" height="4" rx="2" fill="{accents[i]}"/>')
        out.append(text(value, x + 22, y + 66, fit(value, 34, 158 - 22 - 22), p["text"], "ExtraBold"))
        out.append(text(l1, x + 158, y + 32, 15, p["dim"]))
        out.append(text(l2, x + 158, y + 54, 15, p["dim"]))
        out.append(text(src, x + 158, y + 82, 14, p["dim"]))
    h = (len(STATS) // cols) * (th + gap) - gap + 10
    desc = "; ".join(f"{v} {a} {b} ({s})" for v, a, b, s in STATS)
    return svg(w, h, "".join(out), "omni in eight numbers", desc)


def stats_narrow(mode: str) -> str:
    """The same eight cards in one column, for phones: at a 324 px column the captions are 12 px."""
    p = DARK if mode == "dark" else LIGHT
    w, tw, th, gap = 420, 419, 92, 8
    surface = p["surface"] if mode == "dark" else "#F7F8FB"
    border = p["border"] if mode == "dark" else "#CDD1DE"
    accents = [p["accent"]] * len(STATS)  # one accent: the cards are results, not outcomes or crates
    out = []
    for i, (value, l1, l2, src) in enumerate(STATS):
        x, y = 0.5, i * (th + gap) + 5
        out.append(f'<rect x="{x}" y="{y}" width="{tw}" height="{th}" rx="14" fill="{surface}" stroke="{border}"/>')
        out.append(f'<rect x="{x + 18}" y="{y + 14}" width="24" height="4" rx="2" fill="{accents[i]}"/>')
        out.append(text(value, x + 18, y + 60, fit(value, 30, 138 - 18 - 18), p["text"], "ExtraBold"))
        out.append(text(l1, x + 138, y + 28, 15, p["dim"]))
        out.append(text(l2, x + 138, y + 50, 15, p["dim"]))
        out.append(text(src, x + 138, y + 74, 14, p["dim"]))
    h = len(STATS) * (th + gap) - gap + 10
    desc = "; ".join(f"{v} {a} {b} ({s})" for v, a, b, s in STATS)
    return svg(w, h, "".join(out), "omni in eight numbers", desc)


def divider(mode: str) -> str:
    p = DARK if mode == "dark" else LIGHT
    w, h = 1280, 28
    out = [gradient_def(f"dv-{mode}", [p["bg"] if mode == "dark" else "#FFFFFF", p["accent"], p["accent2"],
                                      p["bg"] if mode == "dark" else "#FFFFFF"], 0, 0, 1, 0)]
    out.append(f'<rect x="0" y="13" width="{w}" height="2" rx="1" fill="url(#dv-{mode})" opacity="0.9"/>')
    for k in range(1, 9):
        out.append(f'<circle cx="{w / 2 - 20 - k * 12}" cy="14" r="1.6" fill="{p["accent"]}" opacity="{1 - k / 9:.2f}"/>')
        out.append(f'<circle cx="{w / 2 + 20 + k * 12}" cy="14" r="1.6" fill="{p["accent2"]}" opacity="{1 - k / 9:.2f}"/>')
    out.append(diamond(w / 2, 14, 8, p["accent"]))
    return svg(w, h, "".join(out), "section divider")


# 24-unit icon glyphs (stroke paths). Two-tone where a second colour carries meaning.
ICONS: dict[str, tuple[str, str]] = {
    "ring": ('<circle cx="12" cy="12" r="8"/><path d="M12 4v3M20 12h-3M12 20v-3M4 12h3"/>', '<circle cx="12" cy="4" r="1.6"/>'),
    "window": ('<path d="M3 18l4-6 3 3 4-8 3 5 4-3"/>', '<path d="M12 4h8v16h-8z"/>'),
    "sigma": ('<path d="M17 5H7l5 7-5 7h10"/>', '<path d="M19 15v4M17 17h4"/>'),
    "quantile": ('<path d="M3 19c3 0 4-12 9-12s6 12 9 12"/>', '<path d="M15.5 4v16"/>'),
    "spike": ('<path d="M3 15h4l2-3 2 2 3-10 2 11h5"/>', '<path d="M14 2l1.5 1.5L14 5l-1.5-1.5z"/>'),
    "search": ('<circle cx="10.5" cy="10.5" r="6.5"/><path d="M20 20l-4.8-4.8"/>', '<path d="M8 10.5h5"/>'),
    "braille": ('<circle cx="8" cy="5" r="1.2"/><circle cx="8" cy="10" r="1.2"/><circle cx="16" cy="10" r="1.2"/>'
                '<circle cx="8" cy="15" r="1.2"/><circle cx="16" cy="20" r="1.2"/>',
                '<circle cx="16" cy="5" r="1.2"/><circle cx="16" cy="15" r="1.2"/><circle cx="8" cy="20" r="1.2"/>'),
    "palette": ('<path d="M4 18h16"/><path d="M4 14c4-8 12-8 16 0"/>', '<circle cx="12" cy="8" r="2"/>'),
    "binary": ('<path d="M5 5v6M9 5h2v6H9zM15 13v6M5 13h2v6H5z"/>', '<path d="M17 5h2v6h-2zM11 13h2v6h-2z"/>'),
    "file": ('<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>', '<path d="M9 12h6M9 16h4"/>'),
    "thread": ('<path d="M4 7h11M4 17h11"/><path d="M15 4l3 3-3 3M15 14l3 3-3 3"/>', '<circle cx="20.5" cy="12" r="1.5"/>'),
    "loop": ('<path d="M20 12a8 8 0 1 1-3-6.2"/><path d="M17 3v3h-3"/>', '<circle cx="12" cy="12" r="2"/>'),
    "clock": ('<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>', '<path d="M3 5l2-2M3 5l2 2"/>'),
    "shield": ('<path d="M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z"/>', '<path d="M9 12l2 2 4-4"/>'),
    "dice": ('<rect x="4" y="4" width="16" height="16" rx="3"/>', '<circle cx="9" cy="9" r="1.3"/><circle cx="15" cy="15" r="1.3"/><circle cx="15" cy="9" r="1.3"/><circle cx="9" cy="15" r="1.3"/>'),
    "root": ('<path d="M3 13h3l3 7 5-16h7"/>', '<path d="M14 11l5 6M19 11l-5 6"/>'),
    "terminal": ('<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 10l3 2-3 2"/>', '<path d="M12 15h5"/>'),
    "tree": ('<path d="M6 4v16M6 9h6M6 15h6"/>', '<circle cx="15" cy="9" r="2"/><circle cx="15" cy="15" r="2"/>'),
}


def icon(name: str) -> str:
    stroke, accent = ICONS[name]
    d = DARK
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="56" height="56" viewBox="0 0 56 56" role="img" aria-hidden="true">'
        f'<rect x="1" y="1" width="54" height="54" rx="15" fill="{d["raised"]}" stroke="{d["border"]}" stroke-width="1.5"/>'
        f'<g transform="translate(10 10) scale(1.5)" fill="none" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">'
        f'<g stroke="{d["accent"]}">{stroke}</g><g stroke="{d["accent2"]}" fill="none">{accent}</g></g></svg>\n'
    )


def social(data: dict) -> str:
    p = DARK
    w, h = 1280, 640
    mark, mw = wordmark(96, 316, 1.3, "url(#wm-s)", p["accent"], 17)
    body = (
        backdrop(p, "dark", w, h).replace('rx="22"', 'rx="0"').replace('rx="21.5"', 'rx="0"')
        + f"<defs>{gradient_def('wm-s', [p['ice'], p['accent'], p['accent2']], 86, 0, 96 + mw, 0, 'userSpaceOnUse')}</defs>"
        + diamond(104, 112, 9, p["accent"])
        + text("MK.03", 124, 120, 22, p["accent"], "Bold", tracking=3)
        + text("·", 124 + advance("MK.03", 22, "Bold", 3) + 14, 120, 22, p["dim"], "SemiBold", tracking=3)
        + text("RUST SYSTEMMONITOR", 124 + advance("MK.03", 22, "Bold", 3) + 14 + advance("·", 22, "SemiBold", 3) + 14, 120, 22, p["dim"], "SemiBold", tracking=3)
        + mark
        + text("A real-time system observatory", 96, 380, 26, p["text"], "Medium")
        + text("for the terminal, with a memory.", 96, 416, 26, p["text"], "Medium")
        + chips(p, ["time travel", "event journal", "session replay"], 96, 496, 17)
        + text("github.com/667700996/Mk.03-Rust-SystemMonitor", 96, 586, 18, p["dim"], "Medium")
        + f'<rect x="720" y="215" width="480" height="290" rx="14" fill="{p["surface"]}" stroke="{p["border"]}"/>'
        + text("CPU", 744, 247, 14, p["accent"], "Bold", tracking=1)
        + text("demo seed 42", 784, 247, 14, p["dim"])
        + chart(p, "dark", data, 744, 265, 432, 196, 108)
    )
    return svg(w, h, body, "omni · Mk.03 Rust SystemMonitor. A real-time system observatory for the terminal, with a memory.",
               "The kicker MK.03 · RUST SYSTEMMONITOR above the omni wordmark, the tagline, three chips (time travel, "
               "event journal, session replay) and the repository URL, beside a Braille-style area chart of the "
               "synthetic workstation's CPU history, per-core heat rows below it, an anomaly marker and a "
               "time-travel cursor.")


def main() -> None:
    data = json.loads(Path(sys.argv[1]).read_text())
    out = Path(sys.argv[2])
    (out / "icons").mkdir(parents=True, exist_ok=True)
    for mode in ("dark", "light"):
        (out / f"banner-{mode}.svg").write_text(banner(mode, data))
        (out / f"stats-{mode}.svg").write_text(stats(mode))
        (out / f"stats-narrow-{mode}.svg").write_text(stats_narrow(mode))
        (out / f"banner-narrow-{mode}.svg").write_text(banner_narrow(mode))
        (out / f"divider-{mode}.svg").write_text(divider(mode))
    for name in ICONS:
        (out / "icons" / f"{name}.svg").write_text(icon(name))
    (out / "social-preview.svg").write_text(social(data))
    print("wrote", ", ".join(sorted(p.name for p in out.glob("*.svg"))), f"+ {len(ICONS)} icons")


if __name__ == "__main__":
    main()
