# Testing

Every change is checked before it goes into the repository. The CI runs the
data check and a syntax check; the layout checks need a browser and therefore
run locally.

## Card data

```powershell
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out tools/.demo/source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source tools/.demo/source.json --deck src/data --expect 350 --images src/assets/source --image-hashes "04. Documentation/source-images.sha256"
```

Expected: `matched: 350/350` and `Deviations: 0`. The checker exits with
exit code 1 as soon as it finds a deviation. It compares position by position
(350 records on each side, no moved rows, every field at every index); the 12
notes about the three picture questions (cards 55, 110, 289) are expected and
not an error: the original contains only images there, so the four hidden
option placeholders of each card cannot be compared with the source. The
visible question, key, section and level of these cards are checked, and their
12 answer images are compared with the approved crops
(`04. Documentation/source-images.sha256`).

A green run alone is not enough: the number of assigned records must match the
number in the original. To test it, deliberately fill in a card incorrectly and
check whether the checker reports it.

## Layout

All `tools/*.mjs` need a Chrome with remote debugging on port 9222
(`CDP_PORT` overrides):

```powershell
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
node tools/check-cards.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html
node tools/check-align.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html
```

- `check-cards.mjs` reports card faces and inner boxes whose content overflows
  the text area (height and width). `N=350` checks the whole set,
  `VL=58,0,31` checks several directions. The tool waits until the requested
  direction has loaded and been adjusted. For the text boxes it measures the
  glyphs, like the autofit in `src/deck.js`: the inline content area of a font
  is taller than a tight line box and is not an overflow. Boxes that only
  report this metric are counted in `metricOverflow` and are not findings.
  The exit code is 1 with findings (`REPORT_ONLY=1` keeps exit code 0).
- `check-align.mjs` compares the height of header and footer on the front and
  the back; the expectation is `"bad": []`. `VL=58,0,31` checks several
  directions, `N=350` the whole set (default). With several directions the
  report is a list with the field `v`. The report is written to
  `tools/.demo/align.json`.

## Contrasts

```powershell
node tools/contrast-check.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html measure all
```

The measurement is done on the rendered pixels: the card is photographed twice,
once with and once without text. Where the two images differ, there is a glyph
pixel; there the pixel of the second image counts as background. This way
gradients, patterns, images and pseudo-elements are counted as well, which a
pure CSS analysis would miss. In addition, the tool reports characters that
are not visible at all (same colour as the background, covered or cut off). A
background colour counts only if at least 2 % of the glyph pixels (and at least
12) lie on it.

Every element with its own text is captured on all four card pages (front,
back, instruction card and its back), not just the first element of a fixed
selector list. Every hit gets its own selector; a rule applies to a whole group
only if the group selector hits exactly the text elements of that group.

The report names per direction the text elements below the WCAG AA limit
(4.5:1, 3:1 for large text) and the chosen correction. If the text colour is
not enough, the carrier is adapted (chip, plate, own surface, and last of all a
decorative pseudo-element); if neither works or two places want to colour the
same selector differently, the tool reports "MANUAL". Two cases are always
only reported, never corrected automatically, because the source has to be
adapted: text in pseudo-elements (`content:"…"`) and text whose colour is set
by an inline style (a generated rule does not win against it). The mode `fix`
writes the correction rules to `tools/.demo/contrast-fix.css`; they are appended to
`src/variants.css` by hand. `CC_DEBUG=1` prints the measured background
colours per hit.

After appending, always run `measure all`. A correction changes the measurement
itself (the glyph mask depends on the text colour), so sometimes a few hits
stay just below the limit; they are brought up to date with `fix <directions>`
on the corrected state and appended after the block. At the end the
expectation is `Variants with corrections: 0 of 59`. The exit code is 1 with
findings (`REPORT_ONLY=1` keeps exit code 0). The measurement covers the first
card of each side, so it is a spot check, not a certificate.

## Print PDF

```powershell
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Expected: 702 pages, every page 69.5 x 94.9 mm, the grouped order (instruction
card, 350 fronts, 350 backs, back of the instruction card), card number and
denominator `/350`, the side marker in the footer, question and options on the
front, correct letter, correct answer and background text on the back, the
answer images of the picture questions against `src/assets/source`, and text
that is visible in the rendered page. The comparison ignores case, punctuation
and spacing. The exit code is 1 if something deviates. Without an argument the
tool checks the reduced PDF in the repository. Because it compares the content
with `src/data` and `src/explain.js`, a PDF from an older content revision
fails.

## Credentials and personal paths

```powershell
python tools/security_audit.py
```

Scans the tracked files for keys, tokens, secret-looking assignments and
personal home directories (standard library only). Exit code 1 with findings.
It covers the current tree, not the Git history.

## Reduced PDF

```powershell
python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Images over 400 dpi are downscaled to 200 dpi, text and geometry remain
unchanged. What is always printed is the large PDF.

## Background texts and banners

```powershell
node tools/check-content.mjs
```

Expected: 350 cards, 350 with background text, 202 texts all used, 350 banners
with an existing file. The exit code is 1 in case of problems.

## Quiz app

The test sequences of the quiz app (`uitest.mjs`, `uiextra.mjs`, `webapp-test.mjs`)
need Playwright and are therefore not in the repository, but local in
`tools/.demo/`. `play/pages.js` can be regenerated with
`tools/build-pages.py` from the original PDF (prerequisite: `tools/.demo/source.json` from
`extract_source.py`).

The installability of the site folder (manifest, service worker, icons, offline reload) is
checked with a CDP script against a local server; it lives in `tools/.demo/` and is not
part of the repository. The CI checks the syntax of `play/sw.js` with `node --check`.

## What the CI checks

- Card data against the original, position by position, with the 12 answer
  images (Python 3.14, PyMuPDF)
- Syntax of `src/deck.js`, `src/explain.js`, `src/banners.js`,
  `src/data/*.js`, `tools/*.mjs` and `play/*.js` with `node --check`
- Background texts and banners with `tools/check-content.mjs`
- the print PDF with `tools/pdfchk.py`
- credentials and personal paths with `tools/security_audit.py`
