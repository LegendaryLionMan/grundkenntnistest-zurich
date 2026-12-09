# Mitwirken

Dieses Repository ist ein druckfertiges Kartenspiel mit den 350 Fragen des
kantonalen Grundkenntnistests des Kantons Zuerich. Es hat keinen Build-Schritt
und keine Abhaengigkeiten; `src/index.html` laesst sich per Doppelklick oeffnen.

Die verbindlichen Regeln stehen in [AGENTS.md](../AGENTS.md). Die wichtigsten:

1. **Kartendaten sind woertlich.** Frage, Antwortoptionen, richtige Antwort,
   Abschnitt und Ebene muessen exakt dem Original-PDF entsprechen. Bei einer
   Abweichung ist die Karte falsch, nicht das Original.
2. **Keine Massenersetzung in den Daten.** Ein globales Suchen-und-Ersetzen
   trifft dieselbe Wortfolge in Frage und Antwortoption, wo das Original
   bewusst unterschiedlich schreibt.
3. **Druckgeometrie bleibt.** 63,5 x 88,9 mm netto, 3 mm Beschnitt,
   69,5 x 94,9 mm Seitenformat, 3 mm Eckenradius.
4. **Kopf- und Fusszeile skalieren nicht mit dem Autofit** (`.hd` und `.ft`
   setzen `--fit:1`).
5. **Keine Abhaengigkeiten.** Kein npm-Paket, kein Bundler, kein Framework.

## Vor dem Commit pruefen

```powershell
# Kartendaten gegen das Original
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source source.json --deck src/data

# Layout (Chrome mit Remote-Debugging auf Port 9222)
node tools/check-cards.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html
node tools/check-align.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html

# Nach jeder neuen Druck-PDF
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Die CI fuehrt die Datenpruefung und einen Syntaxcheck der Skripte bei jedem
Push und Pull Request aus. Die Layoutpruefungen brauchen einen Browser und
laufen deshalb nur lokal.

## Was nicht ins Repository gehoert

- `align.json` und `source.json` (generierte Pruefberichte)
- die grosse Druck-PDF `print/Grundkenntnistest-Zuerich-Karten-V58.pdf`
  (233 MB; GitHub nimmt keine Dateien ueber 100 MB). Im Repository liegt
  `...-V58-klein.pdf`, erzeugt von `tools/pdf-small.py`.
- `tools/.demo/`, `tools/.sheets/` und andere Laufzeitdateien
- `__pycache__/`, `node_modules/`, Editor- und Betriebssystemdateien

## Sprache

Die Dokumentation ist deutsch, die Oberflaeche der Karten ebenfalls. Code-
Kommentare sind deutsch, Bezeichner in den Skripten englisch.
