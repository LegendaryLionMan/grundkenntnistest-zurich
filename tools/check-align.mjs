// Checks for all cards whether the header and the footer line sit at exactly
// the same height on front and back side.
//   node tools/check-align.mjs <url> [tools/.demo/align.json]
//   VL=58,0,31   Design variants (default: 58, the standard design)
//   N=350        Number of cards (default: 350, the whole deck)
// The report has the shape { total, bad, maxDeltaHd, maxDeltaFt }; with several
// variants it is a list of such objects with the field "v".
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const [, , baseUrl] = process.argv;
const PORT = process.env.CDP_PORT || '9222';
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const list = (process.env.VL || '58').split(',');
const N = process.env.N || '350';

async function target() {
  for (let i = 0; i < 60; i++) {
    try {
      const l = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
      const p = l.find(t => t.type === 'page' && t.webSocketDebuggerUrl);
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
ws.onmessage = (ev) => { const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const { res, rej } = pending.get(m.id); pending.delete(m.id);
    m.error ? rej(new Error(JSON.stringify(m.error))) : res(m.result); } };
const send = (method, params = {}) => new Promise((res, rej) => {
  const myId = ++id; pending.set(myId, { res, rej });
  ws.send(JSON.stringify({ id: myId, method, params })); });

await send('Page.enable');
await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', {
  width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });

const results = [];
/* Readiness is kept next to the results: the report of a single variant has the
   shape { total, bad, maxDeltaHd, maxDeltaFt } and carries no `ready` field. */
const readiness = [];
for (const v of list) {
  const want = v === '0' ? null : v;
  await send('Page.navigate', { url: baseUrl + '?v=' + v + '&n=' + N });
  /* Wait until the page with the requested variant has finished fitting. */
  let ready = false;
  for (let i = 0; i < 240; i++) {
    await sleep(500);
    const r = await send('Runtime.evaluate', {
      expression: "document.body && document.body.getAttribute('data-fitted') === '1' && document.body.getAttribute('data-v') === " + JSON.stringify(want),
      returnByValue: true });
    if (r.result && r.result.value === true) { ready = true; break; }
  }

  const r = await send('Runtime.evaluate', {
    expression: `(() => {
      const fronts = [...document.querySelectorAll('.card:not(.back):not(.rules)')];
      const backs  = [...document.querySelectorAll('.card.back:not(.rules)')];
      const out = { total: fronts.length, bad: [], maxDeltaHd: 0, maxDeltaFt: 0 };
      // Compare positions RELATIVE to the respective card sheet,
      // not absolutely on the long scroll page.
      const rel = (card, sel) => {
        const f = card.querySelector('.face').getBoundingClientRect();
        const e = card.querySelector(sel).getBoundingClientRect();
        return { top: e.top - f.top, bottom: f.bottom - e.bottom, h: e.height };
      };
      fronts.forEach((f, i) => {
        const b = backs[i];
        if (!b) { out.bad.push({i:i+1, why:'no back side'}); return; }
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
  const parsed = JSON.parse(r.result.value);
  readiness.push(ready);
  results.push(list.length > 1 ? { v, ready, ...parsed } : parsed);
}
const payload = results.length === 1 ? results[0] : results;
console.log(JSON.stringify(payload, null, 1));
/* The report never lands in the root: tools/.demo/ is the place for generated files. */
const outFile = process.argv[3] || path.join('tools', '.demo', 'align.json');
mkdirSync(path.dirname(outFile), { recursive: true });
writeFileSync(outFile, JSON.stringify(payload, null, 1));
ws.close();
/* Findings make the exit code 1; REPORT_ONLY=1 keeps the old behaviour. */
const findings = results.filter((r, i) => !readiness[i] || (r.bad && r.bad.length));
if (findings.length && !process.env.REPORT_ONLY) {
  console.error('Findings: ' + findings.length + ' variant(s) not ready or with a header/footer offset.');
  process.exit(1);
}
process.exit(0);
