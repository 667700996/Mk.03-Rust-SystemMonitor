"""Assembles docs/media/demo.webp from rasterised capture frames.

    python3 make_demo.py <frames-dir> <out.webp>

<frames-dir> holds NNN.png (from raster.mjs) and frames.txt (from `capture frames`), whose lines are
"NNN.svg <hold>": each hold unit is 0.4 s, and may be a fraction, and the last frame is held 1.2 s longer.
"""

import sys
from pathlib import Path

from PIL import Image

frames_dir, out = Path(sys.argv[1]), Path(sys.argv[2])
rows = [line.split() for line in (frames_dir / "frames.txt").read_text().splitlines() if line.strip()]
images = [Image.open(frames_dir / name.replace(".svg", ".png")).convert("RGB") for name, _ in rows]
durations = [round(float(hold) * 400) for _, hold in rows]
durations[-1] += 1200
images[0].save(out, save_all=True, append_images=images[1:], duration=durations, loop=0, quality=82, method=6)
print(f"{out}: {len(images)} frames, {sum(durations) / 1000:.1f} s, {out.stat().st_size} bytes")
