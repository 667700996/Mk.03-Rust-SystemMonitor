#!/usr/bin/env python3
"""Draw the blue → yellow gradient of the README's colour deep dive twice: mixed in sRGB and in OKLab.

    OMNI_FONT_DIR=…/JetBrainsMono-2.304/fonts/ttf python3 docs/media/tools/gradient_strip.py

writes docs/media/diagrams/oklab-strip-{light,dark}.svg. The OKLab conversion is Björn Ottosson's, the
same one `omni-tui/src/ui/theme.rs` uses; the endpoints are the ones the test `oklab_midpoint_is_not_muddy`
checks (pure blue and pure yellow).
"""
from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "diagrams"
BLUE, YELLOW = (0, 0, 255), (255, 255, 0)
STEPS = 64
W = 520


def lin(c):
    c /= 255
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def gam(c):
    c = max(0.0, min(1.0, c))
    return 255 * (12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055)


def to_oklab(rgb):
    r, g, b = (lin(v) for v in rgb)
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    return (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s)


def from_oklab(lab):
    L, a, b = lab
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (gam(4.0767416621 * l - 3.3077085312 * m + 0.2309604281 * s),
            gam(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
            gam(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s))


def hexc(rgb):
    return "#" + "".join(f"{round(v):02X}" for v in rgb)


def mix_srgb(t):
    return tuple(a + (b - a) * t for a, b in zip(BLUE, YELLOW))


def mix_oklab(t):
    a, b = to_oklab(BLUE), to_oklab(YELLOW)
    return from_oklab(tuple(x + (y - x) * t for x, y in zip(a, b)))


def svg(ink, theme):
    """Two labelled rows; each is one rect filled with a many-stop linear gradient (no seams when scaled)."""
    from svgkit import text  # JetBrains Mono outlines, like the rest of the artwork (needs OMNI_FONT_DIR)
    lab, row, gap = 17, 40, 14
    h = 2 * (lab + 6 + row) + gap
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {h}" width="{W}" height="{h}">', "<defs>"]
    for name, mix in (("srgb", mix_srgb), ("oklab", mix_oklab)):
        out.append(f'<linearGradient id="{name}-{theme}" x1="0" x2="1" y1="0" y2="0">')
        for i in range(STEPS):
            t = i / (STEPS - 1)
            out.append(f'<stop offset="{t:.4f}" stop-color="{hexc(mix(t))}"/>')
        out.append("</linearGradient>")
    out.append("</defs>")
    y = 0
    for name, label in (("srgb", "sRGB mix"), ("oklab", "OKLab mix")):
        out.append(text(label, 0, y + lab - 4, lab, ink, weight="Bold"))
        y += lab + 6
        out.append(f'<rect x="0" y="{y}" width="{W}" height="{row}" rx="4" fill="url(#{name}-{theme})"/>')
        y += row + gap
    out.append("</svg>")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    for theme, ink in (("light", "#1F2328"), ("dark", "#E6EDF3")):
        (OUT / f"oklab-strip-{theme}.svg").write_text(svg(ink, theme))
    print("midpoint sRGB", hexc(mix_srgb(0.5)), "OKLab", hexc(mix_oklab(0.5)))
