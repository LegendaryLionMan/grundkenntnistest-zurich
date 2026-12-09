// Erzeugt die Druck-PDF aus src/index.html ueber einen Chrome mit Remote-Debugging.
//   node tools/print-pdf.mjs <url> <ausgabe.pdf>
// Die Seitengrösse kommt aus @page in style.css (69,5 x 94,9 mm, Rand 0).
import fs from 'node:fs';
import path from 'node:path';

const PORT = process.env.CDP_PORT || '9222';
const base = process.argv[2];
const out = process.argv[3];
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

async function target() {
  for (let i = 0; i < 60; i++) {
    try {
      const list = await (await fetch('http://127.0.0.1:' + PORT + '/json/list')).json();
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
await send('Page.navigate', { url: base });

// Warten, bis alle Karten gerendert sind.
let cards = 0;
for (let i = 0; i < 240; i++) {
  await sleep(1000);
  const r = await send('Runtime.evaluate', {
    expression: "document.querySelectorAll('.card').length",
    returnByValue: true
  });
  cards = Number(r.result.value || 0);
  if (cards >= 702) break;
}
console.log('Karten gerendert:', cards);

// Schriften und alle Banner-Bilder laden, damit der Druck nichts nachlaedt.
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
    /* Bildfragen: die Antwortoptionen sind <img>-Elemente, keine Hintergruende. */
    let okImg = 0, badImg = 0;
    for (const el of document.querySelectorAll('img')) {
      try { await el.decode(); okImg++; } catch { badImg++; }
    }
    return JSON.stringify({ fonts: document.fonts.status, images: urls.length, ok, bad, inlineImages: okImg, inlineBad: badImg });
  })()`,
  awaitPromise: true,
  returnByValue: true
});
console.log('Bilder:', ready.result.value);

const pdf = await send('Page.printToPDF', {
  printBackground: true,
  preferCSSPageSize: true,
  marginTop: 0, marginBottom: 0, marginLeft: 0, marginRight: 0,
  scale: 1,
  displayHeaderFooter: false
});
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, Buffer.from(pdf.data, 'base64'));
console.log('geschrieben:', out, (fs.statSync(out).size / 1048576).toFixed(1), 'MB');
ws.close();
process.exit(0);
