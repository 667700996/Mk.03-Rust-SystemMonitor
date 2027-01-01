"""Renders the static fallback images of the Mermaid diagrams in the README and in docs/*.md.

    python3 docs/media/tools/diagrams.py

It runs mermaid-cli 12.2.0 through `npx` (Node.js 22.13 or newer, which mermaid-cli 12.2.0 requires; npx caches it outside the repository),
or the `mmdc` named by $MMDC.

A Mermaid block has a fallback when a `<picture>` of `docs/media/diagrams/<name>-dark.svg` (in a document,
`media/diagrams/<name>-dark.svg`) follows it within a few lines. Each one is rendered twice with mermaid-cli, on white and on GitHub's dark
background (#0d1117), into `docs/media/diagrams/<name>-{light,dark}.svg`. Chrome or Chromium must be
installed; set PUPPETEER_EXECUTABLE_PATH if mermaid-cli cannot find it.
"""

import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parents[2]
MMDC = os.environ.get("MMDC", "").split() or ["npx", "-y", "@mermaid-js/mermaid-cli@12.2.0"]


def fix_size(svg: pathlib.Path) -> None:
    """mmdc writes width="100%"; inside an <img> that stretches the figure to the column. Give it its own size."""
    t = svg.read_text()
    vb = re.search(r'viewBox="[-\d.]+ [-\d.]+ ([\d.]+) ([\d.]+)"', t)
    if vb:
        w, h = (round(float(v)) for v in vb.groups())
        t = re.sub(r'<svg id="my-svg" width="100%"', f'<svg id="my-svg" width="{w}" height="{h}"', t, count=1)
        t = re.sub(r'style="max-width: [\d.]+px; ', 'style="', t, count=1)
        svg.write_text(t)


def fix_scheme(svg: pathlib.Path, tag: str) -> None:
    """A chart's card follows prefers-color-scheme. Each image is drawn for one scheme, so settle the rules for that one."""
    t = svg.read_text()
    while m := re.search(r"@media \(prefers-color-scheme: ?dark\)\{", t):
        i, a = m.span()
        depth, b = 1, a
        while depth:
            depth += {"{": 1, "}": -1}.get(t[b], 0)
            b += 1
        t = t[:i] + (t[a:b - 1] if tag == "dark" else "") + t[b:]
    svg.write_text(t)


def main() -> int:
    pages = [p.read_text() for p in (REPO / "README.md", *sorted((REPO / "docs").glob("*.md")))]
    cfg = {"args": ["--no-sandbox"]}
    if os.environ.get("PUPPETEER_EXECUTABLE_PATH"):
        cfg["executablePath"] = os.environ["PUPPETEER_EXECUTABLE_PATH"]
    n = 0
    with tempfile.TemporaryDirectory() as tmp:
        pcfg = pathlib.Path(tmp) / "puppeteer.json"
        pcfg.write_text(json.dumps(cfg))
        for page, m in ((p, m) for p in pages for m in re.finditer(r"```mermaid\n(.*?)```", p, re.S)):
            after = page[m.end():m.end() + 400]
            f = re.search(r"\bmedia/diagrams/([a-z0-9-]+)-dark\.svg", after)
            if not f:
                continue
            src = pathlib.Path(tmp) / f"{f.group(1)}.mmd"
            src.write_text(m.group(1))
            for bg, tag in (("white", "light"), ("#0d1117", "dark")):
                out = REPO / "docs/media/diagrams" / f"{f.group(1)}-{tag}.svg"
                r = subprocess.run([*MMDC, "-p", str(pcfg), "-i", str(src), "-o", str(out), "-b", bg, "-q"],
                                   capture_output=True, text=True)
                if r.returncode:
                    print(f"{out.name}: {r.stderr.strip()[-300:]}", file=sys.stderr)
                    return 1
                fix_size(out)
                fix_scheme(out, tag)
                n += 1
                print(out.relative_to(REPO))
    print(f"{n} images")
    return 0


if __name__ == "__main__":
    sys.exit(main())
