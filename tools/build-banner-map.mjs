import fs from 'node:fs';
import path from 'node:path';
const ROOT = process.argv[2];
const prompts = JSON.parse(fs.readFileSync(path.join(ROOT, 'tools', 'banner-prompts.json'), 'utf8'));
const dir = path.join(ROOT, 'src', 'assets', 'banners');
const map = {};
let fehlend = 0;
/* "use" (optional) names the file a card shows instead of its own generated file.
   The prompt keeps its own output_file, so a later regeneration does not overwrite
   the file another card shows. */
for (const p of prompts) {
  const name = p.use || p.output_file;
  const rel = 'assets/banners/' + name + '.jpg';
  const f = path.join(dir, name + '.jpg');
  if (fs.existsSync(f) && fs.statSync(f).size > 20000) map[p.id || p.n] = rel;
  else fehlend++;
}
const body = '/* Automatisch erzeugt von tools/build-banner-map.mjs - Banner pro Karte.\n' +
  '   Karten ohne Datei fallen auf das Kapitel-Banner zurueck. */\n' +
  'window.BANNERS = ' + JSON.stringify(map, null, 1) + ';\n';
fs.writeFileSync(path.join(ROOT, 'src', 'banners.js'), body);
console.log('banners.js:', Object.keys(map).length, 'entries,', fehlend, 'without file');
