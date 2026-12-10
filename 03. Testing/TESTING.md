# Pruefen

Jede Aenderung wird geprueft, bevor sie ins Repository geht. Die CI fuehrt die
Datenpruefung und einen Syntaxcheck aus; die Layoutpruefungen brauchen einen
Browser und laufen deshalb lokal.

## Kartendaten

```powershell
python .github/skills/verify-quiz-cards/scripts/extract_source.py source/grundkenntnistest-fragen.pdf --out source.json
python .github/skills/verify-quiz-cards/scripts/verify_cards.py --source source.json --deck src/data
```

Erwartet: `zugeordnet: 350/350` und `Abweichungen: 0`. Der Pruefer beendet
sich mit Exit-Code 1, sobald er eine Abweichung findet. Die 15 Hinweise zu den
drei Bildfragen (Karten 55, 110, 289) sind erwartet und kein Fehler.

Ein gruener Lauf allein genuegt nicht: die Zahl der zugeordneten Datensaetze
muss der Zahl im Original entsprechen. Zum Test eine Karte absichtlich falsch
einfraerben und pruefen, ob der Pruefer es meldet.

## Layout

Alle `tools/*.mjs` brauchen einen Chrome mit Remote-Debugging auf Port 9222
(`CDP_PORT` ueberschreibt):

```powershell
chrome --headless=new --remote-debugging-port=9222 --disable-gpu about:blank
node tools/check-cards.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html
node tools/check-align.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html
```

- `check-cards.mjs` meldet Kartenflaechen und innere Kaesten, deren Inhalt ueber
  den Satzspiegel hinauslaeuft (Hoehe und Breite). `N=350` prueft den ganzen Satz,
  `VL=58,0,31` mehrere Richtungen. Das Werkzeug wartet, bis die angeforderte
  Richtung geladen und angepasst ist.
- `check-align.mjs` vergleicht die Hoehe von Kopf- und Fusszeile auf Vorder-
  und Rueckseite; erwartet wird `"bad": []`. `VL=58,0,31` prueft mehrere
  Richtungen, `N=350` den ganzen Satz (Standard). Bei mehreren Richtungen ist der
  Bericht eine Liste mit Feld `v`.

## Kontraste

```powershell
node tools/contrast-check.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html measure all
```

Gemessen wird an den gerenderten Pixeln: die Karte wird zweimal fotografiert, einmal
mit und einmal ohne Text. Wo sich die Bilder unterscheiden, liegt ein Glyphenpixel;
dort zaehlt das Pixel des zweiten Bildes als Hintergrund. Damit zaehlen Verlaeufe,
Muster, Bilder und Pseudo-Elemente mit, die eine reine CSS-Analyse uebersieht.
Zusaetzlich meldet das Werkzeug Zeichen, die gar nicht sichtbar sind (gleiche Farbe
wie der Hintergrund, verdeckt oder abgeschnitten). Eine Hintergrundfarbe zaehlt
erst, wenn mindestens 2 % der Glyphenpixel (und wenigstens 12) darauf liegen.

Erfasst wird jedes Element mit eigenem Text auf allen vier Kartenseiten
(Vorderseite, Rueckseite, Anleitungskarte und deren Rueckseite), nicht nur das
erste Element einer festen Selektorliste. Jede Fundstelle bekommt einen eigenen
Selektor; eine Regel gilt nur dann fuer eine ganze Gruppe, wenn der Gruppenselektor
genau die Textelemente dieser Gruppe trifft.

Der Bericht nennt je Richtung die Textelemente unter der WCAG-AA-Grenze (4,5:1, bei
grosser Schrift 3:1) und die gewaehlte Korrektur. Reicht die Textfarbe nicht aus,
wird der Traeger angepasst (Chip, Platte, eigene Flaeche, ganz zuletzt ein
dekoratives Pseudo-Element); geht beides nicht oder wollen zwei Stellen denselben
Selektor unterschiedlich faerben, meldet das Werkzeug "manuell". Zwei Faelle werden
immer nur gemeldet, nie automatisch korrigiert, weil die Quelle angepasst werden
muss: Text in Pseudo-Elementen (`content:"…"`) und Text, dessen Farbe ein
Inline-Stil setzt (eine generierte Regel gewinnt dagegen nicht). Der Modus `fix`
schreibt die Korrekturregeln nach `contrast-fix.css`; sie werden von Hand an
`src/variants.css` angehaengt. `CC_DEBUG=1` gibt je Fundstelle die gemessenen
Hintergrundfarben aus.

Nach dem Anhaengen immer `measure all` laufen lassen. Eine Korrektur veraendert
die Messung selbst (die Glyphenmaske haengt an der Textfarbe), deshalb bleiben
manchmal wenige Stellen knapp unter der Grenze; sie werden mit
`fix <Richtungen>` auf dem korrigierten Stand nachgezogen und hinter den Block
gehaengt. Erwartet wird am Ende `Richtungen mit Korrekturen: 0 von 59`.

## Druck-PDF

```powershell
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Erwartet: 702 Seiten, 69,5 x 94,9 mm, Kartennummern 1 bis 350 ohne Luecken.
Die Nummern 1 bis 350 erscheinen zweimal, einmal auf der Vorder- und einmal auf
der Rueckseite. Der Exit-Code ist 1, wenn etwas abweicht. Ohne Argument prueft
das Werkzeug die verkleinerte PDF im Repository.

## Verkleinerte PDF

```powershell
python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Bilder ueber 400 dpi werden auf 200 dpi heruntergerechnet, Text und Geometrie
bleiben unveraendert. Gedruckt wird immer die grosse PDF.

## Hintergrundtexte und Banner

```powershell
node tools/check-content.mjs
```

Erwartet: 350 Karten, 350 mit Hintergrundtext, 202 Texte alle verwendet, 350 Banner
mit vorhandener Datei. Der Exit-Code ist 1 bei Problemen.

## Quiz-App

Die Testreihen der Quiz-App (`pwtest.mjs`, `uitest.mjs`, `uiextra.mjs`) brauchen
Playwright und liegen deshalb nicht im Repository, sondern lokal in `tools/.demo/`.
`play/pages.js` laesst sich mit `tools/build-pages.py` aus dem Original-PDF neu
erzeugen (Voraussetzung: `source.json` aus `extract_source.py`).

## Was die CI prueft

- Kartendaten gegen das Original (Python 3.12, PyMuPDF)
- Syntax von `src/deck.js`, `src/explain.js`, `src/banners.js`,
  `src/data/*.js`, `tools/*.mjs` und `play/*.js` mit `node --check`
- Hintergrundtexte und Banner mit `tools/check-content.mjs`
- die Druck-PDF mit `tools/pdfchk.py`
