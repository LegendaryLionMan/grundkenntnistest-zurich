"""Checks the print PDF against the card data.

    python tools/pdfchk.py [pdf] [report.txt] [--no-images] [--no-render]

Without an argument the reduced PDF in the repository is checked. The exit code
is 1 if anything deviates (so CI stops the run).

Checked for every page:
  * page format 69.5 x 94.9 mm (not only the first page),
  * the grouped order: instruction card, 350 fronts, 350 backs, back of the
    instruction card,
  * card number and denominator ("07 /350"), section, level and the side
    marker in the footer (FRAGE / ANTWORT),
  * front: question and the four options in order (letters a-d); for the
    picture questions the four option images against src/assets/source,
  * back: correct letter, the correct option or the answer image of the key,
    the label RICHTIGE ANTWORT and the background text of the card,
  * instruction card and its back,
  * rendered spot check: text that is covered or drawn in the background
    colour (overlay) has no contrast in the rendered page.

The content comparison removes case, punctuation and spacing, because the PDF
sets some headings with letter spacing.
"""
import io
import os
import re
import sys
import unicodedata

import pymupdf

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT = os.path.join("print", "Grundkenntnistest-Zuerich-Karten-V58-klein.pdf")

EXPECT_W = 69.5
EXPECT_H = 94.9
TOL = 0.05
THUMB = 96
BLOCKS = 8
IMAGE_TOL = 15.0        # worst block difference (0..255) for the expected image
INK_TOL = 40            # luminance range a text line needs to be visible

STRING = re.compile(r'"((?:[^"\\]|\\.)*)"')
HEAD = re.compile(r"^\s*(\d{1,3})\s*(?:/\s*(\d{1,4})\s*)?$")


# --------------------------------------------------------------------- data
def _text(literal):
    """Decodes a JavaScript string literal."""
    try:
        import json
        return json.loads('"' + literal + '"')
    except Exception:
        return (literal.replace('\\"', '"').replace("\\n", "\n")
                .replace("\\t", "\t").replace("\\\\", "\\"))


def load_deck():
    """Reads the card rows from src/data/*.js (verbatim strings, pipe separated)."""
    deck = []
    data = os.path.join(ROOT, "src", "data")
    for name in sorted(os.listdir(data)):
        if not name.endswith(".js"):
            continue
        with open(os.path.join(data, name), encoding="utf-8") as fh:
            for line in fh:
                for literal in STRING.findall(line):
                    fields = _text(literal).split("|")
                    if len(fields) not in (8, 9) or not fields[7].isdigit():
                        continue
                    deck.append({
                        "section": fields[0], "level": fields[1], "q": fields[2],
                        "opts": fields[3:7], "key": int(fields[7]),
                        "img": len(fields) > 8 and fields[8] == "img",
                    })
    return deck


def load_explain():
    """Reads the background texts and their card mapping from src/explain.js."""
    texts, mapping = [], {}
    with open(os.path.join(ROOT, "src", "explain.js"), encoding="utf-8") as fh:
        src = fh.read()
    block = re.search(r"window\.EXPLAIN\s*=\s*\[(.*?)\n\];", src, re.S)
    if block:
        for literal in STRING.findall(block.group(1)):
            texts.append(_text(literal))
    block = re.search(r"window\.EXPLAIN_CARD\s*=\s*\{(.*?)\n\};", src, re.S)
    if block:
        for card, index in re.findall(r"(\d+)\s*:\s*(\d+|null)", block.group(1)):
            mapping[int(card)] = None if index == "null" else int(index)
    return texts, mapping


# ------------------------------------------------------------- text helpers
def norm(text):
    """Lower case letters and digits only: case, punctuation and spacing removed."""
    text = unicodedata.normalize("NFKD", text).casefold()
    return "".join(ch for ch in text if ch.isalnum())


def ordered(page, items):
    """Returns the items that do not follow each other in the page text."""
    missing = []
    pos = 0
    for item in items:
        needle = norm(item)
        if not needle:
            continue
        found = page.find(needle, pos)
        if found < 0:
            missing.append(item)
        else:
            pos = found + len(needle)
    return missing


def lines_of(page):
    return [line.strip() for line in page.get_text().split("\n") if line.strip()]


def head_of(lines):
    if not lines:
        return None
    m = HEAD.match(lines[0])
    if not m:
        return None
    return int(m.group(1)), (int(m.group(2)) if m.group(2) else None)


# ------------------------------------------------------------------- images
def _thumb(pix):
    doc = pymupdf.open()
    page = doc.new_page(width=pix.width, height=pix.height)
    page.insert_image(pymupdf.Rect(0, 0, pix.width, pix.height), pixmap=pix)
    out = page.get_pixmap(matrix=pymupdf.Matrix(THUMB / pix.width, THUMB / pix.height),
                          colorspace=pymupdf.csRGB, alpha=False)
    samples = out.samples
    doc.close()
    return samples


def _worst_block(a, b):
    """Largest mean difference of an 8 x 8 block: local differences count."""
    step = THUMB // BLOCKS
    worst = 0.0
    for by in range(BLOCKS):
        for bx in range(BLOCKS):
            total = 0
            count = 0
            for y in range(by * step, (by + 1) * step):
                i0 = (y * THUMB + bx * step) * 3
                i1 = (y * THUMB + (bx + 1) * step) * 3
                for i in range(i0, i1):
                    total += abs(a[i] - b[i])
                    count += 1
            worst = max(worst, total / count)
    return worst


def option_images(page):
    """Images of a page without the full-width banner, in reading order."""
    width = page.rect.width
    infos = [i for i in page.get_image_info(xrefs=True)
             if i["bbox"][2] - i["bbox"][0] < 0.6 * width]
    infos.sort(key=lambda i: (round(i["bbox"][1] / 10), i["bbox"][0]))
    return infos


def check_answer_images(doc, page, card, sources, problems, label):
    """The pictures of a picture question: the expected source image in every slot."""
    infos = option_images(page)
    letters = list(sources.keys())
    if not letters:
        problems.append("%s: no source images to compare with" % label)
        return
    if len(infos) != len(letters):
        problems.append("%s: %d images instead of %d" % (label, len(infos), len(letters)))
        return
    for slot, info in enumerate(infos):
        thumb = _thumb(pymupdf.Pixmap(doc, info["xref"]))
        distances = {L: _worst_block(thumb, sources[L]) for L in letters}
        expected = letters[slot]
        best = min(distances, key=distances.get)
        if best != expected or distances[expected] > IMAGE_TOL:
            problems.append("%s: image %d is not option %s (distance %.1f, best %s %.1f)" % (
                label, slot + 1, expected, distances[expected], best, distances[best]))


# ---------------------------------------------------------------- rendering
def ink_range(page, pix):
    """Smallest luminance range of the text lines of a rendered page."""
    scale = pix.width / page.rect.width
    width, n = pix.width, pix.n
    buf = pix.samples
    lowest = 255
    for block in page.get_text("dict")["blocks"]:
        for line in block.get("lines", []):
            x0, y0, x1, y1 = [v * scale for v in line["bbox"]]
            x0, y0 = max(0, int(x0)), max(0, int(y0))
            x1, y1 = min(width, int(x1) + 1), min(pix.height, int(y1) + 1)
            if x1 <= x0 or y1 <= y0:
                continue
            low, high = 255, 0
            for yy in range(y0, y1):
                row = buf[yy * width * n + x0 * n: yy * width * n + x1 * n]
                low = min(low, min(row))
                high = max(high, max(row))
            lowest = min(lowest, high - low)
    return lowest


# -------------------------------------------------------------------- check
def check(pdf, report_path, images=True, render=True):
    buf = io.StringIO()
    problems = []
    deck = load_deck()
    texts, mapping = load_explain()
    total = len(deck)
    buf.write("file: %s\n" % pdf)
    buf.write("cards in src/data: %d\n" % total)
    if total != 350:
        problems.append("src/data has %d cards instead of 350" % total)
    if not texts or not mapping:
        problems.append("src/explain.js: background texts or mapping not readable")

    doc = pymupdf.open(pdf)
    pages = doc.page_count
    expected_pages = 2 * total + 2
    buf.write("pages: %d (expected %d)\n" % (pages, expected_pages))
    if pages != expected_pages:
        problems.append("Page count %d instead of %d" % (pages, expected_pages))

    # expected order: instruction card, fronts, backs, back of the instruction card
    plan = [("rules", 0)]
    plan += [("front", i + 1) for i in range(total)]
    plan += [("back", i + 1) for i in range(total)]
    plan += [("rulesback", 0)]

    sizes = set()
    sources = {}
    if images:
        for number, card in enumerate(deck, start=1):
            if not card["img"]:
                continue
            sources[number] = {}
            for L in "abcd":
                path = os.path.join(ROOT, "src", "assets", "source", "q%03d_%s.png" % (number, L))
                if not os.path.exists(path):
                    problems.append("Card %d: source image missing: %s" % (number, path))
                    continue
                sources[number][L] = _thumb(pymupdf.Pixmap(path))

    low_ink = []
    for index in range(min(pages, len(plan))):
        kind, number = plan[index]
        page = doc[index]
        label = "page %d (%s %d)" % (index + 1, kind, number)
        w = page.rect.width * 25.4 / 72
        h = page.rect.height * 25.4 / 72
        sizes.add((round(w, 2), round(h, 2)))
        if abs(w - EXPECT_W) > TOL or abs(h - EXPECT_H) > TOL:
            problems.append("%s: format %.2f x %.2f mm instead of %.1f x %.1f mm"
                            % (label, w, h, EXPECT_W, EXPECT_H))

        lines = lines_of(page)
        page_norm = norm(" ".join(lines))
        head = head_of(lines)

        if kind == "rules":
            if head is None or head[0] != 0:
                problems.append("%s: instruction card without the number 00" % label)
            wanted = ["Spielanleitung", "Kurz erklärt", "Spielablauf", "Karten mischen",
                      "Frage vorlesen", "Umdrehen, prüfen", "Richtig = 1 Punkt",
                      "Modi", "Bereiche"]
            for item in ordered(page_norm, wanted):
                problems.append("%s: instruction text missing: %s" % (label, item))
        elif kind == "rulesback":
            wanted = ["Grundkenntnistest", "Zürich", "Kanton Zürich",
                      "Einbürgerungsverfahren", "%d Fragen" % total]
            for item in ordered(page_norm, wanted):
                problems.append("%s: back of the instruction card misses: %s" % (label, item))
        else:
            card = deck[number - 1]
            if head is None:
                problems.append("%s: no card number in the first line" % label)
            else:
                if head[0] != number:
                    problems.append("%s: card number %d" % (label, head[0]))
                if head[1] != total:
                    problems.append("%s: denominator %r instead of %d" % (label, head[1], total))
            marker = lines[-1] if lines else ""
            if "grundkenntnistest" not in norm(" ".join(lines[-2:])):
                problems.append("%s: footer GRUNDKENNTNISTEST missing" % label)
            if kind == "front":
                if marker != "FRAGE":
                    problems.append("%s: side marker %r instead of FRAGE" % (label, marker))
                for item in ordered(page_norm, [card["section"], card["level"], card["q"]]):
                    problems.append("%s: missing on the front: %s" % (label, item[:60]))
                letters = [line for line in lines if line in ("a", "b", "c", "d")]
                if letters != ["a", "b", "c", "d"]:
                    problems.append("%s: option letters %r" % (label, letters))
                if card["img"]:
                    if images:
                        check_answer_images(doc, page, card, sources.get(number, {}), problems, label)
                else:
                    for item in ordered(page_norm, card["opts"]):
                        problems.append("%s: option missing: %s" % (label, item[:60]))
                    if images and option_images(page):
                        problems.append("%s: text card with %d images" % (label, len(option_images(page))))
            else:
                if marker != "ANTWORT":
                    problems.append("%s: side marker %r instead of ANTWORT" % (label, marker))
                key = card["key"]
                letter = "abcd"[key]
                for item in ordered(page_norm, [card["section"], card["level"]]):
                    problems.append("%s: missing on the back: %s" % (label, item[:60]))
                if letter not in lines:
                    problems.append("%s: correct letter %s not found" % (label, letter))
                for item in ordered(page_norm, ["Richtige Antwort"]):
                    problems.append("%s: label missing: %s" % (label, item))
                if card["img"]:
                    if images:
                        check_answer_images(doc, page, card,
                                            {letter: sources.get(number, {}).get(letter, b"")},
                                            problems, label)
                else:
                    for item in ordered(page_norm, [card["opts"][key]]):
                        problems.append("%s: correct answer missing: %s" % (label, item[:60]))
                    if images and option_images(page):
                        problems.append("%s: text card with %d images" % (label, len(option_images(page))))
                index_text = mapping.get(number)
                if index_text is not None and index_text < len(texts):
                    for item in ordered(page_norm, ["Hintergrund", texts[index_text]]):
                        problems.append("%s: background text missing: %s" % (label, item[:60]))

        if render:
            pix = page.get_pixmap(matrix=pymupdf.Matrix(2, 2), colorspace=pymupdf.csGRAY, alpha=False)
            lowest = ink_range(page, pix)
            if lowest < INK_TOL:
                low_ink.append((index + 1, lowest))
    if low_ink:
        for number, lowest in low_ink[:20]:
            problems.append("page %d: text without contrast (luminance range %d)" % (number, lowest))
        buf.write("pages with invisible text: %d\n" % len(low_ink))

    buf.write("page formats: %s\n" % ", ".join("%.2f x %.2f mm" % s for s in sorted(sizes)))
    buf.write("pages checked: %d\n" % min(pages, len(plan)))
    doc.close()

    buf.write("PROBLEMS:\n - %s\n" % "\n - ".join(problems) if problems else "ok\n")
    os.makedirs(os.path.dirname(report_path) or ".", exist_ok=True)
    with open(report_path, "w", encoding="utf-8") as fh:
        fh.write(buf.getvalue())
    print("written:", report_path)
    print("ok" if not problems else "PROBLEMS: %d (see %s)" % (len(problems), report_path))
    for problem in problems[:25]:
        print(" -", problem)
    return 1 if problems else 0


def main(argv):
    args = [a for a in argv[1:] if not a.startswith("--")]
    flags = {a for a in argv[1:] if a.startswith("--")}
    pdf = args[0] if args else DEFAULT
    report = args[1] if len(args) > 1 else os.path.join(
        os.environ.get("TEMP", os.path.join("tools", ".demo")), "pdfchk.txt")
    return check(pdf, report, images="--no-images" not in flags, render="--no-render" not in flags)


if __name__ == "__main__":
    sys.exit(main(sys.argv))
