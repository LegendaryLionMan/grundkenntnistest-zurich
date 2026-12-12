// Renders the app icons of the quiz (PWA): the favicon of the quiz,
// a gold cross on navy ground, as crisp vector PNGs.
//
//   node tools/render-icons.mjs
//
// Writes play/assets/icon-192.png, icon-512.png, icon-maskable-512.png and
// apple-touch-icon.png. Needs a Chrome with remote debugging on port 9222
// (CDP_PORT overrides it). The temporary page goes to tools/.demo/.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const PORT = process.env.CDP_PORT || '9222';
const OUT = path.join(ROOT, 'play', 'assets');
const TMP = path.join(ROOT, 'tools', '.demo', 'icons.html');
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

async function target() {
  for (let i = 0; i < 60; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
      const page = list.find(t => t.type === 'page' && t.webSocketDebuggerUrl);
      if (page) return page;
    } catch { /* not up yet */ }
    await sleep(500);
  }
  throw new Error('CDP: no page target');
}

const page = await target();
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    const { res, rej } = pending.get(m.id);
    pending.delete(m.id);
    m.error ? rej(new Error(JSON.stringify(m.error))) : res(m.result);
  }
};
const send = (method, params = {}) => new Promise((res, rej) => {
  const myId = ++id;
  pending.set(myId, { res, rej });
  ws.send(JSON.stringify({ id: myId, method, params }));
});
const ev = async (expression) => (await send('Runtime.evaluate', { expression, returnByValue: true })).result.value;

/* The favicon of play/index.html, 32 x 32 units: navy ground, gold cross.
   "any" icons keep the rounded corners (transparent outside), maskable and
   apple-touch icons are full bleed; the cross stays inside the safe zone. */
const svg = (size, maskable) => '<svg xmlns="http://www.w3.org/2000/svg" width="' + size + '" height="' + size + '" viewBox="0 0 32 32">'
  + '<rect width="32" height="32" rx="' + (maskable ? 0 : 6) + '" fill="#14213D"/>'
  + '<path d="M13 6h6v7h7v6h-7v7h-6v-7H6v-6h7z" fill="#C9A227"/></svg>';

const html = `<!doctype html>
<html lang="de-CH">
<head>
<meta charset="utf-8">
<style>
* { box-sizing: border-box; margin: 0; padding: 0; }
html, body { background: transparent; }
</style>
</head>
<body></body>
</html>`;
fs.mkdirSync(path.dirname(TMP), { recursive: true });
fs.writeFileSync(TMP, html);

await send('Page.enable');
await send('Runtime.enable');
const variants = [
  { file: 'icon-512.png', size: 512, maskable: false, transparent: true },
  { file: 'icon-192.png', size: 192, maskable: false, transparent: true },
  { file: 'icon-maskable-512.png', size: 512, maskable: true, transparent: false },
  { file: 'apple-touch-icon.png', size: 180, maskable: true, transparent: false }
];
for (const v of variants) {
  await send('Emulation.setDeviceMetricsOverride', { width: v.size, height: v.size, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url: pathToFileURL(TMP).href });
  for (let i = 0; i < 40; i++) {
    if (await ev("document.readyState === 'complete'")) break;
    await sleep(100);
  }
  await ev(`document.body.innerHTML = ${JSON.stringify(svg(v.size, v.maskable))}`);
  await send('Emulation.setDefaultBackgroundColorOverride', { color: v.transparent ? { r: 0, g: 0, b: 0, a: 0 } : { r: 20, g: 33, b: 61, a: 1 } });
  await sleep(200);
  const shot = await send('Page.captureScreenshot', { format: 'png', omitBackground: v.transparent });
  fs.writeFileSync(path.join(OUT, v.file), Buffer.from(shot.data, 'base64'));
  console.log('icon: play/assets/' + v.file + ' (' + fs.statSync(path.join(OUT, v.file)).size + ' bytes)');
}
ws.close();
process.exit(0);
