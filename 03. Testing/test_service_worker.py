"""Regression tests for the service worker of the quiz (play/sw.js).

    python -m pytest -q "03. Testing/test_service_worker.py"

Every GitHub Pages site of the account shares one origin, so the worker may only
read from and write to its own cache, and a failed write must never break the
response. These tests read the source; the behaviour is covered by the browser
suite in tools/.demo/e2e.py.
"""
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SW = os.path.join(ROOT, "play", "sw.js")


def source():
    with open(SW, encoding="utf-8") as fh:
        return fh.read()


def function(text, name):
    match = re.search(r"function " + name + r"\(.*?\n}\n", text, re.S)
    assert match, "play/sw.js has no function %s()" % name
    return match.group(0)


def test_reads_come_from_the_cache_of_this_app():
    text = source()
    assert "caches.match(" not in text, "a global read searches the caches of every app"
    assert "caches.open(CACHE).then((cache) => cache.match(request))" in function(text, "matchIn")


def test_writes_are_kept_alive_and_cannot_fail_the_response():
    keep = function(source(), "keep")
    assert "event.waitUntil(caches.open(CACHE).then((cache) => cache.put(request, copy)).catch(() => {}))" in keep
    assert "return response;" in keep


def test_only_complete_answers_of_this_origin_are_cached():
    keep = function(source(), "keep")
    assert "response.status === 200" in keep
    assert "response.type === 'basic'" in keep


def test_requests_outside_the_app_are_left_to_the_browser():
    text = source()
    assert "url.origin !== self.location.origin" in text
    assert "url.pathname.startsWith(SCOPE_PATH)" in text


def test_only_own_caches_are_deleted():
    text = source()
    assert "key.startsWith(PREFIX) && key !== CACHE" in text
    assert "caches.delete(key)" in text
