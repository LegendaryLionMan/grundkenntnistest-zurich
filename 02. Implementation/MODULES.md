# Module

Wo im Repository was liegt und welche Datei welche Aufgabe hat.

## src/ - die Anwendung

| Datei | Rolle |
| :--- | :--- |
| `index.html` | Einstieg, Bedienleiste, Script-Einbindung, setzt `data-v` |
| `deck.js` | Parser, Renderer, Filter, Autofit, Drucklogik, Anleitungskarte |
| `explain.js` | Hintergrundtexte fuer die Rueckseiten, Zuordnung pro Kartennummer |
| `style.css` | Grunddesign, Druckgeometrie, Schnittmarken |
| `variants.css` | 58 Designrichtungen, gekapselt ueber `body[data-v="N"]` |
| `fonts.css` | `@font-face`, erzeugt von `tools/fetch_fonts.py` |
| `banners.js` | Zuordnung Karte -> Banner, erzeugt von `tools/build-banner-map.mjs` |
| `data/*.js` | 350 Fragen, eine Zeile pro Karte, `|` getrennt |
| `assets/banners/` | 350 Banner, eines pro Karte, fuer Richtung 58 |
| `assets/explore/` | 48 Grafikbaender, je sechs fuer die Richtungen 51-58 |
| `assets/band/` | 6 Bildbaender fuer das Grunddesign |
| `assets/art/` | 6 Platten, derzeit nicht referenziert |
| `assets/fonts/` | 29 Schriftdateien, 16 Familien |

## play/ - Quiz-App

| Datei | Rolle |
| :--- | :--- |
| `index.html` | Einstieg, drei Bildschirme (Auswahl, Karte, Resultat) |
| `game.js` | Rundenlogik, Wende-Animation, Tastatur, Auswertung |
| `game.css` | Gestaltung der Quiz-Karte im Stil der Druckkarte |
| `pages.js` | Seitenzahl jeder Frage im Original-PDF, erzeugt von `tools/build-pages.py` |

Die Quiz-App laedt `src/data/*.js`, `src/explain.js` und `src/banners.js` direkt.

## tools/ - Werkzeuge

| Datei | Zweck |
| :--- | :--- |
| `print-pdf.mjs` | Druck-PDF aus der Seite erzeugen (Chrome, CDP) |
| `pdf-small.py` | verkleinerte Kopie der Druck-PDF fuer das Repository |
| `pdfchk.py` | Seitenzahl, Format und Kartennummern einer PDF pruefen |
| `check-cards.mjs` | Ueberlauf der Kartenflaechen und inneren Kaesten pruefen (`N=350` fuer den ganzen Satz) |
| `check-content.mjs` | Hintergrundtexte und Banner-Dateien ohne Browser pruefen |
| `build-pages.py` | `play/pages.js` aus dem Original-Fragenkatalog erzeugen |
| `check-align.mjs` | Hoehe von Kopf- und Fusszeile auf beiden Seiten pruefen (`VL`, `N`) |
| `contrast-check.mjs` | Textkontraste aller Textelemente einer Richtung an den gerenderten Pixeln messen, unsichtbare Zeichen melden, Korrekturregeln erzeugen |
| `probe.mjs` | Diagnose des Autofit |
| `shot.mjs` | Seite laden, PNG- und PDF-Export |
| `variants.mjs` | dieselbe Karte in allen Designrichtungen rendern |
| `sheet.py` | Vergleichsboegen aus Varianten-PNGs (Pillow) |
| `dumptext.py` | Text einzelner PDF-Seiten ausgeben |
| `fetch_fonts.py` | Schriften nach `src/assets/fonts/` laden |
| `build-banner-prompts.mjs` | Prompts fuer die Banner aus den Fragen ableiten |
| `generate-banners.mjs` | Banner einzeln erzeugen und laden |
| `generate-banner-sheets.mjs` | Blaetter mit je neun Bannern erzeugen |
| `slice-sheet.py` | Blaetter in einzelne Banner zuschneiden |
| `build-banner-map.mjs` | `src/banners.js` aus den vorhandenen Bannern erzeugen |

## print/ - Druckergebnisse

| Datei | Inhalt |
| :--- | :--- |
| `Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` | aktuelle PDF, verkleinert fuer das Repository |
| `Grundkenntnistest-Zuerich-Karten-V58.pdf` | aktuelle PDF in voller Aufloesung, nicht im Repository |
| `Grundkenntnistest-Zuerich-Karten-V28.pdf` | veraltet, Design 28 ohne Kartenbanner |
| `archive/` | aelterer Build mit 696 Seiten |

## _OLD/ - Stand vor der Revision vom 10.12.2026

Kopien der 25 Dateien, die die Revision geaendert hat, im Stand des Commits
`efa6a58` (gleiche Pfade wie im Repository), dazu die vorherige verkleinerte
Druck-PDF. Nur als Referenz; keine Seite, kein Werkzeug und keine Pruefung
verwendet den Ordner. Beschreibung in `_OLD/INFO.md`.

## source/ - amtliche Originaldokumente

| Datei | Inhalt |
| :--- | :--- |
| `grundkenntnistest-fragen.pdf` | Quelle aller 350 Karten |
| `lernbroschuere.pdf` | Grundlage der Hintergrundtexte |

## .github/skills/ - Projekt-Skills

| Skill | Zweck |
| :--- | :--- |
| `verify-quiz-cards` | Kartendaten Wort fuer Wort gegen das Original pruefen |
| `generate-card-banners` | Banner fuer die Karten erzeugen und zuordnen |
