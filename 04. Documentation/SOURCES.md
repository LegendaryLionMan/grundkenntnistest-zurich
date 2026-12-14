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
| Option text fields of the picture questions in `src/data/*.js` | **empty**: the original contains only images there. What the twelve images show is described in `src/img-desc.js` (own text, checked against the PDF) | this project |

### 2.1 Own sentences with source reference

Two background texts contain own sentences that were corrected on 10.12.2026 and
are unchanged since:

| Text | Card | Sentence | Reference |
| :--- | :--- | :--- | :--- |
| 105 | 269 | «Die höchste Bergspitze der Schweiz ist die Dufourspitze im Monte-Rosa-Massiv.» | Wikipedia, Brockhaus, HLS |
| 106 | 273 | «Der Föhn ist ein trockener und warmer Südwind, der auf der Alpennordseite als Fallwind auftritt.» | DWD, MeteoSchweiz |

- https://de.wikipedia.org/wiki/Dufourspitze
- https://brockhaus.de/ecs/enzy/article/dufourspitze
- https://hls-dhs-dss.ch/de/articles/008784/2005-11-07/
- https://www.dwd.de/DE/service/lexikon/begriffe/F/Foehn.html
- https://www.meteoschweiz.admin.ch/wetter/wetter-und-klima-von-a-bis-z/foehn.html

### 2.2 Corrections and additions of 12.12.2026

On 12.12.2026 the background texts of the cards below were rewritten, corrected or
newly added (22 texts, five of them new). A sentence that comes from the study
brochure names its page; every other sentence is an own sentence, checked against
the official source named next to it. All pages were opened on 12.12.2026.

| Text | Cards | Content | Source |
| :--- | :--- | :--- | :--- |
| 12 | 27, 28, 29, 30 | Stimm- und Wahlrecht ab 18 Jahren; wer wählen darf, darf auch abstimmen | ch.ch, Stimm- und Wahlrecht |
| 35 | 182, 184, 189 | Heirat ab 18 Jahren und bei Urteilsfähigkeit, nicht unter nahen Verwandten, Ehe für alle | ch.ch, Heiraten in der Schweiz; ZGB Art. 94 |
| 42 | 171 | Der Arbeitsvertrag regelt Rechte und Pflichten, unter anderem den Lohn | Lernbroschüre S. 33 (OR) |
| 47 | 181 | 14 Wochen Mutterschaftsurlaub; 9 Monate AHV-versichert, davon mindestens 5 Monate erwerbstätig | BSV, EO bei Mutterschaft |
| 50 | 173 | Own sentence: a Berufsbildungszentrum is a place where several offers of vocational education meet (the brochure does not use the term); the second sentence is from the brochure | Lernbroschüre S. 67; Kanton Zürich, Berufsfachschule und Berufsmaturitätsschule |
| 54 | 135, 159 | Notfallnummern 117 Polizei, 118 Feuerwehr, 144 Sanitätsnotruf, 145 Vergiftungen | Lernbroschüre S. 35 |
| 56 | 202, 204 | Sozialhilfe wird bei der Gemeinde beantragt | Lernbroschüre S. 59; Kanton Zürich, Sozialhilfe |
| 58 | 139, 145, 147, 175, 239 | Referenzalter nach Jahrgang: 1961 bis 1963 liegen zwischen 64 und 65, ab Jahrgang 1964 gilt 65 | BSV, AHV 21; fedlex (AHVG); ahv-iv.ch |
| 60 | 140 | BVG obligatorisch über der Eintrittsschwelle, der Sparprozess beginnt mit 25 Jahren | BSV, Altersvorsorge und berufliche Vorsorge |
| 61 | 141 | Säule 3a steuerlich gefördert und gebunden, über 3b kann man jederzeit verfügen | BSV, Die dritte Säule |
| 65 | 131, 146 | Kinderzulage im Kanton Zürich seit 1. Januar 2025: 215 Franken bis zum 12. Geburtstag, danach 268 Franken (Stand Dezember 2026) | SVA Zürich, Familienzulagen |
| 73 | 226 | Bundesbrief von Anfang August 1291; der Rütlischwur ist eine Legende | admin.ch, Bundesbrief von 1291 |
| 85 | 321 | Das Rütli erinnert an das Bündnis von 1291; der Rütlischwur ist der Sage nach überliefert | admin.ch, Bundesbrief von 1291; HLS, Rütli |
| 104 | 39, 323 | Bern ist Bundesstadt und erfüllt die Rolle einer Hauptstadt; eine formell bestimmte Hauptstadt gibt es nicht | EDA, Politisches System |
| 119 | 103 | Die Organisation der Universität ist eine kantonale Aufgabe; die Universität Zürich trägt der Kanton, die ETH ist eine eidgenössische Hochschule, die älteste Universität ist Basel | Lernbroschüre S. 67; Kanton Zürich, Eigentümerstrategie UZH; ETH Zürich, Porträt |
| 151 | 242, 336 | Wichtigster Handelspartner ist die EU; die Beziehungen sind in den Bilateralen Verträgen geregelt | Lernbroschüre S. 47; SECO, Europäische Union |
| 167 | 110 | Das Wappen ist «von Silber und Blau schräg geteilt», Zürich führt es seit dem 14. Jahrhundert | Kanton Zürich, Über das Wappen und den Zürcher Löwen |
| 202 (new) | 35 | Nationalrat 200 und Ständerat 46 Mitglieder, zusammen 246; das Volk wählt beide Räte | Lernbroschüre S. 17; parlament.ch, Ratsmitglieder |
| 203 (new) | 165 | Kündigungsschutz während der Schwangerschaft und in den 16 Wochen nach der Geburt, erst nach der Probezeit | SECO, Häufige Fragen zur Kündigung; OR Art. 336c |
| 204 (new) | 205 | Primarschule: Kanton und Gemeinden gemeinsam; der Kanton legt den Rahmen fest, die Gemeinden organisieren die Schulen | Lernbroschüre S. 59; Kanton Zürich, Organisation der Volksschule |
| 205 (new) | 270 | Die Raumplanung schützt unverbauter Landschaften: die Landschaft wird geschont, das Baugebiet vom Nichtbaugebiet getrennt | Lernbroschüre S. 59; ARE, Natur und Landschaft; RPG Art. 1 und 3 |
| 206 (new) | 312 | Allgemeiner Alarm: Radio hören oder Alertswiss, Anweisungen befolgen; beim Wasseralarm das gefährdete Gebiet sofort verlassen | Lernbroschüre S. 35; Alertswiss, Bei Gefahr richtig reagieren |

- https://www.ch.ch/de/politisches-system/politische-rechte/stimm-und-wahlrecht/
- https://www.ch.ch/de/familie-und-partnerschaft/heirat--konkubinat--partenariat/heiraten/
- https://www.fedlex.admin.ch/eli/cc/24/233_245_233/de
- https://www.bsv.admin.ch/de/eo-bei-mutterschaft
- https://www.zh.ch/de/bildung/schulen/berufsfachschule.html
- https://www.zh.ch/de/bildung/schulen/maturitaetsschule/berufsmaturitaetsschule.html
- https://www.zh.ch/de/soziales/sozialhilfe.html
- https://www.bsv.admin.ch/de/ahv-21
- https://www.fedlex.admin.ch/eli/oc/2023/92/de
- https://www.ahv-iv.ch/p/3.01.d
- https://www.bsv.admin.ch/de/altersvorsorge-beruflichen-vorsorge
- https://www.bsv.admin.ch/de/die-dritte-saeule
- https://svazurich.ch/unsere-produkte/weitere-produkte/weitere-leistungen/familienzulagen/sinn-und-zweck.html
- https://www.admin.ch/de/bundesbrief-von-1291
- https://hls-dhs-dss.ch/de/articles/008794/2012-01-06/
- https://www.aboutswitzerland.eda.admin.ch/de/politisches-system
- https://www.zh.ch/de/news-uebersicht/medienmitteilungen/2025/09/regierungsrat-definiert-eigentuemerstrategie-fuer-die-universitaet-zuerich-2025-2028.html
- https://ethz.ch/de/die-eth-zuerich/portraet.html
- https://www.seco.admin.ch/de/europaeische-union-eu
- https://www.zh.ch/de/politik-staat/kanton/kantonale-verwaltung.html
- https://www.parlament.ch/de/%C3%BCber-das-parlament/parlamentsportraet/ratsmitglieder
- https://www.seco.admin.ch/de/faq-kuendigung
- https://www.fedlex.admin.ch/eli/cc/27/317_321_377/de
- https://www.zh.ch/de/bildung/informationen-fuer-schulen/informationen-volksschule/volksschule-organisation.html
- https://www.are.admin.ch/de/natur-und-landschaft
- https://www.fedlex.admin.ch/eli/cc/1979/1573_1573_1573/de
- https://www.alert.swiss/de/vorsorge/bei-gefahr-richtig-reagieren.html

The additions appear only in the background texts. The answers of the cards stay
verbatim as in `grundkenntnistest-fragen.pdf`, for example card 175 («65 Jahre bei
Frauen und Männern»).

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
