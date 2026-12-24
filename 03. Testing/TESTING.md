# Testing

Every change is checked before it goes into the repository. The CI runs the
data check, a syntax check, the tracked tests and the print PDF check; the layout
checks need a browser and therefore run locally.

## Card data

```powershell
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out tools/.demo/source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source tools/.demo/source.json --deck src/data --expect 350 --images src/assets/source --image-hashes "04. Documentation/source-images.sha256"
```

Expected: `matched: 350/350`, `Deviations: 0` and `Notes: 0`. The checker exits
with exit code 1 as soon as it finds a deviation. It compares position by position
(350 records on each side, no moved rows, every field at every index). The three
picture questions (cards 55, 110, 289) carry no option text in the original, and the
deck has none either, so nothing is left to report; their question, key, section and
level are checked, and their 12 answer images are compared with the approved crops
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

The same two checks run without Node; they read the same variables and print the
same report:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- cards file:///C:/dev/grundkenntnistest-zurich/src/index.html
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- align file:///C:/dev/grundkenntnistest-zurich/src/index.html
```

- `check-cards.mjs` reports card faces and inner boxes whose content overflows
  the text area (height and width). `N=350` checks the whole set,
  `VL=58,0,31` checks several directions. The tool waits until the requested
  direction has loaded and been adjusted. For the text boxes it measures the
  glyphs, like the autofit of the card page (`rust/crates/gkt-cards`): the inline content area of a font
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

The same measurement runs without Node; it reads the same variables, prints the same
report and writes the same correction rules:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- contrast file:///C:/dev/grundkenntnistest-zurich/src/index.html measure all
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

`gkt pdf` is the native twin of the same check. It takes the same PDF, report
and flags (`--no-images`, `--no-render`), writes the same report and exits with
the same code:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

## Credentials and personal paths

```powershell
python tools/security_audit.py
```

Scans the tracked files for keys, tokens, secret-looking assignments and
personal home directories (standard library only). Exit code 1 with findings.
It covers the current tree, not the Git history.

The same scan runs without Python; it takes the same arguments (`--root`, `-q`),
reports the same findings and exits with the same code:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- audit
```

`tools/security_audit.py` stays: `tools/security_gate.py` imports it as a module.

## Release security gate

```powershell
python tools/security_gate.py --profile webapp --offline --fail-on high
```

Runs the audit, the credential and `.gitignore` checks, the static WebApp/StopWatch checks,
the workflow checks and the `.security-ignore.json` waivers. `--fail-on` sets the blocking
severity, `--out` and `--json-out` write the Markdown and JSON reports, and `--sbom-out`
with `--validate-sbom` writes and validates the CycloneDX 1.5 SBOM.

`gkt gate` (Rust) repeats the gate with the same flags, console output, exit codes and
written files; `--root` defaults to the current directory like the other native tools (the
Python tool defaults to the repository). `tools/security_gate.py` stays the reference:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- gate --profile webapp --offline --fail-on high
```

## Documentation

```powershell
python tools/check_documentation.py
python tools/check_documentation.py --advisory
```

Expected exit code 0 and the pass message. The blocking checks cover local links and
images, Markdown anchors, Mermaid text equivalents and the HTML surfaces of `site/`. The
exit code is 1 with findings. `--advisory` prints readability suggestions and always
exits with 0. `--json` prints the errors or suggestions as JSON.

`gkt docs` (Rust) repeats the check with the same flags, console output and exit codes.
It reads `--root` from the working directory; the Python tool defaults to the repository.
The script `tools/check_documentation.py` stays the reference:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- docs
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- docs --advisory
```

## Dependency health and licence policy

```powershell
python tools/deps_check.py --offline --markdown
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- deps --offline --markdown
```

Reads `tools/deps-policy.json` (merged over the defaults), `pyproject.toml`,
`platformio.ini`, every `package.json` below the root and the GitHub workflows. `--profile`
selects `webapp` or `stopwatch`, `--offline` skips the registry lookups, `--markdown` prints
the table, `--json-out` writes the JSON report, `--check-policy` prints the loaded policy,
`--should-open-pr` prints whether automated dependency PRs are enabled and
`--apply-safe-updates` rewrites safe minor/patch updates in place. The exit code is 1 when
there are licence violations, otherwise 0.

`gkt deps` (Rust) repeats the check with the same flags, reports, exit codes and rewrites.
Online lookups go through the system `curl` (the Python tool uses `urllib`); `--offline`
needs neither curl nor network. Like the other native tools, `--root` defaults to the
repository of the working directory; the Python tool defaults to the repository that
contains `tools/`. `tools/deps_check.py` stays the reference. The fixtures in
`rust/crates/gkt-cli/tests/fixtures/deps/` were captured from it and
`rust/crates/gkt-cli/tests/deps.rs` covers policy loading, parsing, evaluation, the reports,
registry payloads and the safe rewrites without network or Python.

## Release tool

```powershell
python tools/auto_release.py get tag_prefix
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- release get tag_prefix
```

`gkt release` (Rust) repeats `tools/auto_release.py` with the sub-commands `prepare`, `guard`,
`get`, `check-tag` and `notes`, the same console output, plan JSON, rewritten files and exit
codes. Never run `prepare` against the repository: it rewrites the version fields and rolls the
CHANGELOG; try it in a scratch clone only. The patterns of `tools/release.json` run on a small
hand-written regex engine whose fixtures were captured from Python. `tools/auto_release.py`
stays the reference.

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

Expected: 350 cards, 350 with background text, 207 texts all used, 350 banners
with an existing file. The exit code is 1 in case of problems.

## Web versions

```powershell
python tools/build-quiz.py
```

Builds the single-file quiz in `download/` and the `site/` folder. `--download`
builds only the single file, `--site` only the site folder. Expected: a
`download: … (29.8 MB)` line, a `site: site (22.5 MB)` line and exit code 0. The
tool checks the twelve answer images, the web banners, the start card, the play
assets, the single file for external references and the service worker precache
lists. The exit code is 1 with the message of the failing check on stderr.

`gkt build` (Rust) writes the same two outputs with the same flags (`--download`,
`--site`), console messages, exit codes and files; `--root <dir>` points it at
another repository root, for example a temporary copy. `tools/build-quiz.py`
stays the reference:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- build
```

## Tracked tests

```powershell
python -m pytest -q "03. Testing"
```

The suite in `03. Testing/` checks the checkers. Every positive test runs the tool
on the repository; every negative test breaks exactly one thing in a temporary copy
and expects a non-zero exit code. Nothing outside the temporary directory and
`tools/.demo/` is touched.

| File | Covers |
| :--- | :--- |
| `test_card_data.py` | `verify_cards.py`: swapped rows, changed question, wrong key, missing row, duplicate row, swapped answer images |
| `test_pdfchk.py` | `tools/pdfchk.py`: missing page, blank back, front instead of back, wrong page size |
| `test_content.py` | `tools/check-content.mjs`: missing and unused background text, missing image description, missing banner file |
| `test_security_audit.py` | `tools/security_audit.py`: token, personal home path |
| `test_quiz_official.py` | the official round of the quiz in a browser |

`test_quiz_official.py` opens `play/index.html` from the file system and needs
Playwright with its Chromium build; without them it skips itself, and so it does in
the CI, which installs no browser. It plays one official round and checks that the
choice can be changed until «Weiter» (by click and by key), that nothing is
revealed, that the marking has no colour transition, and that only the last choice
counts for the result.

## Rust workspace

```powershell
cargo fmt --manifest-path rust/Cargo.toml --all -- --check
cargo clippy --manifest-path rust/Cargo.toml --locked --workspace --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml --locked --workspace
cargo build --manifest-path rust/Cargo.toml --locked -p gkt-wasm --target wasm32-unknown-unknown --profile wasm
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt-wasm
cargo build --manifest-path rust/Cargo.toml --locked -p gkt-cards-wasm --target wasm32-unknown-unknown --profile wasm
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt-cards-wasm
```

The toolchain needs the target `wasm32-unknown-unknown`. The tests cover the data set,
the PDF reader, the quiz rules, the card renderer, the native tools and the generators of
`play/wasm.js` and `src/wasm.js`. The quiz tests compare the rendered DOM with the eight
snapshots in `rust/crates/gkt-quiz/tests/fixtures/`, taken from the JavaScript
implementation before the port. The card tests compare their markup with
`rust/crates/gkt-cards/tests/fixtures/markup.json`, taken from the former `src/deck.js`
before the port. The last two commands rewrite `play/wasm.js` and `src/wasm.js`.

`play/wasm.js` and `src/wasm.js` are committed, so they can go stale. `tools/check-wasm.mjs`
and `tools/check-cards-wasm.mjs` compare them with a fresh build: both modules run the same
events or commands against a recording host and must issue the same commands. They compare
behaviour, not bytes, because another Rust version compiles the same sources to other
bytes.

```powershell
cargo build --manifest-path rust/Cargo.toml --locked -p gkt-wasm --target wasm32-unknown-unknown --profile wasm
node tools/check-wasm.mjs
cargo build --manifest-path rust/Cargo.toml --locked -p gkt-cards-wasm --target wasm32-unknown-unknown --profile wasm
node tools/check-cards-wasm.mjs
```

Two native tools repeat checks of the Python and Node tools with the same output:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- verify
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- content
```

`gkt cards`, `gkt align` and `gkt contrast` repeat the three browser checks (see *Layout*
and *Contrasts* above). They speak the DevTools protocol themselves — HTTP for the target
list, a WebSocket for the commands — so they need no Node; the transport is covered by
the tests in `rust/crates/gkt-cli/tests/browser.rs`, which run against a fake browser.
`rust/crates/gkt-cli/tests/gate.rs` covers `gkt gate` with throwaway fixtures: the clean
and failing runs, the reports, waivers, SBOM generation and validation, the workflow and
StopWatch profiles and the Python AST edge cases.

`rust/crates/gkt-cli/tests/docs.rs` covers `gkt docs` with throwaway fixtures. These
cover broken links, anchors, Mermaid equivalents, HTML surfaces and the advisory review.
They also cover the truncated advisory list, the JSON outputs and the real repository.

`rust/crates/gkt-cli/tests/deps.rs` covers `gkt deps` with a throwaway tree and the
fixtures captured from `tools/deps_check.py`: the policy defaults, merge and validation,
`--check-policy`, `--should-open-pr`, all four dependency sources, the version and
cooldown/licence gating, the offline and stubbed evaluations, the Markdown and JSON
reports, registry payload parsing, percent-encoding and `--apply-safe-updates` (including
the no-op case). No test touches the network or needs Python.

`rust/crates/gkt-cli/tests/release.rs` covers `gkt release` on temporary trees: the config
merge, the release rule and tag selection, version and CHANGELOG rewriting, `tag_mismatches`,
`get` and `notes`, and `prepare` and `guard` end to end in a temporary git repository with a
stub `gh` on `PATH`. The regex engine is checked against results captured from Python in
`rust/crates/gkt-cli/tests/fixtures/release/regex.json`.

## Quiz app

`03. Testing/test_quiz_official.py` is the tracked browser test of the quiz (see
above). The complete browser suite (start screen, widths, all 350 cards in
sequence, double tap, keys, dialogs, official rounds, service worker cache, offline,
slow and failing answer images, card page) needs Playwright and stays local in
`tools/.demo/e2e.py`; it serves `site/`, so run `python tools/build-quiz.py` first.
`play/pages.js` can be regenerated with `tools/build-pages.py` from the original PDF
(prerequisite: `tools/.demo/source.json` from `extract_source.py`).

The installability of the site folder (manifest, service worker, icons, offline reload) is
checked with a CDP script against a local server; it lives in `tools/.demo/` and is not
part of the repository. The CI checks the syntax of `play/sw.js` with `node --check`.

## Clean-checkout validation

A fresh clone outside the repository proves that the toolchain, the generated
artefacts and the checks work without local state
(`git clone --local --branch codex/rust-wasm-migration <repo> <tmp>\clean`).
The prerequisites are the Rust toolchain with the target
`wasm32-unknown-unknown`, Node, Python 3 with PyMuPDF and a Chrome with remote
debugging on port 9222 and its own `--user-data-dir`. All commands run inside
the checkout; reports go outside it (for example to the parent temporary
folder). `cargo test` compares the extracted cards with `tools/.demo/source.json`
from `extract_source.py` (see *Card data*), which is not tracked: without that
file the comparison test skips itself locally and fails in the CI, where the
step before `cargo test` writes it.

```powershell
rustup target add wasm32-unknown-unknown
cargo fmt --manifest-path rust/Cargo.toml --all -- --check
cargo clippy --manifest-path rust/Cargo.toml --locked --workspace --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml --locked --workspace
cargo build --manifest-path rust/Cargo.toml --locked -p gkt-wasm --target wasm32-unknown-unknown --profile wasm
node tools/check-wasm.mjs
cargo build --manifest-path rust/Cargo.toml --locked -p gkt-cards-wasm --target wasm32-unknown-unknown --profile wasm
node tools/check-cards-wasm.mjs
cargo build --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt
rust\target\debug\gkt.exe verify
rust\target\debug\gkt.exe content
rust\target\debug\gkt.exe audit
rust\target\debug\gkt.exe gate --profile webapp --offline --fail-on high
rust\target\debug\gkt.exe docs
rust\target\debug\gkt.exe pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf ..\gkt-pdf-report.txt
rust\target\debug\gkt.exe build
git status --porcelain
python tools/security_audit.py
python tools/check_documentation.py
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf ..\py-pdf-report.txt
python tools/build-quiz.py
git status --porcelain
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out ..\source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source ..\source.json --deck src/data --expect 350 --images src/assets/source --image-hashes "04. Documentation/source-images.sha256"
node tools/check-content.mjs
```

The three browser checks run twice, as the Rust twins and as the Node originals,
against the card page of the checkout while Chrome is running:

```powershell
chrome --headless=new --remote-debugging-port=9222 --disable-gpu --user-data-dir=<tmp>\chrome-profile about:blank
$Page = "file:///" + ((Resolve-Path .\src\index.html).Path -replace '\\', '/')
rust\target\debug\gkt.exe cards $Page
rust\target\debug\gkt.exe align $Page ..\rust-align.json
rust\target\debug\gkt.exe contrast $Page measure
node tools/check-cards.mjs $Page
node tools/check-align.mjs $Page ..\node-align.json
node tools/contrast-check.mjs $Page measure
```

Expected: every command exits with 0, `gkt verify` and `verify_cards.py` print
`matched: 350/350` and `Deviations: 0  Notes: 0`, both `git status --porcelain`
runs print nothing (the builds rebuild tracked files identically and `site/` is
ignored), `check-wasm.mjs` and `check-cards-wasm.mjs` print `ok`, `gkt align`
and `check-align.mjs` report `"bad": []`, and both contrast runs end with
`Variants with corrections: 0 of 59`.

## What the CI checks

`.github/actions/validate` runs the same checks in the CI, in the Pages build and
in the release:

- Card data against the original, position by position, with the 12 answer
  images (Python 3.14, PyMuPDF) and its Rust twin `gkt verify`
- credentials and personal paths with `tools/security_audit.py`
- Syntax of `src/host.js`, `src/wasm.js`, `src/explain.js`, `src/banners.js`,
  `src/data/*.js`, `tools/*.mjs`, `play/*.js` and `rust/crates/gkt-cli/js/*.js` with
  `node --check`
- Background texts and banners with `tools/check-content.mjs` and its Rust twin
  `gkt content`
- the Rust workspace with `cargo fmt --check`, `cargo clippy -D warnings` and
  `cargo test`, and that `play/wasm.js` and `src/wasm.js` behave like the compiled
  modules (`tools/check-wasm.mjs`, `tools/check-cards-wasm.mjs`)
- the print PDF with `tools/pdfchk.py` and its Rust twin `gkt pdf`
- the documentation with `tools/check_documentation.py` and its Rust twin `gkt docs`
- the dependency health and licence policy with `tools/deps_check.py` and its Rust twin `gkt deps` (online lookups through `curl`)
- the release rule and the version guard with `tools/auto_release.py` and its Rust twin `gkt release`
- the web versions with the Rust twin `gkt build`; the committed single file
  must stay unchanged
- the tracked tests with `python -m pytest -q "03. Testing"`; the browser test
  skips itself

The CI adds the check that a pull request does not change the version.
