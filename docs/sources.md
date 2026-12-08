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
(`src/data/*.js`).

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
| Hintergrundtexte (`explain.js`) | sinngemaess aus `lernbroschuere.pdf` | Stadt Zuerich |
| Bildfragen-Ersatztexte (Karten 55, 110, 289) | **eigene** Beschreibung, im Original stehen nur Bilder | dieses Projekt |

---

## 3. Schriften (`src/assets/fonts/`)

29 Dateien, 16 Familien. Alle ueber Google Fonts bezogen
(`src/tools/fetch_fonts.py`), alle frei lizenziert.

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

**Nur Poppins** wird vom ausgelieferten Design (Richtung 28) tatsaechlich
gebraucht. Die uebrigen Schriften gehoeren zu den Designrichtungen
`?v=1..50` und bleiben als Entwurfsgeschichte erhalten.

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
| `assets/banners/` | Grafikbaender (JPEG), eines pro Karte, derzeit 24 von 350 | Standardrichtung 58 |
| `assets/fonts/` | Schriften, siehe oben | Designrichtungen |

Die Grafiken sind **KI-generiert** und nicht aus den amtlichen Dokumenten
uebernommen.

Die 48 Dateien in `assets/explore/` und die bisher 24 Dateien in `assets/banners/` stammen aus dem **MiniMax-Bildmodell H3**
(je sechs Kapitelmotive pro Richtung, Format 3:1, 2K). Die Entwurfsgeschichte der
aelteren Grafiken geht auf frueher im Projekt verwendete Bildmodelle zurueck.

---

## 5. Werkzeuge und Laufzeit

| Werkzeug | Verwendung | Lizenz |
| :--- | :--- | :--- |
| Chrome / Chromium (headless, CDP) | Rendern, PDF-Export, Messungen | BSD |
| PyMuPDF | PDF-Textextraktion und -pruefung | AGPL-3.0 |
| Pillow | Vergleichsbogen (`tools/sheet.py`) | MIT-CMU |
| Node.js | CDP-Treiber (`tools/*.mjs`) | MIT |

PyMuPDF wird nur als Werkzeug verwendet; sein Code liegt nicht im Repo.

---

## 6. Kein offizielles Angebot

Dieses Projekt ist ein **privates Lernmaterial**. Es steht in keiner Verbindung
zum Kanton Zuerich oder zur Stadt Zuerich und wird von keiner Behoerde
unterstuetzt. Fuer die Einbuergerung gelten allein die offiziellen Vorgaben.
