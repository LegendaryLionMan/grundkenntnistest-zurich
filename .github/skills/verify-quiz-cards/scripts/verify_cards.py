#!/usr/bin/env python
"""Checks the card data word for word against the original PDF.

Usage:
  python verify_cards.py --source tools/.demo/source.json --deck <src/data>
                         [--json report.json] [--limit 0]

Procedure
  1. Bring both sides into a canonical form (capitalisation, typographic
     characters, soft hyphens, ellipses).
  2. Match the records in delivery order (difflib). That way duplicate
     question texts are assigned correctly and missing cards become visible,
     instead of comparing everything against a wrong position.
  3. Check each pair field by field: question, options a-d, correct
     letter, section, level.
  4. First the condensed comparison (without whitespace/hyphens), then a
     word-for-word diff. That separates layout artefact from content error.

Return code 0 = everything identical, 1 = deviations.
"""
import argparse
import difflib
import json
import os
import re
import sys
import unicodedata

LETTERS = "abcd"

# Allowed normalisations. Purely typographic, never content.
TYPO = [
    (r"[\u2018\u2019\u02bc\u00b4]", "'"),   # typographic apostrophe
    (r"[\u201c\u201d\u201e\u201f\u00ab\u00bb]", '"'),  # quotation marks
    (r"[\u2010\u2011\u2012\u2013\u2014\u2015]", "-"),  # hyphen variants
    (r"\u00a0", " "),
    (r"\u2026", "..."),                  # ellipsis
    # The PDF extraction delivers "..." as ". . ." with spaces.
    (r"\s*\.\s*\.\s*\.", "..."),
    (r"\u00ad", ""),                     # soft hyphen
]


def canon(s: str) -> str:
    if not s:
        return ""
    s = unicodedata.normalize("NFC", s)
    for pat, rep in TYPO:
        s = re.sub(pat, rep, s)
    return re.sub(r"\s+", " ", s).strip()


def key(s: str) -> str:
    """Condensed comparison key: lower case, without separators."""
    s = canon(s).lower()
    return re.sub(r"[^\w'.,%]+", "", s)


def words(s: str):
    s = canon(s).lower()
    s = re.sub(r"[^a-z0-9äöüß']+", " ", s)
    return [w for w in s.split(" ") if w]


def first_diff(expected, got):
    if expected == got:
        return None
    n = min(len(expected), len(got))
    for i in range(n):
        if expected[i] != got[i]:
            return {"pos": i, "src": expected[i], "deck": got[i]}
    return {"pos": n,
            "src": " ".join(expected[n:n + 4]) or "<Ende>",
            "deck": " ".join(got[n:n + 4]) or "<Ende>"}


def load_deck(deck_dir: str):
    """Reads the card rows in delivery order."""
    out = []
    for path in sorted(os.listdir(deck_dir)):
        if not path.endswith(".js"):
            continue
        src = open(os.path.join(deck_dir, path), encoding="utf-8").read()
        src = re.sub(r"/\*.*?\*/", " ", src, flags=re.S)
        src = re.sub(r"^\s*//.*$", " ", src, flags=re.M)
        for m in re.finditer(r'"((?:[^"\\]|\\.)*)"\s*(?=,|\))', src):
            out.append(m.group(1).replace('\\"', '"').replace("\\\\", "\\"))
    return out


def parse_row(row: str):
    p = row.split("|")
    if len(p) < 8:
        return None
    try:
        idx = int(p[7])
    except ValueError:
        return None
    return {"section": p[0], "level": p[1], "q": p[2],
            "opts": [p[3], p[4], p[5], p[6]], "correct": idx,
            "img": len(p) > 8 and p[8] == "img"}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--source", required=True)
    ap.add_argument("--deck", required=True)
    ap.add_argument("--json")
    ap.add_argument("--limit", type=int, default=0)
    a = ap.parse_args()

    src = json.load(open(a.source, encoding="utf-8"))["records"]
    rows = load_deck(a.deck)
    deck = [parse_row(r) for r in rows]
    bad = [i + 1 for i, d in enumerate(deck) if d is None]

    print(f"Original : {len(src)} records")
    print(f"Cards   : {len(deck)} rows" + (f"  ({len(bad)} unparsable)" if bad else ""))

    issues = []


    notes = []
    sm = difflib.SequenceMatcher(None, [key(r["q"]) for r in src],
                                 [key(d["q"]) for d in deck], autojunk=False)
    matched = 0
    def compare(s, d, card):
        """Checks one pair of source and deck field by field."""
        nonlocal matched
        matched += 1
        if s["section"] != d["section"]:
            issues.append({"kind": "section", "card": card,
                           "detail": f"{d['section']} != Original {s['section']}"})
        if s["level"] != d["level"]:
            issues.append({"kind": "level", "card": card,
                           "detail": f"{d['level']} != Original {s['level']}"})
        if s["correct"] != d["correct"]:
            got = LETTERS[d["correct"]] if d["correct"] is not None else "?"
            want = LETTERS[s["correct"]] if s["correct"] is not None else "?"
            issues.append({"kind": "correct", "card": card,
                           "detail": f"Card {got} != Original {want}"})
        if bool(s["img"]) != bool(d["img"]):
            issues.append({"kind": "imgflag", "card": card,
                           "detail": f"Image question={bool(d['img'])}, "
                                     f"Original={bool(s['img'])}"})
        fields = [("Question", s["q"], d["q"])]
        fields += [(f"Option {LETTERS[i]}", s["opts"][i], d["opts"][i])
                   for i in range(4)]
        for lbl, es, ds in fields:
            if s["img"]:
                # Image question: in the original there is no option text.
                # Cards that added text are only noted down - added
                # text cannot be checked.
                if ds and canon(ds):
                    notes.append({"kind": "imgtext", "card": card,
                                  "field": lbl, "detail": canon(ds)})
                continue
            if key(es) == key(ds):
                # Words identical. Report punctuation/formatting
                # anyway - the assignment is word for word.
                if canon(es) != canon(ds):
                    issues.append({"kind": "format", "card": card,
                                   "field": lbl, "original": canon(es),
                                   "deck": canon(ds), "diff": None})
                continue
            issues.append({"kind": "text", "card": card, "field": lbl,
                           "original": canon(es), "deck": canon(ds),
                           "diff": first_diff(words(es), words(ds))})

    for tag, i1, i2, j1, j2 in sm.get_opcodes():
        if tag == "equal":
            for k in range(i2 - i1):
                compare(src[i1 + k], deck[j1 + k], j1 + k + 1)
        elif tag == "replace":
            # Same number, different text -> field comparison, do NOT
            # treat as missing/extra. Otherwise real word deviations
            # disappear unreported.
            common = min(i2 - i1, j2 - j1)
            for k in range(common):
                compare(src[i1 + k], deck[j1 + k], j1 + k + 1)
            for i in range(i1 + common, i2):
                issues.append({"kind": "missing", "card": 0,
                               "source_n": src[i]["n"],
                               "detail": canon(src[i]["q"]),
                               "opts": [canon(o) for o in src[i]["opts"]],
                               "correct": src[i]["correct"],
                               "section": src[i]["section"]})
            for j in range(j1 + common, j2):
                issues.append({"kind": "extra", "card": j + 1,
                               "detail": canon(deck[j]["q"]),
                               "section": deck[j]["section"],
                               "opts": [canon(o) for o in deck[j]["opts"]],
                               "correct": deck[j]["correct"]})
        elif tag == "delete":
            for i in range(i1, i2):
                issues.append({"kind": "missing", "card": 0,
                               "source_n": src[i]["n"],
                               "detail": canon(src[i]["q"]),
                               "opts": [canon(o) for o in src[i]["opts"]],
                               "correct": src[i]["correct"],
                               "section": src[i]["section"]})
        elif tag == "insert":
            for j in range(j1, j2):
                issues.append({"kind": "extra", "card": j + 1,
                               "detail": canon(deck[j]["q"]),
                               "section": deck[j]["section"],
                               "opts": [canon(o) for o in deck[j]["opts"]],
                               "correct": deck[j]["correct"]})

    # Missing and surplus cards with identical question text are the
    # same question at a different position. That is allowed - but ONLY
    # if options, correct letter and section match as well.
    # Otherwise it is a real deviation and stays reported.
    missing = [i for i in issues if i["kind"] == "missing"]
    extra = [i for i in issues if i["kind"] == "extra"]
    kept = [i for i in issues if i["kind"] not in ("missing", "extra")]
    used_extra = set()
    for m in missing:
        cand = [(j, e) for j, e in enumerate(extra)
                if j not in used_extra and e["detail"] == m["detail"]]
        if not cand:
            kept.append(m)
            continue
        j, e = cand[0]
        used_extra.add(j)
        bad = []
        if m.get("section") and e.get("section") and m["section"] != e["section"]:
            bad.append(f"Section {e['section']} != Original {m['section']}")
        if m.get("correct") is not None and e.get("correct") is not None \
                and m["correct"] != e["correct"]:
            bad.append(f"correct {LETTERS[e['correct']]} != "
                       f"Original {LETTERS[m['correct']]}")
        for i in range(4):
            es, ds = (m.get("opts") or [""] * 4)[i], (e.get("opts") or [""] * 4)[i]
            if es and ds and key(es) != key(ds):
                bad.append(f"Option {LETTERS[i]}: '{canon(es)}' != '{canon(ds)}'")
        if bad:
            kept.append({"kind": "moved_differs", "card": e["card"],
                         "detail": m["detail"], "problems": bad})
        else:
            notes.append({"kind": "moved", "card": e["card"], "field": "",
                          "detail": m["detail"]})
    for j, e in enumerate(extra):
        if j not in used_extra:
            kept.append(e)
    issues = kept

    out = {"records_source": len(src), "records_deck": len(deck),
           "matched": matched, "issues": issues, "issue_count": len(issues),
           "notes": notes}
    if a.json:
        json.dump(out, open(a.json, "w", encoding="utf-8"),
                  ensure_ascii=False, indent=1)

    print(f"matched: {matched}/{min(len(src), len(deck))}")
    print(f"Deviations: {len(issues)}  Notes: {len(notes)}")
    shown = issues[:a.limit] if a.limit else issues
    for it in shown:
        if it["kind"] == "text":
            print(f"\n[Card {it['card']}] {it['field']}")
            print(f"  Original : {it['original']}")
            print(f"  Card    : {it['deck']}")
            d = it.get("diff")
            if d:
                print(f"  at pos {d['pos']}: '{d['src']}' vs '{d['deck']}'")
        elif it["kind"] == "missing":
            print(f"\n[MISSING — Original no. {it['source_n']}] {it['detail']}")
            for i, o in enumerate(it["opts"]):
                if o:
                    print(f"    {LETTERS[i]}) {o}")
            print(f"    -> correct: {LETTERS[it['correct']] if it['correct'] is not None else '?'}")
        else:
            print(f"\n[{it['kind']}] " + (f"Card {it['card']}: " if it["card"] else "")
                  + f"{it['detail']}")
    if a.limit and len(issues) > a.limit:
        print(f"\n... and {len(issues) - a.limit} more")
    for n in notes:
        if n["kind"] == "moved":
            print("\n[NOTE] Question filed at a different position: " + n["detail"])
            continue
        print("\n[NOTE Card " + str(n["card"]) + "] " + n["field"]
              + ": in the original there is only an image here, no text.")
        print("  Card addition: " + n["detail"])

    return 1 if issues else 0


if __name__ == "__main__":
    sys.exit(main())