# Requirements

What the card game must deliver and what is not negotiable in the process. The
short version is in [AGENTS.md](../AGENTS.md), the origin of the content in
[SOURCES.md](../04.%20Documentation/SOURCES.md).

## Content

- All 350 questions of the cantonal basic knowledge test in the naturalisation
  procedure of the Canton of Zurich, in the order of the original.
- Per card: question, four answer options, correct answer, section and level.
- The wording is taken over verbatim from `source/grundkenntnistest-fragen.pdf`.
  In case of a deviation, the card is wrong, not the original.
- Three picture questions (cards 55, 110, 289) show only images in the
  original; the cards add their own descriptive text.

## Form

- Pure HTML/CSS/JS, no build step, no dependencies, no framework.
- `src/index.html` can be opened by double-click.
- Front: question with four options. Back: correct answer and a short
  background text.
- An instruction card with the number 00 explains the flow of the game.

## Print

| | |
| :--- | :--- |
| Trim size | 63.5 x 88.9 mm |
| Bleed | 3 mm all round |
| Page format | 69.5 x 94.9 mm |
| Corner radius | 3 mm |
| Pages per card | 2 (front and back) |
| Pages total | 702 |

- Header and footer must not scale with the autofit. `.hd` and `.ft` set
  `--fit:1`, otherwise the lines drift apart on the front and back.
- The finished PDF is in `print/`.

## Design

- The default is direction 58 (Mosaic) with one banner per card.
- 58 design directions, encapsulated via `body[data-v="N"]` in
  `src/variants.css`.
- Direction-specific CSS belongs in `variants.css`, not in `style.css`.

## Rights

The official PDFs in `source/` and the texts taken from them are not covered by
the MIT licence of this repository. Do not modify them, do not rename them and
do not present them as your own material.
