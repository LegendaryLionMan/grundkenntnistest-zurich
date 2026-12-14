"""Regression tests for tools/pdfchk.py.

    python -m pytest -q "03. Testing/test_pdfchk.py"

The positive test checks the reduced print PDF of the repository. Every negative
test builds a damaged copy in a temporary directory and expects a non-zero exit
code. The copies are disposable; print/ is never modified. The fixtures run
without the image and render checks, which the CI step of the workflow keeps.
"""
import os
import subprocess
import sys

import pymupdf

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PDFCHK = os.path.join(ROOT, "tools", "pdfchk.py")
PDF = os.path.join(ROOT, "print", "Grundkenntnistest-Zuerich-Karten-V58-klein.pdf")
PAGES = 702
FIRST_BACK = 351          # zero based index of the back of card 1


def check(pdf, report):
    return subprocess.run([sys.executable, PDFCHK, pdf, report, "--no-images", "--no-render"],
                          cwd=ROOT, capture_output=True, text=True)


def damaged(tmp_path, name, build):
    target = tmp_path / name
    doc = pymupdf.open(PDF)
    build(doc, target)
    doc.close()
    return str(target)


def test_repository_pdf_is_consistent(tmp_path):
    proc = check(PDF, str(tmp_path / "report.txt"))
    assert proc.returncode == 0, proc.stdout + proc.stderr


def test_missing_page_is_reported(tmp_path):
    def build(doc, target):
        doc.delete_page(0)
        doc.save(target)
    pdf = damaged(tmp_path, "missing.pdf", build)
    proc = check(pdf, str(tmp_path / "report.txt"))
    assert proc.returncode != 0, proc.stdout


def test_blank_back_is_reported(tmp_path):
    def build(doc, target):
        rect = doc[FIRST_BACK].rect
        doc.delete_page(FIRST_BACK)
        doc.insert_page(FIRST_BACK, width=rect.width, height=rect.height)
        doc.save(target)
    pdf = damaged(tmp_path, "blank.pdf", build)
    proc = check(pdf, str(tmp_path / "report.txt"))
    assert proc.returncode != 0, proc.stdout


def test_front_instead_of_back_is_reported(tmp_path):
    def build(doc, target):
        out = pymupdf.open()
        out.insert_pdf(doc, from_page=0, to_page=FIRST_BACK - 1)
        out.insert_pdf(doc, from_page=1, to_page=1, start_at=FIRST_BACK)
        out.insert_pdf(doc, from_page=FIRST_BACK + 1, to_page=doc.page_count - 1,
                       start_at=FIRST_BACK + 1)
        out.save(target)
        out.close()
    pdf = damaged(tmp_path, "front-as-back.pdf", build)
    proc = check(pdf, str(tmp_path / "report.txt"))
    assert proc.returncode != 0, proc.stdout


def test_wrong_page_size_is_reported(tmp_path):
    def build(doc, target):
        page = doc[20]
        before = (page.rect.width, page.rect.height)
        page.set_mediabox(pymupdf.Rect(0, 0, 200, 300))
        if (page.rect.width, page.rect.height) == before:
            page.set_cropbox(pymupdf.Rect(0, 0, 200, 300))
        assert (page.rect.width, page.rect.height) != before, "the fixture did not change the page size"
        doc.save(target)
    pdf = damaged(tmp_path, "size.pdf", build)
    proc = check(pdf, str(tmp_path / "report.txt"))
    assert proc.returncode != 0, proc.stdout

