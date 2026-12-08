// Minimal Chrome DevTools Protocol driver.
// usage: node shot.mjs <url> <outPng> [width] [height] [waitMs] [pdfPath]
import { writeFileSync } from 'node:fs';

const [, , url, outPng, w = '1500', h = '1200', waitMs = '6000', pdfPath, limit] = process.argv;
const PORT = process.env.CDP_PORT || '9222';

const sleep = (ms) => new Promise(r => setTimeout(r, ms));

async function targets() {
  for (let i = 0; i < 60; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${PORT}/json/list`);
      const list = await r.json();
      const page = list.find(t => t.type === 'page' && t.webSocketDebuggerUrl);
      if (page) return page;
    } catch { /* not up yet */ }
    await sleep(500);
  }
  throw new Error('CDP: no page target');
}

const page = await targets();
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });

let id = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { res, rej } = pending.get(msg.id);
    pending.delete(msg.id);
    msg.error ? rej(new Error(JSON.stringify(msg.error))) : res(msg.result);
  }
};
const send = (method, params = {}) => new Promise((res, rej) => {
  const myId = ++id;
  pending.set(myId, { res, rej });
  ws.send(JSON.stringify({ id: myId, method, params }));
});

await send('Page.enable');
await send('Runtime.enable');
const errs = [];
ws.addEventListener('message', (ev) => {
  const m = JSON.parse(ev.data);
  if (m.method === 'Runtime.exceptionThrown') errs.push(JSON.stringify(m.params.exceptionDetails.text));
  if (m.method === 'Log.entryAdded') errs.push('LOG:' + m.params.entry.text);
});
await send('Log.enable');
await send('Page.navigate', { url });
await sleep(+waitMs);

if (limit) {
  await send('Runtime.evaluate', {
    expression: `(() => {
      const sh = document.getElementById('sheet');
      const off = +(new URLSearchParams(location.search).get('off') || 0);
      const kids = Array.from(sh.children).slice(off, off + ${+limit});
      sh.innerHTML = kids.map(k => k.outerHTML).join('');
      document.body.classList.add('crop');
    })()` });
  await sleep(1500);
}

// report what actually rendered
const probe = await send('Runtime.evaluate', {
  expression: `(() => {
    const c = document.querySelector('.card');
    const cs = c ? getComputedStyle(c) : null;
    const sh = document.getElementById('sheet');
    return JSON.stringify({
      innerW: window.innerWidth, innerH: window.innerHeight,
      docH: document.documentElement.offsetHeight,
      bodyH: document.body.offsetHeight,
      bodyDisplay: getComputedStyle(document.body).display,
      sheetDisplay: sh ? getComputedStyle(sh).display : null,
      sheetH: sh ? sh.offsetHeight : null,
      cardDisplay: cs ? cs.display : null,
      cardVis: cs ? cs.visibility : null,
      cardPos: cs ? cs.position : null,
      cardW: cs ? cs.width : null, cardH: cs ? cs.height : null,
      cardRect: c ? JSON.stringify(c.getBoundingClientRect()) : null
    });
  })()`, returnByValue: true
});
console.log('PROBE', probe.result.value);
if (errs.length) console.log('PAGE ERRORS', errs.slice(0, 5));

if (pdfPath) {
  const pdf = await send('Page.printToPDF', {
    printBackground: true, preferCSSPageSize: true, marginTop: 0,
    marginBottom: 0, marginLeft: 0, marginRight: 0
  });
  writeFileSync(pdfPath, Buffer.from(pdf.data, 'base64'));
  console.log('PDF', pdfPath);
}

if (outPng && outPng !== '-') {
  const shot = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
  writeFileSync(outPng, Buffer.from(shot.data, 'base64'));
  console.log('PNG', outPng);
}

ws.close();
process.exit(0);



