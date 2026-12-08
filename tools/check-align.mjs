// Prueft fuer alle Karten, ob Kopf- und Fusszeile auf Vorder- und Rueckseite
// exakt auf gleicher Hoehe stehen.
import { writeFileSync } from 'node:fs';

const [, , baseUrl] = process.argv;
const PORT = process.env.CDP_PORT || '9222';
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

async function target() {
  for (let i = 0; i < 60; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
      const p = list.find(t => t.type === 'page' && t.webSocketDebuggerUrl);
      if (p) return p;
    } catch { }
    await sleep(500);
  }
  throw new Error('kein CDP-Target');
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
await send('Emulation.setDeviceMetricsOverride', {
  width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url: baseUrl });
await sleep(45000);

const r = await send('Runtime.evaluate', {
  expression: `(() => {
    const fronts = [...document.querySelectorAll('.card:not(.back):not(.rules)')];
    const backs  = [...document.querySelectorAll('.card.back:not(.rules)')];
    const out = { total: fronts.length, bad: [], maxDeltaHd: 0, maxDeltaFt: 0 };
    // Positionen RELATIV zum jeweiligen Kartenblatt vergleichen,
    // nicht absolut auf der langen Scrollseite.
    const rel = (card, sel) => {
      const f = card.querySelector('.face').getBoundingClientRect();
      const e = card.querySelector(sel).getBoundingClientRect();
      return { top: e.top - f.top, bottom: f.bottom - e.bottom, h: e.height };
    };
    fronts.forEach((f, i) => {
      const b = backs[i];
      if (!b) { out.bad.push({i:i+1, why:'keine Rueckseite'}); return; }
      const fh = rel(f, '.hd'), bh = rel(b, '.hd');
      const ff = rel(f, '.ft'), bf = rel(b, '.ft');
      const dHd = Math.max(Math.abs(fh.top-bh.top), Math.abs(fh.h-bh.h));
      const dFt = Math.max(Math.abs(ff.top-bf.top), Math.abs(ff.bottom-bf.bottom), Math.abs(ff.h-bf.h));
      out.maxDeltaHd = Math.max(out.maxDeltaHd, dHd);
      out.maxDeltaFt = Math.max(out.maxDeltaFt, dFt);
      if (dHd > 0.5 || dFt > 0.5) {
        out.bad.push({ i:i+1, dHd:+dHd.toFixed(2), dFt:+dFt.toFixed(2),
                       ftFront: ff.top.toFixed(1), ftBack: bf.top.toFixed(1) });
      }
    });
    return JSON.stringify(out);
  })()`, returnByValue: true });

console.log(r.result.value);
writeFileSync(process.argv[4] || 'align.json', r.result.value);
ws.close();
process.exit(0);