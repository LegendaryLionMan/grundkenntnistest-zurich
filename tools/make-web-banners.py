#!/usr/bin/env python3
"""Write the web banner set used by both web versions of the quiz.

  python tools/make-web-banners.py           # all banners and the start card image
  python tools/make-web-banners.py --splash  # only web/splash.webp

Reads the full-resolution banners of the print PDF (src/assets/banners/*.jpg)
and writes web/banners/<name>.webp at 800 px wide, quality 68. The set is
committed, so tools/build-quiz.py needs no image library and the single-file
quiz and the GitHub Pages site use exactly the same images.

web/splash.webp is the mosaic band of the quiz start card (the back of the
instruction card, src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg),
at 1200 px wide.

Requires Pillow (pip install pillow).
"""
import argparse
import os
import sys
from concurrent.futures import ThreadPoolExecutor

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "src", "assets", "banners")
OUT = os.path.join(ROOT, "web", "banners")
WIDTH = 800
QUALITY = 68

SPLASH_SRC = os.path.join(ROOT, "src", "assets", "explore", "mosaik",
                           "explore-mosaik-querschnitt.jpg")
SPLASH_OUT = os.path.join(ROOT, "web", "splash.webp")
SPLASH_WIDTH = 1200


def convert(job):
    source, target, width = job
    im = Image.open(source).convert("RGB")
    if im.width < width:
        raise SystemExit("%s is narrower than %d px" % (source, width))
    height = round(im.height * width / im.width)
    im = im.resize((width, height), Image.LANCZOS)
    os.makedirs(os.path.dirname(target), exist_ok=True)
    im.save(target, "WEBP", quality=QUALITY, method=6)
    return os.path.getsize(target)


def main():
    parser = argparse.ArgumentParser(description="Write the web banner set of the quiz.")
    parser.add_argument("--splash", action="store_true",
                        help="only write web/splash.webp, leave web/banners/ untouched")
    args = parser.parse_args()

    names = []
    jobs = []
    if not args.splash:
        names = sorted(n for n in os.listdir(SRC) if n.lower().endswith(".jpg"))
        if not names:
            raise SystemExit("no banners found in %s" % SRC)
        jobs = [(os.path.join(SRC, n),
                 os.path.join(OUT, os.path.splitext(n)[0] + ".webp"), WIDTH)
                for n in names]
    jobs.append((SPLASH_SRC, SPLASH_OUT, SPLASH_WIDTH))

    with ThreadPoolExecutor(max_workers=8) as pool:
        sizes = list(pool.map(convert, jobs))

    if names:
        wanted = {os.path.splitext(n)[0] + ".webp" for n in names}
        for old in os.listdir(OUT):
            if old.endswith(".webp") and old not in wanted:
                os.remove(os.path.join(OUT, old))
        print("%d banners, %.1f MB, %d px wide, quality %d"
              % (len(names), sum(sizes[:-1]) / 1048576, WIDTH, QUALITY))
    print("splash: %s (%.0f kB, %d px wide)"
          % (os.path.relpath(SPLASH_OUT, ROOT), sizes[-1] / 1024, SPLASH_WIDTH))
    return 0


if __name__ == "__main__":
    sys.exit(main())
