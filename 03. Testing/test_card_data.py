"""Regression tests for the card data check (verify-quiz-cards).

    python -m pytest -q "03. Testing/test_card_data.py"

The positive test runs the checker on the repository. Every negative test copies
src/data into a temporary directory, breaks exactly one thing and expects a
non-zero exit code. The official PDF in source/ is never modified.
"""
import os
import shutil
import subprocess
import sys

import pytest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SKILL = os.path.join(ROOT, ".github", "skills", "verify-quiz-cards", "scripts")
EXTRACT = os.path.join(SKILL, "extract_source.py")
VERIFY = os.path.join(SKILL, "verify_cards.py")
PDF = os.path.join(ROOT, "source", "grundkenntnistest-fragen.pdf")
DECK = os.path.join(ROOT, "src", "data")
IMAGES = os.path.join(ROOT, "src", "assets", "source")
HASHES = os.path.join(ROOT, "04. Documentation", "source-images.sha256")


def run(args):
    return subprocess.run([sys.executable] + args, cwd=ROOT, capture_output=True, text=True)


@pytest.fixture(scope="module")
def source(tmp_path_factory):
    out = tmp_path_factory.mktemp("source") / "source.json"
    proc = run([EXTRACT, PDF, "--out", str(out)])
    assert proc.returncode == 0, proc.stdout + proc.stderr
    return str(out)


def verify(deck, source):
    return run([VERIFY, "--source", source, "--deck", deck, "--expect", "350"])


def copy_deck(tmp_path):
    target = tmp_path / "data"
    shutil.copytree(DECK, target)
    return str(target)


def read(path):
    with open(path, encoding="utf-8", newline="") as fh:
        return fh.read()


def write(path, text):
    with open(path, "w", encoding="utf-8", newline="") as fh:
        fh.write(text)


def row_lines(text):
    """Indexes of the card rows of a data file (a quoted line, with or without comma)."""
    lines = text.splitlines()
    return [i for i, line in enumerate(lines)
            if line.strip().startswith('"') and line.strip().rstrip(",").endswith('"')]


def test_repository_matches_the_original(source):
    proc = run([VERIFY, "--source", source, "--deck", DECK, "--expect", "350",
                "--images", IMAGES, "--image-hashes", HASHES])
    assert proc.returncode == 0, proc.stdout + proc.stderr
    assert "matched: 350/350" in proc.stdout, proc.stdout
    assert "Deviations: 0" in proc.stdout, proc.stdout
    # the three picture questions carry no option text in the original, and the deck
    # has none either, so the checker has nothing left to report
    assert "Notes: 0" in proc.stdout, proc.stdout


def test_swapped_rows_are_reported(tmp_path, source):
    deck = copy_deck(tmp_path)
    path = os.path.join(deck, "01-demokratie-bund.js")
    lines = read(path).splitlines()
    idx = row_lines(read(path))
    assert len(idx) > 1, "the data file has no card rows"
    lines[idx[0]], lines[idx[1]] = lines[idx[1]], lines[idx[0]]
    write(path, "\n".join(lines))
    proc = verify(deck, source)
    assert proc.returncode != 0, proc.stdout


def test_changed_picture_question_is_reported(tmp_path, source):
    deck = copy_deck(tmp_path)
    path = os.path.join(deck, "01-demokratie-bund.js")
    text = read(path)
    assert "Welche ist die Schweizer Nationalfahne?" in text
    write(path, text.replace("Welche ist die Schweizer Nationalfahne?",
                             "Welche ist die Flagge der Schweiz?"))
    proc = verify(deck, source)
    assert proc.returncode != 0, proc.stdout


def test_wrong_key_is_reported(tmp_path, source):
    deck = copy_deck(tmp_path)
    path = os.path.join(deck, "01-demokratie-bund.js")
    text = read(path)
    old = "Sie will als Transitland wirtschaftlich unabhängig sein.|2"
    assert old in text
    write(path, text.replace(old, "Sie will als Transitland wirtschaftlich unabhängig sein.|0"))
    proc = verify(deck, source)
    assert proc.returncode != 0, proc.stdout
    assert "1" in proc.stdout, proc.stdout


def test_missing_row_is_reported(tmp_path, source):
    deck = copy_deck(tmp_path)
    path = os.path.join(deck, "01-demokratie-bund.js")
    text = read(path)
    lines = text.splitlines()
    idx = row_lines(text)
    assert len(idx) > 1, "the data file has no card rows"
    del lines[idx[-1]]
    write(path, "\n".join(lines))
    proc = verify(deck, source)
    assert proc.returncode != 0, proc.stdout


def test_duplicate_row_is_reported(tmp_path, source):
    deck = copy_deck(tmp_path)
    path = os.path.join(deck, "01-demokratie-bund.js")
    text = read(path)
    lines = text.splitlines()
    idx = row_lines(text)
    assert len(idx) > 1, "the data file has no card rows"
    lines.insert(idx[1], lines[idx[0]])
    write(path, "\n".join(lines))
    proc = verify(deck, source)
    assert proc.returncode != 0, proc.stdout


def test_swapped_answer_images_are_reported(tmp_path, source):
    images = tmp_path / "source"
    shutil.copytree(IMAGES, images)
    a, b, tmp = images / "q055_a.png", images / "q055_b.png", images / "swap.png"
    a.rename(tmp)
    b.rename(a)
    tmp.rename(b)
    proc = run([VERIFY, "--source", source, "--deck", DECK, "--expect", "350",
                "--images", str(images), "--image-hashes", HASHES])
    assert proc.returncode != 0, proc.stdout

