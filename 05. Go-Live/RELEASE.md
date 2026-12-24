# Go-live and releases

Procedure for a new publication. The current state is in
[project-status.json](../project-status.json).

## Versioning

Every pull request merged into `main` publishes a release: fewer than 5 pull requests in the release → patch (`v1.2.0` → `v1.2.1`), 5 or more → minor (`v1.2.4` → `v1.3.0`); the major number changes only with the owner's approval (Actions → *Release on merge* → Run workflow → `bump: major`).

The version lives in `project-status.json` (`version`, with `updated`), in the info panel of
`play/index.html` (`Version X.Y.Z vom DD.MM.YYYY`, next to the link to the GitHub release),
in the single file built from it and as `## [vX.Y.Z] - YYYY-MM-DD` in the
[CHANGELOG](../CHANGELOG.md). The release workflow writes all of them; a pull request that
changes the version fails CI.

## 1. Check

- [ ] `verify_cards.py` (or `gkt verify`) reports `Deviations: 0` and `matched: 350/350` (with `--expect 350 --images src/assets/source --image-hashes "04. Documentation/source-images.sha256"`)
- [ ] `check-cards.mjs` (or `gkt cards`) reports no overflow (ink of the glyphs, see `AGENTS.md`)
- [ ] `check-align.mjs` (or `gkt align`) reports `"bad": []`
- [ ] `node tools/check-content.mjs` (or `gkt content`) reports no problem (the quiz texts match the card data)
- [ ] `python tools/security_audit.py` (or `gkt audit`) reports no finding (the tracked files of the current tree)
- [ ] `python tools/deps_check.py --offline` (or `gkt deps --offline`) reports no licence violation; online runs need `curl`
- [ ] `python tools/auto_release.py get tag_prefix` (or `gkt release get tag_prefix`) prints the configured tag prefix
- [ ] the CI is green

## 2. Produce the print PDF

```powershell
node tools/print-pdf.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html print/Grundkenntnistest-Zuerich-Karten-V58.pdf
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf
python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

The large PDF stays local, the small one goes into the repository. `pdfchk.py` (or `gkt pdf`) compares the
content of every page with `src/data` and `src/explain.js` (number, side, section, level,
question, options, correct letter, background text) and the answer pictures with
`src/assets/source`; a PDF from an older content revision therefore fails. The report is
written to `tools/.demo/` (second argument), not into the root.

## 3. Build the web versions

```powershell
python tools/make-web-banners.py   # only after a banner changed
python tools/build-quiz.py         # writes download/ and site/ (or: gkt build)
```

`download/Grundkenntnistest-Zuerich-Quiz.html` is committed; `site/` is generated and
stays out of the repository.

## 4. In the pull request

- [ ] describe the change under `## [Unreleased]` in the CHANGELOG
- [ ] leave the version, `updated` and the info panel unchanged; never push tags

## 5. After the merge (automatic)

`.github/workflows/auto-release.yml` runs the native `gkt release` tool (the twin of
`tools/auto_release.py`): it counts the pull requests merged since the last tag
(1–4 → patch, 5+ → minor), updates the version fields listed in `tools/release.json`,
rebuilds the single file, rolls the CHANGELOG and opens `release: vX.Y.Z`. It waits for the
required check `pruefen` on that pull request, merges it once it passes, tags the merge
commit and starts:

- `.github/workflows/release.yml`: title = the tag, notes = the section `## [vX.Y.Z]` of the
  CHANGELOG, attachment `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf`. Before it
  creates the release it checks that the tag is `vMAJOR.MINOR.PATCH`, that the version is the
  same literal text in `project-status.json`, in `play/index.html` (`Version X.Y.Z vom`) and
  in the CHANGELOG heading, that the notes are not empty, and that the reduced PDF passes
  `pdfchk.py` (so the attachment belongs to the released content). It creates the release with
  `--verify-tag`; one run per tag (`concurrency`), 15 minutes at most.
- `.github/workflows/pages.yml`: the site with the new version

A major version only with the owner's approval: **Actions → Release on merge → Run workflow
→ bump: major**. If the run fails (a failed check, a conflict), fix the cause and run the
workflow again by hand; a release that was merged but not tagged is finished by the next run.
The release pull request is opened with the repository secret `RELEASE_TOKEN` (the owner's fine-grained personal access token: Contents, Pull requests and Workflows read and write), so its checks run like those of any pull request; without it GitHub holds them on every release until the owner clicks *Approve and run workflows*. A release pull request opened with the token shows the owner as its author (not `github-actions[bot]`) and its checks start at once: that is how you see that the secret is in use.

## 6. GitHub Pages

The quiz is published at
<https://legendarylionman.github.io/grundkenntnistest-zurich/>. There is no separate
step: every push to `main` runs `.github/workflows/pages.yml`, which builds `site/`,
checks that the committed single file is up to date and deploys. The workflow fails if
`download/Grundkenntnistest-Zuerich-Quiz.html` does not match the current sources, so
rebuild it before pushing.

## 7. Print PDF in full resolution

The full-resolution print PDF (234 MB) is not published: neither in the repository nor in
the release. The release contains only the reduced PDF; the large file stays local.
