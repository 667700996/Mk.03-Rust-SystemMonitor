"""Small SVG toolkit for the README artwork.

Text is converted to outlines with fontTools, so the SVGs render identically everywhere and embed no
font. The typeface is JetBrains Mono (SIL Open Font License 1.1); its outlines may be embedded in
artwork. Point OMNI_FONT_DIR at the `fonts/ttf` folder of the JetBrains Mono 2.304 release.
"""

from __future__ import annotations

import os
import re
from html import escape
from functools import lru_cache
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

FONT_DIR = Path(os.environ.get("OMNI_FONT_DIR", "fonts/ttf"))

# The two palettes, taken from crates/omni-tui/src/ui/theme.rs (nebula and paper).
DARK = dict(
    bg="#0B0D17", surface="#0F121F", raised="#141829", border="#2A304A", text="#E4E9F5", dim="#939CB8",
    muted="#4A526E", accent="#5EE7FF", accent2="#8B5CF6", hot="#F97316", ok="#4ADE80", warn="#FBBF24",
    crit="#FF4D6D", glow1="#06B6D4", glow2="#8B5CF6", ice="#E0FBFF", deep="#1E3A8A",
)
LIGHT = dict(
    bg="#F6F4EF", surface="#FBFAF7", raised="#F0EDE6", border="#CFC9BC", text="#1F232B", dim="#5B616E",
    muted="#A7A399", accent="#1D4ED8", accent2="#6D28D9", hot="#C2410C", ok="#15803D", warn="#B45309",
    crit="#DC2626", glow1="#93C5FD", glow2="#C4B5FD", ice="#1E40AF", deep="#BFDBFE",
)


@lru_cache(maxsize=None)
def font(weight: str = "Regular") -> TTFont:
    return TTFont(FONT_DIR / f"JetBrainsMono-{weight}.ttf")


def text_path(s: str, x: float, y: float, size: float, weight: str = "Regular", anchor: str = "start",
              tracking: float = 0.0) -> tuple[str, float]:
    """Outline of `s` with its baseline at `y`. Returns (path data, advance width in px)."""
    f = font(weight)
    upm = f["head"].unitsPerEm
    cmap = f.getBestCmap()
    gs = f.getGlyphSet()
    hmtx = f["hmtx"]
    scale = size / upm
    names = [cmap.get(ord(c), ".notdef") for c in s]
    width = sum(hmtx[n][0] for n in names) * scale + tracking * max(len(s) - 1, 0)
    if anchor == "middle":
        x -= width / 2
    elif anchor == "end":
        x -= width
    pen = SVGPathPen(gs)
    cursor = x
    for n in names:
        tp = TransformPen(pen, (scale, 0, 0, -scale, cursor, y))
        gs[n].draw(tp)
        cursor += hmtx[n][0] * scale + tracking
    d = re.sub(r"-?\d+\.\d+", lambda m: f"{float(m.group()):.1f}".rstrip("0").rstrip("."), pen.getCommands())
    return d, width


def text(s: str, x: float, y: float, size: float, fill: str, weight: str = "Regular", anchor: str = "start",
         tracking: float = 0.0, extra: str = "") -> str:
    d, _ = text_path(s, x, y, size, weight, anchor, tracking)
    return f'<path d="{d}" fill="{fill}" {extra}/>'


def advance(s: str, size: float, weight: str = "Regular", tracking: float = 0.0) -> float:
    return text_path(s, 0, 0, size, weight, "start", tracking)[1]


def wordmark(x: float, baseline: float, scale: float, stroke: str, dot: str, sw: float = 16) -> tuple[str, float]:
    """The geometric `omni` wordmark: a ring, two arches, one arch and a stem, all monoline.

    Coordinates are in a unit where the x-height is 84. Returns (svg, width).
    """
    s = scale
    b = baseline
    parts = []
    cx = x + 42 * s
    parts.append(f'<circle cx="{cx:.1f}" cy="{b - 42 * s:.1f}" r="{34 * s:.1f}"/>')
    mx = x + (84 + 22 + 8) * s
    parts.append(
        f'<path d="M{mx:.1f} {b:.1f}V{b - 76 * s:.1f}M{mx:.1f} {b - 48 * s:.1f}'
        f'A{28 * s:.1f} {28 * s:.1f} 0 0 1 {mx + 56 * s:.1f} {b - 48 * s:.1f}V{b:.1f}'
        f'M{mx + 56 * s:.1f} {b - 48 * s:.1f}A{28 * s:.1f} {28 * s:.1f} 0 0 1 {mx + 112 * s:.1f} {b - 48 * s:.1f}V{b:.1f}"/>'
    )
    nx = mx + (112 + 8 + 22 + 8) * s
    parts.append(
        f'<path d="M{nx:.1f} {b:.1f}V{b - 76 * s:.1f}M{nx:.1f} {b - 42 * s:.1f}'
        f'A{34 * s:.1f} {34 * s:.1f} 0 0 1 {nx + 68 * s:.1f} {b - 42 * s:.1f}V{b:.1f}"/>'
    )
    ix = nx + (68 + 8 + 22 + 8) * s
    parts.append(f'<path d="M{ix:.1f} {b:.1f}V{b - 76 * s:.1f}"/>')
    body = (f'<g fill="none" stroke="{stroke}" stroke-width="{sw * s:.1f}" stroke-linecap="round" '
            f'stroke-linejoin="round">{"".join(parts)}</g>')
    dot_svg = f'<circle class="idot" cx="{ix:.1f}" cy="{b - 106 * s:.1f}" r="{10 * s:.1f}" fill="{dot}"/>'
    return body + dot_svg, ix + 8 * s - x


def diamond(cx: float, cy: float, r: float, fill: str, extra: str = "") -> str:
    return f'<path d="M{cx:.1f} {cy - r:.1f}L{cx + r:.1f} {cy:.1f}L{cx:.1f} {cy + r:.1f}L{cx - r:.1f} {cy:.1f}Z" fill="{fill}" {extra}/>'


def svg(width: int, height: int, body: str, title: str, desc: str = "", style: str = "") -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" '
        f'role="img" aria-labelledby="t d">'
        f'<title id="t">{escape(title, quote=False)}</title><desc id="d">{escape(desc, quote=False)}</desc>'
        + (f"<style>{style}</style>" if style else "")
        + body
        + "</svg>\n"
    )
