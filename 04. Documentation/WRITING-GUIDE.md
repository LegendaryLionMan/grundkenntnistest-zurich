# Technical Writing Guide

Use this guide whenever you write or update user manuals, READMEs, release guides, or skill instructions (`TPL-007`).

---

## 1. Core Writing Rules

- **Lead with the condition.** Put "If …" or "When …" before the action so readers know whether a step applies.
- **Put warnings before the action.** Place a `> [!WARNING]` callout directly above commands that spend API quota, overwrite user files, or alter remote GitHub settings.
- **One action per numbered step.** Split compound steps instead of chaining three unrelated commands into one sentence.
- **Prefer active voice.** Name who or what performs the action (`cli build` writes `dist/`, rather than `dist/` is written).
- **Use canonical terms.** Follow [`04. Documentation/GLOSSARY.md`](GLOSSARY.md) instead of mixing synonyms across docs and UI labels.
- **Keep facts separate from assumptions.** Mark results as **observed** only after running and reading output in the current session.

---

## 2. Soft Readability Targets (`--advisory`)

`python tools/check_documentation.py --advisory` flags dense prose for review without breaking CI:

| Element | Target | Purpose |
| :--- | :--- | :--- |
| Instruction step | `<= 20` words | Keeps procedural steps scannable while typing commands |
| Descriptive sentence | `<= 25` words | Prevents buried conditions or nested clauses |
| Paragraph length | `<= 6` sentences | Keeps sections broken into digestable blocks |

---

## 3. Separating Command Safety Tiers

Always label commands in manuals and Quick Starts under explicit execution tiers so users never trigger side effects unintentionally:

1. **Read-Only Local Checks** — `cli status`, `cli doctor`, `pytest`, `check_documentation.py`, `security_audit.py`, `install_harness_rules.py --dry-run`.
2. **Local Build & Asset Generators** — `cli build`, `qa_capture.py`, `render_branding.py`, `render_icons.py`.
3. **Local Loopback Preview Server (`127.0.0.1`)** — `cli serve --port 8765` (never `0.0.0.0`).
4. **Live AI Calls, Global Config & Remote Admin** — `mmx` without `--dry-run`, `install_harness_rules.py` without `--dry-run`, GitHub `gh` mutations.

---

## 4. Warnings Before Side-Effecting Actions

- **Live MiniMax calls (`mmx`)**: Run `--dry-run` first; live requests spend API credits and write media outputs.
- **Global harness sync (`install_harness_rules.py`)**: Run `--dry-run` first to review exact targets before writing outside the repository.
- **Repository bootstrap (`tools/bootstrap.py`)**: Runs once per copy; run `--dry-run` first to validate the package slug and preview rewrites.
