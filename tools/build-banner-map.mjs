import fs from 'node:fs';
import path from 'node:path';
const ROOT = process.argv[2];
const prompts = JSON.parse(fs.readFileSync(path.join(ROOT, 'tools', 'banner-prompts.json'), 'utf8'));
const dir = path.join(ROOT, 'src', 'assets', 'banners');
const map = {};
let fehlend = 0;
for (const p of prompts) {
  const rel = 'assets/banners/' + p.output_file + '.jpg';
  const f = path.join(dir, p.output_file + '.jpg');
  if (fs.existsSync(f) && fs.statSync(f).size > 20000) map[p.id || p.n] = rel;
  else fehlend++;
}
const body = '/* Automatisch erzeugt von tools/build-banner-map.mjs - Banner pro Karte.\n' +
  '   Karten ohne Datei fallen auf das Kapitel-Banner zurueck. */\n' +
  'window.BANNERS = ' + JSON.stringify(map, null, 1) + ';\n';
fs.writeFileSync(path.join(ROOT, 'src', 'banners.js'), body);
console.log('banners.js:', Object.keys(map).length, 'Eintraege,', fehlend, 'ohne Datei');
