#!/usr/bin/env python3
"""tools/check_documentation.py — Deterministic & advisory documentation quality checks (`TPL-009`).

Deterministic checks block CI only on objective, repeatable failures:
  - Missing local file/image links and broken Markdown `#anchor` links.
  - Missing text equivalents on `<img>`, `<svg>`, and Mermaid blocks.
  - External CDN script/stylesheet/image URLs or missing local files in `site/*.html`.

Advisory mode (`--advisory`) always exits `0` and surfaces non-blocking readability
suggestions (`<= 20` words per instruction step, `<= 6` steps per procedure,
`<= 25` words per sentence, `<= 6` sentences / `<= 90` words per paragraph) while
skipping YAML frontmatter, fenced code blocks, Markdown tables, URLs, and historical logs.
"""
from __future__ import annotations

import argparse
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import sys
from typing import Any
from urllib.parse import unquote, urlsplit

TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent
SKIP_DIRS = {
    ".git",
    ".pytest_cache",
    ".venv",
    "venv",
    "dist",
    "node_modules",
    ".tmp",
    "__pycache__",
    "qa_screenshots",
}
ADVISORY_SKIP_FILES = {"CHANGELOG.md", "BUG_REPORT.md", "PROJECT-REVIEW.md", "PROJECTS.md"}

_HEADING_RE = re.compile(r"^(#{1,6})\s+(.+?)\s*#*\s*$")
_MD_LINK_RE = re.compile(r"(?<!!)\[([^\]]*)\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
_MD_IMG_RE = re.compile(r"!\[([^\]]*)\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
_HTML_IMG_TAG_RE = re.compile(r"<img\b[^>]*>", re.IGNORECASE)
_HTML_ATTR_RE = re.compile(r"""([A-Za-z_:][A-Za-z0-9_.:-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')""")
_ORDERED_STEP_RE = re.compile(r"^\s*\d+\.\s+(.+)$")
_SENTENCE_SPLIT_RE = re.compile(r"(?<=[.!?])\s+(?=[A-Z0-9`\"'])")
_PASSIVE_RE = re.compile(
    r"\b(?:is|are|was|were|be|been)\s+(?:[a-z]+ed|written|shown|kept|cleared|stored|sent|run)\s+by\b",
    re.IGNORECASE,
)


class _HtmlInspector(HTMLParser):
    """Collect local/external references, image alt texts, and SVG accessibility labels."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.references: list[tuple[str, str, int]] = []
        self.missing_img_alts: list[int] = []
        self.svg_errors: list[int] = []
        self._figure_has_caption: list[bool] = []
        self._hidden_stack: list[bool] = []
        self._in_svg = False
        self._svg_line = 0
        self._svg_has_label = False
        self._svg_has_title = False
        self._in_svg_title = False
        self._title_buf: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attr_map = {k.lower(): (v or "") for k, v in attrs}
        line, _col = self.getpos()
        is_hidden = (
            attr_map.get("aria-hidden", "").lower() == "true"
            or attr_map.get("role", "").lower() == "presentation"
        )
        parent_hidden = bool(self._hidden_stack and self._hidden_stack[-1])
        self._hidden_stack.append(parent_hidden or is_hidden)

        if tag == "figure":
            self._figure_has_caption.append(False)
        elif tag == "figcaption" and self._figure_has_caption:
            self._figure_has_caption[-1] = True
        elif tag == "img":
            src = attr_map.get("src", "").strip()
            if src:
                self.references.append(("img", src, line))
            if not attr_map.get("alt", "").strip():
                self.missing_img_alts.append(line)
        elif tag in {"a", "link"}:
            href = attr_map.get("href", "").strip()
            if href:
                self.references.append((tag, href, line))
        elif tag == "script":
            src = attr_map.get("src", "").strip()
            if src:
                self.references.append(("script", src, line))
        elif tag == "svg":
            self._in_svg = True
            self._svg_line = line
            has_aria = bool(attr_map.get("aria-label", "").strip() or attr_map.get("aria-labelledby", "").strip())
            self._svg_has_label = has_aria or self._hidden_stack[-1]
            self._svg_has_title = False
        elif self._in_svg and tag == "title":
            self._in_svg_title = True
            self._title_buf = []

    def handle_data(self, data: str) -> None:
        if self._in_svg_title:
            self._title_buf.append(data)

    def handle_endtag(self, tag: str) -> None:
        if tag == "title" and self._in_svg_title:
            if "".join(self._title_buf).strip():
                self._svg_has_title = True
            self._in_svg_title = False
        elif tag == "svg" and self._in_svg:
            in_captioned_fig = bool(self._figure_has_caption and self._figure_has_caption[-1])
            if not (self._svg_has_label or self._svg_has_title or in_captioned_fig):
                self.svg_errors.append(self._svg_line)
            self._in_svg = False
        elif tag == "figure" and self._figure_has_caption:
            self._figure_has_caption.pop()
        if self._hidden_stack:
            self._hidden_stack.pop()


def github_anchor_slugs(md_path: Path) -> set[str]:
    """Compute GitHub-compatible heading anchor slugs for a Markdown file."""
    slugs: set[str] = set()
    counts: dict[str, int] = {}
    in_fence = False
    for raw_line in md_path.read_text(encoding="utf-8", errors="replace").splitlines():
        stripped = raw_line.strip()
        if stripped.startswith("```"):
            in_fence = not in_fence
            continue
        if in_fence:
            continue
        m = _HEADING_RE.match(raw_line)
        if not m:
            continue
        text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", m.group(2))
        text = re.sub(r"<[^>]+>", "", text).replace("`", "")
        base = re.sub(r"[^\w\s-]", "", text.lower(), flags=re.UNICODE).strip().replace(" ", "-")
        if not base:
            continue
        n = counts.get(base, 0)
        counts[base] = n + 1
        slugs.add(base if n == 0 else f"{base}-{n}")
    return slugs


def _parse_html_attrs(tag_text: str) -> dict[str, str]:
    attrs: dict[str, str] = {}
    for match in _HTML_ATTR_RE.finditer(tag_text):
        key = match.group(1).lower()
        val = match.group(2) if match.group(2) is not None else (match.group(3) or "")
        attrs[key] = val
    return attrs


def check_markdown_links(root: Path) -> list[str]:
    """Return blocking errors for broken internal Markdown links, images, and anchors."""
    root = Path(root).resolve()
    slug_cache: dict[Path, set[str]] = {}
    errors: list[str] = []

    for md in sorted(root.rglob("*.md")):
        if any(part in SKIP_DIRS for part in md.parts):
            continue
        rel_md = md.relative_to(root).as_posix()
        in_fence = False
        for lineno, line in enumerate(md.read_text(encoding="utf-8", errors="replace").splitlines(), start=1):
            if line.strip().startswith("```"):
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            line_no_code = re.sub(r"`[^`]+`", "", line)
            for m in _MD_IMG_RE.finditer(line_no_code):
                alt_text, raw_href = m.group(1).strip(), m.group(2).strip("<>")
                if not alt_text:
                    errors.append(f"{rel_md}:{lineno}: image {raw_href!r} is missing alt text.")
                if not raw_href.startswith(("http://", "https://", "data:")):
                    file_part = raw_href.partition("#")[0]
                    target = (md.parent / unquote(file_part)).resolve()
                    if not target.exists():
                        errors.append(f"{rel_md}:{lineno}: missing local image {raw_href}")
            for m in _HTML_IMG_TAG_RE.finditer(line_no_code):
                attrs = _parse_html_attrs(m.group(0))
                src = attrs.get("src", "").strip()
                alt_text = attrs.get("alt", "").strip()
                if not alt_text:
                    errors.append(f"{rel_md}:{lineno}: HTML <img> {src or '(no src)'} is missing non-empty alt text.")
                if src and not src.startswith(("http://", "https://", "data:", "//")):
                    file_part = src.partition("#")[0].partition("?")[0]
                    target = (md.parent / unquote(file_part)).resolve()
                    if not target.exists():
                        errors.append(f"{rel_md}:{lineno}: missing local HTML image {src}")
            for m in _MD_LINK_RE.finditer(line_no_code):
                href = m.group(2).strip("<>")
                if href.startswith(("http://", "https://", "mailto:", "file://")):
                    continue
                file_part, _, anchor = href.partition("#")
                target = md if not file_part else (md.parent / unquote(file_part)).resolve()
                if not target.exists():
                    try:
                        rel_parts = target.relative_to(root).parts
                    except ValueError:
                        rel_parts = ()
                    if rel_parts and rel_parts[0] in {"dist", ".tmp"}:
                        continue
                    errors.append(f"{rel_md}:{lineno} -> missing {href}")
                    continue
                if anchor and target.is_file() and target.suffix.lower() == ".md":
                    if target not in slug_cache:
                        slug_cache[target] = github_anchor_slugs(target)
                    if anchor not in slug_cache[target]:
                        errors.append(f"{rel_md}:{lineno} -> missing anchor #{anchor} in {target.name}")
    return errors


def check_mermaid_equivalents(root: Path) -> list[str]:
    """Ensure every fenced Mermaid diagram has written text (steps/table/summary) in its section."""
    root = Path(root).resolve()
    errors: list[str] = []
    for md in sorted(root.rglob("*.md")):
        if any(part in SKIP_DIRS for part in md.parts):
            continue
        lines = md.read_text(encoding="utf-8", errors="replace").splitlines()
        in_mermaid = False
        mermaid_start = 0
        blocks: list[tuple[int, int]] = []
        for idx, line in enumerate(lines, start=1):
            stripped = line.strip()
            if not in_mermaid and stripped.startswith("```mermaid"):
                in_mermaid = True
                mermaid_start = idx
            elif in_mermaid and stripped.startswith("```"):
                blocks.append((mermaid_start, idx))
                in_mermaid = False
        for start, end in blocks:
            sec_start = 0
            for i in range(start - 2, -1, -1):
                if lines[i].lstrip().startswith("#"):
                    sec_start = i + 1
                    break
            sec_end = len(lines)
            for i in range(end, len(lines)):
                if lines[i].lstrip().startswith("#"):
                    sec_end = i
                    break
            neighbor_lines = lines[sec_start:start - 1] + lines[end:sec_end]
            cleaned = [
                ln.strip()
                for ln in neighbor_lines
                if ln.strip()
                and not ln.strip().startswith(("```", "<!--"))
                and not re.fullmatch(r"[-:| ]+", ln.strip())
            ]
            if not cleaned:
                errors.append(
                    f"{md.relative_to(root).as_posix()}:{start}: Mermaid block lacks a nearby written text equivalent."
                )
    return errors


def check_html_surfaces(root: Path) -> list[str]:
    """Verify local assets, zero external CDNs, and image/SVG text equivalents in `site/*.html`."""
    root = Path(root).resolve()
    site_dir = root / "site"
    if not site_dir.is_dir():
        return []

    errors: list[str] = []
    for html_path in sorted(site_dir.rglob("*.html")):
        if any(part in SKIP_DIRS for part in html_path.parts):
            continue
        inspector = _HtmlInspector()
        inspector.feed(html_path.read_text(encoding="utf-8", errors="replace"))
        rel = html_path.relative_to(root).as_posix()
        for line in inspector.missing_img_alts:
            errors.append(f"{rel}:{line}: <img> is missing non-empty alt text.")
        for line in inspector.svg_errors:
            errors.append(f"{rel}:{line}: <svg> needs aria-label, aria-labelledby, <title>, aria-hidden, or <figcaption>.")
        for tag, ref, line in inspector.references:
            parsed = urlsplit(ref)
            if parsed.scheme in {"data", "mailto", "javascript"}:
                continue
            if parsed.scheme or parsed.netloc:
                if tag != "a":
                    errors.append(f"{rel}:{line}: external asset forbidden in offline HTML: {ref}")
                continue
            if parsed.path:
                target_rel = unquote(parsed.path)
                if not (html_path.parent / target_rel).exists() and not (root / target_rel).exists():
                    errors.append(f"{rel}:{line}: missing referenced local file {ref}")
    return errors


def check_repo(root: Path = REPO_ROOT) -> list[str]:
    """Run all deterministic blocking documentation checks."""
    root = Path(root).resolve()
    errors: list[str] = []
    errors.extend(check_markdown_links(root))
    errors.extend(check_mermaid_equivalents(root))
    errors.extend(check_html_surfaces(root))
    return errors


def _strip_inline_markup(text: str) -> str:
    text = re.sub(r"`[^`]+`", " token ", text)
    text = re.sub(r"https?://\S+", " url ", text)
    text = re.sub(r"!\[([^\]]*)\]\([^)]+\)", r"\1", text)
    text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)
    text = re.sub(r"<[^>]+>", " ", text)
    text = re.sub(r"[*_~]+", "", text)
    return re.sub(r"\s+", " ", text).strip()


def advisory_suggestions(root: Path = REPO_ROOT) -> list[dict[str, Any]]:
    """Return non-blocking readability hints with file:line locations."""
    root = Path(root).resolve()
    suggestions: list[dict[str, Any]] = []

    for md in sorted(root.rglob("*.md")):
        if any(part in SKIP_DIRS for part in md.parts) or md.name in ADVISORY_SKIP_FILES:
            continue
        rel = md.relative_to(root).as_posix()
        lines = md.read_text(encoding="utf-8", errors="replace").splitlines()
        in_fence = False
        in_frontmatter = bool(lines and lines[0].strip() == "---")
        para_lines: list[tuple[int, str]] = []
        step_streak = 0
        step_streak_start = 0

        def flush_steps() -> None:
            nonlocal step_streak, step_streak_start
            if step_streak > 6:
                suggestions.append({
                    "path": rel,
                    "line": step_streak_start,
                    "rule": "advisory.procedure_too_long",
                    "message": f"Numbered procedure has {step_streak} consecutive steps (target <= 6).",
                })
            step_streak = 0
            step_streak_start = 0

        def flush_paragraph() -> None:
            if not para_lines:
                return
            start_line = para_lines[0][0]
            joined = " ".join(text for _ln, text in para_lines)
            clean = _strip_inline_markup(joined)
            if not clean:
                para_lines.clear()
                return
            sentences = [s.strip() for s in _SENTENCE_SPLIT_RE.split(clean) if s.strip()]
            para_words = re.findall(r"[A-Za-z0-9'-]+", clean)
            if len(sentences) > 6 or len(para_words) > 90:
                suggestions.append({
                    "path": rel,
                    "line": start_line,
                    "rule": "advisory.paragraph_too_long",
                    "message": f"Paragraph has {len(sentences)} sentences / {len(para_words)} words (target <= 6 sentences, <= 90 words).",
                })
            for sent in sentences:
                words = re.findall(r"[A-Za-z0-9'-]+", sent)
                if len(words) > 25:
                    suggestions.append({
                        "path": rel,
                        "line": start_line,
                        "rule": "advisory.sentence_too_long",
                        "message": f"Descriptive sentence has {len(words)} words (target <= 25).",
                    })
                    break
            para_lines.clear()

        for lineno, raw in enumerate(lines, start=1):
            stripped = raw.strip()
            if in_frontmatter:
                if lineno > 1 and stripped == "---":
                    in_frontmatter = False
                continue
            if "<!-- project-bug-log -->" in stripped:
                flush_paragraph()
                flush_steps()
                break
            if stripped.startswith("```"):
                flush_paragraph()
                flush_steps()
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            if (
                not stripped
                or stripped.startswith(("#", "|", ">", "<!--", "---", "<details", "</details", "<summary"))
            ):
                flush_paragraph()
                if stripped.startswith("#"):
                    flush_steps()
                continue

            step_match = _ORDERED_STEP_RE.match(raw)
            if step_match:
                flush_paragraph()
                if step_streak == 0:
                    step_streak_start = lineno
                step_streak += 1
                clean_bullet = _strip_inline_markup(step_match.group(1))
                words = re.findall(r"[A-Za-z0-9'-]+", clean_bullet)
                if len(words) > 20:
                    suggestions.append({
                        "path": rel,
                        "line": lineno,
                        "rule": "advisory.step_too_long",
                        "message": f"Instruction step has {len(words)} words (target <= 20).",
                    })
            elif stripped.startswith(("- ", "* ")):
                flush_paragraph()
                flush_steps()
                clean_bullet = _strip_inline_markup(stripped[2:])
            else:
                flush_steps()
                clean_bullet = _strip_inline_markup(stripped)
                para_lines.append((lineno, stripped))

            if _PASSIVE_RE.search(clean_bullet):
                suggestions.append({
                    "path": rel,
                    "line": lineno,
                    "rule": "advisory.passive_voice",
                    "message": "Consider active voice.",
                })

        flush_paragraph()
        flush_steps()
    return suggestions


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=REPO_ROOT, help="Repository root to inspect.")
    parser.add_argument(
        "--advisory",
        action="store_true",
        help="Run non-blocking readability review instead of blocking checks.",
    )
    parser.add_argument("--json", action="store_true", help="Emit JSON results to stdout.")
    args = parser.parse_args(argv)
    root = args.root.resolve()

    if args.advisory:
        hints = advisory_suggestions(root)
        if args.json:
            print(json.dumps({"advisory": hints}, indent=2))
            return 0
        print(f"### Documentation Advisory Review ({len(hints)} suggestion(s))")
        for item in hints[:60]:
            print(f"- `{item['path']}:{item['line']}` (`{item['rule']}`): {item['message']}")
        if len(hints) > 60:
            print(f"- ... and {len(hints) - 60} more suggestion(s).")
        return 0

    errors = check_repo(root)
    if args.json:
        print(json.dumps({"errors": errors}, indent=2))
    elif errors:
        print(f"DOCUMENTATION CHECK FAILED ({len(errors)} error(s)):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
    else:
        print("DOCUMENTATION CHECK PASSED: 0 broken links/anchors, missing text equivalents, or external offline assets.")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
