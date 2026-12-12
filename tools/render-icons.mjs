// Renders the app icons of the quiz (PWA) in the style of the cards:
// navy ground, gold cross, the number of questions and the mosaic band.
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

const font = (family, file, weight) => `@font-face{font-family:'${family}';src:url('${pathToFileURL(path.join(ROOT, 'src', 'assets', 'fonts', file)).href}') format('woff2');font-weight:${weight};font-display:block;}`;
const band = pathToFileURL(path.join(ROOT, 'src', 'assets', 'banners', 'banner-001.jpg')).href;
const html = `<!doctype html>
<html lang="de-CH">
<head>
<meta charset="utf-8">
<style>
${font('Poppins', 'Poppins-800.woff2', 800)}
${font('Zen Kaku Gothic New', 'ZenKakuGothicNew-700.woff2', 700)}
* { box-sizing: border-box; margin: 0; padding: 0; }
html, body { width: 512px; height: 512px; overflow: hidden; background: transparent;
  font-family: 'Zen Kaku Gothic New', Verdana, sans-serif; }
.icon { position: relative; width: 512px; height: 512px; background: #14213D; overflow: hidden;
  display: flex; flex-direction: column; align-items: center; padding-top: 62px; }
.icon.any { border-radius: 112px; }
/* maskable: full bleed, everything that matters inside the central 80 % */
.icon.maskable { padding-top: 84px; }
.icon.maskable .num { font-size: 168px; }
.icon.maskable .band { height: 104px; }
.cross { font-size: 62px; line-height: 1; color: #C9A227; margin-bottom: 12px; }
.num { font-family: 'Poppins', Verdana, sans-serif; font-weight: 800; font-size: 190px; line-height: 1;
  letter-spacing: -.03em; color: #ffffff; }
.lbl { font-size: 40px; font-weight: 700; letter-spacing: .3em; text-transform: uppercase;
  color: #C9A227; margin-top: 8px; padding-left: .3em; }
.band { position: absolute; left: 0; right: 0; bottom: 0; height: 118px; border-top: 6px solid #14213D;
  background-image: url('${band}'); background-size: cover; background-position: center; }
</style>
</head>
<body>
  <div class="icon any" id="icon">
    <div class="cross">✚</div>
    <div class="num">350</div>
    <div class="lbl">Fragen</div>
    <div class="band"></div>
  </div>
</body>
</html>`;
fs.mkdirSync(path.dirname(TMP), { recursive: true });
fs.writeFileSync(TMP, html);

await send('Page.enable');
await send('Runtime.enable');
const variants = [
  { file: 'icon-512.png', cls: 'any', size: 512, transparent: true },
  { file: 'icon-192.png', cls: 'any', size: 192, transparent: true },
  { file: 'icon-maskable-512.png', cls: 'maskable', size: 512, transparent: false },
  { file: 'apple-touch-icon.png', cls: 'maskable', size: 180, transparent: false }
];
for (const v of variants) {
  await send('Emulation.setDeviceMetricsOverride', { width: 512, height: 512, deviceScaleFactor: v.size / 512, mobile: false });
  await send('Page.navigate', { url: pathToFileURL(TMP).href });
  await sleep(900);
  for (let i = 0; i < 40; i++) {
    if (await ev("document.readyState === 'complete' && document.fonts.status === 'loaded'")) break;
    await sleep(200);
  }
  await ev(`document.getElementById('icon').className = 'icon ${v.cls}'`);
  await send('Emulation.setDefaultBackgroundColorOverride', { color: v.transparent ? { r: 0, g: 0, b: 0, a: 0 } : { r: 20, g: 33, b: 61, a: 1 } });
  await sleep(300);
  const shot = await send('Page.captureScreenshot', { format: 'png', omitBackground: v.transparent });
  fs.writeFileSync(path.join(OUT, v.file), Buffer.from(shot.data, 'base64'));
  console.log('icon: play/assets/' + v.file + ' (' + fs.statSync(path.join(OUT, v.file)).size + ' bytes)');
}
ws.close();
process.exit(0);
