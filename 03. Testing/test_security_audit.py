"""Regression tests for tools/security_audit.py.

    python -m pytest -q "03. Testing/test_security_audit.py"

The positive test scans the tracked files of the repository. The negative tests build
a throwaway Git repository with one planted finding and expect a non-zero exit code.
"""
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
AUDIT = os.path.join(ROOT, "tools", "security_audit.py")


def audit(script, cwd):
    return subprocess.run([sys.executable, script, "--quiet"], cwd=cwd, capture_output=True, text=True)


def build_repo(tmp_path, content):
    root = tmp_path / "repo"
    (root / "tools").mkdir(parents=True)
    shutil.copy(AUDIT, root / "tools" / "security_audit.py")
    (root / "settings.txt").write_text(content, encoding="utf-8")
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    subprocess.run(["git", "add", "-A"], cwd=root, check=True)
    return root


def test_repository_has_no_findings():
    proc = audit(AUDIT, ROOT)
    assert proc.returncode == 0, proc.stdout + proc.stderr


def test_clean_copy_has_no_findings(tmp_path):
    root = build_repo(tmp_path, "port = 8080\n")
    proc = audit(str(root / "tools" / "security_audit.py"), str(root))
    assert proc.returncode == 0, proc.stdout + proc.stderr


def test_github_token_is_reported(tmp_path):
    root = build_repo(tmp_path, "token = ghp_" + "a1B2" * 10 + "\n")
    proc = audit(str(root / "tools" / "security_audit.py"), str(root))
    assert proc.returncode != 0, proc.stdout + proc.stderr


def test_personal_home_path_is_reported(tmp_path):
    # The path is assembled at run time: a literal personal home directory in a
    # tracked file would be reported by tools/security_audit.py itself.
    home = "/".join(["", "home", "irgendeinname", "backup"])
    root = build_repo(tmp_path, "export BACKUP=%s\n" % home)
    proc = audit(str(root / "tools" / "security_audit.py"), str(root))
    assert proc.returncode != 0, proc.stdout + proc.stderr

