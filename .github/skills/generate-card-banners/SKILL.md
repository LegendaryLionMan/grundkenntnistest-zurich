---
name: generate-card-banners
description: |
  Generate and maintain the per-card art banners of the Grundkenntnistest card
  game: one banner per card, with a motif derived from the topic of the question.
  Use when banners have to be added or regenerated, when a card's topic changed,
  or when the banner mapping (src/banners.js) has to be rebuilt. Covers prompt
  derivation, the batched H3 generation driver, downloads, the mapping file and
  the checks. Does NOT cover the chapter banner sets of directions 51-57.
---

# Generate Card Banners

The default design direction (58, Mosaik) shows one banner per card. The motif
follows the topic of the question, so a card about the AHV shows a pension
motif and a card about the Gotthard shows a tunnel.

## Files

| File | Role |
| :--- | :--- |
| `tools/build-banner-prompts.mjs` | derives one prompt per card from the question text |
| `tools/banner-motifs-extra.json` | extra German keyword -> English motif pairs |
| `tools/banner-prompts.json` | generated prompts, one per card (input of the driver) |
| `tools/generate-banners.mjs` | batched H3 generation + download driver |
| `tools/banner-progress.json` | node ids of generated banners (state, resumable) |
| `tools/build-banner-map.mjs` | writes `src/banners.js` from the files that exist |
| `src/assets/banners/` | the banner images, `banner-001.jpg` … `banner-350.jpg` |
| `src/banners.js` | generated mapping card id -> file (never edit by hand) |

## Procedure

1. **Rebuild the prompts** after a data or motif change:

   ```powershell
   node tools/build-banner-prompts.mjs src/data tools/banner-prompts.json
   ```

   The script reports how many cards got a keyword motif and how many fall back
   to the chapter motif. Aim for as few fallbacks as possible; extend
   `tools/banner-motifs-extra.json` when a topic is missing.

2. **Generate and download.** The driver is resumable: it skips everything that
   already has a node id or a file, so a stopped run can simply be restarted.

   ```powershell
   node tools/generate-banners.mjs .
   ```

   Environment switches: `BATCH` (default 10), `WAIT` (default 62000 ms),
   `AREA` (default `1K`), `LIMIT` (only the first N pending), `NO_DL=1`
   (generate without downloading).

3. **Rebuild the mapping** once the files are on disk:

   ```powershell
   node tools/build-banner-map.mjs .
   ```

   Cards without a file are left out of `src/banners.js` and fall back to the
   chapter banner, so a partial run never breaks the page.

4. **Check the result** in a Chrome with remote debugging on port 9222:

   ```powershell
   $env:VL = '58'; node tools/check-cards.mjs "file:///C:/dev/grundkenntnistest-zurich/src/index.html"
   ```

   `gkt cards` is the native equivalent with the same report:

   ```powershell
   cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt -- cards "file:///C:/dev/grundkenntnistest-zurich/src/index.html"
   ```

   Look at `bannerCount` (number of distinct banner files on the page) and
   `overflow` (must be empty).

## Pitfalls

- **Rate limit:** the connector accepts roughly ten image requests per minute.
  The driver waits between batches; do not lower `WAIT` or raise `BATCH`
  far above ten, or batches fail with `err_code: 429`.
- **Credit block:** on `err_code: 402` the driver stops and writes
  `blocked: "402"`. Do not retry. Tell the user that the plan allowance or the
  credit balance does not cover the generation, and that credit auto-consumption
  can be enabled in Settings > Usage & model > Credits.
- **Area:** banners are generated at `1K` (3:1). The banner is only 20 mm tall,
  so 2K only inflates the repository.
- **Never regenerate a banner to "improve" it** after looking at it. The skill
  that owns the image model forbids inspecting a result to trigger a new
  generation; deliver what the model returned.
- **`src/banners.js` is generated.** Edit the prompts or the mapping builder,
  never the file itself.
