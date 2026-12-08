import sys, os, io, pymupdf

p = sys.argv[1]
pages = [int(x) for x in sys.argv[2].split(",")]
out = sys.argv[3]

d = pymupdf.open(p)
buf = io.StringIO()
for pn in pages:
    t = d[pn - 1].get_text()
    lines = [x for x in t.split("\n") if x.strip()]
    buf.write("--- page %d ---\n%s\n" % (pn, " | ".join(lines[:14])))
d.close()
with open(out, "w", encoding="utf-8") as f:
    f.write(buf.getvalue())
print("written:", out)
