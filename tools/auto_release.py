#!/usr/bin/env python3
"""Release on merge — shared by every repository built from the LegendaryLionMan WebApp Boilerplate.

Rule (``04. Documentation/HARNESS-RULES.md``, rule 7):

- every pull request merged into the default branch publishes a release;
- fewer than 5 pull requests in the release  -> patch bump (``v1.4.2`` -> ``v1.4.3``);
- 5 or more pull requests in the release     -> minor bump (``v1.4.3`` -> ``v1.5.0``);
- the major number changes only when the owner runs the workflow by hand with ``bump: major``.

`.github/workflows/auto-release.yml` drives this script. Everything that differs between
repositories lives in ``tools/release.json`` (project-owned); this file is managed by the
boilerplate and must stay identical everywhere.

Subcommands:

- ``prepare``  find the PRs merged since the last tag, pick the bump, rewrite every version
               field, roll the CHANGELOG and run the project's ``after_bump`` commands;
               prints a JSON plan.
- ``guard``    fail when the working tree's version differs from ``--base`` (used by CI so a
               pull request from any harness, LLM or person cannot change the version). The
               release workflow's own pull request (branch release/vX.Y.Z, title
               "release: vX.Y.Z", a higher version, same repository) is let through.
- ``get``      print one value from ``tools/release.json`` for the workflow.
- ``notes``    print the CHANGELOG section of a version (release notes).
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
CONFIG_PATH = REPO_ROOT / "tools" / "release.json"
BUMPS = ("auto", "patch", "minor", "major")
SEMVER = r"(\d+\.\d+\.\d+)"
MONTHS_PT = (
    "janeiro", "fevereiro", "março", "abril", "maio", "junho",
    "julho", "agosto", "setembro", "outubro", "novembro", "dezembro",
)
DEFAULTS = {
    "branch": "main",
    "tag_prefix": "v",
    "minor_threshold": 5,
    "files": [],
    "after_bump": [],
    "setup": "",
    "verify": "",
    "check_workflows": [],
    "publish": [],
    "changelog": {
        "path": "CHANGELOG.md",
        "unreleased": "## [Unreleased]",
        "heading": "## [v{version}] - {date}",
        "changes_heading": "### Changed",
        "pr_heading": "### Pull requests",
    },
}


# --------------------------------------------------------------------------- config
def load_config(root: Path = REPO_ROOT) -> dict:
    raw = json.loads((root / "tools" / "release.json").read_text(encoding="utf-8"))
    cfg = {**DEFAULTS, **raw}
    cfg["changelog"] = {**DEFAULTS["changelog"], **raw.get("changelog", {})}
    if "version_file" not in cfg:
        raise SystemExit("tools/release.json needs a version_file {path, pattern}")
    return cfg


def date_fields(day: dt.date) -> dict:
    return {
        "date": day.isoformat(),
        "date_de": day.strftime("%d.%m.%Y"),
        "date_pt": f"{day.day} de {MONTHS_PT[day.month - 1]} de {day.year}",
    }


# --------------------------------------------------------------------------- the rule
def next_version(current: str, part: str) -> str:
    major, minor, patch = (int(x) for x in current.split("."))
    if part == "major":
        return f"{major + 1}.0.0"
    if part == "minor":
        return f"{major}.{minor + 1}.0"
    if part == "patch":
        return f"{major}.{minor}.{patch + 1}"
    raise ValueError(f"Unknown bump {part!r}")


def decide_bump(pr_count: int, requested: str = "auto", threshold: int = 5) -> str | None:
    """Return the bump to apply, or None when there is nothing to release."""
    if requested not in BUMPS:
        raise ValueError(f"Unknown bump {requested!r}")
    if requested != "auto":
        return requested  # chosen by hand in the workflow form (major needs the owner)
    if pr_count <= 0:
        return None
    return "minor" if pr_count >= threshold else "patch"


def is_release_pr(pr: dict) -> bool:
    """The workflow's own ``release: vX.Y.Z`` pull requests never count as released work."""
    return re.match(r"release: v?\d+\.\d+\.\d+$", pr.get("title", "")) is not None


def prs_until_release(commits: list[list[dict]]) -> list[dict]:
    """Merged PRs of first-parent commits (newest first) up to a release merge, which ends the range."""
    prs: dict[int, dict] = {}
    for found in commits:
        if any(is_release_pr(pr) for pr in found):
            break
        for pr in found:
            prs.setdefault(pr["number"], pr)
    return sorted(prs.values(), key=lambda p: p["number"])


def release_version_of(prs: list[dict]) -> str | None:
    for pr in prs:
        match = re.match(r"release: v?(\d+\.\d+\.\d+)$", pr.get("title", ""))
        if match:
            return match.group(1)
    return None


# --------------------------------------------------------------------------- files
def _pattern_regex(pattern: str, version: str | None = None) -> str:
    """Regex for a ``{version}`` pattern: the given version, or any SemVer when None."""
    if "{version}" not in pattern:
        raise SystemExit(f"Pattern without {{version}}: {pattern!r}")
    before, after = pattern.split("{version}", 1)
    middle = re.escape(version) + r"(?![0-9])" if version else SEMVER
    return re.escape(before) + middle + re.escape(after)


def read_version(cfg: dict, root: Path = REPO_ROOT, text: str | None = None) -> str:
    vf = cfg["version_file"]
    if text is None:
        text = (root / vf["path"]).read_text(encoding="utf-8")
    match = re.search(_pattern_regex(vf["pattern"]), text)
    if not match:
        raise SystemExit(f"No version matching {vf['pattern']!r} in {vf['path']}")
    return match.group(1)


def apply_version(cfg: dict, root: Path, old: str, new: str, day: dt.date) -> list[str]:
    """Write ``new`` into the version file and every entry of ``files``; each must match."""
    fields = {"version": new, **date_fields(day)}
    entries = [cfg["version_file"], *cfg["files"]]
    changed: list[str] = []
    for entry in entries:
        path = root / entry["path"]
        text = path.read_text(encoding="utf-8")
        if "regex" in entry:
            updated, count = re.subn(entry["regex"], entry["replace"].format(**fields), text)
        else:
            replacement = entry["pattern"].replace("{version}", new)
            updated, count = re.subn(_pattern_regex(entry["pattern"], old), lambda _m: replacement, text)
        if count == 0:
            raise SystemExit(f"tools/release.json: {entry.get('pattern') or entry.get('regex')!r} not found in {entry['path']}")
        if updated != text:
            path.write_text(updated, encoding="utf-8", newline="\n")
            changed.append(entry["path"])
    return changed


def roll_changelog(text: str, cl: dict, version: str, day: dt.date, prs: list[dict]) -> str:
    """Move the ``unreleased`` notes (if any) under a new dated heading and list the pull requests."""
    heading = cl["heading"].format(version=version, **date_fields(day))
    pr_lines = "\n".join(f"- {pr['title']} (#{pr['number']})" for pr in prs)
    version_heading = re.compile(_heading_regex(cl["heading"]), re.M)

    unreleased = cl.get("unreleased") or ""
    start = text.find(unreleased + "\n") if unreleased else -1
    if start != -1:
        body_start = start + len(unreleased) + 1
        nxt = version_heading.search(text, body_start)
        body_end = nxt.start() if nxt else len(text)
        body = text[body_start:body_end].strip("\n")
        insert_at, tail = body_start, text[body_end:]
        prefix = text[:insert_at] + "\n"
    else:
        body = ""
        nxt = version_heading.search(text)
        insert_at = nxt.start() if nxt else len(text)
        prefix, tail = text[:insert_at], text[insert_at:]
        if prefix and not prefix.endswith("\n\n"):
            prefix = prefix.rstrip("\n") + "\n\n"

    if not body:
        body = cl["changes_heading"] + "\n" + (pr_lines or "- Maintenance release.")
    elif pr_lines:
        body += "\n\n" + cl["pr_heading"] + "\n" + pr_lines
    return prefix + f"{heading}\n\n{body}\n\n" + tail.lstrip("\n")


def _heading_regex(heading: str) -> str:
    """Regex matching any version heading written with the configured template."""
    out, i = "^", 0
    for match in re.finditer(r"\{(version|date|date_de|date_pt)\}", heading):
        out += re.escape(heading[i:match.start()])
        out += SEMVER if match.group(1) == "version" else ".+?"
        i = match.end()
    return out + re.escape(heading[i:]) + "$"


def changelog_section(text: str, cl: dict, version: str) -> str:
    regex = re.compile(_heading_regex(cl["heading"]), re.M)
    for match in regex.finditer(text):
        if match.group(1) == version:
            nxt = regex.search(text, match.end())
            return text[match.end():nxt.start() if nxt else len(text)].strip("\n") + "\n"
    raise SystemExit(f"No CHANGELOG section for {version}")


# --------------------------------------------------------------------------- git / GitHub
def _run(*cmd: str) -> str:
    return subprocess.run(cmd, cwd=REPO_ROOT, check=True, capture_output=True, text=True).stdout.strip()


def _pulls_of(repo: str, ref: str, branch: str) -> list[dict]:
    out = _run(
        "gh", "api", f"repos/{repo}/commits/{ref}/pulls",
        "--jq", f'[.[] | select(.merged_at != null and .base.ref == "{branch}") | {{number, title}}]',
    )
    return json.loads(out or "[]")


def merged_prs_since_last_tag(repo: str, cfg: dict) -> tuple[str, list[dict]]:
    tag = _run("git", "describe", "--tags", "--abbrev=0", "--match", f"{cfg['tag_prefix']}*", "HEAD")
    shas = _run("git", "rev-list", "--first-parent", f"{tag}..HEAD").split()
    return tag, prs_until_release([_pulls_of(repo, sha, cfg["branch"]) for sha in shas])


def pending_release(repo: str, cfg: dict) -> str | None:
    """Version of a release merge on HEAD that has no tag yet (a run interrupted after the merge)."""
    version = release_version_of(_pulls_of(repo, "HEAD", cfg["branch"]))
    if version is None:
        return None
    tagged = subprocess.run(
        ["git", "rev-parse", "-q", "--verify", f"refs/tags/{cfg['tag_prefix']}{version}"],
        cwd=REPO_ROOT, capture_output=True, text=True,
    )
    return None if tagged.returncode == 0 else version


# --------------------------------------------------------------------------- commands
def cmd_prepare(args: argparse.Namespace) -> int:
    cfg = load_config()
    tag, prs = merged_prs_since_last_tag(args.repo, cfg)
    bump = decide_bump(len(prs), args.bump, cfg["minor_threshold"])
    old = read_version(cfg)
    pending = pending_release(args.repo, cfg)
    if pending:
        bump = None  # finish the interrupted release (tag + publish) before starting a new one
    plan = {"last_tag": tag, "prs": prs, "bump": bump, "from": old, "pending_tag": pending, "version": None}
    if bump is not None:
        new = next_version(old, bump)
        today = dt.datetime.now(dt.timezone.utc).date()
        plan["version"] = new
        plan["files"] = apply_version(cfg, REPO_ROOT, old, new, today)
        cl = cfg["changelog"]
        path = REPO_ROOT / cl["path"]
        path.write_text(roll_changelog(path.read_text(encoding="utf-8"), cl, new, today, prs), encoding="utf-8", newline="\n")
        env = {**os.environ, "RELEASE_VERSION": new}
        for command in cfg["after_bump"]:
            print(f"$ {command}", file=sys.stderr)
            subprocess.run(command, shell=True, cwd=REPO_ROOT, check=True, env=env, stdout=sys.stderr)
    print(json.dumps(plan, ensure_ascii=False))
    return 0


def _version_key(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


def release_pr_of(event: dict, cfg: dict, base: str, head: str) -> bool:
    """True for the release workflow's own pull request: release/vX.Y.Z titled "release: vX.Y.Z".

    It is opened with RELEASE_TOKEN (or GITHUB_TOKEN) by .github/workflows/auto-release.yml.
    The check keeps harnesses from bumping versions by accident; it is not an access control.
    """
    pr = event.get("pull_request") or {}
    tag = f"{cfg['tag_prefix']}{head}"
    same_repo = (pr.get("head", {}).get("repo") or {}).get("full_name") == (pr.get("base", {}).get("repo") or {}).get("full_name")
    return (
        same_repo
        and pr.get("head", {}).get("ref") == f"release/{tag}"
        and pr.get("title") == f"release: {tag}"
        and _version_key(head) > _version_key(base)
    )


def _github_event() -> dict:
    path = os.environ.get("GITHUB_EVENT_PATH")
    if not path or not Path(path).is_file():
        return {}
    return json.loads(Path(path).read_text(encoding="utf-8"))


def cmd_guard(args: argparse.Namespace) -> int:
    cfg = load_config()
    path = cfg["version_file"]["path"]
    base_text = _run("git", "show", f"{args.base}:{path}")
    base, head = read_version(cfg, text=base_text), read_version(cfg)
    if base != head and release_pr_of(_github_event(), cfg, base, head):
        print(f"Release pull request: version {base} -> {head} by the release workflow.")
        return 0
    if base != head:
        print(
            f"::error::This pull request changes the version ({base} -> {head}). Versions are bumped only by "
            "the release workflow after the merge (HARNESS-RULES.md rule 7, Release on merge). Describe the "
            "change under the CHANGELOG's Unreleased section instead.",
        )
        return 1
    print(f"Version unchanged ({head}).")
    return 0


def cmd_get(args: argparse.Namespace) -> int:
    value = load_config()
    for key in args.key.split("."):
        value = value[key]
    if isinstance(value, list):
        for item in value:
            print(" ".join(str(v) for v in item.values()) if isinstance(item, dict) else item)
    else:
        print(value)
    return 0


def cmd_notes(args: argparse.Namespace) -> int:
    cfg = load_config()
    version = args.version.removeprefix(cfg["tag_prefix"])
    text = (REPO_ROOT / cfg["changelog"]["path"]).read_text(encoding="utf-8")
    sys.stdout.write(changelog_section(text, cfg["changelog"], version))
    return 0


def main(argv: list[str] | None = None) -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("prepare", help="Pick the bump from merged PRs and update every version field")
    p.add_argument("--repo", required=True, help="owner/name of the GitHub repository")
    p.add_argument("--bump", default="auto", choices=BUMPS)
    p.set_defaults(func=cmd_prepare)
    g = sub.add_parser("guard", help="Fail if the version differs from --base")
    g.add_argument("--base", required=True, help="git ref of the pull request's base")
    g.set_defaults(func=cmd_guard)
    k = sub.add_parser("get", help="Print a value of tools/release.json")
    k.add_argument("key")
    k.set_defaults(func=cmd_get)
    n = sub.add_parser("notes", help="Print the CHANGELOG section of a version")
    n.add_argument("version")
    n.set_defaults(func=cmd_notes)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
