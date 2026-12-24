# AGENTS.md - Guidelines for AI agents

Short reference for agents working on this repository. The full overview is in
[README.md](README.md).

## What this project is

A print-ready card game with all 350 questions of the cantonal basic knowledge test
("Grundkenntnistest") for naturalisation in the Canton of Zurich. Plain HTML/CSS/JS,
no build step, no dependencies, no framework. `play/` adds a quiz on the same data.

## Language

- Documentation, code comments and console messages are in English.
- Everything the user sees stays German: the card data (`src/data/*.js`), the background
  texts (`src/explain.js`), the quiz interface (`play/`) and the print PDF. Never
  translate them.

## Non-negotiable rules

1. **The card data is verbatim.** `src/data/*.js` must contain the question, all four
   answer options, the correct answer, section and level exactly as in
   `source/grundkenntnistest-fragen.pdf`. If they differ, **the card is wrong, not the
   original** - fix the card.
2. **Never do bulk replacements in the data.** A global search-and-replace hits the same
   word sequence in the question and in an answer option, where the original deliberately
   writes them differently (typical case: `der Arbeitgeber` vs. `den Arbeitgeber`).
   Change every field individually.
3. **Verify after every data change.** Run both commands until `Deviations: 0` appears:
   ```powershell
   python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out tools/.demo/source.json
   python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source tools/.demo/source.json --deck src/data
   ```
   The native equivalent is `cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- verify`;
   it reads the PDF itself and prints the same `matched` and `Deviations` lines.
   A green run alone is not enough: check that `matched` equals the number of records,
   and deliberately colour one card wrong to see that the checker reports it.
4. **The print geometry stays.** Trim size 63.5 x 88.9 mm, bleed 3 mm, page size
   69.5 x 94.9 mm, corner radius 3 mm. Whoever changes this also changes the finished
   PDF in `print/`.
5. **Header and footer must not scale with the autofit.** `.hd` and `.ft` set `--fit:1`.
   Otherwise the lines drift apart on the front and the back. `tools/check-align.mjs`
   checks this. The autofit measures the **glyphs** of a text box (`INK` in `src/host.js`),
   not the inline content area of the font: a tight line-height must not shrink text
   that has room. `tools/check-cards.mjs` uses the same measurement. `gkt align` and
   `gkt cards` (Rust) run both checks without Node and print the same report.
6. **Do not introduce dependencies.** No npm package, no bundler, no framework. The card
   page and the quiz must stay pages that open with a double click. `tools/build-quiz.py`
   assembles the published web versions from the same files. The Rust workspace in
   `rust/` uses the standard library only: no crate from crates.io, so nothing is
   downloaded and nothing has to be audited. Its build steps are the WebAssembly
   modules of the quiz (`gkt-wasm` writes `play/wasm.js`) and of the card page
   (`gkt-cards-wasm` writes `src/wasm.js`); both are generated and committed on purpose.
7. **Nothing generated or temporary in the root.** Reports (`align.json`, `source.json`,
   `contrast-fix.css`, `pdfchk.txt`), drafts, test scripts and browser profiles go to
   `tools/.demo/`. The root holds only the files of the structure policy. Whoever creates
   a file somewhere else moves or removes it in the same step.
8. **Clear docs & accessible visuals.** Follow [`04. Documentation/WRITING-GUIDE.md`](04.%20Documentation/WRITING-GUIDE.md),
   [`VISUAL-GUIDE.md`](04.%20Documentation/VISUAL-GUIDE.md), and [`GLOSSARY.md`](04.%20Documentation/GLOSSARY.md).
   Run `python tools/check_documentation.py` (blocking) and `--advisory` (non-blocking review tips) plus
   `python tools/security_gate.py --profile webapp --offline --fail-on high` before commits.

## Layout you need to know

| File | Role |
| :--- | :--- |
| `src/data/*.js` | the 350 questions, one line per card, separated by `\|` |
| `src/host.js` | browser bridge of the card page: node store, glyph measurement, events, print |
| `src/wasm.js` | the compiled card renderer as base64, **generated** by `gkt-cards-wasm` |
| `src/explain.js` | background texts, mapping per card number (checked by hand) |
| `src/style.css` | base design and print geometry |
| `src/variants.css` | 58 design directions, scoped with `body[data-v="N"]` |
| `src/fonts.css` | `@font-face`, **generated** by `tools/fetch_fonts.py` |
| `src/banners.js` | card -> banner mapping, **generated** by `tools/build-banner-map.mjs` |
| `play/` | quiz app: same data, multiple choice, session in memory only; `manifest.webmanifest`, `sw.js` and the icons in `assets/` make the published site installable |
| `rust/` | Rust workspace (standard library only): quiz core, WebAssembly bindings, PDF reader, native tools |
| `web/banners/` | web banner set (800 px WebP), **generated** by `tools/make-web-banners.py` |
| `web/splash.webp` | mosaic band of the quiz start card (1200 px WebP), **generated** by `tools/make-web-banners.py --splash` |
| `download/` | single-file quiz, **generated** by `tools/build-quiz.py` (or `gkt build`) |
| `00. Requirements/` to `05. Go-Live/` | project documents, see `04. Documentation/STRUCTURE-POLICY.md` |
| `README.md` | overview; the closing `Related repos` block (`<!-- related-repos:start -->` to `<!-- related-repos:end -->`) is rendered by the boilerplate with `related --repo LegendaryLionMan/grundkenntnistest-zurich --dir . --write` and is not edited by hand |

## Design directions

- The default is **58 (Mosaic)**, set as `data-v` in `index.html`.
- `?v=1..58` selects another direction, `?v=0` removes the attribute and shows the base
  design.
- Always add a new direction as a `body[data-v="N"]` block in `variants.css` and register
  it in `tools/variants.mjs` under `NAMES`. Do not change anything in `style.css` that
  concerns only one direction.
- Directions 27-30 hide the art band (`.art{display:none}`); direction 28 uses Poppins.
- Direction 58 is the default: one banner per card from `src/assets/banners/`, mapped in
  `src/banners.js` (generated by `tools/build-banner-map.mjs`), prompts in
  `tools/banner-prompts.json`. Always generate new banners with
  `tools/generate-banners.mjs`. An entry may carry `use`: the file the card shows
  instead of its own `output_file`, which stays the file that prompt generates.
- Directions 51-58 use their own art sets from `assets/explore/`. The mapping is
  `art_set_name` in `rust/crates/gkt-cards/src/markup.rs`; a new set needs six images
  (chapters 1-5 plus `x` for the cross-section and the instruction card).

## Background texts and picture questions

`explain.js` maps the background texts **per card number** (1-350) through
`window.EXPLAIN_CARD`. The mapping is checked by hand: a text may only appear if it
actually fits the question; otherwise the card stays without a text. New texts must come
from the study brochure (`source/lernbroschuere.pdf`) or be documented as short, correct
sentences in `04. Documentation/SOURCES.md`. After changes to `explain.js` the print PDF
must be regenerated.

The answer options of the picture questions (cards 55, 110, 289) are images from
`source/grundkenntnistest-fragen.pdf`, stored in `src/assets/source/`. The four option
text fields of these cards in `src/data/*.js` are empty, because the original has no
text there; `src/img-desc.js` holds what the twelve images show.

## Tools

All `tools/*.mjs` need a **Chrome with remote debugging on port 9222** (`CDP_PORT`
overrides it); `tools/check-wasm.mjs` runs in plain Node and needs no browser.
`tools/*.py` need Python 3 with `pymupdf`, `sheet.py` and
`tools/make-web-banners.py` additionally Pillow.

The three browser checks exist twice: `tools/check-cards.mjs`, `tools/check-align.mjs`
and `tools/contrast-check.mjs` (Node) and `gkt cards`, `gkt align` and `gkt contrast`
(Rust, in `rust/crates/gkt-cli`). Each one reads the variables of its Node twin
(`CDP_PORT`, `VL`, `N`, `CC_DEBUG`, `REPORT_ONLY`), drives the same Chrome over the
DevTools protocol and prints the same report; the Rust tools need no Node. The
measurement itself stays JavaScript (`rust/crates/gkt-cli/js/`), because only the
browser knows the layout.

After producing a new print PDF always run `tools/pdfchk.py`. It checks 702 pages, the
format of every page (69.5 x 94.9 mm), the order (instruction card, 350 fronts, 350
backs, back of the instruction card), card number and denominator, side marker, the
question, the options, the correct answer, the background text, the answer images of
the picture questions and whether the text is visible in the rendered page. The exit
code is 1 if something deviates. `gkt pdf` (Rust) runs the same check with the same
PDF, report, flags, report text and exit code; `tools/pdfchk.py` stays the reference.

`tools/security_audit.py` scans the tracked files for credentials and personal paths
(standard library only). It is a check of the current tree, not of the Git history.
`gkt audit` (Rust) reports the same findings and exits with the same code; the Python
tool stays, because `tools/security_gate.py` imports it as a module.

`tools/security_gate.py` is the release security gate: it combines the audit with the
credential and `.gitignore` checks, the static WebApp/StopWatch and workflow checks, the
`.security-ignore.json` waivers, the Markdown/JSON reports and the CycloneDX 1.5 SBOM.
`gkt gate` (Rust) repeats it with the same flags, console output, exit codes and written
files; `--root` defaults to the current directory like the other native tools, while the
Python tool defaults to the repository. `tools/security_gate.py` stays the reference.

`tools/check-content.mjs` checks without a browser that every card has a valid background
text and an existing banner file.

`tools/check_documentation.py` checks Markdown links and anchors, text equivalents of
Mermaid diagrams and the HTML surfaces of `site/` (blocking). Its `--advisory` mode
reviews readability without blocking. `gkt docs` (Rust) reports the same findings with
the same flags (`--root`, `--advisory`, `--json`), console output and exit codes. Like
the other native tools, `--root` defaults to the repository of the working directory;
the Python tool defaults to the repository. `tools/check_documentation.py` stays the
reference.

`tools/deps_check.py` is the opt-in dependency health, licence and cooldown check
(standard library only). `gkt deps` (Rust) repeats it with the same flags, console output,
JSON report, exit codes and `--apply-safe-updates` rewrites; `--root` defaults to the
repository of the working directory like the other native tools, while the Python tool
defaults to the repository that contains `tools/`. Online lookups of the registries need
the system `curl`; `--offline` skips them and needs neither curl nor network.
Two edge cases differ from the reference: a policy number written as a float
(`5.0`) is written back as `5` in the JSON report, and the version patterns
match ASCII digits only. `tools/deps_check.py` stays the reference.

`tools/auto_release.py` is the release-on-merge tool configured by `tools/release.json`.
`gkt release` (Rust) repeats it with the sub-commands `prepare`, `guard`, `get`, `check-tag`
and `notes`, the same console output, plan JSON, rewritten files and exit codes. It needs no
Python and uses a small hand-written regex engine for the patterns of `tools/release.json`;
`--root` defaults to the repository of the working directory like the other native tools.
Never run `prepare` against this repository — it rewrites the version fields and rolls the
CHANGELOG (test it in a scratch clone only). `tools/auto_release.py` stays the reference.

`03. Testing/test_*.py` are the tracked tests (`python -m pytest -q "03. Testing"`).
They check the checkers: a negative test breaks one thing in a temporary copy and
expects a non-zero exit code. `test_quiz_official.py` needs Playwright and skips
itself without it. `.github/actions/validate` runs the checks of the CI, the Pages
build and the release.

`tools/contrast-check.mjs` measures the text contrasts per direction against WCAG AA and,
in mode `fix`, writes correction rules that are appended to `src/variants.css` by hand.
It measures the rendered pixels under the glyphs, so also across gradients, patterns and
pseudo-elements; invisible characters are reported. Every element with its own text on
all four card sides is covered. Text in pseudo-elements and text with an inline colour
value is only reported, never corrected automatically: both need a change in the source
(CSS or the card renderer in `rust/crates/gkt-cards`).

`gkt contrast` (Rust) repeats both modes without Node, prints the same report and writes
the same correction rules.

## Quiz app

`play/` is a second interface on the same data: `play/index.html` loads `src/data/*.js`,
`src/explain.js` and `src/banners.js`. Rules: German interface, no sound, session in
memory only, no login, no dependencies. `play/pages.js` is generated by
`tools/build-pages.py`.

The quiz logic lives in `rust/`: `play/index.html` loads `wasm.js` (the compiled module
as base64, written by `gkt-wasm`) and `host.js` (the browser bridge: DOM, events, timers,
images). `play/` holds no game logic any more. After a change in `rust/` run the checks
of `03. Testing/TESTING.md` and regenerate `play/wasm.js`; the CI fails when the
committed module behaves differently from a fresh build (`tools/check-wasm.mjs`).

`play/manifest.webmanifest`, `play/sw.js` and the icons in `play/assets/` make the
published site installable as an app and usable offline; `tools/render-icons.mjs` renders
the icons (Chrome, CDP). The single file stays without them.

The install dialog (`#installDialog`) and its script are part of the `PWA-BEGIN`/`PWA-END`
blocks in `play/index.html`: it asks once per visit after the start card, stores nothing, and
the confirmation of the browser always follows.

## Card page

The card renderer also lives in `rust/`: `src/index.html` loads `wasm.js` (the compiled module
as base64, written by `gkt-cards-wasm`) and `host.js` (the browser bridge: node store, glyph
measurement, events, font and image readiness, print). `src/` holds no card logic any more.
The rendered DOM stays byte-identical to the previous `src/deck.js`. After a change in `rust/`
or `src/host.js` regenerate `src/wasm.js` and run the checks of `03. Testing/TESTING.md`; the
CI fails when the committed module behaves differently from a fresh build
(`tools/check-cards-wasm.mjs`).

## Web versions of the quiz

`tools/build-quiz.py` builds the two published versions from `play/`, `src/`,
`web/banners/` and `web/splash.webp`:

| Output | Purpose |
| :--- | :--- |
| `download/Grundkenntnistest-Zuerich-Quiz.html` | one self-contained file (29 MB) for offline use, committed to the repository |
| `site/` | the folder published to GitHub Pages, generated, never committed |

- `web/banners/*.webp` is the web banner set (800 px wide, quality 68), written by
  `tools/make-web-banners.py` from the full-resolution banners in `src/assets/banners/`.
  It is committed, so the build needs no image library and both versions use exactly the
  same images. Regenerate it whenever a banner changes.
- `web/splash.webp` is the mosaic band of the quiz start card (1200 px wide, quality 68).
  `python tools/make-web-banners.py --splash` rewrites only this file.
- `play/host.js` resolves every image through `window.QUIZ_ASSETS`. Without that table it
  uses the development paths, so `play/index.html` runs without a build.
- `gkt build` (Rust) builds the same two outputs with the same flags
  (`--download`, `--site`), console messages, exit codes and files, plus
  `--root <dir>` like the other native tools. `tools/build-quiz.py` stays the
  reference.
- After every change to the quiz, the card data or the banners: run
  `python tools/make-web-banners.py` (only if banners changed) and
  `python tools/build-quiz.py` (or `gkt build`), then commit `web/banners/` and
  `download/`.
- `site/` additionally contains `manifest.webmanifest`, `sw.js` and the icons (PWA);
  `tools/build-quiz.py` removes the `PWA-BEGIN`/`PWA-END` blocks from the single file,
  because a local file cannot register a service worker.
- `.github/workflows/pages.yml` builds `site/` on every push to `main` and fails if the
  committed single file is out of date.
- Neither version contains a PDF.

The full-resolution print PDF is about 234 MB and stays local. The repository holds
`print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf`, written by `tools/pdf-small.py`.
GitHub does not accept files over 100 MB.

## Versioning and releases

Every pull request merged into `main` publishes a release: fewer than 5 pull requests in the release → patch (`v1.2.0` → `v1.2.1`), 5 or more → minor (`v1.2.4` → `v1.3.0`); the major number changes only with the owner's approval (Actions → *Release on merge* → Run workflow → `bump: major`).

`.github/workflows/auto-release.yml` drives the native `gkt release` tool (the twin of
`tools/auto_release.py` from the WebApp Boilerplate, which stays the reference), configured by
`tools/release.json`: it bumps `project-status.json`
(`version`, `updated`) and the info panel of `play/index.html`, rebuild
`download/Grundkenntnistest-Zuerich-Quiz.html`, move the CHANGELOG `[Unreleased]` notes into
`## [vX.Y.Z] - YYYY-MM-DD` with the list of pull requests, open and merge the pull request
`release: vX.Y.Z`, tag it and start `release.yml` (notes + reduced print PDF) and `pages.yml`.

Every harness and LLM follows the same rule because GitHub enforces it: `main` is protected
(pull request + required check `pruefen`), and the CI step *Versions are bumped only by the
release workflow* fails any pull request that changes the version. In a pull request never
edit the version, push tags or create releases; describe the change under `## [Unreleased]`.
The procedure is in `05. Go-Live/RELEASE.md`.

## Never commit

- `align.json` and `source.json` (generated reports)
- `print/Grundkenntnistest-Zuerich-Karten-V58.pdf` (full-resolution print PDF, about 234 MB)
- `site/` (generated folder for GitHub Pages)
- `rust/target/` (Cargo build output)
- `_OLD/` (local copies of old states)
- runtime files under `.minimax/` (local agent runtime); the project skills live in `.github/skills/` and `.agents/skills/`, which stay identical
- `__pycache__/`, `node_modules/`, editor and operating system files

## Rights

The official PDFs in `source/` and the texts taken from them are **not** covered by the
MIT licence of this repository. Do not change them, do not rename them and do not present
them as your own material. Details in
[04. Documentation/SOURCES.md](04.%20Documentation/SOURCES.md).
