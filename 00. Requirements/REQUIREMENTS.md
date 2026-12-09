# Anforderungen

Was das Kartenspiel leisten muss und was dabei nicht verhandelbar ist. Die
Kurzfassung steht in [AGENTS.md](../AGENTS.md), die Herkunft der Inhalte in
[SOURCES.md](../04.%20Documentation/SOURCES.md).

## Inhalt

- Alle 350 Fragen des kantonalen Grundkenntnistests im Einbuergerungsverfahren
  des Kantons Zuerich, in der Reihenfolge des Originals.
- Je Karte: Frage, vier Antwortoptionen, richtige Antwort, Abschnitt und Ebene.
- Der Wortlaut ist woertlich aus `source/grundkenntnistest-fragen.pdf`
  uebernommen. Bei einer Abweichung ist die Karte falsch, nicht das Original.
- Drei Bildfragen (Karten 55, 110, 289) zeigen im Original nur Bilder; die
  Karten ergaenzen sie um einen eigenen Beschreibungstext.

## Form

- Reines HTML/CSS/JS, kein Build-Schritt, keine Abhaengigkeiten, kein Framework.
- `src/index.html` laesst sich per Doppelklick oeffnen.
- Vorderseite: Frage mit vier Optionen. Rueckseite: richtige Antwort und ein
  kurzer Hintergrundtext.
- Eine Anleitungskarte mit der Nummer 00 erklaert den Spielablauf.

## Druck

| | |
| :--- | :--- |
| Nettoformat | 63,5 x 88,9 mm |
| Beschnitt | 3 mm rundum |
| Seitenformat | 69,5 x 94,9 mm |
| Eckenradius | 3 mm |
| Seiten pro Karte | 2 (Vorder- und Rueckseite) |
| Seiten gesamt | 702 |

- Kopf- und Fusszeile duerfen nicht mit dem Autofit skalieren. `.hd` und
  `.ft` setzen `--fit:1`, sonst wandern die Zeilen auf Vorder- und
  Rueckseite auseinander.
- Die fertige PDF liegt in `print/`.

## Design

- Standard ist Richtung 58 (Mosaik) mit einem Banner pro Karte.
- 58 Designrichtungen, gekapselt ueber `body[data-v="N"]` in
  `src/variants.css`.
- Richtungsspezifisches CSS gehoert in `variants.css`, nicht in
  `style.css`.

## Rechte

Die amtlichen PDFs in `source/` und die daraus uebernommenen Texte stehen
nicht unter der MIT-Lizenz dieses Repositories. Sie nicht veraendern, nicht
umbenennen und nicht als eigenes Material ausgeben.
