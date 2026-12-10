#!/usr/bin/env python3
"""Write the web banner set used by both web versions of the quiz.

  python tools/make-web-banners.py

Reads the full-resolution banners of the print PDF (src/assets/banners/*.jpg)
and writes web/banners/<name>.webp at 800 px wide, quality 68. The set is
committed, so tools/build-quiz.py needs no image library and the single-file
quiz and the GitHub Pages site use exactly the same images.

Requires Pillow (pip install pillow).
"""
import os
import sys
from concurrent.futures import ThreadPoolExecutor

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "src", "assets", "banners")
OUT = os.path.join(ROOT, "web", "banners")
WIDTH = 800
QUALITY = 68


def convert(name):
    im = Image.open(os.path.join(SRC, name)).convert("RGB")
    if im.width < WIDTH:
        raise SystemExit("%s is narrower than %d px" % (name, WIDTH))
    height = round(im.height * WIDTH / im.width)
    im = im.resize((WIDTH, height), Image.LANCZOS)
    target = os.path.join(OUT, os.path.splitext(name)[0] + ".webp")
    im.save(target, "WEBP", quality=QUALITY, method=6)
    return os.path.getsize(target)


def main():
    os.makedirs(OUT, exist_ok=True)
    names = sorted(n for n in os.listdir(SRC) if n.lower().endswith(".jpg"))
    if not names:
        raise SystemExit("no banners found in %s" % SRC)
    with ThreadPoolExecutor(max_workers=8) as pool:
        sizes = list(pool.map(convert, names))
    wanted = {os.path.splitext(n)[0] + ".webp" for n in names}
    for old in os.listdir(OUT):
        if old.endswith(".webp") and old not in wanted:
            os.remove(os.path.join(OUT, old))
    print("%d banners, %.1f MB, %d px wide, quality %d"
          % (len(names), sum(sizes) / 1048576, WIDTH, QUALITY))
    return 0


if __name__ == "__main__":
    sys.exit(main())
