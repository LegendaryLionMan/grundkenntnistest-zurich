import fs from 'node:fs';
const PORT = process.env.CDP_PORT || '9222';
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const base = process.argv[2];
const list = (process.env.VL || '58').split(',');
async function target() {
  for (let i = 0; i < 60; i++) {
    try { const l = await (await fetch('http://127.0.0.1:' + PORT + '/json/list')).json();
      const p = l.find(t => t.type === 'page' && t.webSocketDebuggerUrl); if (p) return p; } catch {}
    await sleep(500);
  }
  throw new Error('kein CDP-Target');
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
  await send('Page.navigate', { url: base + '?v=' + v + '&n=6' });
  await sleep(6500);
  const r = await send('Runtime.evaluate', { expression: `(() => {
    const cards = [...document.querySelectorAll('.card')];
    const over = [];
    cards.forEach((c, i) => { const f = c.querySelector('.face');
      if (f && f.scrollHeight > f.clientHeight + 0.5) over.push({ i, cls: c.className, px: f.scrollHeight - f.clientHeight }); });
    const arts = [...new Set([...document.querySelectorAll('.art')].map(a => getComputedStyle(a).backgroundImage))];
    const back = document.querySelector('.card.back .face');
    const plate = document.querySelector('.card.back .plate');
    return JSON.stringify({
      dataV: document.body.getAttribute('data-v'),
      bannerCount: arts.length,
      banners: arts.map(u => u.replace(/^url\\("?/, '').replace(/"?\\)$/, '').split('/').pop()),
      overflow: over,
      backBg: back ? getComputedStyle(back).backgroundColor : null,
      backColor: back ? getComputedStyle(back).color : null,
      plateBg: plate ? getComputedStyle(plate).backgroundColor : null
    });
  })()`, returnByValue: true });
  out.push({ v, ...JSON.parse(r.result.value) });
}
console.log(JSON.stringify(out, null, 1));
ws.close(); process.exit(0);
