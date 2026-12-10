# Technik

Wie die Anwendung aufgebaut ist und wie gedruckt wird. Der Einstieg steht im
[README](../README.md), die Bedienung im [USER_MANUAL](USER_MANUAL.md).

## Starten

`src/index.html` per Doppelklick oeffnen. Chrome oder Edge empfohlen. Die Seite
laedt 350 Karten und rendert sie als Bogen.

| Parameter | Wirkung |
| :--- | :--- |
| `?n=20` | nur die ersten 20 Karten |
| `?v=58` | Designrichtung waehlen (Standard: 58) |
| `?v=0` | Grunddesign ohne Richtung |

## Datenformat

Jede Karte ist eine Zeile in `src/data/*.js`, Felder getrennt durch `|`:

```text
Abschnitt|Ebene|Frage|a|b|c|d|IndexDerRichtigenAntwort[|img]
```

Die Reihenfolge der Zeilen ist die Reihenfolge der Karten. `00-core.js` legt
`window.DECK` an, die weiteren Dateien fuellen es.

| Datei | Karten |
| :--- | :--- |
| `01-demokratie-bund.js` | 99 |
| `02-demokratie-kanton.js` | 28 |
| `04-sozialstaat-bund-a.js` | 26 |
| `05-sozialstaat-bund-b.js` | 55 |
| `08-geschichte-bund-b-kanton.js` | 48 |
| `09-geografie-bund.js` | 48 |
| `11-kultur-bund.js` | 46 |
| **Summe** | **350** |

## Druckgeometrie

| | |
| :--- | :--- |
| Nettoformat | 63,5 x 88,9 mm |
| Beschnitt | 3 mm rundum |
| Seitenformat | 69,5 x 94,9 mm |
| Eckenradius | 3 mm |
| Seiten pro Karte | 2 (Vorder- und Rueckseite) |
| Seiten gesamt | 702 |

Gesetzt in `src/style.css` ueber `@page{size:69.5mm 94.9mm;margin:0}`. Der
PDF-Export erfolgt mit `Page.printToPDF` und `preferCSSPageSize: true` durch
`tools/print-pdf.mjs`.

## Autofit

Der Autofit in `src/deck.js` schrumpft Text, bis jede Kartenflaeche in den
Satzspiegel passt - Vorder- und Rueckseite einer Karte immer mit **demselben**
Faktor, damit Kopf- und Fusszeile auf gleicher Hoehe bleiben. Kopf und Fuss
selbst skalieren nicht (`.hd, .ft{--fit:1}`).

Die Anleitungskarte mit der Nummer 00 braucht den Autofit nicht: ihr Text ist
so gesetzt, dass er bei Faktor 1 in den Satzspiegel passt. Die beiden Minikarten
liegen auf dem Grafikband am unteren Kartenrand.

Der ganze Satz wird beim Laden einmal aufgebaut (`build()`). Ein Filterwechsel
haengt die fertigen Karten nur noch um und nummeriert sie neu (`render()`); der
Faktor `--fit` bleibt an den Kaesten stehen, ein Wechsel rechnet also keinen
Autofit. Nach dem Laden der Schriften laeuft der Autofit einmal ueber alle
Karten, damit die Zeilenhoehen mit den richtigen Schriften gemessen werden.

## Designrichtungen

- Standard ist 58 (Mosaik), gesetzt als `data-v` in `src/index.html`.
- `?v=1..58` waehlt eine andere Richtung, `?v=0` entfernt das Attribut und
  zeigt das Grunddesign.
- Neue Richtungen immer als `body[data-v="N"]`-Block in `src/variants.css`
  anlegen und in `tools/variants.mjs` unter `NAMES` eintragen. Nichts an
  `style.css` aendern, das nur eine Richtung betrifft.
- Richtung 58 nutzt ein Banner pro Karte aus `src/assets/banners/`; die
  Zuordnung steht in `src/banners.js`.
- Die Richtungen 51-58 benutzen eigene Grafiksaetze aus
  `src/assets/explore/`; die Zuordnung steht in `VARIANT_ART` in
  `src/deck.js`.

## Werkzeuge

Alle `tools/*.mjs` steuern einen Chrome mit Remote-Debugging auf Port 9222
(`CDP_PORT` ueberschreibt):

```powershell
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
```

Die Liste der Werkzeuge steht in [MODULES.md](../02.%20Implementation/MODULES.md),
die Pruefverfahren in [TESTING.md](../03.%20Testing/TESTING.md).
