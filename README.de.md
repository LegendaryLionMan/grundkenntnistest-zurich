<p align="center">
  <img src="qa_screenshots/final/v58-mosaik-front.png" alt="Vorderseite einer Fragenkarte im Design Mosaik" width="300">
  <img src="qa_screenshots/final/v58-mosaik-back.png" alt="Rueckseite einer Fragenkarte im Design Mosaik" width="300">
</p>

<h1 align="center">Grundkenntnistest Zuerich - Kartenspiel</h1>

<p align="center">
  <b>English version: <a href="README.md">README.md</a></b>
</p>

<p align="center">
  Alle 350 Fragen des kantonalen Grundkenntnistests im Einbuergerungsverfahren als druckfertiges,
  zweiseitiges Kartenspiel im Format 63,5 x 88,9 mm. Vorderseite = Frage, Rueckseite = richtige Antwort
  mit Hintergrundtext.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Karten-350-0066CC?style=for-the-badge" alt="350 Karten">
  <img src="https://img.shields.io/badge/Format-63,5_x_88,9_mm-DA291C?style=for-the-badge" alt="Kartenformat">
  <img src="https://img.shields.io/badge/Design-58_Mosaik-0D1B2A?style=for-the-badge" alt="Designrichtung 58">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2a78f4?style=for-the-badge" alt="MIT License"></a>
  <img src="https://img.shields.io/github/v/release/LegendaryLionMan/grundkenntnistest-zurich?style=for-the-badge" alt="Neuestes Release">
</p>

<p align="center">
  <a href="#schnellstart">Schnellstart</a> ·
  <a href="#drucken">Drucken</a> ·
  <a href="#aufbau">Aufbau</a> ·
  <a href="#datenformat">Datenformat</a> ·
  <a href="#daten-pruefen">Daten pruefen</a> ·
  <a href="#designrichtungen">Designrichtungen</a> ·
  <a href="#bekannte-einschraenkungen">Einschraenkungen</a> ·
  <a href="#quellen-und-lizenzen">Quellen</a> ·
  <a href="#releases">Releases</a>
</p>

---

## Worum es geht

Wer sich im Kanton Zuerich einbuergern lassen will, muss den kantonalen Grundkenntnistest
ablegen. Der Kanton veroeffentlicht alle Fragen offiziell. Dieses Projekt macht daraus ein
Kartenspiel zum Lernen - ohne App, ohne Konto, einfach ausdrucken.

- **350 Fragenkarten + 1 Anleitungskarte**, beidseitig bedruckt
- **Woertlich** aus dem offiziellen Formular uebernommen und maschinell dagegen geprueft
- Fuenf Bereiche: Demokratie, Sozialstaat, Geschichte, Geografie, Kultur
- Drei Ebenen: Bund (274), Kanton (56), Gemeinde (20)
- Filterbar nach Bereich und Ebene, direkt im Browser

> **Kein offizielles Angebot.** Privates Lernmaterial ohne Verbindung zum Kanton Zuerich
> oder zur Stadt Zuerich. Massgeblich sind allein die offiziellen Vorgaben.

---

## Schnellstart

Das Projekt braucht **keinen Build-Schritt und keine Abhaengigkeiten** - nur einen Browser.

```powershell
git clone https://github.com/LegendaryLionMan/grundkenntnistest-zurich.git
cd grundkenntnistest-zurich
```

Dann `src/index.html` im Browser oeffnen (Chrome oder Edge empfohlen). Die Seite laedt
alle 350 Karten und zeigt sie als Bogen an.

| Bedienung | Wirkung |
| :--- | :--- |
| **Bereich** | Filter auf einen Abschnitt, z. B. `1.1` |
| **Ebene** | Filter auf Bund, Kanton oder Gemeinde |
| **Beschnitt zeigen** | 3-mm-Beschnitt als gestrichelte Linie ein-/ausblenden |
| **Schnittmarken** | Schnittmarken ein-/ausblenden |
| **Rueckseiten** | Antwortseiten anzeigen oder weglassen |
| **Drucken / PDF** | Druckdialog des Browsers |

Zwei URL-Parameter sind nuetzlich:

| Parameter | Wirkung |
| :--- | :--- |
| `?n=20` | nur die ersten 20 Karten (Entwurfspruefung) |
| `?v=58` | Designrichtung waehlen, siehe unten |

---

## Drucken

Die Seite ist auf **eine Karte pro Druckseite** ausgelegt:

| | |
| :--- | :--- |
| **Seitenformat** | 69,5 x 94,9 mm |
| **Nettoformat** | 63,5 x 88,9 mm (Normalkarte) |
| **Beschnitt** | 3 mm rundum |
| **Eckenradius** | 3 mm |
| **Ränder / Skalierung** | keine / 100 % |

Der Browser-Druckdialog erzeugt damit eine PDF mit **702 Seiten** (1 Anleitungskarte +
350 Vorderseiten + 350 Rueckseiten + 1 Anleitungsrueckseite).

**Fertige Dateien:** [`print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf`](print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf)
liegt im Repository (20 MB, zum Blaettern). Die Druck-PDF in voller Aufloesung
(233 MB) ist nicht im Repository, weil GitHub keine Dateien ueber 100 MB annimmt;
sie wird mit `tools/print-pdf.mjs` erzeugt.

> **Fuer A4-Boegen fehlt ein Ausschiess-Werkzeug.** Die PDF enthaelt eine Karte pro Seite.
> Fuer den Druck auf A4 (9 Karten pro Bogen, beidseitig) braucht es ein Ausschiess-Programm
> oder einen Druckdienstleister. Das Projekt liefert das bewusst nicht mit.

---

## Aufbau

```text
.
├── src/                    # die Anwendung
│   ├── index.html          # Einstieg, Steuerung, Bogen
│   ├── deck.js             # Karten-Renderer, Filter, Autofit
│   ├── banners.js          # Zuordnung Karte -> Banner (generiert)
│   ├── explain.js          # Hintergrundtexte fuer die Rueckseiten
│   ├── style.css           # Grunddesign (Swiss Style)
│   ├── variants.css        # 58 Designrichtungen, ?v=1..58
│   ├── fonts.css           # @font-face, erzeugt von tools/fetch_fonts.py
│   ├── data/               # 350 Fragen, 8 Dateien nach Bereich
│   └── assets/             # Schriften, KI-Grafiken, explore/ und banners/
├── 00. Requirements/       # Anforderungen
├── 01. Planning/           # offene Ideen
├── 02. Implementation/     # Modulkarte
├── 03. Testing/            # Pruefverfahren, bekannte Fehler
├── 04. Documentation/      # Technik, Handbuch, Quellen, Struktur, Skills
├── 05. Go-Live/            # Ablauf fuer eine Veroeffentlichung
├── tools/                  # Render-, Mess- und Pruefwerkzeuge
├── qa_screenshots/         # Entwurfsgeschichte: Proofs, Vergleichsboegen
├── print/                  # Druck-PDFs (Design 58, 702 Seiten)
│   └── archive/            # aelterer Build, 696 Seiten
├── source/                 # amtliche Originaldokumente
├── .github/                # Vorlagen, CI und Projekt-Skills
├── AGENTS.md               # Leitlinien fuer KI-Agenten
├── CLAUDE.md / GEMINI.md   # Verweise auf AGENTS.md
├── project-status.json     # Stand und offene Punkte
├── CHANGELOG.md
├── README.md / README.de.md
└── LICENSE
```

### Die Druck-PDFs

| Datei | Seiten | Stand | Status |
| :--- | :--- | :--- | :--- |
| `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` | 702 | 09.12.2026 | **aktuell**, Design 58, verkleinert fuer das Repository |
| `print/Grundkenntnistest-Zuerich-Karten-V58.pdf` | 702 | 09.12.2026 | aktuell, volle Aufloesung, nur lokal |
| `print/Grundkenntnistest-Zuerich-Karten-V28.pdf` | 702 | 11.10.2026 | veraltet, Design 28 ohne Kartenbanner |
| `print/archive/Grundkenntnistest-Zuerich-Karten-v28-696-seiten-veraltet.pdf` | 696 | 06.10.2026 | veraltet, 3 Karten fehlen |

Die aktuelle Druck-PDF zeigt das Standarddesign **58 (Mosaik)** mit einem Banner pro Karte.
Erzeugt wird sie mit `tools/print-pdf.mjs` (siehe Werkzeuge).

Die aeltere Datei bleibt als Entwurfsgeschichte erhalten. Nicht zum Drucken verwenden.

---

## Datenformat

Jede Karte ist **eine Zeile** in `src/data/*.js`, Felder getrennt durch `|`:

```text
Abschnitt|Ebene|Frage|a|b|c|d|IndexDerRichtigenAntwort[|img]
```

| Feld | Beispiel | Bedeutung |
| :--- | :--- | :--- |
| 0 | `1.1` | Abschnitt |
| 1 | `BUND` | Ebene: `BUND`, `KANTON`, `GEMEINDE` |
| 2 | `Die Schweiz ist neutral. Was heisst das?` | Frage |
| 3-6 | `Sie unterzeichnet keine...` | Antwortoptionen a-d |
| 7 | `2` | Index der richtigen Antwort, 0-3 |
| 8 | `img` | optional: Bildfrage |

Verteilung auf die Dateien:

| Datei | Abschnitt | Karten |
| :--- | :--- | :--- |
| `01-demokratie-bund.js` | 1.1 | 99 |
| `02-demokratie-kanton.js` | 1.2, 1.3 | 28 |
| `04-sozialstaat-bund-a.js` | 2.1 | 26 |
| `05-sozialstaat-bund-b.js` | 2.1, 2.2, 2.3 | 55 |
| `08-geschichte-bund-b-kanton.js` | 3.1, 3.2 | 48 |
| `09-geografie-bund.js` | 4.1, 4.2 | 48 |
| `11-kultur-bund.js` | 5.1, 5.2 | 46 |

---

## Daten pruefen

Der Skill `verify-quiz-cards` prueft die Kartendaten **Wort fuer Wort** gegen das
Original-PDF. Voraussetzung: Python 3 mit `pymupdf`.

```powershell
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source source.json --deck src/data
```

**Stand des Repos:**

```text
Original : 350 Datensaetze
Karten   : 350 Zeilen
Abweichungen: 0   Hinweise: 15
```

Die 15 Hinweise betreffen die drei Bildfragen (Karten 55, 110, 289): im Original stehen
dort nur Bilder, die Karten enthalten stattdessen eigene Beschreibungstexte. Diese drei
Karten sind daher **nicht woertlich verifizierbar**.

---

## Designrichtungen

`variants.css` enthaelt **58 Designrichtungen**, waehlbar ueber `?v=1` bis `?v=58`.
Standard ist **58 (Mosaik)** - mit einem eigenen Banner pro Karte und weisser Rueckseite.

| Runde | Richtungen | Charakter |
| :--- | :--- | :--- |
| 1 | 1-10 | Mitternacht, Bauhaus, Herbarium, Brutal, Neon, Diner, Blueprint, Washi, Zine, Alpines |
| 2 | 11-20 | Memphis, Kinogold, Terminal, Sakura, Kaese-Pop, Vapor, Postkarte, Kobalt, Gelb-Kontrast, Lavendel |
| 3 | 21-30 | Zueriblau, Nachtblau, Tram, Aktenkarte, Seeblau, Mincho, Gitter, **Velo**, Kompakt, Leuchtturm |
| 4 | 31-40 | Heraldik: Wappenschild, Zuerileuen, See und Alpen, Strassenbahn, Grossmuenster, Uetliberg, Polyterrasse, Zurich-Dreieck, Kiesel, Bahnhof |
| 5 | 41-50 | Velo-Feinschliff: Schatten, Nacht, Rotkopf, Kontur, Block, Wechsel, Rund, Haarlinie, Verlauf, Kante |
| 6 | 51-53 | Bildbasiert mit H3-generierten Grafikbändern: Linolschnitt, Aquarell, Risographie |
| 7 | 54-58 | Bildbasiert, Vorderseite nach 51/52, Rueckseite nach 51: Papierschnitt, Bauhaus, Kupferstich, Scherenschnitt, Mosaik |

`?v=0` zeigt das Grunddesign aus `style.css` (Swiss International Style, Helvetica,
mit KI-Bildband am unteren Kartenrand).

Richtung 28 blendet den Bildband aus und nutzt **Poppins**; alle uebrigen Schriften in
`assets/fonts/` gehoeren zu den anderen Richtungen.

Die Richtungen **51-58** sind die bildbasierten Entwuerfe: jede hat einen eigenen
Satz von sechs KI-generierten Grafikbaendern in `src/assets/explore/`
(Linolschnitt, Aquarell, Risographie, Papierschnitt, Bauhaus, Kupferstich,
Scherenschnitt, Mosaik). Die Bander werden ueber `VARIANT_ART` in
`deck.js` zugeordnet. Proofs liegen in `qa_screenshots/variants6-h3/` und `qa_screenshots/variants7-h3/`.

Die Richtung **58 (Mosaik)** ist der Standard und nutzt **ein eigenes Banner pro Karte**:
`src/assets/banners/banner-001.jpg` bis `banner-350.jpg`, erzeugt mit dem MiniMax-Bildmodell H3
(Format 3:1). Das Motiv richtet sich nach dem Thema der Frage; die Zuordnung steht in
`src/banners.js` (erzeugt von `tools/build-banner-map.mjs`). Karten ohne eigene Datei fallen
auf das Kapitel-Banner zurueck. Die Prompts stehen in `tools/banner-prompts.json`.

**Stand:** alle 350 Banner sind erzeugt. Die Karten 1-34 stammen aus Einzelbildern (1K), die Karten
35-350 aus Blaettern mit je neun Bannern (4K), die `tools/generate-banner-sheets.mjs` erzeugt und `tools/slice-sheet.py` zuschneidet.

Vergleichsboegen aller Richtungen liegen in `qa_screenshots/`.

---

## Werkzeuge

Alle Werkzeuge in `tools/` steuern einen **Chrome mit Remote-Debugging auf
Port 9222** (ueberschreibbar mit `CDP_PORT`).

```powershell
# Chrome mit CDP starten
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
```

| Werkzeug | Zweck |
| :--- | :--- |
| `shot.mjs` | Seite laden, PNG- und PDF-Export (`Page.printToPDF`, `preferCSSPageSize`) |
| `print-pdf.mjs` | erzeugt die Druck-PDF und wartet vorher auf Schriften und alle Banner |
| `variants.mjs` | rendert dieselbe Karte in allen Designrichtungen |
| `check-align.mjs` | prueft, ob Kopf- und Fusszeile auf Vorder- und Rueckseite gleich hoch sitzen |
| `probe.mjs` | Diagnose: misst, ob der Autofit eine Karte korrekt schrumpft |
| `sheet.py` | baut Vergleichsboegen aus Varianten-PNGs (Pillow) |
| `pdfchk.py` | prueft Seitenzahl, Format und Kartennummern einer fertigen PDF |
| `pdf-small.py` | schreibt die verkleinerte Kopie der Druck-PDF fuer das Repository |
| `check-cards.mjs` | prueft, ob eine Kartenflaeche ueber den Satzspiegel hinauslaeuft |
| `dumptext.py` | gibt den Text einzelner PDF-Seiten aus |
| `fetch_fonts.py` | laedt die Schriften von Google Fonts nach `assets/fonts/` |

Beispiel - PDF neu erzeugen:

```powershell
node tools/print-pdf.mjs "file:///C:/dev/grundkenntnistest-zurich/src/index.html" print/Grundkenntnistest-Zuerich-Karten-V58.pdf
```

`check-align.mjs` schreibt sein Ergebnis nach `align.json`; der Bericht ist
generiert und deshalb in `.gitignore` ausgenommen.

---

## Bekannte Einschraenkungen

Diese Punkte sind bekannt und noch nicht behoben:

1. **Hintergrundtexte auf den Rueckseiten sind haeufig falsch.** `explain.js` ordnet
   jedem Text ueber eine reine Teilstring-Suche ein Stichwort zu. Das trifft oft daneben:
   117 Karten erhalten denselben Text ueber das Stichwort `stimmen` (das auch in
   *abstimmen* und *bestimmen* steckt), 61 Karten einen zweiten ueber `ausland`.
   Zusammen sind das **178 von 350 Karten (51 %)** mit einem sachlich nicht passenden
   Text, weitere **29 Karten** haben gar keinen. Nur 75 der 142 Texte werden ueberhaupt
   verwendet. Die ausgelieferte PDF enthaelt diesen Fehler.
2. **Drei Bildfragen** (Karten 55, 110, 289) sind nicht woertlich pruefbar, weil im
   Original nur Bilder stehen.
3. **Kein Ausschiessen** auf A4-Boegen, siehe [Drucken](#drucken).
4. **Die Werkzeuge sind nicht parametrisierbar:** `probe.mjs` nutzt fest Port 9222,
   `pdfchk.py` erwartet einen festen Dateinamen als Vorgabe.

---

## Releases

Das Projekt folgt [Semantic Versioning](https://semver.org/). Ein Tag `vX.Y.Z` erzeugt
das GitHub-Release: Der Workflow `.github/workflows/release.yml` uebernimmt die Hinweise
aus dem passenden CHANGELOG-Abschnitt und haengt die verkleinerte Druck-PDF an.

| | |
| :--- | :--- |
| **Releases** | [github.com/LegendaryLionMan/grundkenntnistest-zurich/releases](https://github.com/LegendaryLionMan/grundkenntnistest-zurich/releases) |
| **Druck-PDF** | die Datei in voller Aufloesung (233 MB) wird von Hand angehaengt |
| **Ablauf** | [05. Go-Live/RELEASE.md](05.%20Go-Live/RELEASE.md) |

---

## Quellen und Lizenzen

- **Fragen und Antworten:** Kanton Zuerich, Direktion der Justiz und des Innern,
  Gemeindeamt, Abteilung Einbuergerungen
- **Hintergrundtexte:** Stadt Zuerich, Stadtkanzlei, Lernbroschuere Dezember 2024
- **Schriften:** Google Fonts, SIL OFL 1.1 bzw. Apache 2.0 (Special Elite)
- **Grafiken:** KI-generiert

Vollstaendige Herkunft, Download-Links und Lizenzen:
**[04. Documentation/SOURCES.md](04.%20Documentation/SOURCES.md)**

Der eigene Code steht unter der [MIT-Lizenz](LICENSE). Die amtlichen Dokumente in
`source/` und die daraus uebernommenen Texte fallen **nicht** darunter.
