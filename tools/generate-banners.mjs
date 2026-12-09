import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const ROOT = process.argv[2];
const LIMIT = Number(process.env.LIMIT || 0);
const NO_DL = process.env.NO_DL === '1';
const BATCH = Number(process.env.BATCH || 10);
const AREA = process.env.AREA || '1K';
const WAIT = Number(process.env.WAIT || 62000);

const PROMPTS = path.join(ROOT, 'tools', 'banner-prompts.json');
const STATE = path.join(ROOT, 'tools', 'banner-progress.json');
const OUTDIR = path.join(ROOT, 'src', 'assets', 'banners');
const BATCHFILE = path.join(ROOT, 'tools', '.batch.json');

const sleep = ms => new Promise(r => setTimeout(r, ms));
const prompts = JSON.parse(fs.readFileSync(PROMPTS, 'utf8'));
let state = { nodes: {}, area: AREA, blocked: null };
try { state = Object.assign(state, JSON.parse(fs.readFileSync(STATE, 'utf8'))); } catch {}
const save = () => fs.writeFileSync(STATE, JSON.stringify(state, null, 1));

fs.mkdirSync(OUTDIR, { recursive: true });

const pending = () => prompts.filter(p => !state.nodes[p.output_file]);
const downloaded = p => {
  const f = path.join(OUTDIR, p.output_file + '.jpg');
  return fs.existsSync(f) && fs.statSync(f).size > 20000;
};

function call(file) {
  const out = execFileSync('mcode-tools', ['connector', 'call', 'connector__matrix__generate_image', '--args-file', file],
    { encoding: 'utf8', maxBuffer: 1e8, shell: true });
  return out;
}

async function generate() {
  let queue = pending();
  if (LIMIT) queue = queue.slice(0, LIMIT);
  let guard = 0;
  while (queue.length && guard++ < 200) {
    const batch = queue.slice(0, BATCH);
    const reqs = batch.map(p => ({ prompt: p.prompt, aspect_ratio: '3:1', area: state.area, output_file: p.output_file }));
    fs.writeFileSync(BATCHFILE, JSON.stringify({ requests: reqs }, null, 1));
    let raw;
    try {
      raw = call(BATCHFILE);
    } catch (e) {
      raw = String(e.stdout || '') + String(e.stderr || '');
      console.log('FEHLER beim Aufruf:', raw.slice(0, 400));
      if (/402|allowance|credit/i.test(raw)) { state.blocked = '402'; save(); console.log('ABBRUCH: Kredit-/Kontingentgrenze erreicht.'); return; }
      await sleep(30000);
      continue;
    }
    if (/402|allowance cannot cover/i.test(raw)) { state.blocked = '402'; save(); console.log('ABBRUCH: Kredit-/Kontingentgrenze erreicht.'); return; }
    let json = null;
    try { json = JSON.parse(raw); } catch { console.log('Antwort nicht lesbar:', raw.slice(0, 300)); await sleep(30000); continue; }
    const ok = json.success_items || [];
    for (const it of ok) {
      // The service renames duplicates ("banner-025 (2).jpg"); store the plain card name.
      const key = String(it.file_name).replace(/\.(jpe?g|png)$/i, '').replace(/\s*\(\d+\)$/, '');
      state.nodes[key] = it.node_id;
    }
    const failed = json.failed_items || [];
    const retry = [];
    for (const f of failed) {
      const p = batch[f.index];
      if (!p) continue;
      if (String(f.err_code) === '402' || /allowance|credit/i.test(String(f.error_msg))) {
        state.blocked = '402'; save();
        console.log('ABBRUCH: Kredit-/Kontingentgrenze bei', p.output_file);
        return;
      }
      retry.push(p);
    }
    save();
    console.log('Batch:', ok.length, 'ok,', failed.length, 'fehlgeschlagen, offen:', queue.length - ok.length, '| gesamt fertig:', Object.keys(state.nodes).length + '/' + prompts.length);
    if (!ok.length && !retry.length) { await sleep(30000); }
    queue = queue.filter(p => !state.nodes[p.output_file]);
    if (LIMIT) queue = queue.slice(0, LIMIT - 0);
    if (queue.length) await sleep(WAIT);
  }
}

async function download() {
  let n = 0;
  for (const p of prompts) {
    const id = state.nodes[p.output_file];
    if (!id || String(id).startsWith('sheet:')) continue;
    if (downloaded(p)) continue;
    try {
      const raw = execFileSync('mcode-tools', ['get_asset_url', String(id)], { encoding: 'utf8', maxBuffer: 1e7, shell: true });
      const url = JSON.parse(raw).download_url;
      const res = await fetch(url);
      if (!res.ok) throw new Error('HTTP ' + res.status);
      const buf = Buffer.from(await res.arrayBuffer());
      fs.writeFileSync(path.join(OUTDIR, p.output_file + '.jpg'), buf);
      n++;
      if (n % 25 === 0) console.log('geladen:', n, '| zuletzt', p.output_file);
    } catch (e) {
      console.log('Download-Fehler', p.output_file, String(e.message).slice(0, 120));
    }
    await sleep(250);
  }
  console.log('Downloads in diesem Lauf:', n);
}

await generate();
if (!NO_DL) await download();
const fehlend = prompts.filter(p => !state.nodes[p.output_file]).length;
console.log('FERTIG. Banner vorhanden:', prompts.length - fehlend, '/', prompts.length, '| blockiert:', state.blocked || 'nein');
