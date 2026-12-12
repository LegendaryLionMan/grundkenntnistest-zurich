// Renders the header banner of the README in the style of the cards (design 58):
// a wide white card of 1120x360 px (2240x720 px at 2x) with the header rule of the
// card, the title, four option boxes, two real card faces, the footer line
// ("Grundkenntnistest" / "Frage · Antwort") and the mosaic band of the card.
//
//   node tools/render-banner.mjs [cardNumber]     # default: card 1
//
// The card faces are captured from src/index.html (design 58) without crop marks,
// the version in the last option is read from project-status.json. Needs a Chrome
// with remote debugging on port 9222 (CDP_PORT overrides it).
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const PORT = process.env.CDP_PORT || '9222';
const CARD = parseInt(process.argv[2] || '1', 10);
const OUT = path.join(ROOT, '04. Documentation', 'header-banner.png');
const TMP = path.join(ROOT, 'tools', '.demo', 'banner.html');
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

const status = JSON.parse(fs.readFileSync(path.join(ROOT, 'project-status.json'), 'utf8'));
const VERSION = status.version;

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

/* ---------- 1. Card faces from the card page ---------- */
/* The whole set is loaded, so that the card face shows its number out of 350. */
const cardUrl = pathToFileURL(path.join(ROOT, 'src', 'index.html')).href + '?v=58';
await send('Page.enable');
await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 1800, deviceScaleFactor: 3, mobile: false });
await send('Page.navigate', { url: cardUrl });
await sleep(2500);
for (let i = 0; i < 40; i++) {
  if (await ev("document.readyState === 'complete' && document.fonts.status === 'loaded' && document.querySelectorAll('.card').length >= 3")) break;
  await sleep(250);
}
/* Without crop marks, without the dashed trim line, without the screen UI. */
await ev(`(function(){
  document.body.classList.remove('crop');
  document.body.classList.add('no-bleed');
  var ui = document.getElementById('ui'); if (ui) ui.style.display = 'none';
  var foot = document.querySelector('.ui-foot'); if (foot) foot.style.display = 'none';
})()`);
await sleep(600);
/* The page box is 69.5 x 94.9 mm, the trim box 63.5 x 88.9 mm: 3 mm bleed on every side. */
const BLEED = 3 / 25.4 * 96;
const WANT = String(CARD).padStart(2, '0') + '/';
async function face(backSide) {
  const kind = backSide ? '.card.back:not(.rules)' : '.card:not(.back):not(.rules)';
  const r = JSON.parse(await ev(`(function(){var c=Array.from(document.querySelectorAll('${kind}')).find(function(e){var n=e.querySelector('.num');return n && n.textContent.replace(/\\s/g, '').indexOf('${WANT}') === 0;});if(!c)return 'null';var b=c.getBoundingClientRect();return JSON.stringify({x:b.x,y:b.y,w:b.width,h:b.height});})()`));
  if (!r) throw new Error('card face not found: ' + kind + ' ' + WANT);
  const clip = { x: r.x + BLEED, y: r.y + BLEED, width: r.w - 2 * BLEED, height: r.h - 2 * BLEED, scale: 1 };
  const shot = await send('Page.captureScreenshot', { format: 'png', clip, captureBeyondViewport: true });
  return 'data:image/png;base64,' + shot.data;
}
const front = await face(false);
const back = await face(true);

/* ---------- 2. Banner page ---------- */
const font = (family, file, weight) => `@font-face{font-family:'${family}';src:url('${pathToFileURL(path.join(ROOT, 'src', 'assets', 'fonts', file)).href}') format('woff2');font-weight:${weight};font-display:block;}`;
/* The mosaic band of the card: the banner file of the card, mirrored tile by tile,
   so that the strip runs over the whole width without a seam. */
const bandFile = path.join(ROOT, 'src', 'assets', 'banners', 'banner-' + String(CARD).padStart(3, '0') + '.jpg');
const bandUrl = pathToFileURL(fs.existsSync(bandFile) ? bandFile : path.join(ROOT, 'src', 'assets', 'banners', 'banner-001.jpg')).href;
const TILES = 8;
let tiles = '';
for (let i = 0; i < TILES; i++) tiles += '<i' + (i % 2 ? ' class="m"' : '') + ' style="background-image:url(' + bandUrl + ')"></i>';

const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
${font('Zen Kaku Gothic New', 'ZenKakuGothicNew-500.woff2', 500)}
${font('Zen Kaku Gothic New', 'ZenKakuGothicNew-700.woff2', 700)}
${font('Poppins', 'Poppins-800.woff2', 800)}
* { box-sizing: border-box; margin: 0; padding: 0; }
/* Transparent outside the rounded corners: the page background shows through there. */
html, body { width: 1120px; height: 360px; overflow: hidden; background: transparent;
  font-family: 'Zen Kaku Gothic New', Verdana, sans-serif; color: #14213D; }
.banner { position: relative; width: 1120px; height: 360px; border-radius: 18px; overflow: hidden;
  background: #ffffff; border: 0;
  display: flex; flex-direction: column; }

/* header of the card: tag left, section and level right, thick navy rule */
.hd { flex: 0 0 auto; margin: 16px 44px 0; padding-bottom: 7px; border-bottom: 4px solid #14213D;
  display: flex; justify-content: space-between; align-items: flex-start; }
.hd-l { font-size: 11px; font-weight: 700; letter-spacing: .2em; text-transform: uppercase;
  color: #1F3A6E; padding-top: 3px; }
.tag { font-size: 11px; font-weight: 700; letter-spacing: .2em; text-transform: uppercase;
  color: #1F3A6E; text-align: right; }
.tag .lv { display: block; color: #86650F; letter-spacing: .16em; margin-top: 3px; }

.body { flex: 1 1 auto; min-height: 0; display: flex; align-items: center; justify-content: space-between;
  padding: 10px 44px 12px; }
.left { max-width: 640px; }
.title { font-family: 'Poppins', Verdana, sans-serif; font-size: 36px; font-weight: 800;
  line-height: 1.05; letter-spacing: -.02em; color: #14213D; margin-bottom: 7px; white-space: nowrap; }
.title .gold { color: #A37C14; }
.subtitle { font-size: 18px; font-weight: 700; color: #1F3A6E; margin-bottom: 7px; }
.desc { font-size: 13px; line-height: 1.5; color: #4A5568; max-width: 580px; margin-bottom: 13px; }

/* answer options of the card: navy frame, navy letter square */
.opts { list-style: none; display: grid; grid-template-columns: 1fr 1fr; gap: 6px 8px; max-width: 500px; }
.opt { display: flex; align-items: center; gap: 9px; border: 1.6px solid #14213D; background: #ffffff;
  padding: 6px 10px; font-size: 12.5px; font-weight: 500; color: #14213D; white-space: nowrap; }
.opt .k { flex: 0 0 auto; width: 19px; height: 19px; display: flex; align-items: center; justify-content: center;
  background: #1F3A6E; color: #ffffff; font-size: 10.5px; font-weight: 700; }

.right { position: relative; width: 330px; height: 190px; flex-shrink: 0; }
.c { position: absolute; width: 126px; height: 176px; border-radius: 7px;
  box-shadow: 0 12px 26px rgba(20, 33, 61, 0.30), 0 0 0 1px rgba(20, 33, 61, 0.12); }
.c.back  { right: 150px; top: 12px; transform: rotate(6deg); }
.c.front { right: 30px;  top: 0;    transform: rotate(-5deg); }

/* footer of the card: thin navy rule, gold label left, side right */
.ft { flex: 0 0 auto; margin: 0 44px; padding: 6px 0 7px; border-top: 2px solid #14213D;
  display: flex; justify-content: space-between; align-items: center;
  font-size: 10.5px; font-weight: 700; letter-spacing: .14em; text-transform: uppercase; color: #14213D; }
.ft .ch { color: #86650F; }

/* mosaic band of the card, with its navy top border */
.band { flex: 0 0 auto; height: 57px; border-top: 5px solid #14213D; display: flex; overflow: hidden; }
.band i { flex: 0 0 156px; height: 52px; display: block; background-size: cover; background-position: center; }
.band i.m { transform: scaleX(-1); }
</style>
</head>
<body>
  <div class="banner">
    <div class="hd">
      <div class="hd-l">Canton of Zurich · Basic knowledge test</div>
      <div class="tag">350 questions<span class="lv">Federal · Cantonal · Municipal</span></div>
    </div>
    <div class="body">
      <div class="left">
        <div class="title"><span>GRUNDKENNTNISTEST</span> <span class="gold">ZÜRICH</span></div>
        <div class="subtitle">Print-ready card game and quiz</div>
        <div class="desc">Every question verbatim from the official catalogue, machine-verified word for word.</div>
        <ul class="opts">
          <li class="opt"><span class="k">a</span><span>Print PDF · 702 pages</span></li>
          <li class="opt"><span class="k">b</span><span>63.5 × 88.9 mm</span></li>
          <li class="opt"><span class="k">c</span><span>Quiz · offline</span></li>
          <li class="opt"><span class="k">d</span><span>v${VERSION} · MIT</span></li>
        </ul>
      </div>
      <div class="right">
        <img class="c back" src="${back}" alt="">
        <img class="c front" src="${front}" alt="">
      </div>
    </div>
    <div class="ft"><span class="ch">Grundkenntnistest</span><span>Frage · Antwort</span></div>
    <div class="band">${tiles}</div>
  </div>
</body>
</html>`;
fs.mkdirSync(path.dirname(TMP), { recursive: true });
fs.writeFileSync(TMP, html);

await send('Emulation.setDeviceMetricsOverride', { width: 1120, height: 360, deviceScaleFactor: 2, mobile: false });
await send('Page.navigate', { url: pathToFileURL(TMP).href });
await sleep(1200);
for (let i = 0; i < 40; i++) {
  if (await ev("document.readyState === 'complete' && document.fonts.status === 'loaded' && Array.from(document.images).every(function(i){return i.complete && i.naturalWidth > 0;})")) break;
  await sleep(200);
}
await send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
const shot = await send('Page.captureScreenshot', { format: 'png', omitBackground: true });
fs.writeFileSync(OUT, Buffer.from(shot.data, 'base64'));
console.log('banner: ' + path.relative(ROOT, OUT) + ' (' + fs.statSync(OUT).size + ' bytes, card ' + CARD + ', v' + VERSION + ')');
ws.close();
process.exit(0);
