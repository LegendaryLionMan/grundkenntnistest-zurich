# Canonical Glossary — WebApp Boilerplate

Use these canonical terms consistently across `README.md`, `04. Documentation/`, HTML UI labels, and skill files (`TPL-007`). Derived apps may define domain-specific terms in `04. Documentation/GLOSSARY-LOCAL.md` (marked `project_owned` in `tools/boilerplate-manifest.json`).

| Canonical Term | Meaning | Avoid Mixing With |
| :--- | :--- | :--- |
| **Standalone offline bundle** | Single self-contained HTML file compiled by `cli build` into `dist/` with inlined CSS/JS/images and stripped `PWA-BEGIN`/`PWA-END` blocks. | "Deployed PWA", "web app" |
| **Deployed PWA** | The `site/` folder hosted over HTTPS (or served locally via `cli serve`) with `manifest.webmanifest`, `sw.js`, and icons active. | "Offline HTML file", "bundle" |
| **Loopback server (`127.0.0.1`)** | Local preview HTTP server started by `cli serve`, bound strictly to `127.0.0.1`. | "Public server", "`0.0.0.0`" |
| **Dry run (`--dry-run`)** | Preview mode that prints planned actions or exact `mmx` arguments without writing files or calling remote APIs. | "Run", "test execute" |
| **Optional MiniMax (`mmx`)** | Multimodal CLI integration kept strictly opt-in (`cli doctor` exits `0` without it unless `--require-mmx` is passed). | "Required AI engine" |
| **Observed vs. pending** | Mark browser, device, or API behavior **observed** only after running and reading output in the current session; mark everything else **pending**. | "Verified" (for unexecuted steps) |
| **Managed / Merge / Project-owned** | Boilerplate upgrade tiers in `tools/boilerplate-manifest.json`: auto-merged tools/docs (`managed`), 3-way reviewed workflows (`merge`), and untouched app files (`project_owned`). | Informal "core/user files" |
