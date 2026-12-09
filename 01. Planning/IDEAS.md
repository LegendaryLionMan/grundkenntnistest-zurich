# Offene Ideen

Vorhaben, die noch nicht umgesetzt sind. Erledigte Punkte gehoeren in den
[CHANGELOG](../CHANGELOG.md), der aktuelle Stand in
[project-status.json](../project-status.json).

## Hintergrundtexte der Rueckseiten neu zuordnen

`src/explain.js` ordnet die Hintergrundtexte ueber eine Teilstring-Suche zu
und trifft oft daneben: 178 von 350 Karten erhalten einen sachlich nicht
passenden Text, 29 Karten gar keinen. Die Zuordnung muss pro Kartennummer
erfolgen statt ueber Stichworte. Das ist eine inhaltliche Aufgabe, keine
Layoutkorrektur, und braucht danach eine neue Druck-PDF.

## Ausschiessen auf A4-Boegen

Die Druck-PDF enthaelt eine Karte pro Seite im Format 69,5 x 94,9 mm. Fuer den
Druck auf A4 fehlt ein Ausschiessbogen, der mehrere Karten pro Blatt setzt.
