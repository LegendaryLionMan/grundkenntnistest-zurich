import re, sys, os, io, pymupdf

p = sys.argv[1] if len(sys.argv) > 1 else os.path.join("print", "Grundkenntnistest-Zuerich-Karten-V28.pdf")
out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.environ.get("TEMP", "."), "pdfchk.txt")

buf = io.StringIO()
d = pymupdf.open(p)
buf.write("file: %s\n" % p)
buf.write("pages: %d\n" % d.page_count)
r = d[0].rect
buf.write("size mm: %.2f x %.2f\n" % (r.width * 25.4 / 72, r.height * 25.4 / 72))

denoms = {}
cardnums = []
for pn in range(d.page_count):
    t = d[pn].get_text()
    for m in re.finditer(r"/\s*(\d{1,4})", t):
        denoms[m.group(1)] = denoms.get(m.group(1), 0) + 1
    head = t.strip().split("\n")[0] if t.strip() else ""
    # Design 28 schreibt die Nummer allein, Design 58 als "01 /350".
    m = re.search(r"^\s*(\d{1,3})\s*$", head) or re.search(r"^\s*(\d{1,3})\s*/\s*\d{1,4}\s*$", head)
    if m:
        cardnums.append((pn + 1, int(m.group(1))))

buf.write("denominators seen: %r\n" % denoms)
buf.write("card-number pages found: %d\n" % len(cardnums))
if cardnums:
    vals = [c[1] for c in cardnums]
    buf.write("card number range: %d .. %d\n" % (min(vals), max(vals)))
    dupes = [v for v in set(vals) if vals.count(v) > 1]
    buf.write("duplicate card numbers: %r\n" % dupes)
    missing = sorted(set(range(1, 351)) - set(vals))
    buf.write("missing card numbers: %r\n" % missing[:40])

# last page head
t = d[d.page_count - 1].get_text()
buf.write("last page head: %r\n" % t.strip()[:120])
d.close()

with open(out, "w", encoding="utf-8") as f:
    f.write(buf.getvalue())
print("written:", out)
