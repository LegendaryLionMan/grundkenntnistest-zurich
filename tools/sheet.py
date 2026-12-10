"""Builds a comparison sheet from the variant PNGs (alpha-safe)."""
from PIL import Image, ImageDraw
import glob, os, sys

d = sys.argv[1]
out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(d, '_vergleich.png')

rows = sorted({os.path.basename(f).rsplit('-', 1)[0]
               for f in glob.glob(os.path.join(d, 'v*-front.png'))})
cw, ch, lab, pad = 360, 492, 38, 12
sheet = Image.new('RGB', (cw * 2 + 200, (ch + lab) * len(rows) + pad * 2), (60, 60, 60))
dr = ImageDraw.Draw(sheet)


def flat(path, size):
    """Lay RGBA onto a neutral background -> no black hole."""
    im = Image.open(path)
    if im.mode in ('RGBA', 'LA', 'P'):
        im = im.convert('RGBA')
        bg = Image.new('RGB', im.size, (200, 200, 198))
        bg.paste(im, (0, 0), im)
        im = bg
    else:
        im = im.convert('RGB')
    return im.resize(size, Image.LANCZOS)


for i, r in enumerate(rows):
    y = pad + i * (ch + lab)
    dr.text((10, y + ch // 2 - 8), r.replace('-', ' ').upper(), fill=(255, 255, 255))
    for j, side in enumerate(['front', 'back']):
        f = os.path.join(d, f'{r}-{side}.png')
        if os.path.exists(f):
            sheet.paste(flat(f, (cw, ch)), (160 + j * (cw + 10), y))

sheet.save(out)
print('sheet', sheet.size, len(rows), '->', out)