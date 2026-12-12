# Sources, provenance and licences

This project contains material of third parties. This file documents what
comes from where and under which rights it stands.

---

## 1. Official documents (folder `source/`)

Both PDFs are **official publications** and remain the property of their
publishers. They are only included so that the card data can be checked
(see `verify-quiz-cards`). The MIT licence of this repo does **not** cover
them.

### 1.1 `source/grundkenntnistest-fragen.pdf`

| | |
| :--- | :--- |
| **Title** | Kantonaler Grundkenntnistest im Einbuergerungsverfahren |
| **Publisher** | Kanton Zuerich, Direktion der Justiz und des Innern, Gemeindeamt, Abteilung Einbuergerungen |
| **Extent** | 78 pages, 1.16 MB |
| **Status** | PDF created 15.05.2025 |
| **Topic page** | https://www.zh.ch/de/migration-integration/einbuergerung/grundkenntnistest.html |
| **Direct download** | https://www.zh.ch/content/dam/zhweb/bilder-dokumente/themen/migration-integration/einbuergerung/gkt/grundkenntnistest_kanton_zuerich.pdf |

**Use in the project:** Source of all 350 question cards. Question, answer
options a-d, correct answer, section and level are taken over **verbatim**
(`src/data/*.js`). In addition, the **answer images of the three picture
questions** (cards 55, 110, 289) come from this PDF; they are in
`src/assets/source/`.

### 1.2 `source/lernbroschuere.pdf`

| | |
| :--- | :--- |
| **Title** | Einbuergerung - Lernbroschuere fuer den Grundkenntnistest |
| **Publisher** | Stadt Zuerich, Stadtkanzlei, Stadthausquai 17, 8022 Zuerich |
| **Extent** | 76 pages, 9.26 MB |
| **Status** | December 2024 |
| **Direct download** | https://www.stadt-zuerich.ch/content/dam/web/de/aktuell/publikationen/2024/einbuergerung-lernbroschuere-grundkenntnistest/lernbroschuere-grundkenntnistest.pdf |

**Use in the project:** Basis for the background texts on the card backs
(`src/explain.js`).

> **Note on a mix-up:** The topic page of the canton additionally mentions an
> "Einbuergerungsbroschuere Kanton Zuerich" (also 76 pages, 10 MB). The file
> stored here is the **City of Zurich edition**; the imprint on page 2 names
> the City Chancellery as publisher.

---

## 2. Derived content

| Content | Origin | Rights |
| :--- | :--- | :--- |
| 350 questions + answer options | verbatim from `grundkenntnistest-fragen.pdf` | Canton of Zurich |
| Background texts (`explain.js`) | to the same effect and lightly rephrased from `lernbroschuere.pdf`, plus short own sentences | City of Zurich / this project |
| Answer images of the picture questions (cards 55, 110, 289) | from `grundkenntnistest-fragen.pdf` (`src/assets/source/`) | Canton of Zurich |
| Substitute texts of the picture questions in `src/data/*.js` | **own** description, in the original there are only images; they are not displayed | this project |

### 2.1 Own sentences with source reference

Four background texts contain own sentences (not from the study brochure).
They were factually corrected or supplemented on 10.12.2026:

| Text | Card | Sentence | Reference |
| :--- | :--- | :--- | :--- |
| 85 | 321 | «Der Sage nach trafen sich dort drei Männer aus Uri, Schwyz und Unterwalden.» | Rütli-Schwur, HLS |
| 105 | 269 | «Die höchste Bergspitze der Schweiz ist die Dufourspitze im Monte-Rosa-Massiv.» | Wikipedia, Brockhaus, HLS |
| 106 | 273 | «Der Föhn ist ein trockener und warmer Südwind, der auf der Alpennordseite als Fallwind auftritt.» | DWD, MeteoSchweiz |
| 58 | 175 (also 139, 145, 147, 239) | «Das ordentliche Rentenalter ist 65 Jahre (für Frauen gilt 2026 ein Referenzalter von 64 Jahren und 6 Monaten).» | BSV, fedlex (AHVG), ahv-iv.ch |

- https://de.wikipedia.org/wiki/Dufourspitze
- https://brockhaus.de/ecs/enzy/article/dufourspitze
- https://hls-dhs-dss.ch/de/articles/008784/2005-11-07/
- https://www.dwd.de/DE/service/lexikon/begriffe/F/Foehn.html
- https://www.meteoschweiz.admin.ch/wetter/wetter-und-klima-von-a-bis-z/foehn.html
- https://www.bsv.admin.ch/de/ahv-21
- https://www.fedlex.admin.ch/eli/oc/2023/92/de
- https://www.ahv-iv.ch/p/3.01.d

The addition to text 58 appears only in the background text. The answer on card
175 («65 Jahre bei Frauen und Männern») stays verbatim as in
`grundkenntnistest-fragen.pdf`.

---

## 3. Fonts (`src/assets/fonts/`)

29 files, 16 families. All fetched via Google Fonts
(`tools/fetch_fonts.py`), all freely licensed.

| Family | Weights | Licence |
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

Licence texts: https://github.com/google/fonts/tree/main/ofl and respectively
https://github.com/google/fonts/tree/main/apache

In the shipped design (direction 58) **Poppins** (card number) and
**Zen Kaku Gothic New** (body text) are needed. The remaining fonts belong to
the design directions `?v=1..58` and are kept as design history.

---

## 4. Graphics (`src/assets/`)

| Folder | Content | Use |
| :--- | :--- | :--- |
| `assets/band/` | 6 AI-generated image bands (JPEG) | base design (`?v=0`) |
| `assets/art/` | 6 AI-generated plates (JPEG) | currently **not** referenced |
| `assets/explore/linolschnitt/` | 6 graphic bands (JPEG) | design direction 51 |
| `assets/explore/aquarell/` | 6 graphic bands (JPEG) | design direction 52 |
| `assets/explore/risographie/` | 6 graphic bands (JPEG) | design direction 53 |
| `assets/explore/papierschnitt/` | 6 graphic bands (JPEG) | design direction 54 |
| `assets/explore/bauhaus/` | 6 graphic bands (JPEG) | design direction 55 |
| `assets/explore/kupferstich/` | 6 graphic bands (JPEG) | design direction 56 |
| `assets/explore/scherenschnitt/` | 6 graphic bands (JPEG) | design direction 57 |
| `assets/explore/mosaik/` | 6 graphic bands (JPEG) | design direction 58 |
| `assets/banners/` | 350 graphic bands (JPEG), one per card | default direction 58 |
| `assets/source/` | 12 answer images of the picture questions (PNG) | cards 55, 110, 289 |
| `assets/fonts/` | fonts, see above | design directions |

The graphics are **AI-generated** and not taken over from the official
documents. Exception: the answer images in `assets/source/` come from the
official question PDF.

The 48 files in `assets/explore/` come from the **MiniMax image model H3**
(six chapter motifs per direction, format 3:1, 2K). The 350 banners in
`assets/banners/` were generated as sheets with nine banners each in 4K and
cut up by `tools/slice-sheet.py`. The design history of the older graphics goes
back to image models used earlier in the project.

---

## 5. Tools and runtime

| Tool | Use | Licence |
| :--- | :--- | :--- |
| Chrome / Chromium (headless, CDP) | rendering, PDF export, measurements | BSD |
| PyMuPDF | PDF text extraction, checking and reduction | AGPL-3.0 |
| Pillow | comparison sheet (`tools/sheet.py`) | MIT-CMU |
| Node.js | CDP driver (`tools/*.mjs`) | MIT |

PyMuPDF is only used as a tool; its code is not in the repo.

---

## 6. Not an official offering

This project is **private study material**. It has no connection to the Canton
of Zurich or the City of Zurich and is not supported by any authority. Only
the official regulations apply to naturalisation.

---

## 7. Scope of the MIT licence

`LICENSE` holds the MIT licence text and nothing else, so that GitHub detects
the licence (while the note below was part of the file, GitHub reported
`NOASSERTION`). The note that used to follow the licence text now lives here.
Checked on 12.12.2026.

HINWEIS ZUM UMFANG DIESER LIZENZ

Diese MIT-Lizenz gilt fuer den eigenen Code, das Layout und die eigenen
Grafiken dieses Projekts.

Nicht unter diese Lizenz fallen:

  * die amtlichen Dokumente im Ordner source/ (Kanton Zuerich bzw.
    Stadt Zuerich) - sie bleiben im Eigentum ihrer Herausgeber,
  * die daraus woertlich uebernommenen Frage- und Antworttexte,
  * die Schriften in src/assets/fonts/ (SIL OFL 1.1 bzw.
    Apache License 2.0).

Details und Herkunft: siehe diese Datei (04. Documentation/SOURCES.md).
