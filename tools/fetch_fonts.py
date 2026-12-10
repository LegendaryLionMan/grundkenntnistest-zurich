#!/usr/bin/env python3
"""Laedt Google-Fonts (woff2, latin) lokal nach assets/fonts/."""
import os, re, urllib.request, hashlib

# Die Schriften liegen unter src/ (src/fonts.css, src/assets/fonts).
ROOT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "src")
OUT = os.path.join(ROOT, "assets", "fonts")
os.makedirs(OUT, exist_ok=True)

UA = ("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
      "(KHTML, like Gecko) Chrome/154.0.0.0 Safari/537.36")

FAMILIES = [
    "Oswald:wght@500;700",
    "Playfair+Display:wght@700;900",
    "Poppins:wght@600;800",
    "Cormorant+Garamond:wght@500;700",
    "Archivo+Black",
    "IBM+Plex+Mono:wght@400;600",
    "Orbitron:wght@700;900",
    "Rajdhani:wght@500;700",
    "Bebas+Neue",
    "Fredoka:wght@500;600",
    "Space+Mono:wght@400;700",
    "Shippori+Mincho:wght@600;800",
    "Zen+Kaku+Gothic+New:wght@500;700",
    "Special+Elite",
    "Courier+Prime:wght@400;700",
    "Barlow+Condensed:wght@500;600",
]

def get(url):
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    return urllib.request.urlopen(req, timeout=45).read()

faces = []   # (family, weight, italic, filename, url)
for fam in FAMILIES:
    try:
        css = get(f"https://fonts.googleapis.com/css2?family={fam}&display=swap").decode("utf-8")
    except Exception as e:
        print("  ! css failed", fam, e); continue

    clean = fam.split(":")[0].replace("+", " ")
    blocks = re.split(r"@font-face\s*\{", css)[1:]
    seen = set()
    for b in blocks:
        sub = re.search(r"unicode-range:\s*([^;]+);", b)
        # nur der latin-Block (nicht latin-ext)
        if sub and "U+0000-00FF" not in sub.group(1):
            continue
        url = re.search(r"url\((https://[^)]+\.woff2)\)", b)
        w = re.search(r"font-weight:\s*(\d+)", b)
        it = "italic" if "font-style: italic" in b else "normal"
        if not url:
            continue
        w = w.group(1) if w else "400"
        key = (clean, w, it)
        if key in seen:
            continue
        seen.add(key)
        fn = f"{clean.replace(' ','')}-{w}{'i' if it=='italic' else ''}.woff2"
        faces.append((clean, w, it, fn, url.group(1)))

manifest = {}
for clean, w, it, fn, url in faces:
    dest = os.path.join(OUT, fn)
    if not os.path.exists(dest):
        try:
            data = get(url)
            with open(dest, "wb") as f:
                f.write(data)
            print(f"  + {fn}  {len(data)//1024} KB")
        except Exception as e:
            print("  ! failed", fn, e); continue
    else:
        print(f"  = {fn} (exists)")
    manifest.setdefault(clean, []).append({"w": w, "i": it, "f": fn})

lines = ["/* Automatisch erzeugt von tools/fetch_fonts.py — lokale Schriften */"]
for fam, items in manifest.items():
    for it in items:
        lines.append(
            "@font-face{font-family:'%s';font-style:%s;font-weight:%s;"
            "font-display:swap;src:url('assets/fonts/%s') format('woff2');}"
            % (fam, it["i"], it["w"], it["f"]))
with open(os.path.join(ROOT, "fonts.css"), "w", encoding="utf-8") as f:
    f.write("\n".join(lines) + "\n")
print("\nfaces:", sum(len(v) for v in manifest.values()), "families:", len(manifest))