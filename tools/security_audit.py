"""Scans the tracked files for credentials and personal paths.

    python tools/security_audit.py            # report and exit code
    python tools/security_audit.py --quiet    # only the exit code

Standard library only. The scan covers the files Git tracks in the current
working tree; it is not an audit of the Git history, of untracked files or of
the CI secrets, and it does not judge entropy. A finding has to be looked at;
the exit code is 1 as long as one is open.

Reviewed exceptions are listed in ALLOW with a reason.
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SKIP_DIRS = {"node_modules", "__pycache__", ".git"}
BINARY = {
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".pdf", ".zip", ".ico", ".woff",
    ".woff2", ".ttf", ".otf", ".eot", ".mp3", ".mp4", ".wav", ".ogg", ".exe",
}

# (name, pattern, what it is)
PATTERNS = [
    ("private key", re.compile(r"-----BEGIN (?:[A-Z ]+ )?PRIVATE KEY-----"),
     "a private key block"),
    ("github token", re.compile(r"\bgh[pousr]_[A-Za-z0-9]{36,}\b"), "a GitHub token"),
    ("github fine token", re.compile(r"\bgithub_pat_[A-Za-z0-9_]{22,}"), "a GitHub fine-grained token"),
    ("aws key", re.compile(r"\bAKIA[0-9A-Z]{16}\b"), "an AWS access key id"),
    ("slack token", re.compile(r"\bxox[baprs]-[A-Za-z0-9-]{10,}"), "a Slack token"),
    ("google api key", re.compile(r"\bAIza[0-9A-Za-z_-]{35}\b"), "a Google API key"),
    ("jwt", re.compile(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}"),
     "a JSON web token"),
    ("home path", re.compile(r"(?:[A-Za-z]:[\\/]Users[\\/]|/home/|/Users/)(?!Public[\\/]|Default[\\/]|user[\\/])[A-Za-z0-9._-]+"),
     "a personal home directory"),
]
# key = value with a value that looks like a secret: long, mixed, no placeholder
ASSIGNMENT = re.compile(
    r"(?i)\b(api[_-]?key|secret|password|passwd|access[_-]?token|auth[_-]?token)\b\s*[:=]\s*['\"]([^'\"]{12,})['\"]")
PLACEHOLDER = re.compile(r"(?i)(your|example|placeholder|dummy|redacted|changeme|xxxx|<|\$\{|\{\{)")

# (path, pattern name, reason) — reviewed, not a finding
ALLOW = []


def tracked_files():
    proc = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True)
    if proc.returncode != 0:
        print("git ls-files failed:", proc.stderr.decode("utf-8", "replace").strip())
        sys.exit(2)
    return [p for p in proc.stdout.decode("utf-8").split("\0") if p]


def is_binary(path):
    if os.path.splitext(path)[1].lower() in BINARY:
        return True
    try:
        with open(path, "rb") as fh:
            return b"\0" in fh.read(8192)
    except OSError:
        return True


def redact(text):
    return text if len(text) <= 60 else text[:57] + "..."


def main(argv):
    quiet = "--quiet" in argv
    findings = []
    scanned = 0
    for rel in tracked_files():
        if any(part in SKIP_DIRS for part in rel.split("/")):
            continue
        path = os.path.join(ROOT, rel)
        if not os.path.isfile(path) or is_binary(path):
            continue
        scanned += 1
        with open(path, encoding="utf-8", errors="replace") as fh:
            for number, line in enumerate(fh, start=1):
                for name, pattern, what in PATTERNS:
                    if pattern.search(line) and (rel, name) not in {(a[0], a[1]) for a in ALLOW}:
                        findings.append((rel, number, name, what, redact(line.strip())))
                m = ASSIGNMENT.search(line)
                if m and not PLACEHOLDER.search(m.group(2)):
                    value = m.group(2)
                    if any(ch.isdigit() for ch in value) and any(ch.isalpha() for ch in value):
                        if (rel, "assignment") not in {(a[0], a[1]) for a in ALLOW}:
                            findings.append((rel, number, "assignment",
                                             "a secret-looking value for " + m.group(1), redact(line.strip())))
    if not quiet:
        print("files scanned: %d" % scanned)
        for rel, number, name, what, text in findings:
            print("%s:%d: %s (%s): %s" % (rel, number, name, what, text))
        print("findings: %d" % len(findings))
        if not findings:
            print("ok")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
