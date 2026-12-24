#!/usr/bin/env python
"""Extracts the questions from the original PDF into a canonical format.

Usage:
  python extract_source.py <questions.pdf> [--out tools/.demo/source.json] [--pages 2-78]

Produces the JSON file (default: tools/.demo/source.json) with one record each:
  {n, section, level, q, opts:[a,b,c,d], correct, img}

The PDF breaks words at line ends. Two cases differ:

  'Kollegialitaetsprin' + U+00AD      -> soft hyphen: syllable
  'Glaubens-'                          -> real hyphen: supplementary

Therefore the soft hyphen (U+00AD) is not reinterpreted as a hyphen in
advance, but only decided when the lines are joined. Header/footer lines
and image sources are dropped.

Contents are never changed. verify_cards.py then reports the deviations
from the card deck.
"""
import argparse
import json
import os
import re
import sys

import pymupdf

SHY = "­"                      # soft hyphen
LETTERS = "abcd"

CHROME = [
    re.compile(r"Seite\s+\d+\s*/\s*\d+"),
    re.compile(r"Kanton\s+Zürich"),
    re.compile(r"Direktion der Justiz und des Innern"),
    re.compile(r"^(Gemeindeamt|Abteilung Einbürgerungen|Inhaltsverzeichnis)\s*\d*$"),
    re.compile(r"^Karten:\s*©"),
    re.compile(r"^Kantonaler Grundkenntnistest im?$"),
    re.compile(r"^Einbürgerungsverfahren$"),
]


def clean_line(line):
    line = line.replace(" ", " ").replace("’", "'").replace("‘", "'")
    line = line.replace("„", '"').replace("“", '"')
    line = line.replace("–", "-").replace("—", "-")
    return line.strip()


def is_chrome(line):
    return any(rx.match(line) for rx in CHROME)


def markers_only(line):
    """Line consists only of a) b) c) d) - an image question without option text."""
    return bool(re.findall(r"[a-d]\)", line)) and not re.sub(r"[a-d]\)|\s", "", line)


def join_parts(parts):
    out = ""
    for part in parts:
        part = part.strip()
        if not part:
            continue
        if not out:
            out = part
        elif out.endswith(SHY):
            out = out[:-1] + part          # syllable split -> join
        else:
            out = out + " " + part         # real hyphen stays
    return re.sub(r"[ \t]+", " ", out).strip()


def parse(lines):
    records = []
    state = {"cur": None, "q": [], "opts": [None] * 4,
             "opt": None, "pending": None, "markers": []}
    section, level = "?", "?"

    def reset():
        state["cur"] = None
        state["q"] = []
        state["opts"] = [None] * 4
        state["opt"] = None

    def ensure():
        if state["cur"] is None:
            state["cur"] = {"section": section, "level": level,
                             "correct": None, "img": False}

    def flush():
        if state["cur"] is not None and state["q"]:
            rec = dict(state["cur"])
            rec["q"] = join_parts(state["q"])
            rec["opts"] = [join_parts(p) if p else ""
                           for p in state["opts"]]
            records.append(rec)
        reset()

    def resolve_markers():
        """Consecutive marker lines can span several lines
        (card selection on a map)."""
        buf = state["markers"]
        state["markers"] = []
        if not buf:
            return None
        total = sum(len(re.findall(r"[a-d]\)", l)) for l in buf)
        if total >= 3:
            if state["cur"] is not None and state["q"] and not any(state["opts"]):
                state["cur"]["img"] = True
            else:
                flush()
                ensure()
                state["cur"]["img"] = True
        else:
            return buf
        return None

    for raw in lines:
        line = clean_line(raw)
        if not line or is_chrome(line):
            continue

        # Structure on two lines: "1.1" / "Bund"
        if state["cur"] is None and not state["markers"] and \
                re.fullmatch(r"\d+(\.\d+)?", line):
            state["pending"] = line
            continue
        if state["pending"]:
            pending, state["pending"] = state["pending"], None
            if re.fullmatch(r"(Bund|Kanton|Gemeinde)", line):
                section, level = pending, line.upper()
                flush()
            else:
                flush()
            continue

        if markers_only(line):
            state["markers"].append(line)
            continue
        leftover = resolve_markers()
        if leftover:
            for l in leftover:
                m = re.match(r"^([a-d])\)\s*(.*)$", l)
                if m:
                    ensure()
                    state["opt"] = LETTERS.index(m.group(1))
                    state["opts"][state["opt"]] = [m.group(2)] if m.group(2).strip() else []
            continue

        m = re.fullmatch(r"Richtige\s+Antwort\s*:\s*([a-d])\s*", line, re.I)
        if m:
            if state["cur"] is not None:
                state["cur"]["correct"] = LETTERS.index(m.group(1).lower())
            flush()
            continue

        m = re.match(r"^([a-d])\)\s*(.*)$", line)
        if m:
            ensure()
            state["opt"] = LETTERS.index(m.group(1))
            state["opts"][state["opt"]] = ([m.group(2)] if m.group(2).strip() else [])
            continue

        ensure()
        if state["opt"] is not None:
            state["opts"][state["opt"]].append(line)
        else:
            state["q"].append(line)

    resolve_markers()
    flush()
    for i, r in enumerate(records, 1):
        r["n"] = i
    return records


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("pdf")
    ap.add_argument("--out", default=os.path.join("tools", ".demo", "source.json"))
    ap.add_argument("--pages", default="2-78")
    a = ap.parse_args()

    doc = pymupdf.open(a.pdf)
    lo, _, hi = a.pages.partition("-")
    lo = int(lo) if lo else 1
    hi = int(hi) if hi else doc.page_count

    lines = []
    for pno in range(lo - 1, min(hi, doc.page_count)):
        lines.extend(doc[pno].get_text("text").splitlines())

    recs = parse(lines)
    os.makedirs(os.path.dirname(a.out) or ".", exist_ok=True)
    json.dump({"records": recs}, open(a.out, "w", encoding="utf-8"),
              ensure_ascii=False, indent=1)

    ok = sum(1 for r in recs if r["correct"] is not None)
    img = sum(1 for r in recs if r["img"])
    print(f"Records: {len(recs)}  with answer: {ok}  image questions: {img}")
    return 0 if ok == len(recs) else 1


if __name__ == "__main__":
    sys.exit(main())