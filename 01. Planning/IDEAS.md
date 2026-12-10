# Open ideas

Projects that have not been implemented yet. Finished items belong in the
[CHANGELOG](../CHANGELOG.md), the current state in
[project-status.json](../project-status.json).

## Re-assigning the background texts of the backs

`src/explain.js` assigns the background texts via a substring search and often
misses the mark: 178 of 350 cards get a text that is factually not a good fit,
29 cards get none at all. The assignment has to happen per card number
instead of by keywords. This is a content task, not a layout correction, and
it needs a new print PDF afterwards.

## Imposition on A4 sheets

The print PDF contains one card per page in the format 69.5 x 94.9 mm. For
printing on A4 an imposition sheet is missing that places several cards per
sheet.
