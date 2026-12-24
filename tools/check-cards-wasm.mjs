#!/usr/bin/env node
/* ==========================================================================
   tools/check-cards-wasm.mjs — compares the committed card module with a fresh build

   src/wasm.js is generated and committed, so the card page opens without a
   build step. This check makes sure the committed module still behaves like
   the sources: both modules are instantiated with the same recording host,
   driven through the same script of events and compared command by command.
   The overflow measurement is simulated deterministically per card and face,
   so the autofit steps and the `data-fit` / `data-unfit` markings are part of
   the comparison.

   A byte comparison would fail whenever another Rust version compiles the
   crate; the behaviour is what the page depends on.

   Usage:
     node tools/check-cards-wasm.mjs [path/to/gkt_cards_wasm.wasm]

   Standard library only, no browser. Exit code 1 on a difference.
   ========================================================================== */
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const COMMITTED = path.join(ROOT, 'src', 'wasm.js');
const BUILT = process.argv[2]
  ? path.resolve(process.argv[2])
  : path.join(ROOT, 'rust', 'target', 'wasm32-unknown-unknown', 'wasm', 'gkt_cards_wasm.wasm');

/* The same data files src/index.html loads, in the same order. */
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

/* Initial page, then filter changes, the toggles and both settle outcomes. */
const SCRIPT = [
  { type: 'change', section: '1.2', level: 'all', backs: true },
  { type: 'change', section: '1.2', level: 'BUND', backs: true },
  { type: 'change', section: 'all', level: 'all', backs: false },
  { type: 'bleed', checked: false },
  { type: 'marks', checked: false },
  { type: 'settle', failed: 0 },
  { type: 'change', section: 'all', level: 'all', backs: true },
  { type: 'change', section: 'all', level: 'BUND', backs: true },
  { type: 'bleed', checked: true },
  { type: 'marks', checked: true },
  { type: 'settle', failed: 2 }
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
    imgDesc: win.IMG_DESC || {},
    bodyVariant: '58',
    search: '?v=58',
    filterSection: 'all',
    filterLevel: 'all',
    backs: true
  };
}

function committedModule() {
  const text = fs.readFileSync(COMMITTED, 'utf8');
  const found = text.match(/__GKT_CARDS_WASM_BASE64__ = "([^"]+)"/);
  if (!found) {
    throw new Error('src/wasm.js does not carry the module');
  }
  return Buffer.from(found[1], 'base64');
}

/* Deterministic overflow threshold of one face; some cards never fit. */
function threshold(kind, id, face) {
  if ((id + face) % 97 === 0) return 1.2;
  const seed = (kind * 31 + id * 7 + face * 13) % 17;
  return 0.55 + seed * 0.025;
}

/* Runs one module against a recording host and returns every command it made. */
function drive(bytes, data) {
  const commands = [];
  const decoder = new TextDecoder();
  const encoder = new TextEncoder();
  const fits = new Map();
  let app = null;

  const read = (ptr, len) => decoder.decode(new Uint8Array(app.memory.buffer, ptr, len));
  const note = (entry) => commands.push(entry);
  const fitKey = (kind, id, face) => kind + ':' + id + ':' + face;

  const imports = {
    cards: {
      node: (kind, id, hp, hl) => note(['node', kind, id, read(hp, hl)]),
      sheet_clear: () => note(['sheet_clear']),
      sheet_append: (kind, id) => note(['sheet_append', kind, id]),
      number: (kind, id, n, total) => note(['number', kind, id, n, total]),
      set_fit: (kind, id, face, vp, vl) => {
        const value = read(vp, vl);
        fits.set(fitKey(kind, id, face), parseFloat(value));
        note(['set_fit', kind, id, face, value]);
      },
      face_count: () => 1,
      overflows: (kind, id, face) => {
        const fit = fits.get(fitKey(kind, id, face));
        return (fit === undefined ? 1 : fit) > threshold(kind, id, face) ? 1 : 0;
      },
      card_attr: (kind, id, np, nl, vp, vl, present) =>
        note(['card_attr', kind, id, read(np, nl), present ? read(vp, vl) : null]),
      attr: (sp, sl, np, nl, vp, vl, present) =>
        note(['attr', read(sp, sl), read(np, nl), present ? read(vp, vl) : null]),
      class: (sp, sl, np, nl, on) => note(['class', read(sp, sl), read(np, nl), !!on]),
      text: (sp, sl, tp, tl) => note(['text', read(sp, sl), read(tp, tl)]),
      option: (vp, vl) => note(['option', read(vp, vl)]),
      print_state: (tp, tl, ready) => note(['print_state', read(tp, tl), !!ready]),
      ink_reset: () => note(['ink_reset']),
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
  for (const event of SCRIPT) send(event);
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
  console.error('check-cards-wasm: %s is missing. Build it first:\n  cargo build --manifest-path rust/Cargo.toml --locked -p gkt-cards-wasm --target wasm32-unknown-unknown --profile wasm', BUILT);
  process.exit(1);
}
const built = fs.readFileSync(BUILT);

const committedCommands = drive(committed, data);
const builtCommands = drive(built, data);
const reported = committedCommands.filter((entry) => entry[0] === 'log');

console.log('committed module : %d bytes (src/wasm.js)', committed.length);
console.log('built module     : %d bytes (%s)', built.length, path.relative(ROOT, BUILT));
console.log('host commands    : %d committed, %d built', committedCommands.length, builtCommands.length);

if (reported.length) {
  console.error('check-cards-wasm: the committed module reported %d message(s):', reported.length);
  for (const entry of reported.slice(0, 5)) console.error('  ' + entry[1]);
  process.exit(1);
}

const index = firstDifference(committedCommands, builtCommands);
if (index >= 0) {
  console.error('check-cards-wasm: the committed module differs from the build at command %d', index);
  console.error('  committed: %s', JSON.stringify(committedCommands[index]));
  console.error('  built    : %s', JSON.stringify(builtCommands[index]));
  console.error('Regenerate src/wasm.js:\n  cargo run --manifest-path rust/Cargo.toml --locked -p gkt-cli --bin gkt-cards-wasm');
  process.exit(1);
}

console.log('ok');
