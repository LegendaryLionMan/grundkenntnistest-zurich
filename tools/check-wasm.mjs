#!/usr/bin/env node
/* ==========================================================================
   tools/check-wasm.mjs — compares the committed quiz module with a fresh build

   play/wasm.js is generated and committed, so the published pages open without
   a build step. This check makes sure the committed module still behaves like
   the sources: both modules are instantiated with the same recording host,
   driven through the same script of events and compared command by command.

   A byte comparison would fail whenever another Rust version compiles the
   crate; the behaviour is what the pages depend on.

   Usage:
     node tools/check-wasm.mjs [path/to/gkt_wasm.wasm]

   Standard library only, no browser. Exit code 1 on a difference.
   ========================================================================== */
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const COMMITTED = path.join(ROOT, 'play', 'wasm.js');
const BUILT = process.argv[2]
  ? path.resolve(process.argv[2])
  : path.join(ROOT, 'rust', 'target', 'wasm32-unknown-unknown', 'wasm', 'gkt_wasm.wasm');

/* The same files play/index.html loads, in the same order. */
const DATA_SCRIPTS = [
  'src/data/00-core.js',
  'src/data/01-demokratie-bund.js',
  'src/data/02-demokratie-kanton.js',
  'src/data/04-sozialstaat-bund-a.js',
  'src/data/05-sozialstaat-bund-b.js',
  'src/data/08-geschichte-bund-b-kanton.js',
  'src/data/09-geografie-bund.js',
  'src/data/11-kultur-bund.js',
  'src/explain.js',
  'src/banners.js',
  'src/img-desc.js'
];

/* A fixed round: the start card, an official round, two answered cards with a
   changed choice, the keyboard, and a normal round that is answered and turned. */
const SCRIPT = [
  { type: 'click', action: 'official', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'start', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'option', i: 0, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'option', i: 2, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'next', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'key', key: '2', ctrl: false, alt: false, meta: false, tag: 'BODY', prevented: false, dialog: false },
  { type: 'click', action: 'next', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'brand', i: null, id: null, tag: 'A', self: false, dialog: false },
  { type: 'click', action: 'official', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'count', i: 10, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'mode', i: null, id: 'seq', tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'start', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'option', i: 1, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'card', i: null, id: null, tag: 'DIV', self: true, dialog: false },
  { type: 'click', action: 'flip', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'key', key: 'Enter', ctrl: false, alt: false, meta: false, tag: 'BODY', prevented: false, dialog: false },
  { type: 'click', action: 'quit', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'retry', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'info', i: null, id: null, tag: 'BUTTON', self: true, dialog: false },
  { type: 'click', action: 'close-info', i: null, id: null, tag: 'BUTTON', self: true, dialog: false }
];

function dataset() {
  const sandbox = { window: {} };
  sandbox.window.window = sandbox.window;
  vm.createContext(sandbox);
  for (const relative of DATA_SCRIPTS) {
    vm.runInContext(fs.readFileSync(path.join(ROOT, relative), 'utf8'), sandbox, { filename: relative });
  }
  const win = sandbox.window;
  return {
    deck: win.DECK || [],
    explain: win.EXPLAIN || [],
    explainCard: win.EXPLAIN_CARD || {},
    explainSkip: win.EXPLAIN_SKIP || [],
    banners: win.BANNERS || {},
    imgDesc: win.IMG_DESC || {}
  };
}

function committedModule() {
  const text = fs.readFileSync(COMMITTED, 'utf8');
  const found = text.match(/__GKT_WASM_BASE64__ = "([^"]+)"/);
  if (!found) {
    throw new Error('play/wasm.js does not carry the module');
  }
  return Buffer.from(found[1], 'base64');
}

/* Runs one module against a recording host and returns every command it made. */
function drive(bytes, data) {
  const commands = [];
  const pending = [];
  const decoder = new TextDecoder();
  const encoder = new TextEncoder();
  let app = null;

  const read = (ptr, len) => decoder.decode(new Uint8Array(app.memory.buffer, ptr, len));
  const note = (entry) => commands.push(entry);

  const imports = {
    browser: {
      html: (sp, sl, hp, hl) => note(['html', read(sp, sl), read(hp, hl)]),
      text: (sp, sl, tp, tl) => note(['text', read(sp, sl), read(tp, tl)]),
      attr: (sp, sl, np, nl, vp, vl, present) =>
        note(['attr', read(sp, sl), read(np, nl), present ? read(vp, vl) : null]),
      class: (sp, sl, np, nl, on) => note(['class', read(sp, sl), read(np, nl), !!on]),
      style: (sp, sl, pp, pl, vp, vl) => note(['style', read(sp, sl), read(pp, pl), read(vp, vl)]),
      focus: (sp, sl) => note(['focus', read(sp, sl)]),
      listen: (ep, el) => note(['listen', read(ep, el)]),
      timeout: (ms, token) => {
        note(['timeout', ms, token]);
        pending.push({ type: 'timeout', token });
      },
      media: (qp, ql) => {
        note(['media', read(qp, ql)]);
        return 0;
      },
      seed: () => {
        note(['seed']);
        return 20261223;
      },
      asset: (lp, ll, out, cap) => {
        const value = encoder.encode(read(lp, ll));
        if (cap >= value.length && out) {
          new Uint8Array(app.memory.buffer, out, value.length).set(value);
        }
        return value.length;
      },
      preload: (token, up, ul) => {
        note(['preload', token, read(up, ul)]);
        pending.push({ type: 'images', token, ok: true });
      },
      call: (sp, sl, mp, ml) => note(['call', read(sp, sl), read(mp, ml)]),
      scroll_top: () => note(['scroll_top']),
      log: (mp, ml) => note(['log', read(mp, ml)])
    }
  };

  const instance = new WebAssembly.Instance(new WebAssembly.Module(bytes), imports);
  app = instance.exports;

  const call = (fn, text) => {
    const value = encoder.encode(text);
    const ptr = app.alloc(value.length);
    new Uint8Array(app.memory.buffer, ptr, value.length).set(value);
    try {
      fn(ptr, value.length);
    } finally {
      app.dealloc(ptr, value.length);
    }
  };

  const send = (event) => call((ptr, len) => app.dispatch(ptr, len), JSON.stringify(event));

  call((ptr, len) => app.init(ptr, len), JSON.stringify(data));
  /* The page answers timers and image loads later; here they are answered in
     the order they were requested, which keeps both runs comparable. */
  let guard = 0;
  while (pending.length && guard++ < 10000) send(pending.shift());

  for (const event of SCRIPT) {
    send(event);
    guard = 0;
    while (pending.length && guard++ < 10000) send(pending.shift());
  }
  return commands;
}

function firstDifference(left, right) {
  const count = Math.min(left.length, right.length);
  for (let index = 0; index < count; index++) {
    if (JSON.stringify(left[index]) !== JSON.stringify(right[index])) {
      return index;
    }
  }
  return left.length === right.length ? -1 : count;
}

const data = dataset();
const committed = committedModule();
if (!fs.existsSync(BUILT)) {
  console.error('check-wasm: %s is missing. Build it first:\n  cargo build --manifest-path rust/Cargo.toml --locked -p gkt-wasm --target wasm32-unknown-unknown --profile wasm', BUILT);
  process.exit(1);
}
const built = fs.readFileSync(BUILT);

const committedCommands = drive(committed, data);
const builtCommands = drive(built, data);
const reported = committedCommands.filter((entry) => entry[0] === 'log');

console.log('committed module : %d bytes (play/wasm.js)', committed.length);
console.log('built module     : %d bytes (%s)', built.length, path.relative(ROOT, BUILT));
console.log('host commands    : %d committed, %d built', committedCommands.length, builtCommands.length);

if (reported.length) {
  console.error('check-wasm: the committed module reported %d message(s):', reported.length);
  for (const entry of reported.slice(0, 5)) console.error('  ' + entry[1]);
  process.exit(1);
}

const index = firstDifference(committedCommands, builtCommands);
if (index >= 0) {
  console.error('check-wasm: the committed module differs from the build at command %d', index);
  console.error('  committed: %s', JSON.stringify(committedCommands[index]));
  console.error('  built    : %s', JSON.stringify(builtCommands[index]));
  console.error('Regenerate play/wasm.js:\n  cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt-wasm');
  process.exit(1);
}

console.log('ok');
