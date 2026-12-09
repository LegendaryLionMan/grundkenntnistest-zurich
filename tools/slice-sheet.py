#!/usr/bin/env python3
"""Cut a generated banner sheet into per-card banners.

Usage: python tools/slice-sheet.py <sheet.jpg> <outdir> <card1,card2,...>

The sheet is expected to hold len(cards) horizontal bands of equal height.
Each band is trimmed (divider lines at the edges are removed) and written as
banner-<card>.jpg. Prints a JSON summary on stdout.
"""
import json
import sys
from PIL import Image, ImageStat


def row_profile(im, y, step=8):
    px = im.load()
    w = im.size[0]
    vals = [px[x, y] for x in range(0, w, step)] or [0]
    mean = sum(vals) / len(vals)
    var = sum((v - mean) ** 2 for v in vals) / len(vals)
    return mean, var


def trim_band(im):
    """Drop near-uniform dark rows at the top and bottom (divider lines)."""
    w, h = im.size
    gray = im.convert("L")
    limit = h // 5
    top = 0
    while top < limit:
        mean, var = row_profile(gray, top)
        if var < 80 and mean < 90:
            top += 1
        else:
            break
    bottom = h
    while bottom > h - limit:
        mean, var = row_profile(gray, bottom - 1)
        if var < 80 and mean < 90:
            bottom -= 1
        else:
            break
    if bottom - top < h * 0.45:
        top, bottom = 0, h
    pad = max(1, int((bottom - top) * 0.02))
    top += pad
    bottom -= pad
    return im.crop((0, top, w, bottom)), top, bottom


def main():
    sheet_path, outdir, cards_arg = sys.argv[1], sys.argv[2], sys.argv[3]
    cards = [c for c in cards_arg.split(",") if c]
    im = Image.open(sheet_path).convert("RGB")
    w, h = im.size
    n = len(cards)
    band_h = h // n
    result = {"sheet": sheet_path, "size": [w, h], "bands": []}
    for i, card in enumerate(cards):
        y0 = i * band_h
        y1 = h if i == n - 1 else (i + 1) * band_h
        band = im.crop((0, y0, w, y1))
        trimmed, t, b = trim_band(band)
        stat = ImageStat.Stat(trimmed.convert("L"))
        out = f"{outdir}/banner-{card}.jpg"
        trimmed.save(out, "JPEG", quality=88, optimize=True)
        result["bands"].append({
            "card": card,
            "file": out,
            "height": trimmed.size[1],
            "trimmed_rows": [t, b],
            "stddev": round(stat.stddev[0], 2),
            "suspicious": stat.stddev[0] < 6,
        })
    print(json.dumps(result))


if __name__ == "__main__":
    main()
