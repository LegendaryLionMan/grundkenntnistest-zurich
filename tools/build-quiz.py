#!/usr/bin/env python3
"""Build the two web versions of the quiz.

  python tools/build-quiz.py             # both outputs
  python tools/build-quiz.py --download  # download/Grundkenntnistest-Zuerich-Quiz.html
  python tools/build-quiz.py --site      # site/ (the folder published to GitHub Pages)

The single file inlines everything: stylesheet, scripts, fonts and all banners
as data URIs, so it works offline from a double click. The site folder holds
the same quiz with real files, plus the web app manifest, the service worker
and the icons, so that it can be installed as an app; the single file has none
of them. Neither output contains a PDF.

Input is the committed web banner set (web/banners/*.webp) and the start card
image (web/splash.webp), both written by tools/make-web-banners.py, so no image
library is needed here and both outputs use exactly the same images. Standard
library only.
"""
import argparse
import base64
import json
import os
import re
import shutil
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLAY = os.path.join(ROOT, "play")
SRC = os.path.join(ROOT, "src")
WEB_BANNERS = os.path.join(ROOT, "web", "banners")
DOWNLOAD = os.path.join(ROOT, "download", "Grundkenntnistest-Zuerich-Quiz.html")
SITE = os.path.join(ROOT, "site")

SCRIPT_RE = re.compile(r'<script src="([^"]+)"></script>')
LINK_RE = re.compile(r'<link rel="stylesheet" href="([^"]+)">')
FONT_RE = re.compile(r"url\('([^']+\.woff2)'\)")
BANNER_RE = re.compile(r'"(assets/banners/[^"]+)"')

# Mosaic band of the quiz start card (play/game.js resolves it through the map).
SPLASH_SRC = "assets/explore/mosaik/explore-mosaik-querschnitt.jpg"
SPLASH_WEB = os.path.join(ROOT, "web", "splash.webp")

# Illustrations of the "Offiziell" verdict, stored with the quiz (play/assets/).
PLAY_ASSETS = ["assets/tell-pass.jpg", "assets/tell-fail.jpg"]
PLAY_MIME = {".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".png": "image/png", ".webp": "image/webp"}

# The picture questions (cards 55, 110, 289) show four answer images each.
PICTURE_CARDS = (55, 110, 289)

# Web app manifest, service worker and icons (PWA): only the site folder has them.
PWA_FILES = ["manifest.webmanifest", "sw.js"]
PWA_ASSETS = ["assets/icon-192.png", "assets/icon-512.png",
              "assets/icon-maskable-512.png", "assets/apple-touch-icon.png"]
# Blocks in play/index.html that are marked <!-- PWA-BEGIN --> ... <!-- PWA-END -->
PWA_BLOCK_RE = re.compile(r"[ \t]*<!-- PWA-BEGIN -->.*?<!-- PWA-END -->\n?", re.S)


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def copy(source, target):
    os.makedirs(os.path.dirname(target), exist_ok=True)
    shutil.copyfile(source, target)


def data_uri(path, mime):
    with open(path, "rb") as f:
        return "data:%s;base64,%s" % (mime, base64.b64encode(f.read()).decode("ascii"))


def web_name(path):
    return os.path.splitext(os.path.basename(path))[0] + ".webp"


def banner_paths():
    """Banner files referenced by src/banners.js, in a stable order."""
    paths = sorted(set(BANNER_RE.findall(read(os.path.join(SRC, "banners.js")))))
    missing = [p for p in paths if not os.path.exists(os.path.join(WEB_BANNERS, web_name(p)))]
    if missing:
        raise SystemExit("missing web banners (run tools/make-web-banners.py): %s"
                         % ", ".join(missing))
    return paths


def source_images():
    folder = os.path.join(SRC, "assets", "source")
    return sorted(n for n in os.listdir(folder) if n.lower().endswith(".png"))


def asset_map(resolve):
    """window.QUIZ_ASSETS: key = path used by play/game.js, value = final address."""
    assets = {}
    for path in banner_paths():
        assets["../src/" + path] = resolve("banner", path)
    for name in source_images():
        assets["../src/assets/source/" + name] = resolve("source", name)
    if not os.path.exists(SPLASH_WEB):
        raise SystemExit("missing %s (run tools/make-web-banners.py --splash)"
                         % os.path.relpath(SPLASH_WEB, ROOT))
    assets["../src/" + SPLASH_SRC] = resolve("splash", SPLASH_SRC)
    for rel in PLAY_ASSETS:
        if not os.path.exists(os.path.join(PLAY, rel)):
            raise SystemExit("missing %s" % os.path.relpath(os.path.join(PLAY, rel), ROOT))
        assets[rel] = resolve("play", rel)
    return assets


def download_resolver(kind, name):
    if kind == "banner":
        return data_uri(os.path.join(WEB_BANNERS, web_name(name)), "image/webp")
    if kind == "splash":
        return data_uri(SPLASH_WEB, "image/webp")
    if kind == "play":
        return data_uri(os.path.join(PLAY, name), PLAY_MIME[os.path.splitext(name)[1].lower()])
    return data_uri(os.path.join(SRC, "assets", "source", name), "image/png")


def site_resolver(kind, name):
    if kind == "banner":
        return "assets/banners/" + web_name(name)
    if kind == "splash":
        return "assets/splash.webp"
    if kind == "play":
        return name
    return "assets/source/" + name


def build_download(assets):
    doc = read(os.path.join(PLAY, "index.html"))
    css = read(os.path.join(PLAY, "game.css"))
    css = FONT_RE.sub(
        lambda m: "url('%s')" % data_uri(os.path.normpath(os.path.join(PLAY, m.group(1))), "font/woff2"),
        css)
    doc = LINK_RE.sub(lambda m: "<style>\n" + css + "</style>", doc)

    def inline(match):
        code = read(os.path.normpath(os.path.join(PLAY, match.group(1))))
        code = code.replace("</script", "<\\/script")
        head = ""
        if match.group(1).endswith("game.js"):
            head = "<script>window.QUIZ_ASSETS = %s;</script>\n" % json.dumps(assets, sort_keys=True)
        return head + "<script>\n" + code + "\n</script>"

    doc = SCRIPT_RE.sub(inline, doc)
    doc = PWA_BLOCK_RE.sub("", doc)
    doc = doc.replace("<!DOCTYPE html>",
                      "<!DOCTYPE html>\n<!-- Generated by tools/build-quiz.py. Do not edit by hand. -->", 1)
    write(DOWNLOAD, doc)
    return os.path.getsize(DOWNLOAD)


def build_site(assets):
    if os.path.isdir(SITE):
        shutil.rmtree(SITE)
    os.makedirs(SITE)

    css = read(os.path.join(PLAY, "game.css"))
    for rel in set(FONT_RE.findall(css)):
        name = os.path.basename(rel)
        copy(os.path.normpath(os.path.join(PLAY, rel)), os.path.join(SITE, "assets", "fonts", name))
    css = FONT_RE.sub(lambda m: "url('assets/fonts/%s')" % os.path.basename(m.group(1)), css)
    write(os.path.join(SITE, "game.css"), css)

    doc = read(os.path.join(PLAY, "index.html"))

    def link(match):
        source = match.group(1)
        target = source.replace("../src/", "")
        copy(os.path.normpath(os.path.join(PLAY, source)),
             os.path.join(SITE, target.replace("/", os.sep)))
        head = ""
        if source.endswith("game.js"):
            write(os.path.join(SITE, "assets.js"),
                  "window.QUIZ_ASSETS = %s;\n" % json.dumps(assets, sort_keys=True))
            head = '<script src="assets.js"></script>\n'
        return head + '<script src="%s"></script>' % target

    doc = SCRIPT_RE.sub(link, doc)
    write(os.path.join(SITE, "index.html"), doc)

    for path in banner_paths():
        copy(os.path.join(WEB_BANNERS, web_name(path)),
             os.path.join(SITE, "assets", "banners", web_name(path)))
    for name in source_images():
        copy(os.path.join(SRC, "assets", "source", name),
             os.path.join(SITE, "assets", "source", name))
    copy(SPLASH_WEB, os.path.join(SITE, "assets", "splash.webp"))
    for rel in PLAY_ASSETS:
        copy(os.path.join(PLAY, rel), os.path.join(SITE, rel.replace("/", os.sep)))
    for rel in PWA_FILES + PWA_ASSETS:
        source = os.path.join(PLAY, rel)
        if not os.path.exists(source):
            raise SystemExit("missing %s (run tools/render-icons.mjs)" % os.path.relpath(source, ROOT))
        copy(source, os.path.join(SITE, rel.replace("/", os.sep)))

    total = 0
    for folder, _, files in os.walk(SITE):
        for name in files:
            total += os.path.getsize(os.path.join(folder, name))
    return total


def expected_source_images():
    """File names of the answer images the picture questions need."""
    return ["q%03d_%s.png" % (n, letter) for n in PICTURE_CARDS for letter in "abcd"]


def check_sources():
    """Every picture question needs its four answer images: complete, no extras."""
    folder = os.path.join(SRC, "assets", "source")
    have = sorted(n for n in os.listdir(folder) if n.lower().endswith(".png"))
    want = sorted(expected_source_images())
    missing = [n for n in want if n not in have]
    extra = [n for n in have if n not in want]
    if missing or extra:
        raise SystemExit("answer images differ from the picture questions: missing %s, unexpected %s"
                         % (", ".join(missing) or "-", ", ".join(extra) or "-"))
    for name in want:
        with open(os.path.join(folder, name), "rb") as f:
            data = f.read()
        if data[:8] != b"\x89PNG\r\n\x1a\n" or data[-8:-4] != b"IEND":
            raise SystemExit("%s is not a complete PNG file" % name)


def check_asset_map(assets):
    """Every answer image must be reachable through the map."""
    for name in expected_source_images():
        key = "../src/assets/source/" + name
        if not assets.get(key):
            raise SystemExit("asset map lacks %s" % key)


def check_download(path):
    """The single file must not depend on anything outside itself."""
    doc = read(path)
    for needle in ('<script src="', '<link rel="stylesheet"', "serviceWorker", "manifest.webmanifest"):
        if needle in doc:
            raise SystemExit("single file still contains %r" % needle)


def check_site(folder, assets):
    """Every file the site version refers to must exist, and so must every
    entry of the service worker's precache lists."""
    for key, value in assets.items():
        if value.startswith("data:"):
            continue
        if not os.path.exists(os.path.join(folder, value.replace("/", os.sep))):
            raise SystemExit("site lacks %s (%s)" % (value, key))
    sw = read(os.path.join(folder, "sw.js"))
    for block in ("SHELL", "ESSENTIAL"):
        found = re.search(block + r"\s*=\s*\[(.*?)\]", sw, re.S)
        if not found:
            raise SystemExit("service worker has no %s list" % block)
        for entry in re.findall(r"'([^']+)'", found.group(1)):
            if entry == "./":
                continue
            if not os.path.exists(os.path.join(folder, entry.replace("/", os.sep))):
                raise SystemExit("service worker precaches a missing file: %s" % entry)


def main():
    parser = argparse.ArgumentParser(description="Build the web versions of the quiz.")
    parser.add_argument("--download", action="store_true", help="only the single HTML file")
    parser.add_argument("--site", action="store_true", help="only the site folder")
    args = parser.parse_args()
    both = not (args.download or args.site)

    check_sources()
    if both or args.download:
        assets = asset_map(download_resolver)
        check_asset_map(assets)
        size = build_download(assets)
        check_download(DOWNLOAD)
        print("download: %s (%.1f MB)" % (os.path.relpath(DOWNLOAD, ROOT), size / 1048576))
    if both or args.site:
        assets = asset_map(site_resolver)
        check_asset_map(assets)
        size = build_site(assets)
        check_site(SITE, assets)
        print("site: %s (%.1f MB)" % (os.path.relpath(SITE, ROOT), size / 1048576))
    return 0


if __name__ == "__main__":
    sys.exit(main())
