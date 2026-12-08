# Prompt fuer einen neuen Chat: GitHub-Repository anlegen

Kopiere den folgenden Text in einen neuen Chat, sobald die Banner fertig sind.

---

Ich have a finished local Git repository at `C:/dev/grundkenntnistest-zurich`
(branch `main`, MIT licence, copyright LegendaryLionMan). It is a card game
for the Swiss "Grundkenntnistest" of the Canton of Zurich: 350 cards, an HTML/CSS/JS
renderer, per-card banners, print PDFs and the official source documents.

Please publish it as a **public** GitHub repository:

1. Create the repository `grundkenntnistest-zuerich` under the GitHub account
   `LegendaryLionMan` (`gh` is already authenticated on this machine; use
   `gh repo create` with `--public --source` and push `main`).
2. Do not rewrite history and do not force-push. Do not change the licence, the
   source documents or the card data.
3. Before pushing, run a secrets check (`git log -p | grep -iE "token|secret|password"`)
   and confirm that `src/assets/banners/` holds the banner files that exist
   (24 of 350 at the moment; the remaining cards fall back to the chapter banner)
   and that `print/` holds the current print PDF.
4. After pushing, verify with `gh repo view LegendaryLionMan/grundkenntnistest-zuerich`
   and a fresh clone into a scratch directory: the clone must contain the same
   number of files as the local repository and `README.md` must render.
5. If the repository name is taken, tell me the alternatives instead of guessing.
6. Report the final URL, the number of commits pushed and anything that did not
   work. Do not create issues, releases or a wiki unless I ask for it.
