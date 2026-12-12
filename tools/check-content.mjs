// Checks without a browser that every card has a valid background text, that
// every background text is used, that the banners exist, that the answer
// images of the picture questions are complete and that the service worker
// precaches them. Usage: node tools/check-content.mjs
// Exit code 1 on problems (for CI).
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const src = path.join(root, 'src');

const sandbox = { window: {} };
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
const run = (file) => vm.runInContext(fs.readFileSync(file, 'utf8'), sandbox, { filename: file });

for (const f of fs.readdirSync(path.join(src, 'data')).filter(n => n.endsWith('.js')).sort()) {
  run(path.join(src, 'data', f));
}
run(path.join(src, 'explain.js'));
run(path.join(src, 'banners.js'));
run(path.join(src, 'img-desc.js'));

const DECK = sandbox.window.DECK || [];
const EXPLAIN = sandbox.window.EXPLAIN || [];
const MAP = sandbox.window.EXPLAIN_CARD || {};
const SKIP = new Set(sandbox.window.EXPLAIN_SKIP || []);
const BANNERS = sandbox.window.BANNERS || {};
const DESC = sandbox.window.IMG_DESC || {};

const problems = [];
if (DECK.length !== 350) problems.push('Deck has ' + DECK.length + ' cards, expected 350');

/* ---------- Background texts: complete coverage, every text used ---------- */
const used = new Set();
let withText = 0;
for (let id = 1; id <= DECK.length; id++) {
  const i = MAP[id];
  if (i === undefined || i === null) {
    /* A card may only stay without a text if explain.js says so on purpose. */
    if (!SKIP.has(id)) problems.push('Card ' + id + ': no background text and not listed in EXPLAIN_SKIP');
    continue;
  }
  if (SKIP.has(id)) problems.push('Card ' + id + ': listed in EXPLAIN_SKIP but has a background text');
  withText++;
  if (!Number.isInteger(i) || i < 0 || i >= EXPLAIN.length) {
    problems.push('Card ' + id + ': background text index ' + i + ' points to nothing (0..' + (EXPLAIN.length - 1) + ')');
    continue;
  }
  if (typeof EXPLAIN[i] !== 'string' || !EXPLAIN[i].trim()) {
    problems.push('Card ' + id + ': background text ' + i + ' is empty');
  }
  used.add(i);
}
for (const id of SKIP) {
  if (!Number.isInteger(id) || id < 1 || id > DECK.length) problems.push('EXPLAIN_SKIP lists an unknown card: ' + id);
}
const unused = EXPLAIN.map((_, i) => i).filter(i => !used.has(i));
if (unused.length) problems.push('Background texts that no card uses: ' + unused.join(', '));

/* ---------- Banners ---------- */
let banners = 0;
for (let id = 1; id <= DECK.length; id++) {
  const b = BANNERS[id];
  if (!b) { problems.push('Card ' + id + ': no entry in banners.js'); continue; }
  banners++;
  if (!fs.existsSync(path.join(src, b))) problems.push('Card ' + id + ': banner file missing: ' + b);
}

/* ---------- Picture questions: four complete images each, precached ---------- */
const pictures = [];
DECK.forEach((row, n) => { if (row.split('|')[8] === 'img') pictures.push(n + 1); });
const letters = ['a', 'b', 'c', 'd'];
const sw = fs.readFileSync(path.join(root, 'play', 'sw.js'), 'utf8');
const want = [];
for (const n of pictures) {
  const set = DESC[n];
  for (const l of letters) {
    const name = 'q' + String(n).padStart(3, '0') + '_' + l + '.png';
    want.push(name);
    const file = path.join(src, 'assets', 'source', name);
    if (!fs.existsSync(file)) { problems.push('Card ' + n + ': answer image missing: ' + name); continue; }
    const data = fs.readFileSync(file);
    if (data.subarray(0, 8).toString('binary') !== '\x89PNG\r\n\x1a\n' || data.subarray(data.length - 8, data.length - 4).toString('binary') !== 'IEND') {
      problems.push('Card ' + n + ': ' + name + ' is not a complete PNG file');
    }
    if (sw.indexOf("'assets/source/" + name + "'") === -1) problems.push('Service worker does not precache ' + name);
    if (!set || !set[l] || !set[l].trim()) problems.push('Card ' + n + ': no description for option ' + l + ' in img-desc.js');
  }
}
const have = fs.readdirSync(path.join(src, 'assets', 'source')).filter(n => n.toLowerCase().endsWith('.png')).sort();
const extra = have.filter(n => !want.includes(n));
if (extra.length) problems.push('Unexpected files in src/assets/source: ' + extra.join(', '));
for (const font of ['Poppins-600', 'Poppins-800', 'ZenKakuGothicNew-500', 'ZenKakuGothicNew-700']) {
  if (sw.indexOf("'assets/fonts/" + font + ".woff2'") === -1) problems.push('Service worker does not precache the font ' + font);
}
if (sw.indexOf("'img-desc.js'") === -1) problems.push('Service worker does not precache img-desc.js');

console.log('Cards: ' + DECK.length + ', with background text: ' + withText + ', without (declared): ' + SKIP.size);
console.log('Background texts: ' + EXPLAIN.length + ', used: ' + used.size + ', unused: ' + unused.length);
console.log('Banners: ' + banners + ' of ' + DECK.length);
console.log('Picture questions: ' + pictures.join(', ') + ' (' + want.length + ' answer images)');
if (problems.length) {
  console.error('Problems:\n - ' + problems.join('\n - '));
  process.exit(1);
}
console.log('ok');
