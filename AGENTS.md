# AGENTS.md - Leitlinien fuer KI-Agenten

Kurzreferenz fuer Agenten, die an diesem Repository arbeiten. Der vollstaendige
Ueberblick steht in [README.md](README.md).

## Was dieses Projekt ist

Ein druckfertiges Kartenspiel mit allen 350 Fragen des kantonalen Grundkenntnistests
im Einbuergerungsverfahren des Kantons Zuerich. Reines HTML/CSS/JS ohne Build-Schritt,
ohne Abhaengigkeiten, ohne Framework.

## Unverhandelbare Regeln

1. **Die Kartendaten sind woertlich.** `src/data/*.js` muss Frage, alle vier
   Antwortoptionen, die richtige Antwort, Abschnitt und Ebene exakt so enthalten wie
   `source/grundkenntnistest-fragen.pdf`. Bei einer Abweichung ist **die Karte
   falsch, nicht das Original** - korrigiere die Karte.
2. **Niemals Massenersetzung in den Daten.** Ein globales Suchen-und-Ersetzen trifft
   dieselbe Wortfolge in Frage und Antwortoption, wo das Original bewusst
   unterschiedlich schreibt (typischer Fall: `der Arbeitgeber` vs. `den Arbeitgeber`).
   Aendere jedes Feld einzeln.
3. **Nach jeder Datenänderung pruefen.** Beide Befehle ausfuehren, bis
   `Abweichungen: 0` erscheint:
   ```powershell
   python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out source.json
   python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source source.json --deck src/data
   ```
   Ein gruener Lauf allein genuegt nicht: pruefe, dass `matched == Datensatzanzahl`
   ist, und faerbe zum Test eine Karte absichtlich falsch ein, um zu sehen, dass der
   Pruefer es meldet.
4. **Die Druckgeometrie bleibt.** Nettoformat 63,5 x 88,9 mm, Beschnitt 3 mm,
   Seitenformat 69,5 x 94,9 mm, Eckenradius 3 mm. Wer das aendert, aendert auch die
   fertige PDF in `print/`.
5. **Kopf- und Fusszeile duerfen nicht mit dem Autofit skalieren.** `.hd` und
   `.ft` setzen `--fit:1`. Sonst wandern die Zeilen auf Vorder- und Rueckseite
   auseinander. `tools/check-align.mjs` prueft das.
6. **Keine Abhaengigkeiten einfuehren.** Kein npm-Paket, kein Bundler, kein
   Framework. Die Seite muss `index.html` bleiben, die man per Doppelklick oeffnet.

## Aufbau, den man kennen muss

| Datei | Rolle |
| :--- | :--- |
| `src/data/*.js` | die 350 Fragen, eine Zeile pro Karte, `|` getrennt |
| `src/deck.js` | Parser, Renderer, Filter, Autofit, Drucklogik |
| `src/explain.js` | Hintergrundtexte, Zuordnung ueber Stichworte |
| `src/style.css` | Grunddesign und Druckgeometrie |
| `src/variants.css` | 58 Designrichtungen, gekapselt ueber `body[data-v="N"]` |
| `src/fonts.css` | `@font-face`, **generiert** von `tools/fetch_fonts.py` |

## Designrichtungen

- Standard ist **28 (Velo)**, gesetzt als `data-v` in `index.html`.
- `?v=1..50` waehlt eine andere Richtung, `?v=0` entfernt das Attribut und zeigt
  das Grunddesign.
- Neue Richtungen immer als `body[data-v="N"]`-Block in `variants.css` anlegen und
  in `tools/variants.mjs` unter `NAMES` eintragen. Nichts an `style.css`
  aendern, das nur eine Richtung betrifft.
- Richtung 28 blendet den Bildband aus (`.art{display:none}`) und nutzt Poppins.
- Richtung 58 ist der Standard: ein Banner pro Karte aus `src/assets/banners/`, Zuordnung
  in `src/banners.js` (erzeugt von `tools/build-banner-map.mjs`), Prompts in
  `tools/banner-prompts.json`. Neue Banner immer ueber `tools/generate-banners.mjs` erzeugen.
- Die Richtungen 51-58 benutzen eigene Grafiksaetze aus `assets/explore/`. Die
  Zuordnung steht in `VARIANT_ART` in `deck.js`; ein neuer Satz braucht sechs Bilder
  (Kapitel 1-5 plus `x` fuer Querschnitt und Anleitungskarte).

## Bekannte Fehlerquelle

`explain.js` ordnet Hintergrundtexte ueber eine **Teilstring-Suche** zu und trifft
oft daneben: 178 von 350 Karten erhalten einen unpassenden Text, 29 keinen. Wer die
Rueckseiten verbessern will, muss die Zuordnung grundsätzlich neu aufbauen (z. B.
Zuordnung pro Kartennummer statt ueber Stichworte) und danach die PDF neu erzeugen.
Das ist eine inhaltliche Aufgabe, keine Layoutkorrektur.

## Werkzeuge

Alle `tools/*.mjs` brauchen einen **Chrome mit Remote-Debugging auf Port 9222**
(`CDP_PORT` ueberschreibt). `tools/*.py` brauchen Python 3 mit `pymupdf`,
`sheet.py` zusaetzlich Pillow.

Nach dem Erzeugen einer neuen Druck-PDF immer `tools/pdfchk.py` laufen lassen
(Seitenzahl 702, Format 69,5 x 94,9 mm, Kartennummern 1-350 ohne Luecken).

## Nicht einchecken

- `align.json` (generierter Pruefbericht)
- Laufzeitdateien unter `.minimax/` (lokale Agenten-Laufzeit); die Projekt-Skills liegen in `.github/skills/`
- `__pycache__/`, `node_modules/`, Editor- und Betriebssystemdateien

## Rechte

Die amtlichen PDFs in `source/` und die daraus uebernommenen Texte stehen **nicht**
unter der MIT-Lizenz dieses Repos. Sie nicht veraendern, nicht umbenennen und nicht
als eigenes Material ausgeben. Details in [docs/sources.md](docs/sources.md).
