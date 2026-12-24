# Changelog

All notable changes to **Grundkenntnistest Zuerich - Kartenspiel** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- **Rust core of the quiz** (`rust/`): the rules, the session state and the views of the quiz run in Rust (`gkt-core`, `gkt-quiz`) and are compiled to WebAssembly (`gkt-wasm`). The workspace uses the standard library only, so the pages still open with a double click and nothing is downloaded.
- **Card renderer in Rust** (`rust/`): the card page parses the data, builds the card markup, filters, autofits and prints through `gkt-cards`, compiled to WebAssembly by `gkt-cards-wasm`. `src/deck.js` is replaced by `src/wasm.js` (generated and committed) and `src/host.js` (the browser bridge); the rendered DOM stays byte-identical.
- **Native tools** (`gkt-cli`): `gkt verify` compares the card data with the original PDF and the approved answer images, `gkt content` repeats the background text and banner check, `gkt build` repeats `tools/build-quiz.py` (the single-file quiz and the site folder, with the same flags, console messages, exit codes and output files), `gkt cards` and `gkt align` repeat the two browser checks, `gkt contrast` repeats the contrast measurement and its `fix` mode (they speak the DevTools protocol themselves, so they need no Node and print the same report), `gkt audit` repeats the scan for secrets, private keys and personal paths (same findings, same exit code), `gkt gate` repeats `tools/security_gate.py` (audit, credentials, `.gitignore`, static WebApp/StopWatch checks, workflows, waivers, Markdown/JSON reports and CycloneDX 1.5 SBOM, with the same flags, console output, exit codes and written files), `gkt pdf` repeats the print PDF check of `tools/pdfchk.py` (same report, same exit code, empty stderr; `gkt-pdf` gained PNG/JPEG decoders and a small grayscale page rasterizer), `gkt docs` repeats `tools/check_documentation.py` (links, anchors, Mermaid text equivalents, HTML surfaces and the advisory review, with the same flags, console output, exit codes and JSON reports), `gkt deps` repeats `tools/deps_check.py` (dependency health, licence policy, cooldown and the safe update rewrites, with the same flags, console output, JSON report and exit codes; online lookups use the system `curl` and `--offline` skips them), `gkt-wasm` embeds the compiled quiz module into `play/wasm.js` and `gkt-cards-wasm` the compiled card module into `src/wasm.js`. `tools/check-cards-wasm.mjs` checks that the committed card module behaves like a fresh build.
- **Release tool in Rust** (`gkt release`): the native twin of `tools/auto_release.py` with the sub-commands `prepare`, `guard`, `get`, `check-tag` and `notes` (same console output, plan JSON, rewritten files and exit codes), backed by a small hand-written regex engine for the patterns of `tools/release.json` (standard library only).

### Changed
- **`gkt audit` scan**: the token rule no longer collects a line into a `Vec<char>` and no longer tries every position of every prefix. It looks the prefixes up with the substring search of the standard library, walks the run behind an occurrence once and stops at the first boundary that counts; the path rules skip a line without their literal marker before its characters are collected. On this repository `gkt audit` takes 6.2 s instead of 27.1 s in the debug profile the CI uses and 1.55 s instead of 3.12 s in release, `gkt gate` 13.7 s instead of 41.8 s in debug and 3.96 s instead of 5.95 s in release. A differential test compares the new token rule with the position by position algorithm on 6000 generated lines and on payload lines.
- **Release configuration and workflow**: `tools/release.json` runs the native `gkt build --download` in `after_bump` instead of `python tools/build-quiz.py --download`. `.github/workflows/auto-release.yml` builds the Rust workspace once and runs the native `gkt release` tool for `get`, `prepare` and `notes`, reading the plan values with `jq`. The job installs neither Python nor an extra toolchain action. The release rule is unchanged.
- **Testing documentation**: `03. Testing/TESTING.md` records the validation in a fresh clone outside the repository (toolchain, WebAssembly modules, native and reference checks, the browser twins) with the expected results.
- **Skills and boilerplate record**: the two project skills (`verify-quiz-cards`, `generate-card-banners`) now exist as identical copies in `.github/skills/` and `.agents/skills/`. `project-status.json` records the comparison with the boilerplate revision `c8952012` (v2.0.0): managed 1 identical, 17 different, 45 missing, 8 only in the project; merge 5 different, 2 missing; the exclusions and the pending conflict (the boilerplate's Rust twins of the dependency check, the release and the security gate need 16 crates, this workspace uses the standard library only).
- **Quiz app**: `play/game.js` is replaced by `play/wasm.js` (the compiled module as base64, generated and committed) and `play/host.js` (the browser bridge). `play/sw.js` precaches both (cache `v4`), `tools/build-quiz.py` writes `window.QUIZ_ASSETS` before `host.js`. The single file and the site folder are rebuilt.
- **CI**: `.github/actions/validate` checks the Rust workspace (format, lints, tests), runs the Rust card check `gkt verify` next to the Python card check, runs the Rust background-text check `gkt content` next to `tools/check-content.mjs`, runs the Rust print PDF check `gkt pdf` next to `tools/pdfchk.py`, runs the Rust release gate `gkt gate` next to `tools/security_gate.py`, runs the Rust documentation check `gkt docs` next to `tools/check_documentation.py`, builds the web versions with `gkt build` and checks that the committed single file stays unchanged, fails when `play/wasm.js` or `src/wasm.js` behaves differently from a fresh build (`tools/check-wasm.mjs`, `tools/check-cards-wasm.mjs`), and checks the syntax of `src/host.js` and `src/wasm.js`. The weekly `.github/workflows/deps-check.yml` builds the workspace once and runs the native `gkt deps` with the same flags and environment variables, reading the report values with `jq` instead of Python.

### Fixed
- **`gkt audit` and `gkt verify` line endings**: both tools print with the line endings of the platform, like the Python tools they replace. The console output and the exit code are byte-identical to `tools/security_audit.py` and `verify_cards.py`.
- **`gkt gate` credentials check**: three cases now match `tools/security_gate.py`. The password of an HTTP credential URI ends at `<` and `>` as in the reference regex `[^@\s"'<>]{4,}`; the fallback for a directory that is not a git repository drops every path with a component in `SKIP_DIRS`; and the check reports `path.resolve()` relative to `root.resolve()`, so a file that leaves the root through a symlink is skipped.
- **`cargo test` in a fresh clone**: `extract_source_matches_reference_json_field_by_field` needs the untracked `tools/.demo/source.json`. The test now skips itself with a note when the file is absent and fails when `CI` is set, so the CI stays strict.
- **`gkt docs` parity test on Linux**: the test expected the Windows file order of the reported errors. Python sorts `Path` objects through `PurePath._str_normcase`, which is lower-cased on Windows and case-sensitive elsewhere, so the test failed on Linux while `gkt docs` itself was right. The expectation now follows the platform, like `tools/check_documentation.py`.
- **`tools/check-align.mjs` with a single variant**: the tool always exited with 1, because the report of a single variant carries no `ready` field and the exit code read it from there. Readiness is now kept next to the results; the report keeps its documented shape.

## [v1.2.5] - 2026-12-17

### Added
- **Documentation quality gate & writing guides**: added [`04. Documentation/WRITING-GUIDE.md`](04.%20Documentation/WRITING-GUIDE.md), [`VISUAL-GUIDE.md`](04.%20Documentation/VISUAL-GUIDE.md), [`GLOSSARY.md`](04.%20Documentation/GLOSSARY.md), `tools/check_documentation.py`, and `03. Testing/test_documentation.py`, wired into `.github/actions/validate`.

### Security
- **Release & gate hardening**: synced `tools/auto_release.py`, `tools/security_gate.py`, `tools/deps_check.py`, `.github/workflows/{auto-release,deps-check,security-scan}.yml`, and tag-SHA pinned `.github/workflows/release.yml`.

### Pull requests
- chore: adopt documentation quality gate and release security hardening (#13)

## [v1.2.4] - 2026-12-16

### Added
- **Blocking Release Security Gate, Credentials Check & `.gitignore` Verification** (`tools/security_gate.py`, `.github/workflows/security-scan.yml`, `.github/workflows/release.yml`): checks credentials and mandatory `.gitignore` patterns on CI and every release, publishes `SECURITY-REPORT-<tag>.md`, CycloneDX SBOM (`sbom-<tag>.cdx.json`), and SLSA build provenance (`actions/attest-build-provenance`).
- **Opt-In Dependency Check** (`tools/deps_check.py`, `tools/deps-policy.json`, `.github/workflows/deps-check.yml`, `.github/workflows/dependency-review.yml`, `.github/dependabot.yml`): report-only weekly summary by default (`"auto_pr": false`, Dependabot `open-pull-requests-limit: 0`), plus hardened `.gitignore`.

### Pull requests
- chore: add blocking release security gate & opt-in deps check (#11)

## [v1.2.3] - 2026-12-14

### Added
- **Tracked tests** in `03. Testing/`: `test_card_data.py`, `test_pdfchk.py`, `test_content.py` and `test_security_audit.py` check the checkers (every negative test breaks one thing in a temporary copy and expects a non-zero exit code); `test_quiz_official.py` plays one official round of the quiz in a browser and skips itself without Playwright.
- **Shared validation action** `.github/actions/validate`: the CI, the Pages build and the release run the same checks (card data, credentials and personal paths, syntax, background texts and banners, print PDF, tracked tests).
- **Five new background texts** (202 to 206) for the cards 35, 165, 205, 270 and 312.

### Changed
- **Background texts:** 17 texts were rewritten or corrected against primary sources (ch.ch, BSV, SECO, SVA Zürich, Kanton Zürich, EDA, admin.ch, parlament.ch, ARE, Alertswiss): the cards 27-30, 39, 103, 110, 131, 135, 139-141, 146, 159, 171, 173, 175, 181, 182, 184, 189, 202, 204, 226, 239, 242, 321, 323 and 336. Text 58 now names the reference age by year of birth. The sources are listed in `04. Documentation/SOURCES.md`.
- **Picture questions:** the four option text fields of the cards 55, 110 and 289 are empty, as in the original; the card check now reports `Notes: 0`.
- **Quiz, official round:** the choice can be changed until «Weiter», by click and by key; only the last choice counts for the result. The marking no longer animates, so no green tone appears before the gold.
- **Banners:** the cards 26 and 47 show `banner-047.jpg`, the banner that is not stretched; `banner-026.jpg` is no longer used. In `tools/banner-prompts.json` the prompt of card 26 keeps its own `output_file` and names the file it shows with `use`; `src/banners.js` is regenerated.
- **Service worker:** `keep()` caches only complete answers of this origin (`status === 200`, `type === 'basic'`, because `cache.put` rejects partial 206 answers), and a failed write no longer fails the event (`.catch(() => {})`). Reads and writes were already limited to the cache of this app.
- **Print PDF and web versions** regenerated (`print/`, `download/`).

### Pull requests
- fix: sourced background texts, official round choice, banners and service worker (#9)

## [v1.2.2] - 2026-12-12

### Added
- **Descriptions of the answer images:** `src/img-desc.js` says what the twelve answer images of the picture questions (cards 55, 110, 289) show, without naming the answer. The quiz uses the texts as alternative text of the option images and names the chosen variant in the result.
- **Quiz offline:** the service worker precaches the twelve answer images and the four fonts of the design, so the picture questions can be answered and the text is set in the right typeface without a network connection. `tools/check-content.mjs` keeps that list in step with the card data.
- **`tools/security_audit.py`:** scans the tracked files for keys, tokens and personal paths (standard library only); it runs in the CI.
- **`04. Documentation/source-images.sha256`:** hashes of the twelve source images. `verify_cards.py` compares them, so a replaced picture is noticed.

### Changed
- **Card text is no longer shrunk without need:** the autofit measures the ink of the glyphs instead of the content area of the font. With Oswald the content area is larger than the line height, so the old measurement shrank text that did not overflow: 16 cards of direction 15 were marked `unfit` and 330 faces were set at 62 %. Now no card of the 59 directions is `unfit`, and 27 235 of 41 418 faces are set at 100 % (before 25 743). `tools/check-cards.mjs` uses the same criterion and reports the old measurement as `metricOverflow` (informational).
- **Contrast:** five colour rules in `src/variants.css` (directions 13, 20, 29, 34) for footer and option text that now reaches a darker background; all 59 directions are above the WCAG AA limit.
- **Quiz:** an answer to a picture question is recorded only when all four option images are loaded (until then the options are disabled, with a loading note and a retry), and a key pressed while they load is kept and answered as soon as they are there; in an official round a picture question shows no banner before it is answered, because it could show the answer; the live region announces the position in the round; touch targets are at least 44 px; a timer of an older card no longer moves the focus of the next one.
- **Card page:** the print button stays disabled until fonts and images are loaded and says why.
- **Release workflow:** `release.yml` checks the tag format, the version in the three places, notes that are not empty and the reduced print PDF against the card data before it creates the release (`--verify-tag`, one run per tag, 15 minutes at most). The CI runs the card verifier with the image hashes and the security audit.
- **`tools/pdfchk.py`:** checks the content of every page against `src/data` and `src/explain.js` (number, side, section, level, question, options, correct letter, background text) and the answer pictures against `src/assets/source`.
- **License:** `LICENSE` contains only the MIT text, so GitHub shows the license; the note on the scope moved to `04. Documentation/SOURCES.md`.

### Pull requests
- fix: audit corrections for the cards, the quiz and the release checks (#7)

## [v1.2.1] - 2026-12-12

### Added
- **Release on merge**: every pull request merged into `main` publishes a release (1–4 pull requests → patch, 5 or more → minor, major only with the owner's approval). `.github/workflows/auto-release.yml` and `tools/auto_release.py` from the WebApp Boilerplate, configured by `tools/release.json`, bump `project-status.json`, the info panel of `play/index.html` and the single file, roll the CHANGELOG, merge the `release: vX.Y.Z` pull request, tag it and start `release.yml` and `pages.yml`.
- Release pull requests are opened with the repository secret `RELEASE_TOKEN` (the owner's fine-grained token), so their checks run without a manual approval; the CI version check lets through only the release workflow's own pull request (`release/vX.Y.Z`, titled `release: vX.Y.Z`, with a higher version).
- CI step *Versions are bumped only by the release workflow*: a pull request that changes the version fails, whichever tool or person wrote it.
- **Repository banner:** `04. Documentation/header-banner.png` (2240 x 720) opens the README.
  It is rendered by the new `tools/render-banner.mjs` from card 1 of the page (a text card
  without picture options), in the style of the cards (design 58): header rule, option boxes,
  footer line "Grundkenntnistest / Frage · Antwort" and the mosaic band. The area outside
  the rounded corners is transparent and the banner has no outline, so the corners also show
  on a dark background.
- **Quiz installable as an app (PWA):** the published site now has a web app manifest
  (`play/manifest.webmanifest`), a service worker (`play/sw.js`) and icons
  (`play/assets/icon-192.png`, `icon-512.png`, `icon-maskable-512.png`,
  `apple-touch-icon.png`), so Chrome and Edge offer "Install app" / "Add to Home screen"
  and the shell stays available offline. `tools/render-icons.mjs` renders the icons from the
  favicon of the quiz (navy ground, gold cross); `play/index.html` links the manifest, registers the service worker
  and asks, after the start card, whether the quiz should be installed as an app: «Ja, installieren»
  opens the confirmation of the browser (a web page cannot install itself), «Nein, danke»
  closes the question for this visit and nothing is stored. On iOS Safari, which has no install
  event, the dialog shows the manual way (Teilen → Zum Home-Bildschirm). All of it is inside the
  `PWA-BEGIN`/`PWA-END` blocks, so the single file stays without it.
- **Related repos:** the README ends with a section that links the WebApp Boilerplate and the
  other public projects built with it. The block between `<!-- related-repos:start -->` and
  `<!-- related-repos:end -->` is rendered from the boilerplate registry `tools/siblings.json`
  (`python tools/boilerplate_upgrade.py related --repo LegendaryLionMan/grundkenntnistest-zurich
  --dir <checkout> --write`) and is not edited by hand.

### Changed
- **README:** the banner and the link to the online quiz are at the top, the card shown is a
  text card without picture options, the long tools table moved to the module map.
- **Root stays clean:** generated reports (`align.json`, `source.json`, `contrast-fix.css`,
  `pdfchk.txt`) are written to `tools/.demo/` by default; `tools/check-align.mjs`,
  `tools/contrast-check.mjs`, `tools/build-pages.py`, `tools/pdfchk.py` and `extract_source.py`
  were adapted, as were the commands in `AGENTS.md`, the README, `TESTING.md` and the CI.
  The root patterns in `.gitignore` were removed, so a file in the root shows up in
  `git status`.
- **Web versions:** `tools/build-quiz.py` copies the manifest, the service worker and the
  icons to `site/` only; the single file `download/Grundkenntnistest-Zuerich-Quiz.html`
  stays without them (the PWA blocks are removed), so it is unchanged and still opens with
  a double click.
- **Documentation:** `play/` in the structure policy, `play/assets/`,
  `tools/render-banner.mjs` and the banner in the module map, the current quiz test scripts
  and Python 3.14 in `TESTING.md`.

### Pull requests
- docs: Related repos section linking the WebApp Boilerplate (#1)
- ci: least-privilege permissions, concurrency and a job timeout (#2)
- Release on every merged PR (1–4 PRs patch, 5+ minor) (#3)
- fix(release): open release PRs with RELEASE_TOKEN so their checks run (#5)

## [v1.2.0] - 2026-12-11

### Added
- **Version in the info panel:** the ⓘ panel shows the version of the program
  (`Version 1.2.0`) with a link to the GitHub release, and names the editions of the
  original documents (question catalogue: PDF of 15.05.2025, 78 pages, 350 questions;
  study brochure: December 2024 edition, 76 pages). The version is the same in the
  CHANGELOG, in `project-status.json`, in the panel and in the GitHub release.
- **Quiz app** in `play/`: the same 350 questions as a multiple-choice quiz in the
  browser (German interface, no account, session only in memory). Documented in the
  README, the manual and the module card.
- `tools/check-content.mjs`: checks without a browser that every card has a valid
  background text and an existing banner file; runs in the CI.
- `tools/build-pages.py`: generates `play/pages.js` from the original question
  catalogue.
- **Quiz as a web app in two versions:** `download/Grundkenntnistest-Zuerich-Quiz.html`
  is a single self-contained file (29 MB) that works offline from a double click, with
  all 350 banners embedded at 800 px wide; the same quiz is published on GitHub Pages
  at https://legendarylionman.github.io/grundkenntnistest-zurich/ by
  `.github/workflows/pages.yml`. Neither version contains a PDF.
- `web/banners/`: the web banner set (350 WebP files, 800 px wide, 20.8 MB),
  written by `tools/make-web-banners.py`.
- `tools/build-quiz.py`: builds the single file and the `site/` folder from
  `play/`, `src/` and `web/banners/`; standard library only.
- `tools/make-web-banners.py`: converts the print banners into the web set (Pillow).
- `web/splash.webp`: the mosaic band of the quiz start card (1200 px wide), written by
  `tools/make-web-banners.py --splash`.
- **Info panel in the quiz:** the ⓘ icon at the top right of the start screen opens a
  panel with the disclaimer, the reduced print PDF, the official source documents
  (question catalogue of the canton, topic page, study brochure of the city), the
  GitHub repository and profile, the single-file version, the keyboard shortcuts and
  the licence note. It is part of every web version of the quiz.
- **«Offiziell» in the quiz start screen:** the new button after «Alle» puts the round
  together like the official test: 50 questions, 35 from Bund, 10 from Kanton and 5 from
  Gemeinde, each drawn at random. It also selects the random order and all chapters.
- **Verdict after an official round:** on the final result screen a square with Wilhelm
  Tell counts the share of correct answers up. From 60 % the round is «Bestanden» (confetti
  and fireworks), below it «Nicht bestanden» (rain). It appears only when «Offiziell» was
  chosen on the start screen; the two illustrations are in `play/assets/`.
- **Percentage on the result screen:** the share of correct answers is shown on every
  result screen, whatever was selected.

### Changed
- **«Offiziell» locks the selection:** while «Offiziell» is selected, the other counts,
  both orders, the chapters and «Alle auswählen» / «Keine» are greyed out and cannot be
  clicked. A second click on «Offiziell» unlocks them and restores the selection made
  before; «Neue Runde» unlocks them as well.
- **Official round without feedback:** during an «Offiziell» round no answer is shown and
  there is no interim result. The card stays on the question, the chosen option is only
  marked, the progress bar does not open the interim result and the «Zwischenstand» button
  is missing. Only the final result shows the verdict. «Fehler wiederholen» then starts a
  normal round with answers and interim result, without the verdict square.
- **Order of the buttons on the result screen:** the interim result shows «Neue Runde»
  before «Runde fortsetzen», the final result «Fehler wiederholen» before «Neue Runde».
  The buttons were reordered in the DOM, so that the tab order matches the visual order.
- **Fail illustration:** `play/assets/tell-fail.jpg` now shows Wilhelm Tell with the arrow
  stuck in the wall next to the untouched apple, in the style of the pass illustration
  (1024 px, part of the single file and of the site folder).
- **GitHub Actions:** the workflows use the current versions (`actions/checkout@v7`,
  `actions/setup-python@v7`, `actions/configure-pages@v6`,
  `actions/upload-pages-artifact@v5`, `actions/deploy-pages@v5`), which run on Node 24
  instead of the deprecated Node 20; the CI checks the card data on Python 3.14. The
  tools also run with PyMuPDF 2.2 and Pillow 13 (card check 350/350, `Deviations: 0`,
  print PDF check ok).
- **Quiz play screen:** the button beside «Weiter» is now called «Zwischenstand», the
  screen it opens.
- **Quiz start screen:** the summary of the selection («20 Fragen in Reihenfolge aus
  5 Kapiteln») moved from below the button into «Quiz starten». «Sequenziell» is the
  default order and stands left of «Zufällig»; the number 50 was removed.
- **A round can be paused:** clicking the title returns to the selection without losing the round.
  While a round is open the start screen shows «Runde fortsetzen» with the current position.
  The progress bar in the header opens the interim result («Zwischenstand»), from there the round
  can be continued or a new session started.
- **Last card:** only «Resultat anzeigen» is shown; «Runde beenden» is hidden there.
- **Result screen:** the three numbers are replaced by one bar (richtig, falsch, offen) and the
  number of answered questions. The table lists the sections of the cards, one line each, and ends
  with a row of totals.
- **Quiz play screen:** «Runde beenden» no longer sits above the card. It stands in a row
  under the card, to the left of «Weiter», both equally wide and 44 px high, and both
  appear only after answering. The hint «Karte antippen …» is gone: the card still turns
  on tap, and the turn button shows itself only when it has the keyboard focus.
- **Quiz header:** the ⓘ icon stays visible on every screen. During a round the line under
  the title reads «Quiz», then the progress bar, the counter and «Fragen» in the colour of
  the counter; on the result screen the line shows the number of questions of the round.
  Clicking the title returns to the selection.
- **Quiz start screen:** the number of questions and the new order block (random or
  sequential) are above the chapter list. "Alle auswählen" is highlighted while all
  chapters are selected, "Keine" while none is. The footer notice appears on the start
  screen only, and the link to the print PDF only in the info panel.
- **Start card:** every time the quiz opens, the back of the instruction card is shown
  for three seconds and then fades into the selection menu. Nothing is stored.
- **Print PDF in full resolution:** it is no longer published; the downloads in the
  README and in the releases point to the reduced PDF.
- **Print PDFs V58 regenerated:** `print/Grundkenntnistest-Zuerich-Karten-V58.pdf`
  (233.8 MB) and `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` (19.9 MB),
  702 pages each, 69.5 x 94.9 mm, checked with `tools/pdfchk.py`.
- **Contrast measurement:** `tools/contrast-check.mjs` now records every element
  with its own text on all four card pages (previously only the first element of a
  fixed selector list) and reports text in pseudo-elements as well as text with an
  inline colour value, without correcting it automatically.
- **Design 30:** the instruction card and its back stay in the dark part of the
  gradient; the light part carried neither white nor yellow text (4.15:1).
- **Design 16:** the instruction card ends in a darker magenta, so that the white text
  of the areas reaches the border (previously 3.94:1).
- **Design 19:** the warning band is narrower on the instruction card, so that the
  second column of the areas does not run into the stripes.
- **Back of the instruction card:** the line «Kanton Zürich …» has its colour value as
  a class `.rbsub` in `src/style.css` instead of in the inline style of
  `src/deck.js`; only that way do the contrast corrections apply.
- **Background texts corrected:** text 85 (card 321) «Der Sage nach» instead of
  «Der Sagesage nach»; text 105 (card 269) «Monte-Rosa-Massiv» instead of
  «Monte-Massa-Verbund»; text 106 (card 273) describes the Foehn as a warm, dry fall
  wind on the north side of the Alps.
- **Background text 58 added** (cards 139, 145, 147, 175, 239): besides the regular
  retirement age of 65 it names the transition rule for women (2026: reference age
  64 years and 6 months, year of birth 1962). The answer on card 175 stays literally
  as in the original PDF; sources in `04. Documentation/SOURCES.md`.
- **Card page:** the whole sheet is built once when it is loaded. Changing the filter
  now only rearranges the finished cards and renumbers them, without rendering or
  adapting them again (measured 45 to 204 ms per change).
- **Quiz:** when a card is shown it already loads the banner and the answer images of
  the next card, so that nothing has to be loaded again when «Weiter» is clicked.
- **Contrasts:** `--grey-60` is darker (5.3:1 on white), new `--grey-70` for
  text on a dark background; the gold of design 58 is darker for text (`#86650F`,
  5.4:1). The quiz app uses the same darker gold.
- **Alignment (rule 5):** the footer sits at the same height on the front and the back
  of all 59 designs (base design, 31-40, 51-57).
- **Autofit:** it now also checks horizontal overflow, so that long words are no longer
  cut off at the edge of the card.
- **Header bar:** it no longer sticks on phones and in landscape format.
- `tools/pdfchk.py` checks the reduced PDF in the repository without arguments,
  counts front and back separately and ends with exit code 1 on deviations.
- `tools/check-cards.mjs` checks the whole set with `N=350`, also measures
  the inner boxes and the width and waits for the requested design.
- The CI additionally checks `play/*.js`, the background texts and banners as well
  as the print PDF.
- `play/game.js` resolves images through `window.QUIZ_ASSETS`; without that
  table it uses the development paths, so `play/index.html` still runs without a
  build.
- `play/index.html` carries an inline favicon, so the published site no longer
  logs a 404 for `/favicon.ico`.
- Documentation, code comments and console messages are in English; the card data, the
  quiz interface and the print PDF stay German.

### Fixed
- **Percentage on the result screen:** it is computed with whole numbers and rounded
  down. 29 of 50 shows 58 %, not 57 % (29 / 50 * 100 is 57.999… in floating point).
- **Contrasts:** text that previously was not measured at all (answer options B-D,
  second mode line, areas 2-5, back of the instruction card) is now checked. The
  correction rules stand as a generated block at the end of `src/variants.css` and
  are regenerated with `tools/contrast-check.mjs`.
- **Design 14:** the seal on the card reached only 4.42:1.
- **Quiz:** fast answering with the number key and Enter within the flip time showed a
  focused «Weiter» button on the next card; the timer is now bound to the card and the
  round.
- **Quiz:** locked buttons look locked; the options are really locked after answering,
  the card can still be flipped; flipping has its own button instead of a role on the
  card; the focus goes to the result; the count buttons report `aria-pressed`;
  number keys with Ctrl/Alt/Cmd are no longer intercepted; «Runde beenden» leads back to
  the selection.
- **Card page:** the hint names 58 design directions and the standard 58 again;
  «Beschnitt zeigen» is now called «Beschnittlinie zeigen», and the hint explains that
  the bleed is always printed; the page has a description and a `<noscript>` hint.
- `src/fonts.css` contains Oswald only once; `tools/fetch_fonts.py` writes
  to `src/` instead of the repository root.
- `.minimax/` is in `.gitignore`.

### Removed
- Five unused background texts from `src/explain.js`; the texts of all 350 cards
  stay unchanged.
- The outdated `print/Grundkenntnistest-Zuerich-Karten-V28.pdf` is no longer in the
  repository; the copy lies locally in `_OLD/`.
- `README.de.md`: the documentation is English only.

## [v1.1.1] - 2026-12-09

### Changed
- **Background texts of the back sides reassigned:** `src/explain.js` now assigns
  the texts per card number (`window.EXPLAIN_CARD`), checked by hand - a text
  appears only when it fits the question factually. The automatic keyword search has
  been removed. All 350 cards now carry a fitting text (previously 178 cards with a
  text that did not fit, 29 without a text).
- **Picture questions show the original illustrations:** cards 55, 110 and 289 use the
  images from `source/grundkenntnistest-fragen.pdf` (`src/assets/source/`) as
  answer options; on the back the answer plate shows the correct image.
- **Instruction card (No. 00):** no more mini cards on the graphic band and no footer;
  under «Modi» the word «Team» is on the second line.
- **README:** the chapter «Known limitations» / «Bekannte Einschraenkungen» removed,
  new card examples (picture question), hints adjusted to the new state.

### Fixed
- **Print PDF regenerated** with the corrected back texts and the picture question
  illustrations (702 pages, 69.5 x 94.9 mm).

## [v1.1.0] - 2026-12-09

### Changed
- **New main folder `grundkenntnistest-zurich`** with its own git repository.
- **Structure adapted to the conventions of the Casio project:** `src/` (application),
  `04. Documentation/` (origin, application documentation), `tools/` (tools),
  `qa_screenshots/` (proofs), `.github/skills/` (project skills),
  `print/archive/` (old build).
- **Instruction card (No. 00) revised:** AUFBAU section, format note and introductory
  sentence removed; game flow and areas as two-column lists with numbers; two mini cards
  (question/solution) lie on the graphic band. The text is no longer reduced by the
  autofit (previously 4.4 pt, now 6.4 pt).
- **Footer of the instruction card:** the band is now 18 mm high as on the question
  cards. Thus the footer sits at the same height as on all other cards and on both
  sides of card 00.
- **Back of the instruction card:** it carries the same graphic band as the front; the
  footer reads `Grundkenntnistest / Anleitung`.
- **The main README is in English:** `README.md` (English) and `README.de.md`
  (German), with a language switcher in both versions.
- **Project structure:** numbered folders `00. Requirements` to `05. Go-Live`,
  `project-status.json`, `CLAUDE.md` and `GEMINI.md` as references to
  `AGENTS.md`; `docs/` is moved to `04. Documentation/`.
- **The standard design is now 58 (Mosaic) instead of 28 (Velo)**, with a **white back**;
  plate and graphic band stay coloured.

### Added
- **One banner per card:** H3 banners in `src/assets/banners/` (3:1) whose motif
  follows the topic of the question. Assignment in `src/banners.js`, prompts in
  `tools/banner-prompts.json`. **All 350 generated**; cards 35-350 come from
  sheets with nine banners each (4K), generated by `tools/generate-banner-sheets.mjs`
  and cut by `tools/slice-sheet.py`.
- Tools `tools/build-banner-prompts.mjs`, `tools/generate-banners.mjs`,
  `tools/generate-banner-sheets.mjs`, `tools/slice-sheet.py`,
  `tools/print-pdf.mjs`, `tools/build-banner-map.mjs` and
  `tools/check-cards.mjs`.
- Skill `.github/skills/generate-card-banners`.
- **Reduced print PDF for the repository:**
  `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` (19.9 MB, 702 pages),
  generated by `tools/pdf-small.py`. The print PDF in full resolution (234 MB)
  stays local, because GitHub does not accept files over 100 MB.
- **Release process:** `.github/workflows/release.yml` creates from a tag
  `vX.Y.Z` a GitHub release with the notes from the matching CHANGELOG section
  and the reduced print PDF as attachment. The procedure is in
  `05. Go-Live/RELEASE.md`.
- **GitHub templates and CI:** issue and pull request templates,
  `.github/CONTRIBUTING.md` and `.github/workflows/ci.yml` (data check
  against the original and syntax check of the scripts).

### Fixed
- **Print PDF in design 58:** `print/Grundkenntnistest-Zuerich-Karten-V58.pdf`
  (702 pages, 69.5 x 94.9 mm, one banner per card), generated with
  `tools/print-pdf.mjs`.
- **Footer in design 58:** the back reserved 22 mm for an 18 mm high banner, which put
  the footer 4 mm too high. `tools/check-align.mjs` now reports 0 deviations with
  350 cards.
- **`tools/pdfchk.py` recognises the card numbers of design 58** (`01 /350`).
- **Design 58, BUND on the front:** the same gold as on the back.
- **Design 58, graphic band on the back:** opaque instead of transparent.
- **Design 58, card number on the back:** the same blue as in front.
- **The footer of the instruction card was invisible:** the text was set in white on a
  white background.
- **Print PDF regenerated:** 702 pages, 69.5 x 94.9 mm, with the revised instruction
  card.
- **Duplicate file names in the banner generation:** the image service renames
  duplicates (`banner-025 (2).jpg`), and `tools/generate-banners.mjs` stored
  this name as key. The cards therefore never counted as done and were regenerated in
  every round. The keys are now normalised to the card name.

### Added
- **Five more image-based design directions** `?v=54` (Papierschnitt), `?v=55`
  (Bauhaus), `?v=56` (Kupferstich), `?v=57` (Scherenschnitt) and `?v=58`
  (Mosaik). They follow the style of 51/52 on the front and of 51 on the back and use
  six new H3 graphic bands each in `cardgame/assets/explore/`. Proofs in
  `cardgame/proof/variants7-h3/`.
- **English README** [README.md](README.md) for international readers, with a language
  switcher in both versions.


### Added
- **Three image-based design directions** `?v=51` (Linolschnitt), `?v=52`
  (Aquarell) and `?v=53` (Risographie). Each uses its own set of six graphic bands
  in `cardgame/assets/explore/`, generated with the MiniMax image model H3
  (format 3:1, 2K). Proofs in `cardgame/proof/variants6-h3/`.
- `deck.js` assigns graphic sets via `VARIANT_ART` to the respective
  direction.


### Fixed
- **The back sides of designs 52-54 had a light background with white text.** The
  foreground rule `body[data-v="N"] .face` overrode the base rule `.back .face`;
  now `background:var(--ink)` applies on the back for these designs.
- **The game instructions were cut off at the bottom in the image designs 51-58.** The
  graphic band occupies 18-20 mm at the card edge; now band, title and spacing of the
  instruction card are reduced, so that the text stays fully visible.

### Known, but not yet fixed
- **The background texts on the back sides are often wrong.** `explain.js` assigns
  the texts via a pure substring search. 178 of 350 cards (51 %) get a text that does
  not fit factually, 29 cards none at all. Details in [README.md](README.md) (section of the
  README at the time of this release).
- No exclusion of the card PDF on A4 sheets.

## [v1.0.0] - 2026-12-08

First public version. The card stock itself is unchanged compared with the state of
11.10.2026.

### Added
- **Card game with 350 questions** from the cantonal Grundkenntnistest, taken over
  verbatim: 1.1 (99), 1.2 (17), 1.3 (11), 2.1 (68), 2.2 (4), 2.3 (9), 3.1 (38),
  3.2 (10), 4.1 (32), 4.2 (16), 5.1 (37), 5.2 (9). Levels: Bund 274, Kanton 56,
  Gemeinde 20.
- **Print-ready PDF** with 702 pages in the format 69.5 x 94.9 mm
  (63.5 x 88.9 mm net + 3 mm bleed).
- **Renderer** (`deck.js`) with filters by area and level, bleed and crop mark
  display, selectable back sides and autofit, which keeps the header and the footer at
  the same height on the front and the back.
- **50 design directions** (`variants.css`, `?v=1..50`) including comparison
  sheets in `cardgame/proof/`.
- **Data check** `verify-quiz-cards`: word-for-word comparison of the card data
  against the original PDF. State: 350 records, 350 cards, 0 deviations, 15 hints (three
  picture questions).
- **Tools** for rendering, PDF export, layout measurement and PDF checking
  (`cardgame/tools/`).
- **Documentation**: README, SOURCES, AGENTS, CHANGELOG, LICENSE.

### Changed
- **Design direction 28 (Velo) is now the standard.** `index.html` sets
  `data-v="28"`; thus the page corresponds to the delivered PDF. `?v=1..50`
  still selects another direction, `?v=0` shows the base design.
- **Print hint in the interface corrected.** The old text named A4, duplex and page
  flip at the short edge - that does not match the print geometry
  (`@page{size:69.5mm 94.9mm}`, one card per page). The hint now describes the
  actual behaviour.

### Fixed
- **`cardgame/README.md` was unreadable** (716 KB of junk text) and has been
  rewritten.
- **Empty file `$null`** in the project root removed.

### Notes
- `cardgame/print/Grundkenntnistest-Zuerich-Karten-v28.pdf` is an older build
  with 696 pages (06.10.2026) to which three cards are missing. It is kept as build
  history; the current file lies in `print/`.
- `align.json` is a generated test report and excluded in `.gitignore`.
