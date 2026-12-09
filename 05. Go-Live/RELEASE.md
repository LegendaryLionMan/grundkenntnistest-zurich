# Go-Live

Ablauf fuer eine neue Veroeffentlichung. Der aktuelle Stand steht in
[project-status.json](../project-status.json).

## 1. Pruefen

- [ ] `verify_cards.py` meldet `Abweichungen: 0` und `zugeordnet: 350/350`
- [ ] `check-cards.mjs` meldet keinen Ueberlauf
- [ ] `check-align.mjs` meldet `"bad": []`
- [ ] `CHANGELOG.md` ist nachgefuehrt

## 2. Druck-PDF erzeugen

```powershell
node tools/print-pdf.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html print/Grundkenntnistest-Zuerich-Karten-V58.pdf
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf
python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

Die grosse PDF bleibt lokal, die kleine geht ins Repository.

## 3. Veroeffentlichen

- [ ] Aenderungen committen
- [ ] `git push`
- [ ] CI ist gruen
- [ ] Bei einer neuen Version: Tag setzen und im CHANGELOG verlinken
