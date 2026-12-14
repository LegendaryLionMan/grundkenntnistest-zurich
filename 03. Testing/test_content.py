"""Regression tests for tools/check-content.mjs.

    python -m pytest -q "03. Testing/test_content.py"

The positive test runs the checker on the repository. Every negative test builds a
copy of the files the checker reads in a temporary directory, breaks one thing and
expects a non-zero exit code.
"""
import os
import re
import shutil
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CHECK = os.path.join(ROOT, "tools", "check-content.mjs")


def node(script):
    return subprocess.run(["node", script], capture_output=True, text=True)


def build_tree(tmp_path):
    """A copy of everything the checker reads; the banner files are empty placeholders."""
    root = tmp_path / "repo"
    (root / "tools").mkdir(parents=True)
    (root / "play").mkdir()
    shutil.copy(CHECK, root / "tools" / "check-content.mjs")
    shutil.copy(os.path.join(ROOT, "play", "sw.js"), root / "play" / "sw.js")
    (root / "src").mkdir()
    shutil.copytree(os.path.join(ROOT, "src", "data"), root / "src" / "data")
    for name in ("explain.js", "banners.js", "img-desc.js"):
        shutil.copy(os.path.join(ROOT, "src", name), root / "src" / name)
    shutil.copytree(os.path.join(ROOT, "src", "assets", "source"), root / "src" / "assets" / "source")
    with open(root / "src" / "banners.js", encoding="utf-8") as fh:
        for rel in re.findall(r'"(assets/banners/[^"]+)"', fh.read()):
            path = root / "src" / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch()
    return root


def check_tree(root):
    return node(str(root / "tools" / "check-content.mjs"))


def test_repository_content_is_complete():
    proc = node(CHECK)
    assert proc.returncode == 0, proc.stdout + proc.stderr
    assert "ok" in proc.stdout


def test_copy_of_the_repository_is_complete(tmp_path):
    proc = check_tree(build_tree(tmp_path))
    assert proc.returncode == 0, proc.stdout + proc.stderr


def test_missing_background_text_is_reported(tmp_path):
    root = build_tree(tmp_path)
    path = root / "src" / "explain.js"
    text = path.read_text(encoding="utf-8")
    assert "27: 12, " in text
    path.write_text(text.replace("27: 12, ", "", 1), encoding="utf-8")
    proc = check_tree(root)
    assert proc.returncode != 0, proc.stdout
    assert "Card 27" in proc.stdout + proc.stderr


def test_unused_background_text_is_reported(tmp_path):
    root = build_tree(tmp_path)
    path = root / "src" / "explain.js"
    text = path.read_text(encoding="utf-8")
    new = re.sub(r"\n\];", '\n/* 207 */ "Ein Text, den keine Karte benutzt."\n];', text, count=1)
    assert new != text
    path.write_text(new, encoding="utf-8")
    proc = check_tree(root)
    assert proc.returncode != 0, proc.stdout
    assert "207" in proc.stdout + proc.stderr


def test_missing_image_description_is_reported(tmp_path):
    root = build_tree(tmp_path)
    path = root / "src" / "img-desc.js"
    text = path.read_text(encoding="utf-8")
    new = re.sub(r"\n\s*a: 'Rotes Rechteck[^\n]*", "", text, count=1)
    assert new != text
    path.write_text(new, encoding="utf-8")
    proc = check_tree(root)
    assert proc.returncode != 0, proc.stdout
    assert "Card 55" in proc.stdout + proc.stderr


def test_missing_banner_file_is_reported(tmp_path):
    root = build_tree(tmp_path)
    (root / "src" / "assets" / "banners" / "banner-001.jpg").unlink()
    proc = check_tree(root)
    assert proc.returncode != 0, proc.stdout
    assert "banner-001.jpg" in proc.stdout + proc.stderr

