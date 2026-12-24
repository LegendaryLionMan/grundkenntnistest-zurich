<p align="center">
  <img src="04.%20Documentation/header-banner.png" alt="Grundkenntnistest Zürich: print-ready card game and quiz with all 350 questions" width="100%">
</p>

<h1 align="center">Grundkenntnistest Zürich — Card Game</h1>

<p align="center">
  All 350 questions of the cantonal basic knowledge test for naturalisation in the Canton of Zurich:
  a print-ready card game in the 63.5 × 88.9 mm format, and the same questions as a quiz.
</p>

<p align="center">
  <a href="https://legendarylionman.github.io/grundkenntnistest-zurich/">
    <img src="https://img.shields.io/badge/%E2%96%B6_Quiz_online-Open_the_app-0066CC?style=for-the-badge" alt="Open the quiz online">
  </a>
</p>

<p align="center">
  <b><a href="https://legendarylionman.github.io/grundkenntnistest-zurich/">https://legendarylionman.github.io/grundkenntnistest-zurich/</a></b>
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
  <a href="#quiz">Quiz</a> ·
  <a href="#cards-and-printing">Cards and printing</a> ·
  <a href="#repository-layout">Layout</a> ·
  <a href="#data-and-verification">Data</a> ·
  <a href="#design-directions">Design directions</a> ·
  <a href="#tools-tests-and-releases">Tools and releases</a> ·
  <a href="#sources-and-licences">Sources</a>
</p>

---

## What this is

For an ordinary naturalisation in the Canton of Zurich you need knowledge about Switzerland,
the canton and the municipalities. Whether the *Grundkenntnistest* has to be taken is decided
case by case — the [cantonal information page](https://www.zh.ch/de/migration-integration/einbuergerung/grundkenntnistest.html)
lists the exemptions (for example schooling in Switzerland). The canton publishes the full
question set officially. This project turns it into a card game for studying — no app, no
account, just print it.

- **350 question cards + 1 instruction card**, printed double-sided: front = question, back = correct answer with background text
- **Verbatim** from the official catalogue, and machine-verified against it
- Five subject areas (democracy, welfare state, history, geography, culture) and three levels: federal (274), cantonal (56), municipal (20)
- Filterable by area and level, straight in the browser
- **Picture questions** (cards 55, 110, 289) show the original images from the official PDF as the answer options

<p align="center">
  <img src="qa_screenshots/final/v58-mosaik-front.png" alt="Front of card 1 in the Mosaic design" width="260">
  <img src="qa_screenshots/final/v58-mosaik-back.png" alt="Back of card 1 in the Mosaic design" width="260">
</p>

> **Not an official offering.** Private study material with no connection to the Canton of
> Zurich or the City of Zurich. Only the official requirements are authoritative.

The questions and answers are in German, as in the official test.

---

## Quiz

The same 350 questions as a multiple-choice quiz:
**[play it online](https://legendarylionman.github.io/grundkenntnistest-zurich/)** — no account, nothing stored.

| Version | Where |
| :--- | :--- |
| **Online** | <https://legendarylionman.github.io/grundkenntnistest-zurich/> (GitHub Pages) |
| **Offline, one file** | [`download/Grundkenntnistest-Zuerich-Quiz.html`](download/Grundkenntnistest-Zuerich-Quiz.html) (29 MB) — download it, double-click it, done |
| **In the repository** | `play/index.html`, opens with a double click |

Choose the number of questions, random or sequential order and the chapters — or the official
round of 50 questions (35 federal, 10 cantonal, 5 municipal). Answer with a tap or the keys
`1`-`4`, turn the card to see the answer and the background text. The round lives in memory only.

The online version can be **installed as an app** where the browser offers it: open the link in
Chrome or Edge and choose *Install app* / *Add to Home screen* (iOS Safari: *Add to Home Screen*).
Whether the offer appears depends on the platform and the browser; without it the page simply
stays a web page. The shell, the fonts and the 12 answer images of the picture questions are
cached by the service worker, so the installed app also opens without a connection; the 350
banners are cached the first time they are shown. The single file and `play/index.html` cannot
be installed. When the online version is opened, it asks after the start card whether it should
be installed; the browser then shows its own confirmation.

Two things differ from a native app: a round lives in memory only, so closing the tab ends it —
the cached files stay, the progress does not. And in the official round of 50 questions the quiz
withholds the feedback: no right or wrong, no intermediate result, only the verdict at the end.

Both web versions are built by `tools/build-quiz.py` (or the native `gkt build`) from `play/`,
`src/`, `web/banners/` and `web/splash.webp`. After changing the quiz, run it again and commit
`download/`.

The quiz logic runs in Rust and is compiled to WebAssembly (`rust/`, `play/wasm.js`);
the bridge to the browser is `play/host.js`. The page still opens with a double click,
because the module travels inside the page as base64.

The card renderer runs in Rust as well (`rust/`, `src/wasm.js`, `src/host.js`). Its module
travels inside the page in the same way, and the rendered DOM stays byte-identical to the
former `src/deck.js`.

---

## Cards and printing

No build step and no dependencies — only a browser. Clone the repository and open
`src/index.html` (Chrome or Edge recommended); the page loads all 350 cards and shows them as a sheet.

```powershell
git clone https://github.com/LegendaryLionMan/grundkenntnistest-zurich.git
cd grundkenntnistest-zurich
```

| Control | Effect |
| :--- | :--- |
| **Bereich** (area) | filter to one section, e.g. `1.1` |
| **Ebene** (level) | filter to federal, cantonal or municipal |
| **Beschnitt zeigen** | show/hide the 3 mm bleed as a dashed line |
| **Schnittmarken** | show/hide crop marks |
| **Rückseiten** | show or omit the answer sides |
| **Drucken / PDF** | open the browser print dialog |

Two URL parameters are useful: `?n=20` shows only the first 20 cards, `?v=58` chooses a design direction.

The page is laid out for **one card per printed page**:

| | |
| :--- | :--- |
| **Page size** | 69.5 × 94.9 mm |
| **Trim size** | 63.5 × 88.9 mm (standard playing card) |
| **Bleed** | 3 mm all round |
| **Corner radius** | 3 mm |
| **Margins / scaling** | none / 100 % |

The browser print dialog produces a **702-page** PDF (1 instruction card + 350 fronts + 350 backs
+ 1 instruction back). The pages are grouped: all fronts first, then all backs. A printer that
pairs consecutive pages in duplex mode therefore prints the wrong sides — print the fronts and
the backs separately, or merge them first. An imposition sheet on A4 is not part of the project
yet; see the [manual](04.%20Documentation/USER_MANUAL.md).

**Ready-made file:** [`print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf`](print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf)
(20 MB, for printing and browsing). The full-resolution print PDF (234 MB) is not in the repository,
because GitHub does not accept files over 100 MB; it is produced with `tools/print-pdf.mjs` and stays
local. Older builds in `print/archive/` are design history — do not print them.

---

## Repository layout

```text
.
├── src/                    # the card page: index.html, wasm.js, host.js, explain.js, banners.js, style.css, variants.css, fonts.css
│   ├── data/               # 350 questions, 8 files by area
│   └── assets/             # fonts, AI artwork, banners/ and source/ images
├── play/                   # quiz app: same data, multiple choice, session in memory only; manifest, service worker and icons for the published site
├── rust/                   # Rust workspace (standard library only): quiz and card core, WebAssembly modules, PDF reader, native tools
├── web/                    # web images of the quiz (generated, committed): banners/ at 800 px, splash.webp
├── download/               # the quiz as one self-contained file (generated, committed)
├── tools/                  # render, measure and check tools
├── print/                  # print PDFs (design 58, 702 pages), archive/ with an older build
├── source/                 # official source documents
├── qa_screenshots/         # design history: proofs, comparison sheets
├── 00. Requirements/ … 05. Go-Live/   # project documents
├── .github/                # templates, CI and project skills
├── AGENTS.md               # guidelines for AI agents (CLAUDE.md and GEMINI.md point to it)
├── project-status.json     # state and open items
└── CHANGELOG.md · README.md · LICENSE
```

Details: [module map](02.%20Implementation/MODULES.md), [structure policy](04.%20Documentation/STRUCTURE-POLICY.md).

---

## Data and verification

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

The `verify-quiz-cards` skill checks the card data **word for word** against the original PDF
(requirement: Python 3 with `pymupdf`, or the native `gkt verify`, which needs no Python):

```powershell
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out tools/.demo/source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source tools/.demo/source.json --deck src/data --expect 350 --images src/assets/source --image-hashes "04. Documentation/source-images.sha256"
```

The native equivalent reads the PDF itself and needs no intermediate file:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- verify
```

Both reports are written to `tools/.demo/`, which stays outside the repository. The checker
compares position by position: 350 records on each side, no moved rows, every field at every
index, and the 12 answer images against the approved crops (SHA-256 list in
`04. Documentation/source-images.sha256`).

**Current state of the repository:** `matched: 350/350`, `Deviations: 0`, `Notes: 0`. The three
picture questions (cards 55, 110, 289) carry no option text in the deck either, so there is
nothing to note: the visible question, the key, section and level of these cards are checked
like every other card, and their answer images are checked by hash.

---

## Design directions

`variants.css` holds **58 design directions**, selectable via `?v=1` to `?v=58`; `?v=0` shows the
base design from `style.css`. The default is **58 (Mosaic)** — one banner per card, white back.

| Round | Directions | Character |
| :--- | :--- | :--- |
| 1 | 1-10 | Mitternacht, Bauhaus, Herbarium, Brutal, Neon, Diner, Blueprint, Washi, Zine, Alpines |
| 2 | 11-20 | Memphis, Kinogold, Terminal, Sakura, Käse-Pop, Vapor, Postkarte, Kobalt, Gelb-Kontrast, Lavendel |
| 3 | 21-30 | Züriblau, Nachtblau, Tram, Aktenkarte, Seeblau, Mincho, Gitter, **Velo**, Kompakt, Leuchtturm |
| 4 | 31-40 | Heraldry: Wappenschild, Zürileuen, See und Alpen, Strassenbahn, Grossmünster, Uetliberg, Polyterrasse, Zürich-Dreieck, Kiesel, Bahnhof |
| 5 | 41-50 | Velo refinements: Schatten, Nacht, Rotkopf, Kontur, Block, Wechsel, Rund, Haarlinie, Verlauf, Kante |
| 6 | 51-53 | Image-based with AI art banners: Linolschnitt, Aquarell, Risographie |
| 7 | 54-58 | Image-based: Papierschnitt, Bauhaus, Kupferstich, Scherenschnitt, Mosaik |

Direction 58 uses `src/assets/banners/banner-001.jpg` to `banner-350.jpg` (MiniMax H3 image model,
3:1). The motif follows the topic of the question, the mapping lives in `src/banners.js`, the prompts
in `tools/banner-prompts.json`; cards without their own file fall back to the chapter banner.
Comparison sheets for all directions are in `qa_screenshots/`.

---

## Tools, tests and releases

The tools in `tools/` drive a **Chrome with remote debugging on port 9222** (`CDP_PORT` overrides
it); the Python tools need `pymupdf`, some additionally Pillow. Every tool with its purpose is listed
in the [module map](02.%20Implementation/MODULES.md), the test procedures in
[TESTING.md](03.%20Testing/TESTING.md).

`tools/deps_check.py` checks dependency health, licences and the cooldown policy; the native
`gkt deps` repeats it with the same flags, reports, exit codes and safe update rewrites. Online
lookups need the system `curl`; `--offline` skips them. `tools/deps_check.py` stays the
reference.

`tools/auto_release.py` picks the release bump from the pull requests merged since the last
tag, rewrites the version fields, rolls the CHANGELOG and prints its sections; the native
`gkt release` repeats it with the sub-commands `prepare`, `guard`, `get`, `check-tag` and
`notes`, the same console output, plan JSON and exit codes. It reads `tools/release.json` and
uses a small hand-written regular expression engine for its patterns. `tools/auto_release.py`
stays the reference.

```powershell
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
node tools/print-pdf.mjs "file:///C:/dev/grundkenntnistest-zurich/src/index.html" print/Grundkenntnistest-Zuerich-Karten-V58.pdf
```

The project follows [Semantic Versioning](https://semver.org/). Pushing a tag `vX.Y.Z` creates the
GitHub release: `.github/workflows/release.yml` takes the notes from the matching `CHANGELOG.md`
section and attaches the reduced print PDF. Procedure:
[05. Go-Live/RELEASE.md](05.%20Go-Live/RELEASE.md).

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

---

## Related repos

<!-- related-repos:start -->
This project is adopted into the boilerplate family as a reference project.

| Repository | What it is |
| :--- | :--- |
| [**WebApp Boilerplate**](https://github.com/LegendaryLionMan/legendarylionman-webapp-boilerplate) | Reusable GitHub template for zero-build, offline-capable web apps (Python tooling, plain HTML/CSS/JS). |
| [Pocket Fables](https://github.com/LegendaryLionMan/pocket-fables) | Offline-capable multilingual children's storybook studio (PT-PT, EN, DE) with MiniMax illustrations, per-page narration, music and video, built into single-file HTML books. |
| [IA Leilões](https://github.com/LegendaryLionMan/ia-leiloes) | Portuguese real-estate auction dashboard with a map by municipality, search and filters, and a comparison with residential sale prices per m² (Leaflet + SQLite). |
| [Sonic Sounds](https://github.com/LegendaryLionMan/sonic-sounds) | Local-first music-album design and production studio: 3-pane workspace, persistent cassette header player, 6 themes and a MiniMax mmx pipeline (Quart + SQLite + plain JS). |
<!-- related-repos:end -->
