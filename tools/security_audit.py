"""tools/security_audit.py — Portable secret, private-key & hardcoded user-path scanner.

Findings name the rule, the relative file and the line only: the matched text (a secret or
a personal path) is never stored or printed, so CI logs and chat transcripts stay clean.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

SKIP_DIRS = {
    ".git", "__pycache__", ".pytest_cache", ".venv", "venv",
    "dist", "build", "qa_screenshots", "node_modules", ".meta", ".tmp",
}
SKIP_EXTENSIONS = {
    ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".bmp",
    ".mp3", ".wav", ".flac", ".mp4", ".mov", ".webm",
    ".db", ".db-wal", ".db-shm", ".pyc", ".woff", ".woff2",
}

ALLOWED_PLACEHOLDER_USERS = {
    "<user>", "<username>", "user", "username", "yourname", "your-user",
    "alice", "bob", "runner", "vscode", "codespace", "developer", "...",
}

CONTENT_PATTERNS: list[tuple[str, re.Pattern[str]]] = [
    (
        "api_key_or_token",
        re.compile(
            r"\b(?:sk-[A-Za-z0-9_-]{20,}|sk-or-[A-Za-z0-9_-]{20,}|sk-proj-[A-Za-z0-9_-]{20,}|"
            r"ghp_[A-Za-z0-9_]{20,}|gho_[A-Za-z0-9_]{20,}|ghu_[A-Za-z0-9_]{20,}|"
            r"ghs_[A-Za-z0-9_]{20,}|ghr_[A-Za-z0-9_]{20,}|github_pat_[A-Za-z0-9_]{20,}|"
            r"AIzaSy[A-Za-z0-9_-]{20,}|xai-[A-Za-z0-9_-]{20,}|"
            r"AKIA[A-Z0-9]{16}|ASIA[A-Z0-9]{16})\b"
        ),
    ),
    (
        "private_key_block",
        re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH |DSA |PGP )?PRIVATE KEY-----"),
    ),
    (
        "credentialed_db_uri",
        re.compile(r"(?:postgres|postgresql|mongodb|redis|mysql)://[^\"'\s]+:[^@\s]+@"),
    ),
]

PATH_PATTERNS: list[tuple[str, re.Pattern[str]]] = [
    # One or two backslashes (escaped in JSON / Python strings) or a forward slash after the drive.
    (
        "hardcoded_windows_user_path",
        re.compile(r"[A-Za-z]:(?:\\{1,2}|/)Users(?:\\{1,2}|/)([^\\/\s\"'`<>)\]]+)", re.IGNORECASE),
    ),
    ("hardcoded_macos_user_path", re.compile(r"(?<![A-Za-z0-9_:])/Users/([^/\s\"'`<>)\]]+)")),
    ("hardcoded_linux_user_path", re.compile(r"(?<![A-Za-z0-9_])/home/([^/\s\"'`<>)\]]+)")),
]


def _candidate_files(root: Path) -> list[Path]:
    """Use ``git ls-files`` when inside a git repo, plus fallback walk for pre-init repos."""
    git_dir = root / ".git"
    if git_dir.exists():
        try:
            proc = subprocess.run(
                ["git", "-C", str(root), "ls-files", "--cached", "--others", "--exclude-standard"],
                capture_output=True,
                text=True,
                timeout=15,
                check=True,
            )
            files = [root / line for line in proc.stdout.splitlines() if line.strip()]
            if files:
                return files
        except Exception:
            pass
    return [p for p in root.rglob("*") if p.is_file()]


def scan_repo(root: Path = REPO_ROOT) -> list[dict[str, object]]:
    """Return findings for secrets, private keys, or hardcoded personal user paths."""
    root = Path(root).resolve()
    findings: list[dict[str, object]] = []
    self_path = Path(__file__).resolve()

    for path in _candidate_files(root):
        if not path.is_file():
            continue
        try:
            rel = path.resolve().relative_to(root)
        except ValueError:
            continue
        if any(part in SKIP_DIRS for part in rel.parts):
            continue
        if path.suffix.lower() in SKIP_EXTENSIONS:
            continue
        if path.resolve() == self_path or rel.as_posix() == "tools/security_audit.py":
            continue
        try:
            text = path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue

        for lineno, line in enumerate(text.splitlines(), start=1):
            for rule, pat in CONTENT_PATTERNS:
                if pat.search(line):
                    findings.append({"file": rel.as_posix(), "line": lineno, "rule": rule})
            for rule, pat in PATH_PATTERNS:
                for match in pat.finditer(line):
                    user_seg = match.group(1).strip().strip(".,;:")
                    if user_seg.lower() in ALLOWED_PLACEHOLDER_USERS or user_seg.startswith("<"):
                        continue
                    findings.append({"file": rel.as_posix(), "line": lineno, "rule": rule})
                    break  # one finding per rule and line is enough to locate it
    return findings


# Printed instead of the rule id: fixed text only, nothing derived from what was scanned.
RULE_LABELS = {
    "api_key_or_token": "api_key_or_token (API key or access token)",
    "private_key_block": "private_key_block (PEM private key)",
    "credentialed_db_uri": "credentialed_db_uri (database URL with a password)",
    "hardcoded_windows_user_path": "hardcoded_windows_user_path",
    "hardcoded_macos_user_path": "hardcoded_macos_user_path",
    "hardcoded_linux_user_path": "hardcoded_linux_user_path",
}


def format_finding(finding: dict[str, object]) -> str:
    """One report line: fixed rule label, relative path and line number (never the matched text)."""
    label = RULE_LABELS.get(str(finding["rule"]), "finding")
    return f"  [{label}] {finding['file']}:{int(finding['line'])}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Secret, private-key & hardcoded-path scanner")
    parser.add_argument("--root", type=Path, default=REPO_ROOT)
    parser.add_argument("-q", "--quiet", action="store_true", help="Suppress output when passing")
    args = parser.parse_args(argv)

    findings = scan_repo(args.root)
    if findings:
        print(f"SECURITY AUDIT FAILED ({len(findings)} finding(s)):")
        for f in findings:
            print(format_finding(f))
        print("The matched text is not shown: open each file at that line to review it.")
        return 1

    if not args.quiet:
        print("SECURITY AUDIT PASSED: 0 secrets, private keys, or hardcoded user paths found.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
