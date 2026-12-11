<p align="center">
  <img src="qa_screenshots/final/v58-mosaik-bildfrage-front.png" alt="Front of a picture question card in the Mosaic design" width="300">
  <img src="qa_screenshots/final/v58-mosaik-bildfrage-back.png" alt="Back of the picture question card in the Mosaic design" width="300">
</p>

<h1 align="center">Grundkenntnistest Zürich — Card Game</h1>

<p align="center">
  All 350 questions of the cantonal basic knowledge test for naturalisation in the Canton of Zurich,
  as a print-ready double-sided card game in the 63.5 × 88.9 mm format. Front = question,
  back = correct answer with background text.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/cards-350-0066CC?style=for-the-badge" alt="350 cards">
  <img src="https://img.shields.io/badge/format-63.5_x_88.9_mm-DA291C?style=for-the-badge" alt="Card format">
  <img src="https://img.shields.io/badge/design-58_Mosaik-0D1B2A?style=for-the-badge" alt="Design direction 58">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2a78f4?style=for-the-badge" alt="MIT License"></a>
  <img src="https://img.shields.io/github/v/release/LegendaryLionMan/grundkenntnistest-zurich?style=for-the-badge" alt="Latest release">
</p>

<p align="center">
  <a href="#what-this-is">What this is</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#quiz">Quiz</a> ·
  <a href="#printing">Printing</a> ·
  <a href="#repository-layout">Layout</a> ·
  <a href="#data-format">Data format</a> ·
  <a href="#verifying-the-data">Verify data</a> ·
  <a href="#design-directions">Design directions</a> ·
  <a href="#sources-and-licences">Sources</a> ·
  <a href="#releases">Releases</a>
</p>

---

## What this is

Anyone applying for naturalisation in the Canton of Zurich has to pass the cantonal
*Grundkenntnistest*. The canton publishes the full question set officially. This project turns
it into a card game for studying — no app, no account, just print it.

- **350 question cards + 1 instruction card**, printed double-sided
- **Verbatim** from the official form, and machine-verified against it
- Five subject areas: democracy, welfare state, history, geography, culture
- Three levels: federal (274), cantonal (56), municipal (20)
- Filterable by area and level, straight in the browser
- **Quiz** — the same 350 questions as a multiple-choice quiz, no account, nothing stored:
  [online](https://legendarylionman.github.io/grundkenntnistest-zurich/), as a single offline file, or from `play/`
- **Picture questions** (cards 55, 110, 289) show the original images from the
  official PDF as the answer options

> **Not an official offering.** Private study material with no connection to the Canton of
> Zurich or the City of Zurich. Only the official requirements are authoritative.

The questions and answers are in German, as in the official test.

---

## Quick start

The project needs **no build step and no dependencies** — only a browser. The two published
web versions of the quiz are assembled by `tools/build-quiz.py`, which uses the standard
library only.

```powershell
git clone https://github.com/LegendaryLionMan/grundkenntnistest-zurich.git
cd grundkenntnistest-zurich
```

Then open `src/index.html` in a browser (Chrome or Edge recommended). The page loads all
350 cards and shows them as a sheet.

| Control | Effect |
| :--- | :--- |
| **Bereich** (area) | filter to one section, e.g. `1.1` |
| **Ebene** (level) | filter to federal, cantonal or municipal |
| **Beschnitt zeigen** | show/hide the 3 mm bleed as a dashed line |
| **Schnittmarken** | show/hide crop marks |
| **Rückseiten** | show or omit the answer sides |
| **Drucken / PDF** | open the browser print dialog |

Two URL parameters are useful:

| Parameter | Effect |
| :--- | :--- |
| `?n=20` | only the first 20 cards (draft review) |
| `?v=58` | choose a design direction, see below |

---

## Quiz

The same 350 questions as a multiple-choice quiz, in three forms:

| Version | Where |
| :--- | :--- |
| **Online** | <https://legendarylionman.github.io/grundkenntnistest-zurich/> (GitHub Pages) |
| **Offline, one file** | [`download/Grundkenntnistest-Zuerich-Quiz.html`](download/Grundkenntnistest-Zuerich-Quiz.html) (29 MB) — download it, double-click it, done; no network needed |
| **In the repository** | `play/index.html`, opens with a double click |

The single file and the online version show the same quiz with the same banners at
800 px wide (`web/banners/`, 20.8 MB). Neither contains a PDF; the print PDF is a
separate download from the repository.

Choose the number of questions, random or sequential order and the chapters, answer with
a tap or the keys `1`-`4`, turn the card to see the answer and the background text. The
round lives in memory only: no account, nothing stored.

Every time the quiz opens, the back of the instruction card is shown for three seconds
and then fades into the selection menu.

Both web versions are built by `tools/build-quiz.py` from `play/`, `src/`, `web/banners/`
and `web/splash.webp`. After changing the quiz, run it again and commit `download/`.

---

## Printing

The page is laid out for **one card per printed page**:

| | |
| :--- | :--- |
| **Page size** | 69.5 × 94.9 mm |
| **Trim size** | 63.5 × 88.9 mm (standard playing card) |
| **Bleed** | 3 mm all round |
| **Corner radius** | 3 mm |
| **Margins / scaling** | none / 100 % |

The browser print dialog produces a **702-page** PDF (1 instruction card + 350 fronts +
350 backs + 1 instruction back).

**Ready-made files:** [`print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf`](print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf)
is in the repository (20 MB, for printing and browsing). The full-resolution print PDF (234 MB) is not,
because GitHub does not accept files over 100 MB; it is produced with `tools/print-pdf.mjs` and stays local.


---

## Repository layout

```text
.
├── src/                    # the application
│   ├── index.html          # entry point, controls, sheet
│   ├── deck.js             # card renderer, filters, autofit
│   ├── banners.js          # card -> banner mapping (generated)
│   ├── explain.js          # background texts for the backs
│   ├── style.css           # base design (Swiss style)
│   ├── variants.css        # 58 design directions, ?v=1..58
│   ├── fonts.css           # @font-face, generated by tools/fetch_fonts.py
│   ├── data/               # 350 questions, 8 files by area
│   └── assets/             # fonts, AI artwork, banners/ and source/ images
├── play/                   # quiz app: same data, multiple choice, session in memory only
├── web/banners/            # web banner set, 800 px WebP (generated, committed)
├── web/splash.webp         # mosaic band of the quiz start card (generated, committed)├── download/               # the quiz as one self-contained file (generated, committed)
├── 00. Requirements/       # requirements
├── 01. Planning/           # open ideas
├── 02. Implementation/     # module map
├── 03. Testing/            # checks, known defects
├── 04. Documentation/      # technical notes, manual, sources, structure, skills
├── 05. Go-Live/            # release procedure
├── tools/                  # render, measure and check tools
├── qa_screenshots/         # design history: proofs, comparison sheets
├── print/                  # print PDFs (design 58, 702 pages)
│   └── archive/            # older build, 696 pages
├── source/                 # official source documents
├── .github/                # templates, CI and project skills
├── AGENTS.md               # guidelines for AI agents
├── CLAUDE.md / GEMINI.md   # pointers to AGENTS.md
├── project-status.json     # state and open items
├── CHANGELOG.md
├── README.md
└── LICENSE
```

### The print PDFs

| File | Pages | Date | Status |
| :--- | :--- | :--- | :--- |
| `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` | 702 | 2026-12-10 | **current**, design 58, reduced for the repository |
| `print/Grundkenntnistest-Zuerich-Karten-V58.pdf` | 702 | 2026-12-10 | current, full resolution, local only, not published |
| `print/archive/Grundkenntnistest-Zuerich-Karten-v28-696-seiten-veraltet.pdf` | 696 | 2026-10-06 | outdated, 3 cards missing |

The current print PDF shows the default design **58 (Mosaic)** with one banner per card.
It is produced with `tools/print-pdf.mjs` (see tools).

The older file is kept as design history. Do not use it for printing.

---

## Data format

Each card is **one line** in `src/data/*.js`, fields separated by `|`:

```text
Section|Level|Question|a|b|c|d|IndexOfCorrectAnswer[|img]
```

| Field | Example | Meaning |
| :--- | :--- | :--- |
| 0 | `1.1` | section |
| 1 | `BUND` | level: `BUND`, `KANTON`, `GEMEINDE` |
| 2 | `Die Schweiz ist neutral. Was heisst das?` | question |
| 3-6 | `Sie unterzeichnet keine...` | answer options a-d |
| 7 | `2` | index of the correct answer, 0-3 |
| 8 | `img` | optional: picture question, options are images from the official PDF |

Distribution across the files:

| File | Section | Cards |
| :--- | :--- | :--- |
| `01-demokratie-bund.js` | 1.1 | 99 |
| `02-demokratie-kanton.js` | 1.2, 1.3 | 28 |
| `04-sozialstaat-bund-a.js` | 2.1 | 26 |
| `05-sozialstaat-bund-b.js` | 2.1, 2.2, 2.3 | 55 |
| `08-geschichte-bund-b-kanton.js` | 3.1, 3.2 | 48 |
| `09-geografie-bund.js` | 4.1, 4.2 | 48 |
| `11-kultur-bund.js` | 5.1, 5.2 | 46 |

---

## Verifying the data

The `verify-quiz-cards` skill checks the card data **word for word** against the original PDF.
Requirement: Python 3 with `pymupdf`.

```powershell
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source source.json --deck src/data
```

**Current state of the repository:**

```text
Original : 350 records
Cards    : 350 rows
matched: 350/350
Deviations: 0   Notes: 15
```

The 15 notes concern the three picture questions (cards 55, 110, 289): the original contains
only images there. The cards show those images as the answer options (`src/assets/source/`)
and carry descriptive text of their own. These three cards are therefore **not verifiable
verbatim**.

---

## Design directions

`variants.css` holds **58 design directions**, selectable via `?v=1` to `?v=58`.
The default is **58 (Mosaic)** — with one banner per card and a white back.

| Round | Directions | Character |
| :--- | :--- | :--- |
| 1 | 1-10 | Mitternacht, Bauhaus, Herbarium, Brutal, Neon, Diner, Blueprint, Washi, Zine, Alpines |
| 2 | 11-20 | Memphis, Kinogold, Terminal, Sakura, Käse-Pop, Vapor, Postkarte, Kobalt, Gelb-Kontrast, Lavendel |
| 3 | 21-30 | Züriblau, Nachtblau, Tram, Aktenkarte, Seeblau, Mincho, Gitter, **Velo**, Kompakt, Leuchtturm |
| 4 | 31-40 | Heraldry: Wappenschild, Zürileuen, See und Alpen, Strassenbahn, Grossmünster, Uetliberg, Polyterrasse, Zürich-Dreieck, Kiesel, Bahnhof |
| 5 | 41-50 | Velo refinements: Schatten, Nacht, Rotkopf, Kontur, Block, Wechsel, Rund, Haarlinie, Verlauf, Kante |
| 6 | 51-53 | Image-based with H3-generated art banners: Linolschnitt, Aquarell, Risographie |
| 7 | 54-58 | Image-based, front language from 51/52, back language from 51: Papierschnitt, Bauhaus, Kupferstich, Scherenschnitt, Mosaik |

`?v=0` shows the base design from `style.css` (Swiss International Style, Helvetica, with an
AI art band along the bottom edge of the card).

Direction 28 hides the art band and uses **Poppins**; all other fonts in `assets/fonts/`
belong to the other directions.

Directions **51-58** are the image-based drafts: each has its own set of six
AI-generated art banners in `src/assets/explore/` (linocut, watercolour, risograph, paper cut-out, Bauhaus,
copper engraving, scissor cut, mosaic).
The banners are assigned via `VARIANT_ART` in `deck.js`. Proofs are in `qa_screenshots/variants6-h3/`
and `qa_screenshots/variants7-h3/`.

Direction **58 (Mosaic)** is the default and uses **one banner per card**:
`src/assets/banners/banner-001.jpg` to `banner-350.jpg`, generated with the MiniMax H3 image
model (3:1). The motif follows the topic of the question; the mapping lives in
`src/banners.js` (generated by `tools/build-banner-map.mjs`). Cards without their own file
fall back to the chapter banner. The prompts are in `tools/banner-prompts.json`.

**Status:** all 350 banners are generated. Cards 1-34 come from single images (1K), cards 35-350
from sheets of nine banners (4K) that `tools/generate-banner-sheets.mjs` generates and `tools/slice-sheet.py` cuts apart.

Comparison sheets for all directions are in `qa_screenshots/`.

---

## Tools

All tools in `tools/` drive a **Chrome with remote debugging on port 9222**
(overridable with `CDP_PORT`).

```powershell
# start Chrome with CDP
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
```

| Tool | Purpose |
| :--- | :--- |
| `shot.mjs` | load the page, export PNG and PDF (`Page.printToPDF`, `preferCSSPageSize`) |
| `print-pdf.mjs` | produce the print PDF after waiting for fonts and all banners |
| `variants.mjs` | render the same card in every design direction |
| `check-align.mjs` | check that header and footer sit at the same height on front and back (`VL` for several directions, `N=350` for the full set) |
| `contrast-check.mjs` | measure text contrast of every text element of a direction on the rendered pixels against WCAG AA, report invisible characters, optionally write correction rules |
| `probe.mjs` | diagnostics: measure whether autofit shrinks a card correctly |
| `sheet.py` | build comparison sheets from variant PNGs (Pillow) |
| `pdfchk.py` | check page count, format and card numbers of a finished PDF (exit code 1 on deviations) |
| `pdf-small.py` | write the reduced copy of the print PDF for the repository |
| `check-cards.mjs` | check whether a card face or one of its boxes overflows (`N=350` for the full set) |
| `check-content.mjs` | check without a browser that every card has a valid background text and an existing banner |
| `build-pages.py` | regenerate `play/pages.js` from the official question PDF |
| `dumptext.py` | dump the text of individual PDF pages |
| `fetch_fonts.py` | download the fonts from Google Fonts into `assets/fonts/` |
| `make-web-banners.py` | write the web banner set `web/banners/` from the print banners (Pillow) |
| `build-quiz.py` | build the single-file quiz and the `site/` folder for GitHub Pages |

Example — regenerate the PDF:

```powershell
node tools/print-pdf.mjs "file:///C:/dev/grundkenntnistest-zurich/src/index.html" print/Grundkenntnistest-Zuerich-Karten-V58.pdf
```

`check-align.mjs` writes its result to `align.json`; the report is generated and therefore
excluded in `.gitignore`.

---


## Releases

The project follows [Semantic Versioning](https://semver.org/). Pushing a tag `vX.Y.Z`
creates the GitHub release: the workflow `.github/workflows/release.yml` takes the notes
from the matching `CHANGELOG.md` section and attaches the reduced print PDF.

| | |
| :--- | :--- |
| **Releases** | [github.com/LegendaryLionMan/grundkenntnistest-zurich/releases](https://github.com/LegendaryLionMan/grundkenntnistest-zurich/releases) |
| **Print PDF** | the reduced file `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` (20 MB) is attached to the release; the full-resolution PDF is not published |
| **Procedure** | [05. Go-Live/RELEASE.md](05.%20Go-Live/RELEASE.md) |

---

## Sources and licences

- **Questions and answers:** Canton of Zurich, Directorate of Justice and Home Affairs,
  Municipal Office, Naturalisation Department
- **Background texts:** City of Zurich, City Chancellery, study brochure December 2024
- **Fonts:** Google Fonts, SIL OFL 1.1 or Apache 2.0 (Special Elite)
- **Artwork:** AI-generated

Full provenance, download links and licences:
**[04. Documentation/SOURCES.md](04.%20Documentation/SOURCES.md)**

The project's own code is licensed under the [MIT licence](LICENSE). The official documents
in `source/` and the texts taken from them are **not** covered by it.
