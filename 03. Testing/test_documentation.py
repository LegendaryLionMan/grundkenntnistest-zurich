"""Tests for tools/check_documentation.py (`TPL-009`)."""
from __future__ import annotations

import json
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools import check_documentation as doc_check  # noqa: E402


def test_repo_documentation_check_passes():
    assert doc_check.check_repo(REPO_ROOT) == []


def test_broken_relative_link_and_missing_anchor_fail(tmp_path: Path):
    (tmp_path / "GUIDE.md").write_text("# Target Title\n\nBody.\n", encoding="utf-8")
    (tmp_path / "README.md").write_text(
        "[dist output](dist/)\n[missing file](NOPE.md)\n[bad anchor](GUIDE.md#missing-section)\n",
        encoding="utf-8",
    )
    errors = doc_check.check_markdown_links(tmp_path)
    assert any("missing NOPE.md" in err for err in errors)
    assert any("missing anchor #missing-section" in err for err in errors)
    assert not any("dist" in err for err in errors)


def test_mermaid_written_equivalent_required(tmp_path: Path):
    bad = tmp_path / "BAD.md"
    bad.write_text("## Flow\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\n## Next\n", encoding="utf-8")
    assert len(doc_check.check_mermaid_equivalents(tmp_path)) == 1

    bad.write_text(
        "## Flow\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\nStep 1 sends A to B.\n\n## Next\n",
        encoding="utf-8",
    )
    assert doc_check.check_mermaid_equivalents(tmp_path) == []


def test_html_surfaces_check_alt_svg_and_external_cdn(tmp_path: Path):
    site = tmp_path / "site"
    site.mkdir()
    (site / "index.html").write_text(
        '<!doctype html><html><head>'
        '<link rel="stylesheet" href="https://cdn.example.com/a.css">'
        '<script src="https://cdn.example.com/app.js"></script>'
        "</head><body>"
        '<a href="https://github.com/example/repo">GitHub</a>'
        '<img src="missing.png">'
        '<svg viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>'
        "</body></html>",
        encoding="utf-8",
    )
    errors = doc_check.check_html_surfaces(tmp_path)
    assert any("external asset forbidden" in err and "a.css" in err for err in errors)
    assert any("external asset forbidden" in err and "app.js" in err for err in errors)
    assert any("<img> is missing non-empty alt text" in err for err in errors)
    assert any("missing referenced local file missing.png" in err for err in errors)
    assert any("<svg> needs aria-label" in err for err in errors)
    assert len(errors) == 5
    assert not any("example/repo" in err for err in errors)


def test_html_svg_hidden_ancestor_passes(tmp_path: Path):
    site = tmp_path / "site"
    site.mkdir()
    (site / "index.html").write_text(
        '<span aria-hidden="true"><svg viewBox="0 0 10 10"></svg></span>'
        '<svg aria-label="Logo" viewBox="0 0 10 10"></svg>',
        encoding="utf-8",
    )
    assert doc_check.check_html_surfaces(tmp_path) == []


def test_advisory_skips_frontmatter_and_changelog_and_flags_long_prose(tmp_path: Path, capsys):
    (tmp_path / "CHANGELOG.md").write_text(
        "# Changelog\n\n## [v1.0.0]\n" + "word " * 40 + ".\n",
        encoding="utf-8",
    )
    (tmp_path / "GUIDE.md").write_text(
        "---\nname: test\ndescription: " + "word " * 35 + ".\n---\n\n"
        "# Guide\n\n"
        "1. " + "stepword " * 22 + "\n"
        "2. Short step.\n3. Short step.\n4. Short step.\n5. Short step.\n6. Short step.\n7. Extra step.\n\n"
        + "Long sentence with " + "extra " * 26 + "words.\n",
        encoding="utf-8",
    )
    rc = doc_check.main(["--root", str(tmp_path), "--advisory", "--json"])
    assert rc == 0
    payload = json.loads(capsys.readouterr().out)
    rules = {item["rule"] for item in payload["advisory"]}
    paths = {item["path"] for item in payload["advisory"]}
    assert "CHANGELOG.md" not in paths
    assert {"advisory.step_too_long", "advisory.procedure_too_long", "advisory.sentence_too_long"} <= rules
