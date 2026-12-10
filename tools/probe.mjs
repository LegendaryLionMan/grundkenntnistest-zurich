// Diagnostic: measures whether the autofit shrinks a card correctly.
import { readFileSync } from 'node:fs';

const url = process.argv[2];
const expr = readFileSync(process.argv[3], 'utf-8');
const PORT = 9222;
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
const p = list.find(t => t.type === 'page' && t.webSocketDebuggerUrl);
const ws = new WebSocket(p.webSocketDebuggerUrl);
await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });

let id = 0; const pend = new Map();
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.id && pend.has(m.id)) {
    const { res, rej } = pend.get(m.id); pend.delete(m.id);
    m.error ? rej(new Error(JSON.stringify(m.error))) : res(m.result);
  }
};
const send = (method, params = {}) => new Promise((res, rej) => {
  const i = ++id; pend.set(i, { res, rej });
  ws.send(JSON.stringify({ id: i, method, params }));
});

await send('Page.enable'); await send('Runtime.enable');
await send('Page.navigate', { url });
await sleep(Number(process.argv[4] || 20000));
const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true });
console.log(r.result.value ?? JSON.stringify(r.exceptionDetails || r));
ws.close(); process.exit(0);