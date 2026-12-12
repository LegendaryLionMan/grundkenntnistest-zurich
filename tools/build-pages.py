#!/usr/bin/env python3
"""Creates play/pages.js from the original question catalogue.

Prerequisite is source.json from extract_source.py:

  python .github/skills/verify-quiz-cards/scripts/extract_source.py \
      source/grundkenntnistest-fragen.pdf --out tools/.demo/source.json
  python tools/build-pages.py            # writes play/pages.js
  python tools/build-pages.py tmp.js     # writes elsewhere (for comparison)

The exit code is 1 if a question is not found or the page sequence is not
monotonic.
"""
import json, os, re, sys, unicodedata
import pymupdf

PDF = "source/grundkenntnistest-fragen.pdf"
SRC = os.environ.get("SOURCE_JSON", os.path.join("tools", ".demo", "source.json"))
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join("play", "pages.js")


def norm(s):
    s = unicodedata.normalize("NFKC", s).lower()
    return re.sub(r"[^0-9a-zäöüß]", "", s)


doc = pymupdf.open(PDF)
src = json.load(open(SRC, encoding="utf-8"))["records"]
pages = [norm(doc[i].get_text("text")) for i in range(doc.page_count)]


def candidates(q):
    for L in (len(q), 80, 60, 45, 32, 24, 16):
        key = q[:L]
        if len(key) < 12:
            break
        hits = [i + 1 for i, t in enumerate(pages) if key in t]
        if hits:
            return L, hits
    return 0, []


mapping = {}
prev = 1
nohit = []
for rec in src:
    n = rec["n"]
    q = norm(rec["q"])
    L, hits = candidates(q)
    if not hits:
        nohit.append(n)
        mapping[n] = prev
        continue
    after = [p for p in hits if p >= prev]
    mapping[n] = min(after) if after else max(hits)
    prev = mapping[n]

bad = [n for n in range(2, 351) if mapping[n] < mapping[n - 1]]

lines = [
    "/* Seiten der Fragen im Original-Fragenkatalog (source/grundkenntnistest-fragen.pdf).",
    "   Index = Kartennummer - 1, Wert = Seitenzahl im PDF (gedruckte Nummer = PDF-Seite).",
    "   Abgeleitet aus dem PDF, nicht von Hand bearbeiten: tools/build-pages.py. */",
    "window.PAGE_OF = [" + ", ".join(str(mapping[n]) for n in range(1, 351)) + "];",
]
with open(OUT, "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(lines) + "\n")

print("written:", OUT)
print("Cards:", len(mapping), "without match:", nohit, "not monotonic:", bad)
sys.exit(1 if (nohit or bad) else 0)
