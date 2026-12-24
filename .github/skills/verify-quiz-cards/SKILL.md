---
name: verify-quiz-cards
description: |
  Verify that quiz/trivia card data (questions, answer options, correct answers)
  is word-for-word identical to the authoritative source document — usually a PDF.
  Use when editing card data files, after re-transcribing a question set, when a
  user asks to guarantee exact wording, or before printing/finalising a deck.
  Also reports questions that exist in the source but were never added to the deck.
  Does NOT use this for content editing, layout, or PDF-to-text extraction of
  prose documents that are not question sets.
---

# Verify Quiz Cards

Proves that generated card data reproduces its source exactly. Designed for
question sets where one wrong word invalidates the whole deck.

## Inputs to collect

- **Source file** — the authoritative document (PDF). Ask which one if several
  documents are in the workspace.
- **Deck directory** — the folder holding the card data (`.js` / `.json`).
  If unclear, look for the directory the page's renderer loads data from.
- **Output mode** — check only (default) or also write a JSON report.

Do not invent a source. If the source file is missing, ask for it.

## Procedure

The Rust tool `gkt verify` is the native equivalent: it extracts the catalogue from
the PDF itself and compares it with the deck, so steps 1 and 2 can be run as the
single command:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- verify
```

The Python scripts in steps 1 and 2 stay the reference.

1. **Extract the source to canonical JSON.** Run `extract_source.py`. It is
   not a plain text dump — it reverses the PDF's layout so records can be
   compared. If it reports records without an answer, fix the parser before
   trusting the result; a silent parse failure looks like "content mismatch".
   Reason: PDF layout damage (line breaks inside words, option markers split
   across lines, running headers) is the usual cause of phantom errors.

2. **Compare deck against source.** Run `verify_cards.py`. By default it is
   strict: both sides must have the same number of records, every record is
   compared with the record at the same position, and a row that only moved
   is a deviation. `--expect N` fixes the number of records on each side,
   `--images DIR` and `--image-hashes FILE` compare the answer images of
   picture questions with approved crops. `--allow-moves` switches to
   sequence alignment for decks whose order legitimately differs from the
   source. It checks question, all four options, correct-answer letter,
   section and level.

3. **Read the issue kinds — they mean different things:**
   - `text` — a real word-level difference. **Fix the deck to match the
     source**, not the other way round. The source is the ground truth.
   - `format` — same words, different punctuation/spacing/case. Still a
     deviation if the requirement is verbatim.
   - `missing` — question exists in the source but has no card. **Add it.**
   - `extra` — card has no source counterpart. Investigate: usually a
     duplicate; the script folds verified duplicates into a note, but a
     `moved_differs` issue means a duplicate whose options, answer letter or
     section do **not** match — that is a real error.
   - note "in the original there is only an image here, no text" — picture
     question. The four option strings of the card cannot be compared with the
     source; the visible question, the key, section and level are compared
     like on every other card. With `--images` and `--image-hashes` the
     images themselves are verified. Report the notes to the user; do not
     silently accept them.

4. **Fix, then re-run until `Deviations: 0`.** Do not report success while
   any `text` or `missing` issue remains.

5. **Fix with targeted edits, never bulk replace.** A global find-and-replace
   can hit the same phrase in a question *and* in an option where the source
   deliberately differs — German genitive `der Arbeitgeber` vs `den Arbeitgeber`
   is the classic case. Read each reported pair, then edit that one field.

6. **Do not trust a green run on its own.** Confirm `matched == record count`.
   A verifier can go green while failing to check anything, so after a clean
   run inject one deliberate error (change a word, a letter, delete a row) and
   confirm it is reported. A verifier that never fails is worthless.

## Output contract

Report to the user:

- Source record count, deck record count, matched count.
- `Deviations: 0` only when it is actually true.
- A table of every correction applied (card, field, old → new).
- Any picture-question notes, stated as unverifiable rather than "correct".
- The verifier command so they can re-run it themselves.

## Failure handling

- **Verifier reports content differences the user considers improvements**
  (typo fixes in the source): apply the source verbatim as instructed, then
  tell the user which source typos you propagated and offer a decision. Do not
  silently keep a correction.
- **Extract and deck counts disagree**: do not "fix" by deleting cards.
  Find the genuinely missing questions first.
- **A card is missing**: add it in the correct section, not appended at the
  end. Position matters for the deck's organisation.
- **Verifier cannot reach 0**: stop and report the remaining items. A verifier
  that never passes is worse than no verifier — the user needs to know which
  discrepancy is unresolvable rather than trust a green result.

## Windows (win32) platform notes

- Use `py` or `python` (never `python3`). UTF-8 is essential — pass
  `-Encoding UTF8` when reading/writing files in PowerShell, or use the
  Read/Write/Edit tools for file contents.
- In this repository the reports go to `tools/.demo/` (the default of
  `extract_source.py`), never into the root.
- Example:

```powershell
$Skill = ".github\skills\verify-quiz-cards\scripts"
python "$Skill\extract_source.py" "source\grundkenntnistest-fragen.pdf" --out "$env:TEMP\source.json"
python "$Skill\verify_cards.py" --source "$env:TEMP\source.json" --deck "src\data" --expect 350 --images "src\assets\source" --image-hashes "04. Documentation\source-images.sha256"
```

The native example, in one command with the same defaults:

```powershell
cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- verify
```

- German umlauts render as `?`/`�` in the Windows console. This is a console
  encoding artifact, not data corruption. Redirect to a UTF-8 file and read it
  with the Read tool when inspecting output.

## Examples

Input: "Make sure the cards match the PDF exactly."
Output: extract → verify → fix deck to source wording → re-verify until
`Deviations: 0` → report the correction table and any picture questions.

Input: "Add these 20 questions to the deck."
Output: add in section order → verify → the verifier flags whether the new
cards match the source wording and whether any source question is still absent.