# Known defects

No open defects. Finished items are in the [CHANGELOG](../CHANGELOG.md).

## Fixed (v1.1.1)

- **The background texts of the backs were often wrong:** The assignment was
  done via a substring search; 178 of 350 cards got a text that was factually
  not a good fit, 29 got none. Fixed: `src/explain.js` now assigns the texts
  per card number, checked by hand.
- **Picture questions without images:** Cards 55, 110 and 289 now show the
  images from the original (`src/assets/source/`) as answer options.

## Not a defect

The 15 notes of the checker (`verify_cards.py`) about cards 55, 110 and 289
are expected: in the original there are only images at these places, the cards
add their own descriptive text and the original images.
