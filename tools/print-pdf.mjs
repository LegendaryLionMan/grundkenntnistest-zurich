// Creates the print PDF from src/index.html via a Chrome with remote debugging.
//   node tools/print-pdf.mjs <url> <output.pdf>
// The page size comes from @page in style.css (69.5 x 94.9 mm, margin 0).
// Nothing is written unless the page is complete: 702 card faces, fonts loaded,
// every image decoded and the autofit finished.
import fs from 'node:fs';
import path from 'node:path';

const PORT = process.env.CDP_PORT || '9222';
const base = process.argv[2];
const out = process.argv[3];
const EXPECT_CARDS = 702;
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

function fail(message) {
  console.error(message);
  ws.close();
  process.exit(1);
}

async function target() {
  for (let i = 0; i < 60; i++) {
    try {
      const list = await (await fetch('http://127.0.0.1:' + PORT + '/json/list')).json();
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
await send('Page.navigate', { url: base });

/* Wait until the page itself reports that it is ready for printing. */
let fitted = '';
for (let i = 0; i < 480; i++) {
  await sleep(1000);
  const r = await send('Runtime.evaluate', {
    expression: "document.body ? (document.body.getAttribute('data-fitted') || '') : ''",
    returnByValue: true
  });
  fitted = String(r.result.value || '');
  if (fitted === '1' || fitted === 'error') break;
}
if (fitted !== '1') fail('The page is not ready for printing (data-fitted: ' + (fitted || 'missing') + ').');

const cards = Number((await send('Runtime.evaluate', {
  expression: "document.querySelectorAll('.card').length",
  returnByValue: true
})).result.value || 0);
console.log('Cards rendered:', cards);
if (cards !== EXPECT_CARDS) fail('Expected ' + EXPECT_CARDS + ' card faces, found ' + cards + '.');

/* Load the fonts and all banner images so that printing does not download anything. */
const ready = await send('Runtime.evaluate', {
  expression: `(async () => {
    await document.fonts.ready;
    const urls = [...new Set([...document.querySelectorAll('.art')]
      .map(a => getComputedStyle(a).backgroundImage)
      .filter(u => u && u !== 'none')
      .map(u => u.replace(/^url\\("?/, '').replace(/"?\\)$/, '')))];
    let ok = 0, bad = 0;
    for (const u of urls) {
      try { const img = new Image(); img.src = u; await img.decode(); ok++; } catch { bad++; }
    }
    /* Image questions: the answer options are <img> elements, not backgrounds. */
    let okImg = 0, badImg = 0;
    for (const el of document.querySelectorAll('img')) {
      try { await el.decode(); okImg++; } catch { badImg++; }
    }
    return JSON.stringify({ fonts: document.fonts.status, images: urls.length, ok, bad, inlineImages: okImg, inlineBad: badImg });
  })()`,
  awaitPromise: true,
  returnByValue: true
});
const info = JSON.parse(ready.result.value);
console.log('Images:', JSON.stringify(info));
if (info.fonts !== 'loaded') fail('Fonts are not loaded (' + info.fonts + ').');
if (info.bad > 0 || info.inlineBad > 0) fail('Images failed to decode: ' + info.bad + ' banner(s), ' + info.inlineBad + ' answer image(s).');

const pdf = await send('Page.printToPDF', {
  printBackground: true,
  preferCSSPageSize: true,
  marginTop: 0, marginBottom: 0, marginLeft: 0, marginRight: 0,
  scale: 1,
  displayHeaderFooter: false
});
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, Buffer.from(pdf.data, 'base64'));
console.log('written:', out, (fs.statSync(out).size / 1048576).toFixed(1), 'MB');
ws.close();
process.exit(0);
