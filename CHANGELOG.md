# Changelog

All notable changes to **Grundkenntnistest Zuerich - Kartenspiel** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- **Quiz-App** in `play/`: dieselben 350 Fragen als Multiple-Choice-Quiz im Browser
  (deutsche Oberflaeche, kein Konto, Sitzung nur im Speicher). Dokumentiert in
  README, Handbuch und Modulkarte.
- `tools/check-content.mjs`: prueft ohne Browser, dass jede Karte einen gueltigen
  Hintergrundtext und eine vorhandene Banner-Datei hat; laeuft in der CI.
- `tools/build-pages.py`: erzeugt `play/pages.js` aus dem Original-Fragenkatalog.
- `_OLD/`: Stand der 25 geaenderten Dateien vor dieser Revision (Commit `efa6a58`),
  darunter die vorherige verkleinerte Druck-PDF. Nur als Referenz, siehe `_OLD/INFO.md`.

### Changed
- **Druck-PDFs V58 neu erzeugt:** `print/Grundkenntnistest-Zuerich-Karten-V58.pdf`
  (233,8 MB) und `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` (19,9 MB),
  je 702 Seiten, 69,5 x 94,9 mm, mit `tools/pdfchk.py` geprueft.
- **Kontrastmessung:** `tools/contrast-check.mjs` erfasst jetzt jedes Element mit
  eigenem Text auf allen vier Kartenseiten (vorher nur das erste Element einer
  festen Selektorliste) und meldet Text in Pseudo-Elementen sowie Text mit
  Inline-Farbwert, ohne ihn automatisch zu korrigieren.
- **Richtung 30:** Anleitungskarte und ihre Rueckseite bleiben im dunklen Teil des
  Verlaufs; der helle Anteil trug weder weisse noch gelbe Schrift (4,15:1).
- **Richtung 16:** die Anleitungskarte endet in einem dunkleren Magenta, damit die
  weisse Schrift der Bereiche die Grenze erreicht (vorher 3,94:1).
- **Richtung 19:** das Warnband ist auf der Anleitungskarte schmaler, damit die
  zweite Spalte der Bereiche nicht in die Streifen laeuft.
- **Rueckseite der Anleitungskarte:** die Zeile «Kanton Zürich …» hat ihren
  Farbwert als Klasse `.rbsub` in `src/style.css` statt im Inline-Stil von
  `src/deck.js`; nur so greifen die Kontrastkorrekturen.
- **Hintergrundtexte korrigiert:** Text 85 (Karte 321) «Der Sage nach» statt
  «Der Sagesage nach»; Text 105 (Karte 269) «Monte-Rosa-Massiv» statt
  «Monte-Massa-Verbund»; Text 106 (Karte 273) beschreibt den Foehn als warmen,
  trockenen Fallwind auf der Alpennordseite.
- **Hintergrundtext 58 ergaenzt** (Karten 139, 145, 147, 175, 239): nennt neben
  dem ordentlichen Rentenalter 65 die Uebergangsregelung fuer Frauen (2026:
  Referenzalter 64 Jahre und 6 Monate, Jahrgang 1962). Die Antwort auf Karte 175
  bleibt woertlich wie im Original-PDF; Quellen in `04. Documentation/SOURCES.md`.
- **Kartenseite:** der ganze Satz wird beim Laden einmal aufgebaut. Ein Wechsel
  des Filters haengt die fertigen Karten nur noch um und nummeriert sie neu, ohne
  sie erneut zu rendern oder anzupassen (gemessen 45 bis 204 ms pro Wechsel).
- **Quiz:** laedt beim Anzeigen einer Karte bereits das Banner und die
  Antwortbilder der naechsten Karte, damit beim Klick auf «Weiter» nichts
  nachgeladen werden muss.
- **Kontraste:** `--grey-60` ist dunkler (5,3:1 auf Weiss), neu `--grey-70` fuer
  Text auf dunklem Grund; das Gold der Richtung 58 ist fuer Text dunkler
  (`#86650F`, 5,4:1). Die Quiz-App nutzt dasselbe dunklere Gold.
- **Ausrichtung (Regel 5):** die Fusszeile steht in allen 59 Richtungen auf Vorder-
  und Rueckseite gleich hoch (Grunddesign, 31-40, 51-57).
- **Autofit:** prueft jetzt auch waagerechten Ueberlauf, damit lange Woerter nicht
  mehr am Kartenrand abgeschnitten werden.
- **Kopfleiste:** bleibt auf Telefonen und im Querformat nicht mehr kleben.
- `tools/pdfchk.py` prueft ohne Argument die verkleinerte PDF im Repository, zaehlt
  Vorder- und Rueckseite getrennt und endet mit Exit-Code 1 bei Abweichungen.
- `tools/check-cards.mjs` prueft mit `N=350` den ganzen Satz, misst auch die inneren
  Kaesten und die Breite und wartet auf die angeforderte Richtung.
- Die CI prueft zusaetzlich `play/*.js`, die Hintergrundtexte und Banner sowie die
  Druck-PDF.

### Fixed
- **Kontraste:** Text, der vorher gar nicht gemessen wurde (Antwortoptionen B-D,
  zweite Modi-Zeile, Bereiche 2-5, Rueckseite der Anleitungskarte), wird jetzt
  geprueft. Die Korrekturregeln stehen als erzeugter Block am Ende von
  `src/variants.css` und werden mit `tools/contrast-check.mjs` neu erzeugt.
- **Richtung 14:** das Siegelzeichen auf der Karte erreichte nur 4,42:1.
- **Quiz:** schnelles Antworten per Zifferntaste und Enter innerhalb der Wendezeit
  zeigte auf der naechsten Karte einen fokussierten «Weiter»-Knopf; der Zeitgeber
  ist jetzt an Karte und Runde gebunden.
- **Quiz:** gesperrte Knoepfe sehen gesperrt aus; Optionen sind nach dem Antworten
  wirklich gesperrt, die Karte bleibt trotzdem wendbar; das Wenden hat einen
  eigenen Knopf statt einer Rolle auf der Karte; der Fokus geht auf das Resultat;
  die Anzahl-Knoepfe melden `aria-pressed`; Zifferntasten mit Strg/Alt/Cmd werden
  nicht mehr abgefangen; «Runde beenden» fuehrt zurueck zur Auswahl.
- **Kartenseite:** der Hinweis nennt wieder 58 Designrichtungen und den Standard 58;
  «Beschnitt zeigen» heisst jetzt «Beschnittlinie zeigen», und der Hinweis erklaert,
  dass der Beschnitt immer gedruckt wird; die Seite hat eine Beschreibung und einen
  `<noscript>`-Hinweis.
- `src/fonts.css` enthaelt Oswald nur noch einmal; `tools/fetch_fonts.py` schreibt
  nach `src/` statt ins Repository-Root.
- `.minimax/` steht in `.gitignore`.

### Removed
- Fuenf unbenutzte Hintergrundtexte aus `src/explain.js`; die Texte aller 350 Karten bleiben unveraendert.

## [v1.1.1] - 2026-12-09

### Changed
- **Hintergrundtexte der Rueckseiten neu zugeordnet:** `src/explain.js` ordnet die
  Texte jetzt pro Kartennummer zu (`window.EXPLAIN_CARD`), von Hand geprueft - ein
  Text erscheint nur, wenn er sachlich zur Frage passt. Die automatische
  Stichwort-Suche ist entfernt. Alle 350 Karten tragen jetzt einen passenden Text
  (vorher 178 Karten mit unpassendem Text, 29 ohne Text).
- **Bildfragen zeigen die Original-Abbildungen:** Die Karten 55, 110 und 289
  verwenden die Bilder aus `source/grundkenntnistest-fragen.pdf`
  (`src/assets/source/`) als Antwortoptionen; auf der Rueckseite zeigt die
  Antwortplatte das richtige Bild.
- **Anleitungskarte (Nr. 00):** keine Minikarten mehr auf dem Grafikband und keine
  Fusszeile; unter «Modi» steht «Team» in der zweiten Zeile.
- **README:** Kapitel «Known limitations» / «Bekannte Einschraenkungen» entfernt,
  neue Kartenbeispiele (Bildfrage), Hinweise an den neuen Stand angepasst.

### Fixed
- **Druck-PDF neu erzeugt** mit den korrigierten Rueckseitentexten und den
  Bildfragen-Abbildungen (702 Seiten, 69,5 x 94,9 mm).

## [v1.1.0] - 2026-12-09

### Changed
- **Neuer Hauptordner `grundkenntnistest-zurich`** mit eigenem Git-Repository.
- **Struktur an die Konventionen des Casio-Projekts angepasst:** `src/` (Anwendung),
  `04. Documentation/` (Herkunft, Anwendungsdoku), `tools/` (Werkzeuge),
  `qa_screenshots/` (Proofs), `.github/skills/` (Projekt-Skills),
  `print/archive/` (alter Build).
- **Anleitungskarte (Nr. 00) ueberarbeitet:** AUFBAU-Abschnitt, Formatangabe und
  Einleitungssatz entfernt; Spielablauf und Bereiche als zweispaltige Listen mit
  Nummern; zwei Minikarten (Frage/Loesung) liegen auf dem Grafikband. Der Text wird
  nicht mehr vom Autofit verkleinert (vorher 4,4 pt, jetzt 6,4 pt).
- **Fusszeile der Anleitungskarte:** das Band ist jetzt 18 mm hoch wie auf den
  Fragenkarten. Dadurch sitzt die Fusszeile auf gleicher Hoehe wie auf allen anderen
  Karten und auf beiden Seiten der Karte 00.
- **Rueckseite der Anleitungskarte:** sie traegt dasselbe Grafikband wie die
  Vorderseite; die Fusszeile lautet `Grundkenntnistest / Anleitung`.
- **Die Haupt-README ist englisch:** `README.md` (englisch) und
  `README.de.md` (deutsch), mit Sprachumschalter in beiden Fassungen.
- **Projektstruktur:** nummerierte Ordner `00. Requirements` bis `05. Go-Live`,
  `project-status.json`, `CLAUDE.md` und `GEMINI.md` als Verweise auf `AGENTS.md`;
  `docs/` ist nach `04. Documentation/` verschoben.
- **Standarddesign ist jetzt 58 (Mosaik)** statt 28 (Velo), mit **weisser Rueckseite**;
  Platte und Grafikband bleiben farbig.

### Added
- **Ein Banner pro Karte:** H3-Banner in `src/assets/banners/` (3:1), deren Motiv dem
  Thema der Frage folgt. Zuordnung in `src/banners.js`, Prompts in
  `tools/banner-prompts.json`. **Alle 350 erzeugt**; die Karten 35-350 stammen aus Blaettern
  mit je neun Bannern (4K), erzeugt von `tools/generate-banner-sheets.mjs` und zugeschnitten von `tools/slice-sheet.py`.
- Werkzeuge `tools/build-banner-prompts.mjs`, `tools/generate-banners.mjs`, `tools/generate-banner-sheets.mjs`, `tools/slice-sheet.py`, `tools/print-pdf.mjs`,
  `tools/build-banner-map.mjs` und `tools/check-cards.mjs`.
- Skill `.github/skills/generate-card-banners`.
- **Verkleinerte Druck-PDF fuer das Repository:**
  `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` (19,9 MB, 702 Seiten),
  erzeugt von `tools/pdf-small.py`. Die Druck-PDF in voller Aufloesung (234 MB)
  bleibt lokal, weil GitHub keine Dateien ueber 100 MB annimmt.
- **Release-Prozess:** `.github/workflows/release.yml` erzeugt aus einem Tag
  `vX.Y.Z` ein GitHub-Release mit den Hinweisen aus dem passenden CHANGELOG-Abschnitt
  und der verkleinerten Druck-PDF als Anhang. Der Ablauf steht in
  `05. Go-Live/RELEASE.md`.
- **GitHub-Vorlagen und CI:** Issue- und Pull-Request-Vorlagen,
  `.github/CONTRIBUTING.md` und `.github/workflows/ci.yml` (Datenpruefung gegen
  das Original und Syntaxcheck der Skripte).

### Fixed
- **Druck-PDF in Design 58:** `print/Grundkenntnistest-Zuerich-Karten-V58.pdf` (702 Seiten, 69,5 x 94,9 mm, ein Banner pro Karte), erzeugt mit `tools/print-pdf.mjs`.
- **Fusszeile in Richtung 58:** die Rueckseite reservierte 22 mm fuer ein 18 mm hohes Banner, dadurch sass die Fusszeile 4 mm zu hoch. `tools/check-align.mjs` meldet jetzt 0 Abweichungen bei 350 Karten.
- **`tools/pdfchk.py` erkennt die Kartennummern von Design 58** (`01 /350`).
- **Design 58, BUND auf der Vorderseite:** gleiches Gold wie auf der Rueckseite.
- **Design 58, Grafikband auf der Rueckseite:** deckend statt transparent.
- **Design 58, Kartennummer auf der Rueckseite:** gleiches Blau wie vorne.
- **Fusszeile der Anleitungskarte war unsichtbar:** der Text war weiss auf weissem
  Grund gesetzt.
- **Druck-PDF neu erzeugt:** 702 Seiten, 69,5 x 94,9 mm, mit der ueberarbeiteten
  Anleitungskarte.
- **Doppelte Dateinamen in der Banner-Erzeugung:** der Bilddienst benennt Duplikate um (`banner-025 (2).jpg`), und `tools/generate-banners.mjs` speicherte diesen Namen als Schluessel. Die Karten galten dadurch nie als erledigt und wurden in jeder Runde neu erzeugt. Die Schluessel werden jetzt auf den Kartennamen normalisiert.

### Added
- **Fuenf weitere bildbasierte Designrichtungen** `?v=54` (Papierschnitt), `?v=55`
  (Bauhaus), `?v=56` (Kupferstich), `?v=57` (Scherenschnitt) und `?v=58` (Mosaik).
  Sie folgen der Sprache von 51/52 auf der Vorderseite und der von 51 auf der
  Rueckseite und nutzen je sechs neue H3-Grafikbaender in `cardgame/assets/explore/`.
  Proofs in `cardgame/proof/variants7-h3/`.
- **Englische README** [README.md](README.md) fuer internationale Leser, mit
  Sprachumschalter in beiden Fassungen.


### Added
- **Drei bildbasierte Designrichtungen** `?v=51` (Linolschnitt), `?v=52` (Aquarell) und
  `?v=53` (Risographie). Jede nutzt einen eigenen Satz von sechs Grafikbaendern in
  `cardgame/assets/explore/`, erzeugt mit dem MiniMax-Bildmodell H3 (Format 3:1, 2K).
  Proofs in `cardgame/proof/variants6-h3/`.
- `deck.js` ordnet Grafiksaetze ueber `VARIANT_ART` der jeweiligen Richtung zu.


### Fixed
- **Rueckseiten der Richtungen 52-54 hatten einen hellen Grund mit weisser Schrift.**
  Die Vordergrund-Regel `body[data-v="N"] .face` schlug die Grundregel `.back .face`;
  jetzt gilt fuer diese Richtungen `background:var(--ink)` auf der Rueckseite.
- **Die Spielanleitung war in den Bildrichtungen 51-58 unten abgeschnitten.** Das
  Grafikband belegt 18-20 mm am Kartenrand; jetzt sind Band, Titel und Abstaende
  der Anleitungskarte verkleinert, sodass der Text vollstaendig sichtbar bleibt.

### Bekannt, aber noch nicht behoben
- **Hintergrundtexte auf den Rueckseiten sind haeufig falsch.** `explain.js` ordnet
  die Texte ueber eine reine Teilstring-Suche zu. 178 von 350 Karten (51 %) erhalten
  einen sachlich nicht passenden Text, 29 Karten gar keinen. Details in
  [README.md](README.md#bekannte-einschraenkungen).
- Kein Ausschiessen der Karten-PDF auf A4-Boegen.

## [v1.0.0] - 2026-12-08

Erste oeffentliche Fassung. Der Kartenbestand selbst ist unveraendert gegenueber dem
Stand vom 11.10.2026.

### Added
- **Kartenspiel mit 350 Fragen** aus dem kantonalen Grundkenntnistest, woertlich
  uebernommen: 1.1 (99), 1.2 (17), 1.3 (11), 2.1 (68), 2.2 (4), 2.3 (9), 3.1 (38),
  3.2 (10), 4.1 (32), 4.2 (16), 5.1 (37), 5.2 (9). Ebenen: Bund 274, Kanton 56,
  Gemeinde 20.
- **Druckfertige PDF** mit 702 Seiten im Format 69,5 x 94,9 mm
  (63,5 x 88,9 mm netto + 3 mm Beschnitt).
- **Renderer** (`deck.js`) mit Filtern nach Bereich und Ebene, Beschnitt- und
  Schnittmarken-Anzeige, waehlbaren Rueckseiten und Autofit, der Kopf- und Fusszeile
  auf Vorder- und Rueckseite auf gleicher Hoehe haelt.
- **50 Designrichtungen** (`variants.css`, `?v=1..50`) samt Vergleichsboegen in
  `cardgame/proof/`.
- **Datenpruefung** `verify-quiz-cards`: Wort-fuer-Wort-Abgleich der Kartendaten
  gegen das Original-PDF. Stand: 350 Datensaetze, 350 Karten, 0 Abweichungen,
  15 Hinweise (drei Bildfragen).
- **Werkzeuge** fuer Render, PDF-Export, Layoutmessung und PDF-Pruefung
  (`cardgame/tools/`).
- **Dokumentation**: README, SOURCES, AGENTS, CHANGELOG, LICENSE.

### Changed
- **Designrichtung 28 (Velo) ist jetzt der Standard.** `index.html` setzt
  `data-v="28"`; damit entspricht die Seite der ausgelieferten PDF. `?v=1..50`
  waehlt weiterhin eine andere Richtung, `?v=0` zeigt das Grunddesign.
- **Druckhinweis in der Oberflaeche korrigiert.** Der alte Text nannte A4, Duplex und
  Seitenflip an der kurzen Kante - das stimmt nicht zur Druckgeometrie
  (`@page{size:69.5mm 94.9mm}`, eine Karte pro Seite). Der Hinweis beschreibt jetzt
  das tatsaechliche Verhalten.

### Fixed
- **`cardgame/README.md` war unlesbar** (716 KB Muelltext) und wurde neu geschrieben.
- **Leere Datei `$null`** im Projektstamm entfernt.

### Notes
- `cardgame/print/Grundkenntnistest-Zuerich-Karten-v28.pdf` ist ein aelterer Build
  mit 696 Seiten (06.10.2026), dem drei Karten fehlen. Er bleibt als Entwurfsgeschichte
  erhalten; die aktuelle Datei liegt in `print/`.
- `align.json` ist ein generierter Pruefbericht und in `.gitignore` ausgenommen.
