# Struktur

Wo im Repository was liegt. Die nummerierten Ordner folgen dem Lebenslauf eines
Projekts: Anforderungen, Planung, Umsetzung, Pruefung, Dokumentation, Go-Live.
Der Code liegt weiterhin in `src/` und `tools/`.

## Wurzel

| Pfad | Inhalt |
| :--- | :--- |
| `src/` | die Anwendung, ohne Build-Schritt |
| `tools/` | Render-, Mess- und Pruefwerkzeuge |
| `print/` | Druck-PDFs |
| `source/` | amtliche Originaldokumente, unveraendert |
| `qa_screenshots/` | Entwurfsgeschichte: Proofs und Vergleichsboegen |
| `.github/` | Vorlagen, CI und Projekt-Skills |
| `AGENTS.md` | verbindliche Leitlinien fuer KI-Agenten |
| `CLAUDE.md`, `GEMINI.md` | Verweise auf `AGENTS.md`, keine eigenen Regeln |
| `README.md`, `README.de.md` | Einstieg, englisch und deutsch |
| `CHANGELOG.md` | Aenderungen nach Keep a Changelog |
| `project-status.json` | aktueller Stand und offene Punkte |
| `LICENSE` | MIT |

## Nummerierte Ordner

| Ordner | Inhalt |
| :--- | :--- |
| `00. Requirements/` | was das Projekt leisten muss |
| `01. Planning/` | offene Ideen |
| `02. Implementation/` | Modulkarte |
| `03. Testing/` | Pruefverfahren und bekannte Fehler |
| `04. Documentation/` | Technik, Handbuch, Quellen, Struktur, Skills |
| `05. Go-Live/` | Ablauf fuer eine Veroeffentlichung |

## Regeln

1. **Eine Quelle pro Thema.** Leitlinien stehen nur in `AGENTS.md`; die
   Verweisdatenien fuer andere Werkzeuge enthalten keine eigenen Regeln.
2. **Nichts Generiertes einchecken.** Pruefberichte (`align.json`,
   `source.json`), Laufzeitdateien (`tools/.demo/`, `tools/.sheets/`) und
   die grosse Druck-PDF bleiben ausserhalb des Repositories.
3. **Die amtlichen Dokumente nicht anfassen.** `source/` bleibt unveraendert.
4. **Die Haupt-README ist englisch.** Die deutsche Fassung steht in
   `README.de.md`; die uebrige Dokumentation ist deutsch.
5. **Neue Dokumente in den passenden nummerierten Ordner**, nicht in die
   Wurzel.
