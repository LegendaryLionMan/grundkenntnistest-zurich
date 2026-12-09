"""Verkleinert die Druck-PDF fuer das Repository.

Die Druck-PDF enthaelt jedes Kartenbanner in voller Aufloesung und ist rund
233 MB gross. GitHub nimmt keine Dateien ueber 100 MB an, deshalb liegt im
Repository nur eine verkleinerte Kopie. Gedruckt wird immer die Original-PDF
aus tools/print-pdf.mjs; diese Kopie dient zum Blaettern und Pruefen.

    python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf \
        print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf

Bilder ueber 400 dpi werden auf 200 dpi heruntergerechnet und mit JPEG-Qualitaet
65 neu komprimiert. Text, Vektorgrafik und Seitenformat bleiben unveraendert.
Das reicht zum Blaettern am Bildschirm; fuer den Druck ist die Original-PDF da.
"""
import os
import sys

import pymupdf

DPI_THRESHOLD = 400
DPI_TARGET = 200
QUALITY = 65


def main(argv):
    if len(argv) != 3:
        print(__doc__)
        return 2
    src, dst = argv[1], argv[2]
    doc = pymupdf.open(src)
    pages = doc.page_count
    doc.rewrite_images(dpi_threshold=DPI_THRESHOLD, dpi_target=DPI_TARGET, quality=QUALITY)
    doc.save(dst, garbage=4, deflate=True)
    doc.close()
    before = os.path.getsize(src) / 1048576
    after = os.path.getsize(dst) / 1048576
    print(f"Seiten   : {pages}")
    print(f"vorher   : {before:.1f} MB  {src}")
    print(f"nachher  : {after:.1f} MB  {dst}")
    print(f"Faktor   : {before / after:.1f}x")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
