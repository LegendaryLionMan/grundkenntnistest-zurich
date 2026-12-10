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
| `src/explain.js` | Hintergrundtexte, Zuordnung pro Kartennummer (von Hand geprueft) |
| `src/style.css` | Grunddesign und Druckgeometrie |
| `src/variants.css` | 58 Designrichtungen, gekapselt ueber `body[data-v="N"]` |
| `src/fonts.css` | `@font-face`, **generiert** von `tools/fetch_fonts.py` |
| `src/banners.js` | Zuordnung Karte -> Banner, **generiert** von `tools/build-banner-map.mjs` |
| `play/` | Quiz-App: dieselben Daten, Multiple Choice, Sitzung nur im Speicher |
| `00. Requirements/` bis `05. Go-Live/` | Projektdokumente, siehe `04. Documentation/STRUCTURE-POLICY.md` |

## Designrichtungen

- Standard ist **58 (Mosaik)**, gesetzt als `data-v` in `index.html`.
- `?v=1..58` waehlt eine andere Richtung, `?v=0` entfernt das Attribut und zeigt
  das Grunddesign.
- Neue Richtungen immer als `body[data-v="N"]`-Block in `variants.css` anlegen und
  in `tools/variants.mjs` unter `NAMES` eintragen. Nichts an `style.css`
  aendern, das nur eine Richtung betrifft.
- Die Richtungen 27-30 blenden den Bildband aus (`.art{display:none}`);
  Richtung 28 nutzt Poppins.
- Richtung 58 ist der Standard: ein Banner pro Karte aus `src/assets/banners/`, Zuordnung
  in `src/banners.js` (erzeugt von `tools/build-banner-map.mjs`), Prompts in
  `tools/banner-prompts.json`. Neue Banner immer ueber `tools/generate-banners.mjs` erzeugen.
- Die Richtungen 51-58 benutzen eigene Grafiksaetze aus `assets/explore/`. Die
  Zuordnung steht in `VARIANT_ART` in `deck.js`; ein neuer Satz braucht sechs Bilder
  (Kapitel 1-5 plus `x` fuer Querschnitt und Anleitungskarte).

## Hintergrundtexte und Bildfragen

`explain.js` ordnet die Hintergrundtexte ueber `window.EXPLAIN_CARD` **pro Kartennummer**
(1-350) zu. Die Zuordnung ist von Hand geprueft: ein Text darf nur erscheinen, wenn er
sachlich zur Frage passt; sonst bleibt die Karte ohne Text. Neue Texte muessen aus der
Lernbroschuere (`source/lernbroschuere.pdf`) stammen oder als kurze, korrekte Saetze in
`04. Documentation/SOURCES.md` dokumentiert sein. Nach Aenderungen an `explain.js` muss
die Druck-PDF neu erzeugt werden.

Die Antwortoptionen der Bildfragen (Karten 55, 110, 289) sind Abbildungen aus
`source/grundkenntnistest-fragen.pdf`, abgelegt in `src/assets/source/`. Die Textfelder
dieser Karten in `src/data/*.js` sind Ersatztexte und werden nicht angezeigt.

## Werkzeuge

Alle `tools/*.mjs` brauchen einen **Chrome mit Remote-Debugging auf Port 9222**
(`CDP_PORT` ueberschreibt). `tools/*.py` brauchen Python 3 mit `pymupdf`,
`sheet.py` zusaetzlich Pillow.

Nach dem Erzeugen einer neuen Druck-PDF immer `tools/pdfchk.py` laufen lassen
(Seitenzahl 702, Format 69,5 x 94,9 mm, Kartennummern 1-350 ohne Luecken).
Der Exit-Code ist 1, wenn etwas abweicht.

`tools/check-content.mjs` prueft ohne Browser, dass jede Karte einen gueltigen
Hintergrundtext und eine vorhandene Banner-Datei hat.

`tools/contrast-check.mjs` misst die Textkontraste je Richtung gegen WCAG AA und
schreibt im Modus `fix` Korrekturregeln, die von Hand an `src/variants.css`
angehaengt werden. Gemessen wird an den gerenderten Pixeln unter den Glyphen, also
auch ueber Verlaeufe, Muster und Pseudo-Elemente hinweg; unsichtbare Zeichen werden
gemeldet. Erfasst wird jedes Element mit eigenem Text auf allen vier Kartenseiten.
Text in Pseudo-Elementen und Text mit Inline-Farbwert wird nur gemeldet, nie
automatisch korrigiert: fuer beides muss die Quelle angepasst werden (CSS bzw.
`src/deck.js`).

## Quiz-App

`play/` ist eine zweite Oberflaeche auf denselben Daten: `play/index.html` laedt
`src/data/*.js`, `src/explain.js` und `src/banners.js`. Regeln: deutsche
Oberflaeche, kein Ton, Sitzung nur im Speicher, kein Login, keine Abhaengigkeiten.
`play/pages.js` wird von `tools/build-pages.py` erzeugt.

Die Druck-PDF in voller Aufloesung ist rund 234 MB gross und liegt nur lokal. Im
Repository steht `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf`,
erzeugt von `tools/pdf-small.py`. GitHub nimmt keine Dateien ueber 100 MB an.

## Versionierung und Releases

Versionen folgen Semantic Versioning. Ein Release entsteht, indem ein Tag `vX.Y.Z`
gepusht wird; der Workflow `.github/workflows/release.yml` liest die Hinweise aus dem
passenden CHANGELOG-Abschnitt und haengt die verkleinerte Druck-PDF an. Der Ablauf
steht in `05. Go-Live/RELEASE.md`.

## Nicht einchecken

- `align.json` und `source.json` (generierte Pruefberichte)
- `print/Grundkenntnistest-Zuerich-Karten-V58.pdf` (Druck-PDF in voller Aufloesung, rund 234 MB)
- Laufzeitdateien unter `.minimax/` (lokale Agenten-Laufzeit); die Projekt-Skills liegen in `.github/skills/`
- `__pycache__/`, `node_modules/`, Editor- und Betriebssystemdateien

## Rechte

Die amtlichen PDFs in `source/` und die daraus uebernommenen Texte stehen **nicht**
unter der MIT-Lizenz dieses Repos. Sie nicht veraendern, nicht umbenennen und nicht
als eigenes Material ausgeben. Details in
[04. Documentation/SOURCES.md](04.%20Documentation/SOURCES.md).
