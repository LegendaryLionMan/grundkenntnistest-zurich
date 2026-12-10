// Checks overflow and banners of the cards in the browser (Chrome with remote debugging).
//   node tools/check-cards.mjs <url>
//   VL=58,0,31   Design variants (default 58)
//   N=350        Number of cards (default 6; 350 = the whole deck)
import fs from 'node:fs';
const PORT = process.env.CDP_PORT || '9222';
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const base = process.argv[2];
const list = (process.env.VL || '58').split(',');
const N = process.env.N || '6';
async function target() {
  for (let i = 0; i < 60; i++) {
    try { const l = await (await fetch('http://127.0.0.1:' + PORT + '/json/list')).json();
      const p = l.find(t => t.type === 'page' && t.webSocketDebuggerUrl); if (p) return p; } catch {}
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
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
const out = [];
for (const v of list) {
  const want = v === '0' ? null : v;
  await send('Page.navigate', { url: base + '?v=' + v + '&n=' + N });
  /* Wait until the page has finished fitting — and specifically the one with
     the requested variant. Otherwise you measure the previous page. */
  let ready = false;
  for (let i = 0; i < 240; i++) {
    await sleep(500);
    const r = await send('Runtime.evaluate', {
      expression: "document.body && document.body.getAttribute('data-fitted') === '1' && document.body.getAttribute('data-v') === " + JSON.stringify(want),
      returnByValue: true });
    if (r.result && r.result.value === true) { ready = true; break; }
  }
  const r = await send('Runtime.evaluate', { expression: `(() => {
    const cards = [...document.querySelectorAll('.card')];
    const boxes = ['.opt', '.ex', '.q', '.plate', '.optimg'];
    const over = [];
    cards.forEach((c, i) => {
      const f = c.querySelector('.face');
      if (!f) return;
      if (f.scrollHeight > f.clientHeight + 0.5) over.push({ i: i + 1, cls: c.className, what: 'face', px: f.scrollHeight - f.clientHeight });
      boxes.forEach(sel => {
        c.querySelectorAll(sel).forEach(b => {
          if (b.scrollHeight > b.clientHeight + 0.5) over.push({ i: i + 1, cls: c.className, what: sel + ' tall', px: b.scrollHeight - b.clientHeight });
          if (b.scrollWidth > b.clientWidth + 0.5) over.push({ i: i + 1, cls: c.className, what: sel + ' wide', px: b.scrollWidth - b.clientWidth });
        });
      });
    });
    const arts = [...new Set([...document.querySelectorAll('.art')].map(a => getComputedStyle(a).backgroundImage))];
    const back = document.querySelector('.card.back .face');
    const plate = document.querySelector('.card.back .plate');
    return JSON.stringify({
      dataV: document.body.getAttribute('data-v'),
      cards: cards.length,
      bannerCount: arts.length,
      banners: arts.map(u => u.replace(/^url\\("?/, '').replace(/"?\\)$/, '').split('/').pop()),
      overflow: over,
      backBg: back ? getComputedStyle(back).backgroundColor : null,
      backColor: back ? getComputedStyle(back).color : null,
      plateBg: plate ? getComputedStyle(plate).backgroundColor : null
    });
  })()`, returnByValue: true });
  out.push({ v, ready, ...JSON.parse(r.result.value) });
}
console.log(JSON.stringify(out, null, 1));
ws.close(); process.exit(0);
