// Prueft ohne Browser, dass jede Karte einen gueltigen Hintergrundtext und ein
// vorhandenes Banner hat. Aufruf: node tools/check-content.mjs
// Exit-Code 1 bei Problemen (fuer CI).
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

const DECK = sandbox.window.DECK || [];
const EXPLAIN = sandbox.window.EXPLAIN || [];
const MAP = sandbox.window.EXPLAIN_CARD || {};
const BANNERS = sandbox.window.BANNERS || {};

const problems = [];
if (DECK.length !== 350) problems.push('Kartensatz hat ' + DECK.length + ' Karten, erwartet 350');

const used = new Set();
let withText = 0;
for (let id = 1; id <= DECK.length; id++) {
  const i = MAP[id];
  if (i === undefined || i === null) continue;
  withText++;
  if (!Number.isInteger(i) || i < 0 || i >= EXPLAIN.length) {
    problems.push('Karte ' + id + ': Hintergrundtext-Index ' + i + ' zeigt ins Leere (0..' + (EXPLAIN.length - 1) + ')');
    continue;
  }
  if (typeof EXPLAIN[i] !== 'string' || !EXPLAIN[i].trim()) {
    problems.push('Karte ' + id + ': Hintergrundtext ' + i + ' ist leer');
  }
  used.add(i);
}

let banners = 0;
for (let id = 1; id <= DECK.length; id++) {
  const b = BANNERS[id];
  if (!b) { problems.push('Karte ' + id + ': kein Eintrag in banners.js'); continue; }
  banners++;
  if (!fs.existsSync(path.join(src, b))) problems.push('Karte ' + id + ': Banner-Datei fehlt: ' + b);
}

const unused = EXPLAIN.map((_, i) => i).filter(i => !used.has(i));
console.log('Karten: ' + DECK.length + ', mit Hintergrundtext: ' + withText);
console.log('Hintergrundtexte: ' + EXPLAIN.length + ', verwendet: ' + used.size + ', ungenutzt: ' + unused.length);
console.log('Banner: ' + banners + ' von ' + DECK.length);
if (problems.length) {
  console.error('Probleme:\n - ' + problems.join('\n - '));
  process.exit(1);
}
console.log('ok');
