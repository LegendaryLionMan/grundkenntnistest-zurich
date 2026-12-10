# Go-Live und Releases

Ablauf fuer eine neue Veroeffentlichung. Der aktuelle Stand steht in
[project-status.json](../project-status.json).

## Versionierung

Das Projekt folgt [Semantic Versioning](https://semver.org/):

| Sprung | Beispiele |
| :--- | :--- |
| **Patch** `1.0.x` | Fehler in Layout, Werkzeugen oder Dokumentation; Kartenbestand unveraendert |
| **Minor** `1.x.0` | neue Designrichtung, neue Werkzeuge, neue Dokumente |
| **Major** `x.0.0` | Aenderung am Kartenbestand, an der Druckgeometrie oder am Datenformat |

Die Version steht an zwei Stellen: als `## [vX.Y.Z] - JJJJ-MM-TT` im
[CHANGELOG](../CHANGELOG.md) und als `version` in `project-status.json`.

## 1. Pruefen

- [ ] `verify_cards.py` meldet `Abweichungen: 0` und `zugeordnet: 350/350`
- [ ] `check-cards.mjs` meldet keinen Ueberlauf
- [ ] `check-align.mjs` meldet `"bad": []`
- [ ] die CI ist gruen

## 2. Druck-PDF erzeugen

```powershell
node tools/print-pdf.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html print/Grundkenntnistest-Zuerich-Karten-V58.pdf
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf
python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Die grosse PDF bleibt lokal, die kleine geht ins Repository.

## 3. Version festhalten

- [ ] im CHANGELOG `[Unreleased]` in `## [vX.Y.Z] - JJJJ-MM-TT` umbenennen
- [ ] `project-status.json`: `version` und `updated` anpassen
- [ ] committen und pushen

## 4. Release ausloesen

```powershell
git tag v1.1.0
git push origin v1.1.0
```

Der Workflow `.github/workflows/release.yml` legt daraufhin das GitHub-Release an:

- Titel: der Tag
- Hinweise: der Abschnitt `## [vX.Y.Z]` aus dem CHANGELOG
- Anhang: `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf`

Findet der Workflow keinen passenden CHANGELOG-Abschnitt, bricht er ab, damit kein
Release ohne Hinweise entsteht.

## 5. Druck-PDF anhaengen

Die Druck-PDF in voller Aufloesung (234 MB) liegt nicht im Repository. Sie wird von
Hand an das Release angehaengt, damit sie heruntergeladen werden kann, ohne das
Repository zu belasten.
