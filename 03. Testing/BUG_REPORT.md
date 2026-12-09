# Bekannte Fehler

Keine offenen Fehler. Erledigte Punkte stehen im [CHANGELOG](../CHANGELOG.md).

## Erledigt (v1.1.1)

- **Hintergrundtexte der Rueckseiten waren haeufig falsch:** Die Zuordnung erfolgte
  ueber eine Teilstring-Suche; 178 von 350 Karten erhielten einen sachlich nicht
  passenden Text, 29 keinen. Behoben: `src/explain.js` ordnet die Texte jetzt pro
  Kartennummer zu, von Hand geprueft.
- **Bildfragen ohne Abbildungen:** Die Karten 55, 110 und 289 zeigen jetzt die
  Bilder aus dem Original (`src/assets/source/`) als Antwortoptionen.

## Kein Fehler

Die 15 Hinweise des Pruefers (`verify_cards.py`) zu den Karten 55, 110 und 289
sind erwartet: im Original stehen dort nur Bilder, die Karten ergaenzen sie um
einen eigenen Beschreibungstext und um die Original-Abbildungen.
