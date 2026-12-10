"""Shrinks the print PDF for the repository.

The print PDF contains every card banner in full resolution and is around
233 MB in size. GitHub does not accept files over 100 MB, so only a reduced
copy is kept in the repository. Printing always uses the original PDF from
tools/print-pdf.mjs; this copy is for browsing and checking.

    python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf \
        print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf

Images above 400 dpi are scaled down to 200 dpi and recompressed with JPEG
quality 65. Text, vector graphics and the page format stay unchanged.
That is enough for browsing on screen; for printing the original PDF is there.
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
    print(f"Pages    : {pages}")
    print(f"before   : {before:.1f} MB  {src}")
    print(f"after    : {after:.1f} MB  {dst}")
    print(f"Factor   : {before / after:.1f}x")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
