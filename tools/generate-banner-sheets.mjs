import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

// Banner sheets: several card banners per generated image, then cut apart.
// One generated image is charged once regardless of size, so a sheet with N
// banners costs one charge instead of N.
//
//   RECOVER=1  only normalise the progress file and download what already exists
//   N=4        banners per sheet (2..9); the sheet uses aspect ratio 3:N so
//              every band is exactly 3:1
//   MAXSHEETS  stop after this many sheets (0 = all pending cards)
//   WAIT       milliseconds between two generation calls

const ROOT = process.argv[2] || '.';
const N = Math.min(9, Math.max(2, Number(process.env.N || 4)));
const WAIT = Number(process.env.WAIT || 90000);
const MAXSHEETS = Number(process.env.MAXSHEETS || 0);
const RECOVER = process.env.RECOVER === '1';
const AREA = process.env.AREA || '4K';

const PROMPTS = path.join(ROOT, 'tools', 'banner-prompts.json');
const STATE = path.join(ROOT, 'tools', 'banner-progress.json');
const SHEETS = path.join(ROOT, 'tools', 'banner-sheets.json');
const OUTDIR = path.join(ROOT, 'src', 'assets', 'banners');
const SHEETDIR = path.join(ROOT, 'tools', '.sheets');
const ARGFILE = path.join(ROOT, 'tools', '.sheet.json');
const SLICE = path.join(ROOT, 'tools', 'slice-sheet.py');

const sleep = ms => new Promise(r => setTimeout(r, ms));
const prompts = JSON.parse(fs.readFileSync(PROMPTS, 'utf8'));
const saveJson = (f, v) => fs.writeFileSync(f, JSON.stringify(v, null, 1));

fs.mkdirSync(OUTDIR, { recursive: true });
fs.mkdirSync(SHEETDIR, { recursive: true });

let state = { nodes: {}, area: AREA, blocked: null };
try { state = Object.assign(state, JSON.parse(fs.readFileSync(STATE, 'utf8'))); } catch {}
let sheets = { sheets: [] };
try { sheets = Object.assign(sheets, JSON.parse(fs.readFileSync(SHEETS, 'utf8'))); } catch {}

// The image service renames duplicates: a request for banner-025 comes back as
// "banner-025 (3).jpg". Keys are normalised to the plain card name, keeping the
// newest version; the rest is remembered as duplicates.
function normaliseState() {
  const clean = {};
  const dupes = [];
  const version = k => {
    const m = k.match(/^(.*?)\s*\((\d+)\)$/);
    return m ? { base: m[1], n: Number(m[2]) } : { base: k, n: 0 };
  };
  const best = {};
  for (const [key, id] of Object.entries(state.nodes || {})) {
    const { base, n } = version(key);
    if (!best[base] || n > best[base].n) best[base] = { n, id };
  }
  for (const [key, id] of Object.entries(state.nodes || {})) {
    const { base, n } = version(key);
    if (best[base].id === id && best[base].n === n) clean[base] = id;
    else dupes.push({ key, node_id: id, card: base });
  }
  const before = Object.keys(state.nodes || {}).length;
  state.nodes = clean;
  state.duplicates = dupes;
  saveJson(STATE, state);
  if (before !== Object.keys(clean).length) {
    console.log('Fortschrittsfile bereinigt:', before, '->', Object.keys(clean).length, 'Karten,', dupes.length, 'Duplikate.');
  }
}

const bannerFile = p => path.join(OUTDIR, p.output_file + '.jpg');
const hasFile = p => fs.existsSync(bannerFile(p)) && fs.statSync(bannerFile(p)).size > 20000;

function callTool(file) {
  try {
    return execFileSync('mcode-tools', ['connector', 'call', 'connector__matrix__generate_image', '--args-file', file],
      { encoding: 'utf8', maxBuffer: 1e8, shell: true });
  } catch (e) {
    return String(e.stdout || '') + String(e.stderr || '');
  }
}

function assetUrl(nodeId) {
  const raw = execFileSync('mcode-tools', ['get_asset_url', String(nodeId)], { encoding: 'utf8', maxBuffer: 1e7, shell: true });
  return JSON.parse(raw).download_url;
}

async function downloadTo(nodeId, target) {
  const res = await fetch(assetUrl(nodeId));
  if (!res.ok) throw new Error('HTTP ' + res.status);
  fs.writeFileSync(target, Buffer.from(await res.arrayBuffer()));
}

function sheetPrompt(cards) {
  const style = cards[0].prompt.split('Subject:')[0].trim();
  const bands = cards.map((c, i) => `Band ${i + 1}${i === 0 ? ' (top)' : ''}: ${c.motifs.join(' and ')}.`);
  return `${style} The picture is one tall sheet divided into exactly ${cards.length} horizontal bands of equal height, stacked from top to bottom and separated by thin plain dark horizontal divider lines. Each band is a wide panoramic strip and shows only its own subject, placed in the vertical middle of that band, with calm empty background above and below the subject inside the band. ${bands.join(' ')} No text, no letters, no numbers, no captions. The illustration is purely pictorial, consisting only of drawn motifs and background.`;
}

async function recover() {
  let n = 0;
  for (const p of prompts) {
    const id = state.nodes[p.output_file];
    if (!id || String(id).startsWith('sheet:') || hasFile(p)) continue;
    try {
      await downloadTo(id, bannerFile(p));
      n++;
      console.log('geladen:', p.output_file);
    } catch (e) {
      console.log('Download-Fehler', p.output_file, String(e.message).slice(0, 120));
    }
    await sleep(400);
  }
  console.log('Downloads in diesem Lauf:', n);
}

async function generateSheets() {
  const done = new Set();
  for (const s of sheets.sheets) if (s.status === 'sliced') for (const c of s.cards) done.add(c);
  const pending = prompts.filter(p => !hasFile(p) && !state.nodes[p.output_file] && !done.has(p.output_file));
  console.log('Offene Karten:', pending.length, '| Banner je Blatt:', N);
  let made = 0;
  for (let i = 0; i < pending.length; i += N) {
    if (MAXSHEETS && made >= MAXSHEETS) break;
    const cards = pending.slice(i, i + N);
    const sheetId = `sheet-${cards[0].output_file.replace('banner-', '')}-${cards.length}`;
    const args = { requests: [{ prompt: sheetPrompt(cards), aspect_ratio: `3:${cards.length}`, area: AREA, output_file: sheetId }] };
    saveJson(ARGFILE, args);
    const raw = callTool(ARGFILE);
    if (/402|allowance cannot cover|allowance|credit/i.test(raw) && !/"success_items"\s*:\s*\[\s*\{/.test(raw)) {
      state.blocked = '402'; saveJson(STATE, state);
      console.log('ABBRUCH: Kredit-/Kontingentgrenze erreicht.');
      return;
    }
    let json = null;
    try { json = JSON.parse(raw); } catch { console.log('Antwort nicht lesbar:', raw.slice(0, 300)); await sleep(60000); i -= N; continue; }
    const ok = (json.success_items || [])[0];
    if (!ok) { console.log('Kein Bild erhalten:', JSON.stringify(json).slice(0, 300)); await sleep(60000); i -= N; continue; }
    const sheetFile = path.join(SHEETDIR, sheetId + '.jpg');
    try {
      await downloadTo(ok.node_id, sheetFile);
    } catch (e) {
      console.log('Blatt-Download-Fehler', sheetId, String(e.message).slice(0, 120));
      await sleep(30000); i -= N; continue;
    }
    const cardsArg = cards.map(c => c.output_file.replace('banner-', '')).join(',');
    const out = execFileSync('python', [SLICE, sheetFile, OUTDIR, cardsArg], { encoding: 'utf8', maxBuffer: 1e7 });
    const info = JSON.parse(out);
    const written = info.bands.filter(b => !b.suspicious).map(b => 'banner-' + b.card);
    const suspicious = info.bands.filter(b => b.suspicious).map(b => b.card);
    for (const c of cards) if (written.includes(c.output_file)) state.nodes[c.output_file] = 'sheet:' + sheetId;
    sheets.sheets.push({ id: sheetId, node_id: ok.node_id, file: path.relative(ROOT, sheetFile), cards: cards.map(c => c.output_file), written, suspicious, status: 'sliced' });
    saveJson(SHEETS, sheets);
    state.blocked = null;
    saveJson(STATE, state);
    made++;
    console.log(`Blatt ${made}: ${sheetId} -> ${written.length} Banner${suspicious.length ? ' | verdaechtig: ' + suspicious.join(',') : ''}`);
    if (i + N < pending.length) await sleep(WAIT);
  }
}

normaliseState();
await recover();
if (!RECOVER) await generateSheets();
const fehlend = prompts.filter(p => !hasFile(p)).length;
console.log('FERTIG. Banner auf der Platte:', prompts.length - fehlend, '/', prompts.length, '| blockiert:', state.blocked || 'nein');
