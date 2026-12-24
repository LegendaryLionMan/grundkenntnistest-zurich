# Technical notes

How the application is built and how it is printed. The entry point is in the
[README](../README.md), the operation in the [USER_MANUAL](USER_MANUAL.md).

## Starting

Open `src/index.html` by double-click. Chrome or Edge recommended. The page
loads 350 cards and renders them as a sheet.

| Parameter | Effect |
| :--- | :--- |
| `?n=20` | only the first 20 cards |
| `?v=58` | choose design direction (default: 58) |
| `?v=0` | base design without a direction |

## Data format

Each card is one line in `src/data/*.js`, fields separated by `|`:

```text
Section|Level|Question|a|b|c|d|IndexOfCorrectAnswer[|img]
```

The order of the lines is the order of the cards. `00-core.js` creates
`window.DECK`, the other files fill it.

| File | Cards |
| :--- | :--- |
| `01-demokratie-bund.js` | 99 |
| `02-demokratie-kanton.js` | 28 |
| `04-sozialstaat-bund-a.js` | 26 |
| `05-sozialstaat-bund-b.js` | 55 |
| `08-geschichte-bund-b-kanton.js` | 48 |
| `09-geografie-bund.js` | 48 |
| `11-kultur-bund.js` | 46 |
| **Total** | **350** |

## Print geometry

| | |
| :--- | :--- |
| Trim size | 63.5 x 88.9 mm |
| Bleed | 3 mm all round |
| Page format | 69.5 x 94.9 mm |
| Corner radius | 3 mm |
| Pages per card | 2 (front and back) |
| Pages total | 702 |

Set in `src/style.css` via `@page{size:69.5mm 94.9mm;margin:0}`. The PDF
export is done with `Page.printToPDF` and `preferCSSPageSize: true` by
`tools/print-pdf.mjs`.

## Renderer

`src/index.html` loads `src/wasm.js` (the compiled card renderer as base64) and
`src/host.js` (the browser bridge). The renderer in `rust/crates/gkt-cards` parses the
deck, the background texts, the banners and the picture descriptions, builds the card
markup and decides filters, numbering, print state and the autofit. The host stores the
nodes built from templates, applies the commands of the renderer, measures the glyphs of
a text box and sets `--fit`. The card page still needs no server and no build step.

## Autofit

The autofit in `rust/crates/gkt-cards` shrinks text until every card face fits into the
text area. Every `.card` node holds one face (front or back) and gets its own factor
`--fit`. Header and footer do not scale (`.hd, .ft{--fit:1}`), so they stay at the same
height on every card.

The instruction card with the number 00 does not need the autofit: its text is
set so that it fits into the text area at factor 1. The two mini cards lie on
the graphic band at the lower card edge.

The whole set is built once when the page loads. A filter change only re-hangs the
finished cards and numbers them again; the factor `--fit` stays on the boxes, so a
change does not calculate an autofit. After the fonts have loaded, the autofit runs once
over all cards, so that the line heights are measured with the correct fonts.

## Design directions

- The default is 58 (Mosaic), set as `data-v` in `src/index.html`.
- `?v=1..58` chooses another direction, `?v=0` removes the attribute and
  shows the base design.
- New directions are always created as a `body[data-v="N"]` block in
  `src/variants.css` and entered in `tools/variants.mjs` under `NAMES`. Do not
  change anything in `style.css` that affects only one direction.
- Direction 58 uses one banner per card from `src/assets/banners/`; the
  assignment is in `src/banners.js`.
- Directions 51-58 use their own sets of graphics from
  `src/assets/explore/`; the assignment is in `art_set_name` in
  `rust/crates/gkt-cards/src/markup.rs`.

## Tools

All `tools/*.mjs` drive a Chrome with remote debugging on port 9222
(`CDP_PORT` overrides):

```powershell
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
```

The list of tools is in [MODULES.md](../02.%20Implementation/MODULES.md), the
test procedures in [TESTING.md](../03.%20Testing/TESTING.md).
