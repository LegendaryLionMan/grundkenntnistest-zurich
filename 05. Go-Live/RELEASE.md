# Go-live and releases

Procedure for a new publication. The current state is in
[project-status.json](../project-status.json).

## Versioning

The project follows [Semantic Versioning](https://semver.org/):

| Step | Examples |
| :--- | :--- |
| **Patch** `1.0.x` | fixes in layout, tools or documentation; card set unchanged |
| **Minor** `1.x.0` | new design direction, new tools, new documents |
| **Major** `x.0.0` | change to the card set, the print geometry or the data format |

The version lives in three places, and all three must carry the same number: as
`## [vX.Y.Z] - YYYY-MM-DD` in the [CHANGELOG](../CHANGELOG.md), as `version` in
`project-status.json` and as `Version X.Y.Z` in the info panel of `play/index.html`
(next to the link to the GitHub release).

## 1. Check

- [ ] `verify_cards.py` reports `Deviations: 0` and `matched: 350/350`
- [ ] `check-cards.mjs` reports no overflow
- [ ] `check-align.mjs` reports `"bad": []`
- [ ] the CI is green

## 2. Produce the print PDF

```powershell
node tools/print-pdf.mjs file:///C:/dev/grundkenntnistest-zurich/src/index.html print/Grundkenntnistest-Zuerich-Karten-V58.pdf
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf
python tools/pdf-small.py print/Grundkenntnistest-Zuerich-Karten-V58.pdf print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
python tools/pdfchk.py print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf
```

The large PDF stays local, the small one goes into the repository.

## 3. Build the web versions

```powershell
python tools/make-web-banners.py   # only after a banner changed
python tools/build-quiz.py         # writes download/ and site/
```

`download/Grundkenntnistest-Zuerich-Quiz.html` is committed; `site/` is generated and
stays out of the repository.

## 4. Record the version

- [ ] rename `[Unreleased]` in the CHANGELOG to `## [vX.Y.Z] - YYYY-MM-DD`
- [ ] update `version` and `updated` in `project-status.json`
- [ ] write the same version into the info panel of `play/index.html` and rebuild the web versions
- [ ] commit and push

## 5. Trigger the release

```powershell
git tag v1.2.0
git push origin v1.2.0
```

The workflow `.github/workflows/release.yml` then creates the GitHub release:

- title: the tag
- notes: the section `## [vX.Y.Z]` of the CHANGELOG
- attachment: `print/Grundkenntnistest-Zuerich-Karten-V58-klein.pdf`

If the workflow finds no matching CHANGELOG section, it aborts so that no release
without notes is created.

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
