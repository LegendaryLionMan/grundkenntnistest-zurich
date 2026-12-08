# src - die Anwendung

Dieser Ordner enthaelt die eigentliche Kartenspiel-Anwendung. Es gibt **keinen
Build-Schritt und keine Abhaengigkeiten**: `index.html` im Browser oeffnen genuegt.

Der Gesamtueberblick, Quellen und Lizenzen stehen im [Projekt-README](../README.md).

## Starten

```text
index.html          # Doppelklick, oder
?n=20               # nur die ersten 20 Karten
?v=28               # Designrichtung waehlen (Standard: 28)
?v=0                # Grunddesign ohne Richtung
```

Chrome oder Edge empfohlen. Die Seite laedt 350 Karten und rendert sie als Bogen.

## Dateien

| Datei | Rolle |
| :--- | :--- |
| `index.html` | Einstieg, Bedienleiste, Script-Einbindung |
| `deck.js` | Parser, Renderer, Filter, Autofit, Drucklogik |
| `explain.js` | Hintergrundtexte fuer die Rueckseiten |
| `style.css` | Grunddesign, Druckgeometrie, Schnittmarken |
| `variants.css` | 50 Designrichtungen, gekapselt ueber `body[data-v="N"]` |
| `fonts.css` | `@font-face`, **generiert** von `tools/fetch_fonts.py` |
| `data/*.js` | 350 Fragen, eine Zeile pro Karte |
| `assets/fonts/` | 29 Schriftdateien, 16 Familien |
| `assets/band/` | 6 KI-Bildbaender fuer das Grunddesign |
| `assets/art/` | 6 KI-Platten, derzeit nicht referenziert |
| `assets/explore/` | 48 H3-Grafikbaender fuer die Richtungen 51-58 |
| `assets/banners/` | 350 H3-Banner, eines pro Karte, fuer Richtung 58 |
| `banners.js` | Zuordnung Karte -> Banner, erzeugt von `tools/build-banner-map.mjs` |
| `tools/` | Render-, Mess- und Pruefwerkzeuge |
| `../qa_screenshots/` | Entwurfsgeschichte: Proofs, Vergleichsboegen, `variants6-h3/`, `variants7-h3/` |
| `print/` | aelterer Build mit 696 Seiten (veraltet) |

## Datenformat

Jede Karte ist eine Zeile in `data/*.js`, Felder getrennt durch `|`:

```text
Abschnitt|Ebene|Frage|a|b|c|d|IndexDerRichtigenAntwort[|img]
```

```js
window.DECK.push('1.1|BUND|Die Schweiz ist neutral. Was heisst das?|Sie unterzeichnet keine internationalen Veraetraege.|...|2');
```

Die Reihenfolge der Zeilen ist die Reihenfolge der Karten. `00-core.js` legt
`window.DECK` an, die weiteren Dateien fuellen es.

| Datei | Karten | Abschnitte |
| :--- | :--- | :--- |
| `01-demokratie-bund.js` | 99 | 1.1 |
| `02-demokratie-kanton.js` | 28 | 1.2, 1.3 |
| `04-sozialstaat-bund-a.js` | 26 | 2.1 |
| `05-sozialstaat-bund-b.js` | 55 | 2.1, 2.2, 2.3 |
| `08-geschichte-bund-b-kanton.js` | 48 | 3.1, 3.2 |
| `09-geografie-bund.js` | 48 | 4.1, 4.2 |
| `11-kultur-bund.js` | 46 | 5.1, 5.2 |
| **Summe** | **350** | |

## Druckgeometrie

| | |
| :--- | :--- |
| Nettoformat | 63,5 x 88,9 mm |
| Beschnitt | 3 mm rundum |
| Seitenformat | 69,5 x 94,9 mm |
| Eckenradius | 3 mm |
| Seiten pro Karte | 2 (Vorder- und Rueckseite) |
| Seiten gesamt | 702 |

Gesetzt in `style.css` ueber `@page{size:69.5mm 94.9mm;margin:0}`. Der PDF-Export
erfolgt mit `Page.printToPDF` und `preferCSSPageSize: true`.

Der Autofit in `deck.js` schrumpft Text, bis jede Kartenflaeche in den Satzspiegel
passt - Vorder- und Rueckseite einer Karte immer mit **demselben** Faktor, damit
Kopf- und Fusszeile auf gleicher Hoehe bleiben. Kopf und Fuss selbst skalieren nicht
(`.hd, .ft{--fit:1}`).

## Werkzeuge

Alle `tools/*.mjs` steuern einen Chrome mit Remote-Debugging auf Port 9222
(`CDP_PORT` ueberschreibt):

```powershell
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
```

| Werkzeug | Zweck |
| :--- | :--- |
| `shot.mjs` | Seite laden, PNG- und PDF-Export |
| `variants.mjs` | rendert dieselbe Karte in allen Designrichtungen |
| `check-align.mjs` | prueft die Hoehe von Kopf- und Fusszeile auf beiden Seiten |
| `probe.mjs` | Diagnose des Autofit |
| `sheet.py` | Vergleichsboegen aus Varianten-PNGs (Pillow) |
| `pdfchk.py` | Seitenzahl, Format und Kartennummern einer PDF pruefen |
| `dumptext.py` | Text einzelner PDF-Seiten ausgeben |
| `fetch_fonts.py` | Schriften von Google Fonts nach `assets/fonts/` laden |

## Bekannte Einschraenkung

`explain.js` ordnet die Hintergrundtexte ueber eine Teilstring-Suche zu und trifft
oft daneben: 178 von 350 Karten erhalten einen sachlich nicht passenden Text, 29
Karten gar keinen. Eine korrekte Zuordnung muesste pro Kartennummer erfolgen statt
ueber Stichworte. Siehe [README](../README.md#bekannte-einschraenkungen).
