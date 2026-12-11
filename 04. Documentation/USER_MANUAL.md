# User manual

How the card game is used and printed.

## Viewing the cards

Open `src/index.html` with a double click. The page shows all 350 cards as a sheet. The
bar at the top filters by section and level; the numbers are reassigned when filtering.

| Parameter | Effect |
| :--- | :--- |
| `?n=20` | only the first 20 cards |
| `?v=58` | choose a design direction (default: 58) |
| `?v=0` | base design without a direction |

## Playing

The instruction card with the number 00 explains the procedure: shuffle the cards, read
the question aloud, turn the card and check; a correct answer scores one point.

- **Single:** a wrong card goes back into the pile.
- **Team:** two teams, the points are added up.

Every card shows the card number at the top left and the section (e.g. 1.1) with the
level (BUND, KANTON or GEMEINDE) at the top right.

## Quiz

The quiz asks the same 350 questions as multiple choice: choose chapters and number of
questions, answer, turn the card, continue. The round lives in memory only; there is no
account and nothing is stored.

| Key | Effect |
| :--- | :--- |
| `1`-`4` | choose an answer |
| `Enter` | continue to the next card |
| tap the card | after answering, flip between question and answer |

There are three ways to use it:

| Version | How |
| :--- | :--- |
| In the repository | open `play/index.html` with a double click |
| Offline, one file | download `download/Grundkenntnistest-Zuerich-Quiz.html` (29 MB) and open it with a double click; it needs no network |
| Online | <https://legendarylionman.github.io/grundkenntnistest-zurich/> |

The online version and the single file show the same quiz with the same banners at
800 px. Neither contains a PDF.

The ⓘ icon at the top right of the start screen opens a panel with the disclaimer, the
print PDF, the official source documents, the GitHub repository and profile, the
single-file version, the keyboard shortcuts and the licence note. It closes with the ✕,
with the Escape key or by tapping outside the panel.

## Printing

The finished PDF is in `print/`:

| File | Purpose |
| :--- | :--- |
| `Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` | printing and browsing, 20 MB, in the repository |
| `Grundkenntnistest-Zuerich-Karten-V58.pdf` | printing in full resolution, 234 MB, local only |

The large PDF is neither in the repository nor in the releases. It is regenerated with
`tools/print-pdf.mjs`; the procedure is in [RELEASE.md](../05.%20Go-Live/RELEASE.md).

## Structure of the PDF

| Pages | Content |
| :--- | :--- |
| 1 | instruction card, front |
| 2-351 | fronts of cards 1-350 |
| 352-701 | backs of cards 1-350, same order |
| 702 | instruction card, back |

The format is 69.5 x 94.9 mm with 3 mm bleed, one card per page. For duplex printing the
fronts and backs have to be merged; an imposition sheet on A4 is still missing.
