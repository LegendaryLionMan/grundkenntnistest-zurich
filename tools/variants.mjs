// Rendert dieselbe Karte in allen 10 Designrichtungen und legt sie ab.
// usage: node variants.mjs <baseUrl> <outDir> [cardIndex]
import { writeFileSync, mkdirSync } from 'node:fs';

const [, , baseUrl, outDir, cardIdx = '1'] = process.argv;
const PORT = process.env.CDP_PORT || '9222';
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

const NAMES = {
  1: 'mitternacht', 2: 'bauhaus', 3: 'herbarium', 4: 'brutal', 5: 'neon',
  6: 'diner', 7: 'blueprint', 8: 'washi', 9: 'zine', 10: 'alpines',
  11: 'memphis', 12: 'kinogold', 13: 'terminal', 14: 'sakura', 15: 'kaese-pop',
  16: 'vapor', 17: 'postkarte', 18: 'kobalt', 19: 'gelb-kontrast', 20: 'lavendel',
  21: 'zueriblau', 22: 'nachtblau', 23: 'tram', 24: 'aktenkarte', 25: 'seeblau',
  26: 'mincho-zurich', 27: 'gitter', 28: 'velo', 29: 'kompakt', 30: 'leuchtturm',
  31: 'wappenschild', 32: 'zuerileuen', 33: 'see-und-alpen', 34: 'strassenbahn',
  35: 'grossmuenster', 36: 'uetliberg', 37: 'polyterrasse', 38: 'zurich-dreieck',
  39: 'kiesel', 40: 'bahnhof',
  41: 'velo-schatten', 42: 'velo-nacht', 43: 'velo-rotkopf', 44: 'velo-kontur',
  45: 'velo-block', 46: 'velo-wechsel', 47: 'velo-rund', 48: 'velo-haarlinie',
  49: 'velo-verlauf', 50: 'velo-kante',
  51: 'linolschnitt', 52: 'aquarell', 53: 'risographie',
  54: 'papierschnitt', 55: 'bauhaus',
  56: 'kupferstich', 57: 'scherenschnitt', 58: 'mosaik'
};

mkdirSync(outDir, { recursive: true });

async function target() {
  for (let i = 0; i < 60; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
      const p = list.find(t => t.type === 'page' && t.webSocketDebuggerUrl);
      if (p) return p;
    } catch { }
    await sleep(500);
  }
  throw new Error('no CDP target');
}

const page = await target();
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });

let id = 0; const pending = new Map();
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    const { res, rej } = pending.get(m.id); pending.delete(m.id);
    m.error ? rej(new Error(JSON.stringify(m.error))) : res(m.result);
  }
};
const send = (method, params = {}) => new Promise((res, rej) => {
  const myId = ++id; pending.set(myId, { res, rej });
  ws.send(JSON.stringify({ id: myId, method, params }));
});

await send('Page.enable');
await send('Runtime.enable');
/* genug Höhe, damit beide Karten vollständig im Viewport liegen */
await send('Emulation.setDeviceMetricsOverride', {
  width: 1300, height: 900, deviceScaleFactor: 2, mobile: false });

for (const v of (process.env.VS||"1,2,3,4,5,6,7,8,9,10").split(",").map(Number)) {
  const url = `${baseUrl}?v=${v}&n=${cardIdx}&only=1`;
  await send('Page.navigate', { url });
  await sleep(2600);

  // eine Karte isolieren: Vorderseite (Index cardIdx-1) und Rückseite
  const probe = await send('Runtime.evaluate', {
    expression: `(() => {
      const sh = document.getElementById('sheet');
      const kids = Array.from(sh.children).filter(k => k.classList.contains('card'));
      /* Reihenfolge: 0 = Anleitung, 1..n = Vorderseiten, n+1.. = Rückseiten.
         Bei n=1 liegt die gesuchte Rückseite auf Index kids.length-2. */
      const fi = Math.min(1, kids.length - 1);
      const bi = kids.length - 2;
      const keep = [kids[fi], kids[bi]];
      sh.innerHTML = keep.map(k => k.outerHTML).join('');
      document.body.classList.add('crop');
      return JSON.stringify({total: kids.length, kept: keep.length,
        back: keep[1].classList.contains('back')});
    })()`, returnByValue: true });
  await sleep(900);

  /* beide Karten einzeln fotografieren (ohne UI-Balken) */
  const box = await send('Runtime.evaluate', {
    expression: `(() => {
      const cs = document.querySelectorAll('.card');
      return JSON.stringify([0,1].map(i => {
        const r = cs[i].getBoundingClientRect();
        return {x:r.x, y:r.y, width:r.width, height:r.height};
      }));
    })()`, returnByValue: true });
  const clips = JSON.parse(box.result.value);

  const sides = ['front', 'back'];
  for (let i = 0; i < clips.length; i++) {
    const clip = Object.assign({}, clips[i], { scale: 1 });
    const shot = await send('Page.captureScreenshot', { format: 'png', clip });
    const f = `${outDir}/v${String(v).padStart(2, '0')}-${NAMES[v]}-${sides[i]}.png`;
    writeFileSync(f, Buffer.from(shot.data, 'base64'));
  }
  console.log('v' + v, NAMES[v], probe.result.value, '| clip', JSON.stringify(clips[0]));
}

ws.close();
process.exit(0);