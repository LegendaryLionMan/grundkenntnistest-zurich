import re, sys, os, io, pymupdf

# Prueft die Druck-PDF: Seitenzahl, Format und Kartennummern.
#   python tools/pdfchk.py [pdf] [bericht.txt]
# Ohne Argument wird die verkleinerte PDF im Repository geprueft.
# Der Exit-Code ist 1, wenn etwas abweicht (damit CI den Lauf anhaelt).

DEFAULT = os.path.join("print", "Grundkenntnistest-Zuerich-Karten-V58-klein.pdf")
p = sys.argv[1] if len(sys.argv) > 1 else DEFAULT
out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.environ.get("TEMP", "."), "pdfchk.txt")

EXPECT_PAGES = 702
EXPECT_W = 69.5
EXPECT_H = 94.9
TOL = 0.05

buf = io.StringIO()
d = pymupdf.open(p)
pages = d.page_count
buf.write("file: %s\n" % p)
buf.write("pages: %d\n" % pages)
r = d[0].rect
w = r.width * 25.4 / 72
h = r.height * 25.4 / 72
buf.write("size mm: %.2f x %.2f\n" % (w, h))

# Die Kartennummer ist die erste Textzeile einer Seite: "01" (alte Richtungen)
# oder "01 /350" (Richtung 58). Vorder- und Rueckseite tragen dieselbe Nummer,
# darum ist pro Karte 1 (nur Vorderseite) oder 2 (beide Seiten) erwartet.
counts = {}
for pn in range(pages):
    t = d[pn].get_text()
    head = t.strip().split("\n")[0] if t.strip() else ""
    m = re.search(r"^\s*(\d{1,3})\s*$", head) or re.search(r"^\s*(\d{1,3})\s*/\s*\d{1,4}\s*$", head)
    if m:
        n = int(m.group(1))
        counts[n] = counts.get(n, 0) + 1

nums = [n for n in counts if n != 0]
missing = sorted(set(range(1, 351)) - set(counts))
odd = {n: c for n, c in sorted(counts.items()) if n != 0 and c not in (1, 2)}
buf.write("card numbers found: %d\n" % len(nums))
if nums:
    buf.write("card number range: %d .. %d\n" % (min(nums), max(nums)))
buf.write("missing card numbers: %r\n" % missing[:40])
buf.write("unexpected counts (expected 1 or 2 per card): %r\n" % odd)

t = d[pages - 1].get_text()
buf.write("last page head: %r\n" % t.strip()[:120])
d.close()

problems = []
if pages != EXPECT_PAGES:
    problems.append("Seitenzahl %d statt %d" % (pages, EXPECT_PAGES))
if abs(w - EXPECT_W) > TOL or abs(h - EXPECT_H) > TOL:
    problems.append("Format %.2f x %.2f mm statt %.1f x %.1f mm" % (w, h, EXPECT_W, EXPECT_H))
if missing:
    problems.append("%d Kartennummern fehlen" % len(missing))
if odd:
    problems.append("%d Kartennummern mit unerwarteter Anzahl" % len(odd))
buf.write("PROBLEME:\n - %s\n" % "\n - ".join(problems) if problems else "ok\n")

with open(out, "w", encoding="utf-8") as f:
    f.write(buf.getvalue())
print("written:", out)
print("ok" if not problems else "PROBLEME: " + "; ".join(problems))
sys.exit(1 if problems else 0)
