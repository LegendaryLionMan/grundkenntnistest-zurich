# Handbuch

Wie das Kartenspiel benutzt und gedruckt wird.

## Karten ansehen

`src/index.html` per Doppelklick oeffnen. Die Seite zeigt alle 350 Karten als
Bogen. Oben laesst sich nach Bereich und Ebene filtern; die Nummern werden
beim Filtern neu vergeben.

| Parameter | Wirkung |
| :--- | :--- |
| `?n=20` | nur die ersten 20 Karten |
| `?v=58` | Designrichtung waehlen (Standard: 58) |
| `?v=0` | Grunddesign ohne Richtung |

## Spielen

Die Anleitungskarte mit der Nummer 00 erklaert den Ablauf: Karten mischen,
Frage vorlesen, umdrehen und pruefen; eine richtige Antwort gibt einen Punkt.

- **Einzel:** eine falsche Karte geht zurueck in den Stapel.
- **Team:** zwei Teams, die Punkte werden addiert.

Jede Karte zeigt oben links die Kartennummer und oben rechts den Abschnitt
(z. B. 1.1) mit der Ebene (BUND, KANTON oder GEMEINDE).

## Quiz

`play/index.html` per Doppelklick oeffnen. Die Quiz-App stellt dieselben 350 Fragen
als Multiple Choice: Kapitel und Anzahl waehlen, antworten, Karte wenden, weiter.
Die Runde lebt nur im Speicher; es gibt kein Konto und keine Speicherung.

| Taste | Wirkung |
| :--- | :--- |
| `1`-`4` | Antwort waehlen |
| `Enter` | weiter zur naechsten Karte |
| Karte antippen | nach dem Antworten zwischen Frage und Antwort wenden |

## Drucken

Die fertige PDF liegt in `print/`:

| Datei | Zweck |
| :--- | :--- |
| `Grundkenntnistest-Zuerich-Karten-V58.pdf` | Drucken, volle Aufloesung, 234 MB |
| `Grundkenntnistest-Zuerich-Karten-V58-klein.pdf` | Blaettern am Bildschirm, 20 MB |

Die grosse PDF ist nicht im Repository. Sie wird mit `tools/print-pdf.mjs` neu
erzeugt; der Ablauf steht in [RELEASE.md](../05.%20Go-Live/RELEASE.md).

## Aufbau der PDF

| Seiten | Inhalt |
| :--- | :--- |
| 1 | Anleitungskarte, Vorderseite |
| 2-351 | Vorderseiten der Karten 1-350 |
| 352-701 | Rueckseiten der Karten 1-350, gleiche Reihenfolge |
| 702 | Anleitungskarte, Rueckseite |

Das Format ist 69,5 x 94,9 mm mit 3 mm Beschnitt, eine Karte pro Seite. Fuer den
Duplex-Druck muessen Vorder- und Rueckseiten zusammengefuehrt werden; ein
Ausschiessbogen auf A4 fehlt noch.
