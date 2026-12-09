# Bekannte Fehler

Offene Punkte, die bekannt und noch nicht behoben sind. Erledigte Punkte stehen
im [CHANGELOG](../CHANGELOG.md).

## Hintergrundtexte der Rueckseiten sind haeufig falsch

`src/explain.js` ordnet die Hintergrundtexte ueber eine reine Teilstring-Suche
zu. 178 von 350 Karten (51 %) erhalten dadurch einen sachlich nicht passenden
Text, 29 Karten gar keinen. Eine korrekte Zuordnung muesste pro Kartennummer
erfolgen. Betroffen ist die Rueckseite der Karten in der Druck-PDF.

## Kein Ausschiessen auf A4-Boegen

Die Druck-PDF enthaelt eine Karte pro Seite. Ein Ausschiessbogen fuer A4 fehlt.

## Kein Fehler

Die 15 Hinweise des Pruefers (`verify_cards.py`) zu den Karten 55, 110 und 289
sind erwartet: im Original stehen dort nur Bilder, die Karten ergaenzen sie um
einen eigenen Beschreibungstext.
