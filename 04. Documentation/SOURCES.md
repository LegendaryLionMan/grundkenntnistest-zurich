# Quellen, Herkunft und Lizenzen

Dieses Projekt enthaelt Material Dritter. Diese Datei dokumentiert, was
woher stammt und unter welchen Rechten es steht.

---

## 1. Amtliche Dokumente (Ordner `source/`)

Beide PDFs sind **amtliche Publikationen** und bleiben im Eigentum ihrer
Herausgeber. Sie liegen nur bei, damit die Kartendaten nachpruefbar sind
(siehe `verify-quiz-cards`). Die MIT-Lizenz dieses Repos deckt sie **nicht**
ab.

### 1.1 `source/grundkenntnistest-fragen.pdf`

| | |
| :--- | :--- |
| **Titel** | Kantonaler Grundkenntnistest im Einbuergerungsverfahren |
| **Herausgeber** | Kanton Zuerich, Direktion der Justiz und des Innern, Gemeindeamt, Abteilung Einbuergerungen |
| **Umfang** | 78 Seiten, 1,16 MB |
| **Stand** | PDF erstellt 15.05.2025 |
| **Themenseite** | https://www.zh.ch/de/migration-integration/einbuergerung/grundkenntnistest.html |
| **Direkter Download** | https://www.zh.ch/content/dam/zhweb/bilder-dokumente/themen/migration-integration/einbuergerung/gkt/grundkenntnistest_kanton_zuerich.pdf |

**Verwendung im Projekt:** Quelle aller 350 Fragekarten. Frage, Antwortoptionen
a-d, richtige Antwort, Abschnitt und Ebene werden **woertlich** uebernommen
(`src/data/*.js`). Ausserdem stammen die **Antwortbilder der drei Bildfragen**
(Karten 55, 110, 289) aus diesem PDF; sie liegen in `src/assets/source/`.

### 1.2 `source/lernbroschuere.pdf`

| | |
| :--- | :--- |
| **Titel** | Einbuergerung - Lernbroschuere fuer den Grundkenntnistest |
| **Herausgeberin** | Stadt Zuerich, Stadtkanzlei, Stadthausquai 17, 8022 Zuerich |
| **Umfang** | 76 Seiten, 9,26 MB |
| **Stand** | Dezember 2024 |
| **Direkter Download** | https://www.stadt-zuerich.ch/content/dam/web/de/aktuell/publikationen/2024/einbuergerung-lernbroschuere-grundkenntnistest/lernbroschuere-grundkenntnistest.pdf |

**Verwendung im Projekt:** Grundlage der Hintergrundtexte auf den
Kartenrueckseiten (`src/explain.js`).

> **Hinweis zur Verwechslung:** Die Themenseite des Kantons nennt zusaetzlich
> eine «Einbuergerungsbroschuere Kanton Zuerich» (ebenfalls 76 Seiten,
> 10 MB). Die hier abgelegte Datei ist die **Stadt-Zuerich-Ausgabe**; das
> Impressum auf Seite 2 nennt die Stadtkanzlei als Herausgeberin.

---

## 2. Abgeleitete Inhalte

| Inhalt | Herkunft | Rechte |
| :--- | :--- | :--- |
| 350 Fragen + Antwortoptionen | woertlich aus `grundkenntnistest-fragen.pdf` | Kanton Zuerich |
| Hintergrundtexte (`explain.js`) | sinngemaess und leicht umformuliert aus `lernbroschuere.pdf`, dazu kurze eigene Saetze | Stadt Zuerich / dieses Projekt |
| Antwortbilder der Bildfragen (Karten 55, 110, 289) | aus `grundkenntnistest-fragen.pdf` (`src/assets/source/`) | Kanton Zuerich |
| Ersatztexte der Bildfragen in `src/data/*.js` | **eigene** Beschreibung, im Original stehen nur Bilder; werden nicht angezeigt | dieses Projekt |

### 2.1 Eigene Saetze mit Quellenangabe

Vier Hintergrundtexte enthalten eigene Saetze (nicht aus der Lernbroschuere).
Sie wurden am 10.12.2026 sachlich korrigiert oder ergaenzt:

| Text | Karte | Satz | Beleg |
| :--- | :--- | :--- | :--- |
| 85 | 321 | «Der Sage nach trafen sich dort drei Männer aus Uri, Schwyz und Unterwalden.» | Rütli-Schwur, HLS |
| 105 | 269 | «Die höchste Bergspitze der Schweiz ist die Dufourspitze im Monte-Rosa-Massiv.» | Wikipedia, Brockhaus, HLS |
| 106 | 273 | «Der Föhn ist ein trockener und warmer Südwind, der auf der Alpennordseite als Fallwind auftritt.» | DWD, MeteoSchweiz |
| 58 | 175 (auch 139, 145, 147, 239) | «Das ordentliche Rentenalter ist 65 Jahre (für Frauen gilt 2026 ein Referenzalter von 64 Jahren und 6 Monaten).» | BSV, fedlex (AHVG), ahv-iv.ch |

- https://de.wikipedia.org/wiki/Dufourspitze
- https://brockhaus.de/ecs/enzy/article/dufourspitze
- https://hls-dhs-dss.ch/de/articles/008784/2005-11-07/
- https://www.dwd.de/DE/service/lexikon/begriffe/F/Foehn.html
- https://www.meteoschweiz.admin.ch/wetter/wetter-und-klima-von-a-bis-z/foehn.html
- https://www.bsv.admin.ch/de/ahv-21
- https://www.fedlex.admin.ch/eli/oc/2023/92/de
- https://www.ahv-iv.ch/p/3.01.d

Der Zusatz zu Text 58 steht nur im Hintergrundtext. Die Antwort auf Karte 175
(«65 Jahre bei Frauen und Männern») bleibt woertlich wie im
`grundkenntnistest-fragen.pdf`.

---

## 3. Schriften (`src/assets/fonts/`)

29 Dateien, 16 Familien. Alle ueber Google Fonts bezogen
(`tools/fetch_fonts.py`), alle frei lizenziert.

| Familie | Schnitte | Lizenz |
| :--- | :--- | :--- |
| Archivo Black | 400 | SIL OFL 1.1 |
| Barlow Condensed | 500, 600 | SIL OFL 1.1 |
| Bebas Neue | 400 | SIL OFL 1.1 |
| Cormorant Garamond | 500, 700 | SIL OFL 1.1 |
| Courier Prime | 400, 700 | SIL OFL 1.1 |
| Fredoka | 500, 600 | SIL OFL 1.1 |
| IBM Plex Mono | 400, 600 | SIL OFL 1.1 |
| Orbitron | 700, 900 | SIL OFL 1.1 |
| Oswald | 500, 700 | SIL OFL 1.1 |
| Playfair Display | 700, 900 | SIL OFL 1.1 |
| **Poppins** | 600, 800 | SIL OFL 1.1 |
| Rajdhani | 500, 700 | SIL OFL 1.1 |
| Shippori Mincho | 600, 800 | SIL OFL 1.1 |
| Space Mono | 400, 700 | SIL OFL 1.1 |
| **Special Elite** | 400 | **Apache License 2.0** |
| Zen Kaku Gothic New | 500, 700 | SIL OFL 1.1 |

Lizenztexte: https://github.com/google/fonts/tree/main/ofl bzw.
https://github.com/google/fonts/tree/main/apache

Im ausgelieferten Design (Richtung 58) werden **Poppins** (Kartennummer) und
**Zen Kaku Gothic New** (Fliesstext) gebraucht. Die uebrigen Schriften gehoeren
zu den Designrichtungen `?v=1..58` und bleiben als Entwurfsgeschichte erhalten.

---

## 4. Grafiken (`src/assets/`)

| Ordner | Inhalt | Verwendung |
| :--- | :--- | :--- |
| `assets/band/` | 6 KI-generierte Bildbaender (JPEG) | Grunddesign (`?v=0`) |
| `assets/art/` | 6 KI-generierte Platten (JPEG) | derzeit **nicht** referenziert |
| `assets/explore/linolschnitt/` | 6 Grafikbaender (JPEG) | Designrichtung 51 |
| `assets/explore/aquarell/` | 6 Grafikbaender (JPEG) | Designrichtung 52 |
| `assets/explore/risographie/` | 6 Grafikbaender (JPEG) | Designrichtung 53 |
| `assets/explore/papierschnitt/` | 6 Grafikbaender (JPEG) | Designrichtung 54 |
| `assets/explore/bauhaus/` | 6 Grafikbaender (JPEG) | Designrichtung 55 |
| `assets/explore/kupferstich/` | 6 Grafikbaender (JPEG) | Designrichtung 56 |
| `assets/explore/scherenschnitt/` | 6 Grafikbaender (JPEG) | Designrichtung 57 |
| `assets/explore/mosaik/` | 6 Grafikbaender (JPEG) | Designrichtung 58 |
| `assets/banners/` | 350 Grafikbaender (JPEG), eines pro Karte | Standardrichtung 58 |
| `assets/source/` | 12 Antwortbilder der Bildfragen (PNG) | Karten 55, 110, 289 |
| `assets/fonts/` | Schriften, siehe oben | Designrichtungen |

Die Grafiken sind **KI-generiert** und nicht aus den amtlichen Dokumenten
uebernommen. Ausnahme: die Antwortbilder in `assets/source/` stammen aus dem
amtlichen Fragen-PDF.

Die 48 Dateien in `assets/explore/` stammen aus dem **MiniMax-Bildmodell H3**
(je sechs Kapitelmotive pro Richtung, Format 3:1, 2K). Die 350 Banner in
`assets/banners/` wurden als Blaetter mit je neun Bannern in 4K erzeugt und
von `tools/slice-sheet.py` zugeschnitten. Die Entwurfsgeschichte der
aelteren Grafiken geht auf frueher im Projekt verwendete Bildmodelle zurueck.

---

## 5. Werkzeuge und Laufzeit

| Werkzeug | Verwendung | Lizenz |
| :--- | :--- | :--- |
| Chrome / Chromium (headless, CDP) | Rendern, PDF-Export, Messungen | BSD |
| PyMuPDF | PDF-Textextraktion, -pruefung und -verkleinerung | AGPL-3.0 |
| Pillow | Vergleichsbogen (`tools/sheet.py`) | MIT-CMU |
| Node.js | CDP-Treiber (`tools/*.mjs`) | MIT |

PyMuPDF wird nur als Werkzeug verwendet; sein Code liegt nicht im Repo.

---

## 6. Kein offizielles Angebot

Dieses Projekt ist ein **privates Lernmaterial**. Es steht in keiner Verbindung
zum Kanton Zuerich oder zur Stadt Zuerich und wird von keiner Behoerde
unterstuetzt. Fuer die Einbuergerung gelten allein die offiziellen Vorgaben.
