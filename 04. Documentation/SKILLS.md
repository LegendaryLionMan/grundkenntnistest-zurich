# Project skills

Two skills live in `.github/skills/` and in `.agents/skills/`, as identical copies, and are intended only for this project.

## verify-quiz-cards

Checks the card data word for word against
`source/grundkenntnistest-fragen.pdf`. The skill describes which information
is needed, how the two scripts work together and how to read the messages.

| Script | Purpose |
| :--- | :--- |
| `scripts/extract_source.py` | reads the original PDF and writes `tools/.demo/source.json` |
| `scripts/verify_cards.py` | compares that file with `src/data/` |

Call and expected output are in [TESTING.md](../03.%20Testing/TESTING.md).

## generate-card-banners

Describes how the banner per card comes about: derive prompts from the
questions, generate banners individually or as sheets with nine banners each,
cut them up and rewrite `src/banners.js` from the existing files. Cards
without a file fall back to the chapter banner, an aborted run can simply be
restarted.
