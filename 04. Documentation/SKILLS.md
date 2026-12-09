# Projekt-Skills

Zwei Skills liegen in `.github/skills/` und sind nur fuer dieses Projekt
gedacht.

## verify-quiz-cards

Prueft die Kartendaten Wort fuer Wort gegen
`source/grundkenntnistest-fragen.pdf`. Der Skill beschreibt, welche Angaben
noetig sind, wie die beiden Skripte zusammenspielen und wie die Meldungen zu
lesen sind.

| Skript | Zweck |
| :--- | :--- |
| `scripts/extract_source.py` | liest das Original-PDF und schreibt `source.json` |
| `scripts/verify_cards.py` | vergleicht `source.json` mit `src/data/` |

Aufruf und erwartete Ausgabe stehen in [TESTING.md](../03.%20Testing/TESTING.md).

## generate-card-banners

Beschreibt, wie die Banner pro Karte entstehen: Prompts aus den Fragen
ableiten, Banner einzeln oder als Blaetter mit je neun Bannern erzeugen,
zuschneiden und `src/banners.js` aus den vorhandenen Dateien neu schreiben.
Karten ohne Datei fallen auf das Kapitelbanner zurueck, ein abgebrochener Lauf
kann einfach neu gestartet werden.
