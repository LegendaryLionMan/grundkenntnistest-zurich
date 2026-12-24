# Structure

What sits where in the repository. The numbered folders follow the life cycle
of a project: requirements, planning, implementation, testing, documentation,
go-live. The code still lives in `src/` and `tools/`.

## Root

| Path | Content |
| :--- | :--- |
| `src/` | the application, without build step |
| `play/` | the quiz app on the same data: German interface, session in memory only |
| `rust/` | Rust workspace (standard library only): quiz and card cores, WebAssembly bindings, PDF reader, native tools |
| `tools/` | render, measurement and check tools |
| `print/` | print PDFs |
| `source/` | official original documents, unchanged |
| `qa_screenshots/` | design history: proofs and comparison sheets |
| `.github/` | templates, CI and project skills |
| `AGENTS.md` | binding guidelines for AI agents |
| `CLAUDE.md`, `GEMINI.md` | references to `AGENTS.md`, no rules of their own |
| `README.md` | entry point, in English |
| `web/` | web images for the web versions of the quiz: banner set (800 px) and start card (1200 px) |
| `download/` | the quiz as one self-contained file |
| `CHANGELOG.md` | changes according to Keep a Changelog |
| `project-status.json` | current state and open items |
| `LICENSE` | MIT |

## Numbered folders

| Folder | Content |
| :--- | :--- |
| `00. Requirements/` | what the project must deliver |
| `01. Planning/` | open ideas |
| `02. Implementation/` | module map |
| `03. Testing/` | test procedures and known defects |
| `04. Documentation/` | technical notes, manual, sources, structure, writing/visual/glossary guides, skills, README banner |
| `05. Go-Live/` | procedure for a release |

## Rules

1. **One source per topic.** Guidelines live only in `AGENTS.md`; the
   reference files for other tools contain no rules of their own.
2. **Do not check in generated files.** Check reports (`align.json`,
   `source.json`), runtime files (`tools/.demo/`, `tools/.sheets/`), the
   `site/` folder and the large print PDF stay outside the repository. The
   web banner set (`web/banners/`), the single-file quiz (`download/`) and the
   compiled modules (`play/wasm.js`, written by `gkt-wasm`, and `src/wasm.js`,
   written by `gkt-cards-wasm`) are generated too, but committed on purpose:
   both web versions must use the same images, the single file has to be
   downloadable from the repository, and `play/index.html` and `src/index.html`
   have to open without a build step. The README banner
   (`04. Documentation/header-banner.png`, written by `tools/render-banner.mjs`) is generated as
   well and committed on purpose, so that the README shows it on GitHub. Reports and temporary files
   (`align.json`, `source.json`, `contrast-fix.css`, `pdfchk.txt`, drafts, test scripts, browser
   profiles) go to `tools/.demo/`, never into the root.
3. **Do not touch the official documents.** `source/` stays unchanged.
4. **The documentation is in English.** Only the card data, the quiz
   interface and the print PDF are German, because they follow the official
   test.
5. **New documents in the matching numbered folder**, not in the root.
