# Pruefen

Jede Aenderung wird geprueft, bevor sie ins Repository geht. Die CI fuehrt die
Datenpruefung und einen Syntaxcheck aus; die Layoutpruefungen brauchen einen
Browser und laufen deshalb lokal.

## Kartendaten

```powershell
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source source.json --deck src/data
```

Erwartet: `zugeordnet: 350/350` und `Abweichungen: 0`. Der Pruefer beendet
sich mit Exit-Code 1, sobald er eine Abweichung findet. Die 15 Hinweise zu den
drei Bildfragen (Karten 55, 110, 289) sind erwartet und kein Fehler.

Ein gruener Lauf allein genuegt nicht: die Zahl der zugeordneten Datensaetze
muss der Zahl im Original entsprechen. Zum Test eine Karte absichtlich falsch
einfraerben und pruefen, ob der Pruefer es meldet.

## Layout

Alle `tools/*.mjs` brauchen einen Chrome mit Remote-Debugging auf Port 9222
(`CDP_PORT` ueberschreibt):

```powershell
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
node tools/check-cards.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html
node tools/check-align.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html
```

- `check-cards.mjs` meldet Kartenflaechen, deren Inhalt ueber den Satzspiegel
  hinauslaeuft.
- `check-align.mjs` vergleicht die Hoehe von Kopf- und Fusszeile auf Vorder-
  und Rueckseite; erwartet wird `"bad": []`.

## Druck-PDF

```powershell
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Erwartet: 702 Seiten, 69,5 x 94,9 mm, Kartennummern 0 bis 350 ohne Luecken.
Die Nummern 1 bis 350 erscheinen zweimal, einmal auf der Vorder- und einmal auf
der Rueckseite.

## Verkleinerte PDF

```powershell
python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Bilder ueber 400 dpi werden auf 200 dpi heruntergerechnet, Text und Geometrie
bleiben unveraendert. Gedruckt wird immer die grosse PDF.

## Was die CI prueft

- Kartendaten gegen das Original (Python 3.12, PyMuPDF)
- Syntax von `src/deck.js`, `src/explain.js`, `src/banners.js`,
  `src/data/*.js` und `tools/*.mjs` mit `node --check`
