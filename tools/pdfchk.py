import re, sys, os, io, pymupdf

# Checks the print PDF: page count, format and card numbers.
#   python tools/pdfchk.py [pdf] [report.txt]
# Without an argument the reduced PDF in the repository is checked.
# The exit code is 1 if anything deviates (so CI stops the run).

DEFAULT = os.path.join("print", "Grundkenntnistest-Zuerich-Karten-V58-klein.pdf")
p = sys.argv[1] if len(sys.argv) > 1 else DEFAULT
out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.environ.get("TEMP", os.path.join("tools", ".demo")), "pdfchk.txt")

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

# The card number is the first text line of a page: "01" (old variants)
# or "01 /350" (variant 58). Front and back side carry the same number,
# so per card 1 (front side only) or 2 (both sides) is expected.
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
    problems.append("Page count %d instead of %d" % (pages, EXPECT_PAGES))
if abs(w - EXPECT_W) > TOL or abs(h - EXPECT_H) > TOL:
    problems.append("Format %.2f x %.2f mm instead of %.1f x %.1f mm" % (w, h, EXPECT_W, EXPECT_H))
if missing:
    problems.append("%d card numbers are missing" % len(missing))
if odd:
    problems.append("%d card numbers with an unexpected count" % len(odd))
buf.write("PROBLEMS:\n - %s\n" % "\n - ".join(problems) if problems else "ok\n")

os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
with open(out, "w", encoding="utf-8") as f:
    f.write(buf.getvalue())
print("written:", out)
print("ok" if not problems else "PROBLEMS: " + "; ".join(problems))
sys.exit(1 if problems else 0)
