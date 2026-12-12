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

/* Vertical overflow of a text box, measured on the glyphs — the same criterion
   as src/deck.js (INK). The inline content area of the font is taller than a
   tight line box and is not an overflow; only the letters count. The function
   is injected into the page, so it must not use anything from this module. */
function inkOverflow(box) {
  const cv = window.__inkCtx || (window.__inkCtx = document.createElement('canvas').getContext('2d'));
  const fonts = window.__inkFonts || (window.__inkFonts = {});
  const fontOf = (s, size) => s.fontStyle + ' ' + s.fontWeight + ' ' + size + ' ' + s.fontFamily;
  const ascent = (s) => {
    const key = s.fontStyle + ' ' + s.fontWeight + ' ' + s.fontFamily;
    if (fonts[key] === undefined) { cv.font = fontOf(s, '100px'); fonts[key] = (cv.measureText('Hg').fontBoundingBoxAscent || 0) / 100; }
    return fonts[key] * parseFloat(s.fontSize);
  };
  const tt = (t, m) => m === 'uppercase' ? t.toUpperCase() : m === 'lowercase' ? t.toLowerCase()
    : m === 'capitalize' ? t.replace(/(^|\s)\S/g, x => x.toUpperCase()) : t;
  const ink = (s, t) => { cv.font = fontOf(s, s.fontSize); const m = cv.measureText(tt(t, s.textTransform));
    return { asc: m.actualBoundingBoxAscent, desc: m.actualBoundingBoxDescent }; };
  const cs = getComputedStyle(box), r = box.getBoundingClientRect();
  /* The padding box decides, as with scrollHeight: the ink may use the padding. */
  const top = r.top + parseFloat(cs.borderTopWidth);
  const bottom = r.bottom - parseFloat(cs.borderBottomWidth);
  let worst = -1e9;
  const walker = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
  let node;
  while ((node = walker.nextNode())) {
    if (!node.nodeValue.trim()) continue;
    const ps = getComputedStyle(node.parentElement);
    if (ps.visibility !== 'visible') continue;
    const asc = ascent(ps);
    const rg = document.createRange(); rg.selectNodeContents(node);
    const rects = rg.getClientRects();
    if (!rects.length) continue;
    const whole = ink(ps, node.nodeValue);
    const first = rects[0], last = rects[rects.length - 1];
    const low = Math.max(top - (first.top + asc - whole.asc), (last.top + asc + whole.desc) - bottom);
    if (low <= 0.5) { worst = Math.max(worst, low); continue; }
    const lines = [];
    const text = node.nodeValue;
    for (let i = 0; i < text.length; i++) {
      const c = document.createRange(); c.setStart(node, i); c.setEnd(node, i + 1);
      const rc = c.getBoundingClientRect();
      if (rc.width === 0 && rc.height === 0) { if (lines.length) lines[lines.length - 1].text += text[i]; continue; }
      let L = lines.find(l => Math.abs(l.top - rc.top) < 1);
      if (!L) { L = { top: rc.top, text: '' }; lines.push(L); }
      L.text += text[i];
    }
    for (const L of lines) {
      const k = ink(ps, L.text);
      const base = L.top + asc;
      worst = Math.max(worst, top - (base - k.asc), (base + k.desc) - bottom);
    }
  }
  return worst;
}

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
  await send('Runtime.evaluate', { expression: 'window.__inkOverflow = ' + inkOverflow.toString(), returnByValue: true });
  const r = await send('Runtime.evaluate', { expression: `(() => {
    const cards = [...document.querySelectorAll('.card')];
    const boxes = ['.opt', '.ex', '.q', '.plate', '.optimg'];
    const over = [];
    /* Boxes whose inline content area is taller than the line box without a
       glyph leaving the box: reported, but not a finding. */
    const metric = [];
    cards.forEach((c, i) => {
      const f = c.querySelector('.face');
      if (!f) return;
      if (f.scrollHeight > f.clientHeight + 0.5) over.push({ i: i + 1, cls: c.className, what: 'face', px: f.scrollHeight - f.clientHeight });
      boxes.forEach(sel => {
        c.querySelectorAll(sel).forEach(b => {
          const metricTall = b.scrollHeight > b.clientHeight + 0.5;
          if (sel === '.optimg') {
            if (metricTall) over.push({ i: i + 1, cls: c.className, what: sel + ' tall', px: b.scrollHeight - b.clientHeight });
          } else {
            const ink = window.__inkOverflow(b);
            if (ink > 0.5) over.push({ i: i + 1, cls: c.className, what: sel + ' ink', px: Math.round(ink * 100) / 100 });
            else if (metricTall) metric.push({ i: i + 1, what: sel, px: b.scrollHeight - b.clientHeight });
          }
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
      metricOverflow: metric.length,
      backBg: back ? getComputedStyle(back).backgroundColor : null,
      backColor: back ? getComputedStyle(back).color : null,
      plateBg: plate ? getComputedStyle(plate).backgroundColor : null
    });
  })()`, returnByValue: true });
  out.push({ v, ready, ...JSON.parse(r.result.value) });
}
console.log(JSON.stringify(out, null, 1));
/* Findings make the exit code 1; REPORT_ONLY=1 keeps the old behaviour. */
const findings = out.filter((o) => !o.ready || (o.overflow && o.overflow.length));
ws.close();
if (findings.length && !process.env.REPORT_ONLY) {
  console.error('Findings: ' + findings.length + ' variant(s) not ready or with overflow.');
  process.exit(1);
}
process.exit(0);
