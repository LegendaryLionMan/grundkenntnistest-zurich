// Measures the text contrasts on the cards and creates correction rules if needed.
//   node tools/contrast-check.mjs <url> measure [dirs]     -> report on the console
//   node tools/contrast-check.mjs <url> fix [dirs] [out]   -> write CSS rules to out
// dirs: "0,1,2" or "all" (default: all 59 variants)
//
// Every element with its own text is captured on all four card sides
// (front side, back side, instruction card, back side of the instruction card) as
// well as text in pseudo-elements. The measurement is taken on the actually
// rendered pixels: the card is photographed twice, once with and once without
// text. Where the two images differ, there is a glyph pixel; there the pixel of
// the second image counts as background. So gradients, patterns, images and
// pseudo-elements (::before/::after) count along, while neighbouring elements
// such as the chip frame next to a line stay out. A background colour only
// counts when at least 2 % of the glyph pixels (and at least 12) lie on it.
//
// In addition, each character is checked for whether it is visible at all: a
// character whose tile does not change between the two images is invisible
// (same colour as the background, covered or cut off). Such spots count with
// their background as well.
//
// The report names, per variant, the elements below the WCAG AA limit (4.5:1, for
// large type 3:1) and the chosen correction. If the text colour is not enough,
// the carrier is adjusted (the opaque surface behind it, also a pseudo-element);
// if both fail, the tool reports "MANUAL". Text in pseudo-elements and text
// with an inline colour value are only reported, never corrected automatically:
// for both the source (CSS resp. deck.js) must be adapted.
// With CC_DEBUG=1 the measured background colours are printed per finding.
// Needs a Chrome with remote debugging on port 9222 (CDP_PORT overrides).
import fs from 'node:fs';
import path from 'node:path';

const PORT = process.env.CDP_PORT || '9222';
const DEBUG = !!process.env.CC_DEBUG;
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const base = process.argv[2];
const mode = process.argv[3] || 'measure';
const dirArg = process.argv[4] || 'all';
const outFile = process.argv[5] || path.join('tools', '.demo', 'contrast-fix.css');
const dirs = dirArg === 'all' ? Array.from({ length: 59 }, (_, i) => String(i)) : dirArg.split(',');
const VW = 1400, VH = 1800;
let totalFindings = 0;

/* ---------- Step 1: collect the text positions (runs in the page) ---------- */
function probePage() {
  const SIDES = [
    { key: 'front', sel: '.card:not(.back):not(.rules)' },
    { key: 'back', sel: '.card.back:not(.rules)' },
    { key: 'rules', sel: '.card.rules:not(.back)' },
    { key: 'rulesback', sel: '.card.back.rules' }
  ];
  const parse = (c) => { const m = c.match(/rgba?\(([^)]+)\)/); if (!m) return null;
    const p = m[1].split(',').map(Number); return { rgb: p.slice(0, 3), a: p.length > 3 ? p[3] : 1 }; };
  const box = (r) => [r.left, r.top, r.width, r.height];
  const num = (v) => parseFloat(v) || 0;
  /* Selector of an element relative to the card; with nth=true equally named
     siblings are distinguished via :nth-child. */
  const seg = (n) => {
    const cls = (typeof n.className === 'string' ? n.className.trim().split(/\s+/).filter(Boolean) : []);
    return cls.length ? '.' + cls.join('.') : n.tagName.toLowerCase();
  };
  const pathOf = (el, card, nth) => {
    const parts = [];
    let n = el;
    while (n && n !== card) {
      let s = seg(n);
      if (nth && n.parentElement) {
        const kids = [...n.parentElement.children];
        if (kids.filter(c => seg(c) === s).length > 1) s += ':nth-child(' + (kids.indexOf(n) + 1) + ')';
      }
      parts.unshift(s);
      n = n.parentElement;
    }
    return parts.join(' ');
  };
  /* Opaque surfaces behind the text: the element itself, its ancestors and
     their pseudo-elements. The card itself stays unchanged (kind 'card'). */
  const carriersOf = (el, card) => {
    const list = [];
    let cnode = el;
    while (cnode && cnode !== card.parentElement) {
      const nodeSel = cnode === card ? '' : pathOf(cnode, card, true);
      const cls = (typeof cnode.className === 'string' ? cnode.className.trim().split(/\s+/).filter(Boolean) : []);
      for (const pe of ['', '::before', '::after']) {
        const st = pe ? getComputedStyle(cnode, pe) : getComputedStyle(cnode);
        if (pe && (!st || st.content === 'none' || st.content === 'normal')) continue;
        const c = parse(st.backgroundColor);
        if (!c || c.a < 0.999) continue;
        const isSelf = cnode === el && !pe;
        const kind = isSelf ? 'self'
          : (pe ? 'pseudo' : (cnode === card ? 'card' : (cls.includes('face') ? 'face' : (cls.includes('plate') ? 'plate' : 'other'))));
        list.push({ rgb: c.rgb, sel: nodeSel + pe, kind });
      }
      cnode = cnode.parentElement;
    }
    return list;
  };
  /* Rectangle of a pseudo-element with text. Absolutely positioned pseudo-elements
     can be determined exactly from the computed values, inline ones only via the
     estimated text width. */
  const pseudoRect = (el, st, pe, text) => {
    const pos = st.position;
    if (pos === 'absolute' || pos === 'fixed') {
      let cb = { left: 0, top: 0 };
      if (pos !== 'fixed') {
        let n = el;
        while (n && getComputedStyle(n).position === 'static') n = n.parentElement;
        if (n) {
          const r = n.getBoundingClientRect();
          const cs = getComputedStyle(n);
          cb = { left: r.left + num(cs.borderLeftWidth), top: r.top + num(cs.borderTopWidth) };
        }
      }
      const w = parseFloat(st.width), h = parseFloat(st.height);
      const l = parseFloat(st.left), t = parseFloat(st.top);
      if (!(w > 0.5 && h > 0.5) || isNaN(l) || isNaN(t)) return null;
      return [cb.left + l, cb.top + t, w, h];
    }
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    const cv = document.createElement('canvas').getContext('2d');
    cv.font = st.fontWeight + ' ' + st.fontSize + ' ' + st.fontFamily;
    const w = Math.min(cv.measureText(text).width, r.width);
    if (!(w > 0.5)) return null;
    const lh = parseFloat(st.lineHeight) || parseFloat(st.fontSize) * 1.2;
    const left = r.left + num(cs.borderLeftWidth) + num(cs.paddingLeft);
    const right = r.right - num(cs.borderRightWidth) - num(cs.paddingRight);
    const top = r.top + num(cs.borderTopWidth) + num(cs.paddingTop);
    const bottom = r.bottom - num(cs.borderBottomWidth) - num(cs.paddingBottom);
    return pe === '::before' ? [left, top, w, lh] : [right - w, bottom - lh, w, lh];
  };

  const out = [], els = [], pseudos = [], cards = {};
  for (const side of SIDES) {
    const card = document.querySelector(side.sel);
    if (!card) continue;
    cards[side.key] = box(card.getBoundingClientRect());
    const found = [];
    for (const el of card.querySelectorAll('*')) {
      const nodes = [];
      let direct = '';
      for (const n of el.childNodes) if (n.nodeType === 3 && n.nodeValue.trim()) { direct += n.nodeValue; nodes.push(n); }
      const cs = getComputedStyle(el);
      if (direct.trim()) {
        let hidden = false, op = 1, node = el;
        while (node && node !== document.documentElement) {
          const st = getComputedStyle(node);
          if (st.visibility !== 'visible') hidden = true;
          op *= parseFloat(st.opacity || '1');
          node = node.parentElement;
        }
        if (!hidden) {
          const chars = [];
          for (const n of nodes) {
            const t = n.nodeValue;
            for (let i = 0; i < t.length; i++) {
              if (!/\S/.test(t[i])) continue;
              const rg = document.createRange();
              rg.setStart(n, i); rg.setEnd(n, i + 1);
              const rc = rg.getBoundingClientRect();
              if (rc.width > 0.5 && rc.height > 0.5) chars.push(box(rc));
            }
          }
          if (chars.length) {
            const subRects = [];
            for (const n of el.querySelectorAll('*')) {
              const r = n.getBoundingClientRect();
              if (r.width > 0.5 && r.height > 0.5) subRects.push(box(r));
            }
            found.push({ el, item: {
              side: side.key, sel: pathOf(el, card, true), groupSel: pathOf(el, card, false),
              text: direct.trim().slice(0, 30), color: parse(cs.color).rgb,
              opacity: op, ownOpacity: parseFloat(cs.opacity || '1'),
              size: parseFloat(cs.fontSize), weight: parseInt(cs.fontWeight, 10) || 400,
              chars, subRects, carriers: carriersOf(el, card),
              inlineColor: !!(el.style && el.style.color), pseudo: ''
            }});
          }
        }
      }
      /* Text in pseudo-elements: only reported, never corrected automatically. */
      for (const pe of ['::before', '::after']) {
        const st = getComputedStyle(el, pe);
        if (!st || st.content === 'none' || st.content === 'normal') continue;
        const raw = st.content.replace(/^["']|["']$/g, '');
        if (!raw.trim()) continue;
        if (st.display === 'none' || st.visibility !== 'visible') continue;
        const rect = pseudoRect(el, st, pe, raw);
        if (!rect) continue;
        const psel = pathOf(el, card, true) + pe;
        found.push({ el, item: {
          side: side.key, sel: psel, groupSel: '', text: raw.trim().slice(0, 30),
          color: parse(st.color).rgb, opacity: 1, ownOpacity: parseFloat(st.opacity || '1'),
          size: parseFloat(st.fontSize), weight: parseInt(st.fontWeight, 10) || 400,
          chars: [rect], subRects: [], carriers: carriersOf(el, card),
          inlineColor: false, pseudo: pe
        }});
        pseudos.push('body.cc-ph ' + side.sel + ' ' + psel);
      }
    }
    /* Groups: a rule may apply to a whole group only if the group selector
       matches exactly the text elements of that group. */
    const groups = new Map();
    for (const f of found) {
      const g = f.item.groupSel;
      if (!g) continue;
      if (!groups.has(g)) groups.set(g, { all: card.querySelectorAll(g).length, text: 0 });
      groups.get(g).text++;
    }
    for (const f of found) {
      const g = groups.get(f.item.groupSel);
      f.item.groupAll = g ? g.all : 0;
      f.item.groupText = g ? g.text : 0;
      out.push(f.item);
      if (!f.item.pseudo) els.push(f.el);
    }
  }
  window.__cc = out; window.__ccEls = els; window.__ccPseudo = pseudos;
  return JSON.stringify({ items: out, cards });
}

/* ---------- Step 2: make the text invisible (fill only) ---------- */
function hideText() {
  for (const el of window.__ccEls) {
    el.style.setProperty('-webkit-text-fill-color', 'transparent', 'important');
    el.style.setProperty('text-shadow', 'none', 'important');
  }
  return window.__ccEls.length;
}
function showText() {
  for (const el of window.__ccEls) {
    el.style.removeProperty('-webkit-text-fill-color');
    el.style.removeProperty('text-shadow');
  }
  return true;
}
/* Pseudo-elements can only be hidden via a style rule. */
function hidePseudo() {
  const st = document.createElement('style');
  st.id = 'cc-hide-pseudo';
  st.textContent = (window.__ccPseudo || []).map(function (s) {
    return s + '{ -webkit-text-fill-color:transparent !important; text-shadow:none !important; }';
  }).join('\n');
  document.head.appendChild(st);
  document.body.classList.add('cc-ph');
  return (window.__ccPseudo || []).length;
}
function showPseudo() {
  const st = document.getElementById('cc-hide-pseudo');
  if (st) st.remove();
  document.body.classList.remove('cc-ph');
  return true;
}

/* ---------- Step 3: evaluate the background under the glyphs ---------- */
async function measurePixels(b64Vis, b64Hid, ox, oy) {
  const load = async (b64) => {
    const img = new Image();
    img.src = 'data:image/png;base64,' + b64;
    await img.decode();
    const c = document.createElement('canvas');
    c.width = img.width; c.height = img.height;
    const g = c.getContext('2d', { willReadFrequently: true });
    g.drawImage(img, 0, 0);
    return { data: g.getImageData(0, 0, c.width, c.height).data, w: c.width, h: c.height };
  };
  const vis = await load(b64Vis), hid = await load(b64Hid);
  const W = vis.w, H = vis.h;
  const srgb = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
  const lum = (p) => 0.2126 * srgb(p[0]) + 0.7152 * srgb(p[1]) + 0.0722 * srgb(p[2]);
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const inside = (x, y, r) => x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3];
  const res = [];
  for (const it of window.__cc) {
    const counts = new Map(), hidCounts = new Map();
    let ink = 0, invisible = 0, area = 0;
    for (const b of it.chars) {
      const x0 = Math.max(0, Math.round(b[0] - ox)), y0 = Math.max(0, Math.round(b[1] - oy));
      const x1 = Math.min(W - 1, Math.round(b[0] + b[2] - ox) - 1);
      const y1 = Math.min(H - 1, Math.round(b[1] + b[3] - oy) - 1);
      if (x1 < x0 || y1 < y0) continue;
      let diff = 0, seen = 0;
      for (let y = y0; y <= y1; y++) {
        for (let x = x0; x <= x1; x++) {
          if (it.subRects.some(sr => inside(x + ox, y + oy, sr))) continue;
          const i = (y * W + x) * 4;
          const d = Math.abs(vis.data[i] - hid.data[i]) + Math.abs(vis.data[i + 1] - hid.data[i + 1]) +
            Math.abs(vis.data[i + 2] - hid.data[i + 2]);
          seen++;
          if (d > 24) {
            diff++;
            const key = (hid.data[i] << 16) | (hid.data[i + 1] << 8) | hid.data[i + 2];
            counts.set(key, (counts.get(key) || 0) + 1);
          } else {
            const key = (hid.data[i] << 16) | (hid.data[i + 1] << 8) | hid.data[i + 2];
            hidCounts.set(key, (hidCounts.get(key) || 0) + 1);
          }
        }
      }
      area += seen;
      if (seen > 0 && diff === 0) invisible++;
      ink += diff;
    }
    if (!area) { res.push(null); continue; }
    const minCount = Math.max(12, Math.round(ink * 0.02));
    let list = [...counts].filter(([, n]) => n >= minCount).sort((a, b) => b[1] - a[1]).slice(0, 400);
    if (!list.length) list = [...counts].sort((a, b) => b[1] - a[1]).slice(0, 400);
    const colours = list.map(([k]) => [(k >> 16) & 255, (k >> 8) & 255, k & 255]);
    const hidList = [...hidCounts].sort((a, b) => b[1] - a[1]).slice(0, 200)
      .map(([k]) => [(k >> 16) & 255, (k >> 8) & 255, k & 255]);
    const all = colours.concat(invisible ? hidList : []);
    let worst = null, best = null;
    for (const p of all) {
      const fg = it.opacity >= 0.999 ? it.color
        : [0, 1, 2].map(k => it.color[k] * it.opacity + p[k] * (1 - it.opacity));
      const rr = ratio(fg, p);
      if (!worst || rr < worst.ratio) worst = { ratio: rr, bg: p };
      if (!best || rr > best.ratio) best = { ratio: rr, bg: p };
    }
    res.push({ ink, invisible, colours, hiddenColours: hidList, samples: all, worst, best });
  }
  return JSON.stringify(res);
}

/* ---------- CDP ---------- */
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
const evalPage = async (expr, awaitPromise = false) => {
  const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise });
  if (r.exceptionDetails) throw new Error('Page: ' + JSON.stringify(r.exceptionDetails).slice(0, 300));
  return r.result.value;
};
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: VW, height: VH, deviceScaleFactor: 1, mobile: false });

/* ---------- Colour computation ---------- */
const srgb = (c) => { c /= 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
const lum = (rgb) => 0.2126 * srgb(rgb[0]) + 0.7152 * srgb(rgb[1]) + 0.0722 * srgb(rgb[2]);
const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
const hex = (rgb) => '#' + rgb.map(v => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join('').toUpperCase();
function rgbToHsl([r, g, b]) {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  let h = 0, s = 0; const l = (max + min) / 2;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
    else if (max === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h /= 6;
  }
  return [h, s, l];
}
function hslToRgb([h, s, l]) {
  const f = (p, q, t) => {
    if (t < 0) t += 1; if (t > 1) t -= 1;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * q;
    return p;
  };
  if (s === 0) return [l, l, l].map(v => Math.round(v * 255));
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  return [f(p, q, h + 1 / 3), f(p, q, h), f(p, q, h - 1 / 3)].map(v => Math.round(v * 255));
}
const blend = (fg, bg, op) => (op >= 0.999 ? fg : [0, 1, 2].map(i => fg[i] * op + bg[i] * (1 - op)));
function minRatio(fg, samples, op) {
  let m = Infinity;
  for (const s of samples) { const r = ratio(blend(fg, s, op), s); if (r < m) m = r; }
  return m;
}
/* Moves the lightness in one direction until the worst background fits. */
function adjustText(color, samples, op, target, dir) {
  const [h, s, l0] = rgbToHsl(color);
  for (let i = 0; i <= 200; i++) {
    const l = dir > 0 ? l0 + (i / 200) * (1 - l0) : l0 - (i / 200) * l0;
    const c = hslToRgb([h, s, l]);
    if (minRatio(c, samples, op) >= target) return c;
  }
  return null;
}
/* Moves the carrier colour away from the text until the text fits. */
function adjustCarrier(carrierRgb, color, op, target) {
  const dir = lum(color) > 0.5 ? -1 : 1;
  const [h, s, l0] = rgbToHsl(carrierRgb);
  for (let i = 0; i <= 200; i++) {
    const l = dir > 0 ? l0 + (i / 200) * (1 - l0) : l0 - (i / 200) * l0;
    const c = hslToRgb([h, s, l]);
    if (ratio(blend(color, c, op), c) >= target) return c;
  }
  return null;
}

/* The four card sides; the instruction card and its back side are deliberately
   addressed separately, so that a correction does not affect the other side. */
const sideSel = {
  front: '.card:not(.back):not(.rules)',
  back: '.card.back:not(.rules)',
  rules: '.card.rules:not(.back)',
  rulesback: '.card.back.rules'
};
const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
/* Carrier whose colour matches the worst measured background. */
function pickCarrier(carriers, bg) {
  let best = null, bestD = Infinity;
  for (const c of carriers) { const d = dist(c.rgb, bg); if (d < bestD) { bestD = d; best = c; } }
  return bestD <= 24 ? best : null;
}
const parseDecl = (decl) => decl.split(';').filter(s => s.trim()).map(s => {
  const i = s.indexOf(':');
  return { k: s.slice(0, i).trim(), v: s.slice(i + 1).trim() };
});
const declOf = (m) => [...m].map(([k, v]) => k + ':' + v + ';').join(' ');

/* ---------- Measurement per variant ---------- */
const report = [];
const rules = [];
const manual = [];
let withFix = 0;
for (const v of dirs) {
  const want = v === '0' ? null : v;
  await send('Page.navigate', { url: base + '?v=' + v + '&n=6' });
  let ready = false;
  for (let i = 0; i < 120; i++) {
    await sleep(500);
    const ok = await evalPage("document.body && document.body.getAttribute('data-fitted') === '1' && document.body.getAttribute('data-v') === " + JSON.stringify(want));
    if (ok === true) { ready = true; break; }
  }
  if (!ready) { report.push('v=' + v + ': NOT READY'); continue; }
  await evalPage('window.scrollTo(0, 0)');
  const probe = JSON.parse(await evalPage('(' + probePage.toString() + ')()'));
  const items = probe.items;
  const rects = Object.values(probe.cards);
  if (!rects.length) { report.push('v=' + v + ': NO CARD'); continue; }
  const ox = Math.max(0, Math.floor(Math.min(...rects.map(r => r[0])) - 4));
  const oy = Math.max(0, Math.floor(Math.min(...rects.map(r => r[1])) - 4));
  const w = Math.min(VW - ox, Math.ceil(Math.max(...rects.map(r => r[0] + r[2])) + 4) - ox);
  const h = Math.min(VH - oy, Math.ceil(Math.max(...rects.map(r => r[1] + r[3])) + 4) - oy);
  const clip = { x: ox, y: oy, width: w, height: h, scale: 1 };
  const shotVis = await send('Page.captureScreenshot', { format: 'png', clip });
  await evalPage('(' + hideText.toString() + ')()');
  await evalPage('(' + hidePseudo.toString() + ')()');
  const shotHid = await send('Page.captureScreenshot', { format: 'png', clip });
  await evalPage('(' + showText.toString() + ')()');
  await evalPage('(' + showPseudo.toString() + ')()');
  const stats = JSON.parse(await evalPage('(' + measurePixels.toString() + ')(' +
    JSON.stringify(shotVis.data) + ',' + JSON.stringify(shotHid.data) + ',' + ox + ',' + oy + ')', true));

  const scope = v === '0' ? 'body:not([data-v])' : 'body[data-v="' + v + '"]';
  const findings = [];
  for (let i = 0; i < items.length; i++) {
    const it = items[i], st = stats[i];
    if (!st || !st.worst) continue;
    const large = it.size >= 24 || (it.size >= 18.66 && it.weight >= 700);
    const need = large ? 3.0 : 4.5;
    const cur = st.worst.ratio;
    if (cur >= need) continue;
    const target = need + 0.1;
    const samples = st.samples;
    const dir = lum(st.worst.bg) > lum(it.color) ? -1 : 1;
    const elem = scope + ' ' + sideSel[it.side] + ' ' + it.sel;
    const inv = st.invisible ? '  [' + st.invisible + ' characters invisible]' : '';
    /* Pseudo text and inline colour values are only reported. */
    const blocked = it.pseudo ? 'Text in pseudo-element'
      : (it.inlineColor ? 'Inline colour value (deck.js)' : '');

    let sel = null, decl = null, how = '', after = null, carrierRgb = null, newRgb = null;
    if (!blocked) {
      let fixed = adjustText(it.color, samples, it.opacity, target, dir);
      if (fixed) { how = 'Text'; after = minRatio(fixed, samples, it.opacity); sel = elem; decl = 'color:' + hex(fixed) + ';'; }
      if (!fixed && it.ownOpacity < 0.999) {
        /* Translucent means only: the own opacity falls away. The opacity of the
           ancestors stays, otherwise the prediction would be too optimistic. */
        const ancOp = it.ownOpacity > 0 ? Math.min(1, it.opacity / it.ownOpacity) : 1;
        fixed = adjustText(it.color, samples, ancOp, target, dir);
        if (fixed) { how = 'Text, translucent'; after = minRatio(fixed, samples, ancOp); sel = elem; decl = 'color:' + hex(fixed) + '; opacity:1;'; }
      }
      /* Order: text in its own direction, translucent text, then the carrier, if it
         is the surface the text stands on (chip, plate, own surface). Only after
         that the opposite direction for the text and finally a decorative pseudo-
         element: recolouring an ornament is an intervention in the design. */
      const carrier = pickCarrier(it.carriers, st.worst.bg);
      const tryCarrier = (kinds) => {
        if (fixed || !carrier || !kinds.includes(carrier.kind)) return;
        const c = adjustCarrier(carrier.rgb, it.color, it.opacity, target);
        if (!c) return;
        how = 'Carrier ' + (carrier.sel || 'Card');
        after = ratio(blend(it.color, c, it.opacity), c);
        sel = scope + ' ' + sideSel[it.side] + (carrier.sel ? ' ' + carrier.sel : '');
        decl = 'background-color:' + hex(c) + ';';
        carrierRgb = carrier.rgb; newRgb = c;
        fixed = c;
      };
      tryCarrier(['self', 'plate', 'other']);
      if (!fixed) {
        fixed = adjustText(it.color, samples, it.opacity, target, -dir);
        if (fixed) { how = 'Text, opposite direction'; after = minRatio(fixed, samples, it.opacity); sel = elem; decl = 'color:' + hex(fixed) + ';'; }
      }
      tryCarrier(['pseudo']);
    }
    findings.push({ it, st, cur, inv, sel, decl, how, after, samples, carrierRgb, newRgb,
      conflict: null, blocked, grouped: false });
  }

  /* Conflicts: the same property on the same selector with different
     values. Several places that want to shift the same carrier in the same
     direction get the strongest change. */
  const bySelProp = new Map();
  for (const f of findings) {
    if (!f.sel) continue;
    for (const p of parseDecl(f.decl)) {
      const key = f.sel + '|' + p.k;
      if (!bySelProp.has(key)) bySelProp.set(key, []);
      bySelProp.get(key).push({ f, v: p.v });
    }
  }
  for (const [, list] of bySelProp) {
    if (list.every(x => !x.f.sel)) continue;
    if (new Set(list.map(x => x.v)).size <= 1) continue;
    const fs = list.map(x => x.f);
    const allCarrier = fs.every(f => f.carrierRgb && f.newRgb);
    const dirs = new Set(fs.map(f => (lum(f.newRgb) < lum(f.carrierRgb) ? -1 : 1)));
    if (allCarrier && dirs.size === 1) {
      let best = fs[0];
      for (const f of fs) {
        if (Math.abs(lum(f.newRgb) - lum(f.carrierRgb)) > Math.abs(lum(best.newRgb) - lum(best.carrierRgb))) best = f;
      }
      for (const f of fs) {
        f.newRgb = best.newRgb;
        f.decl = 'background-color:' + hex(best.newRgb) + ';';
        f.after = ratio(blend(f.it.color, best.newRgb, f.it.opacity), best.newRgb);
      }
    } else {
      for (const f of fs) { f.conflict = f.sel; f.sel = null; f.decl = null; }
    }
  }

  /* Summarise the rules per selector. */
  const finalRules = new Map(), ruleOrder = [], selFs = new Map();
  for (const f of findings) {
    if (!f.sel) continue;
    if (!finalRules.has(f.sel)) { finalRules.set(f.sel, new Map()); ruleOrder.push(f.sel); selFs.set(f.sel, []); }
    selFs.get(f.sel).push(f);
    const m = finalRules.get(f.sel);
    for (const p of parseDecl(f.decl)) m.set(p.k, p.v);
  }
  /* Groups: only if the group selector matches exactly the text elements of the
     group and all of them need the same declaration, one rule applies to all. */
  const groupOf = new Map();
  for (const f of findings) {
    if (!f.sel || !f.it.groupSel) continue;
    const gk = f.it.side + '|' + f.it.groupSel;
    if (!groupOf.has(gk)) groupOf.set(gk, []);
    groupOf.get(gk).push(f);
  }
  const groupRules = [];
  for (const [, list] of groupOf) {
    const it0 = list[0].it;
    if (it0.groupAll !== it0.groupText || list.length !== it0.groupText) continue;
    const decls = new Set(list.map(f => declOf(finalRules.get(f.sel))));
    if (decls.size !== 1) continue;
    const gsel = scope + ' ' + sideSel[it0.side] + ' ' + it0.groupSel;
    if (finalRules.has(gsel)) continue;
    groupRules.push(gsel + '{ ' + [...decls][0] + ' }');
    for (const f of list) f.grouped = true;
  }

  const bad = [];
  for (const f of findings) {
    const it = f.it;
    const label = '  ' + it.side + ' ' + it.sel + '  ' + f.cur.toFixed(2);
    if (!f.sel) {
      const why = f.blocked ? f.blocked
        : (f.conflict ? 'Conflict at ' + f.conflict
          : (it.carriers.length ? 'Carrier ' + it.carriers.map(c => c.sel || 'Card').join(', ') : 'no carrier'));
      manual.push('v=' + v + ' ' + it.side + ' ' + it.sel + '  ' + f.cur.toFixed(2) + ':1  ' + why + f.inv + '  (' + it.text + ')');
      bad.push(label + ' -> MANUAL' + f.inv + '  (' + it.text + ')');
    } else {
      bad.push(label + ' -> ' + f.after.toFixed(2) + '  [' + f.how + (f.grouped ? ', group' : '') + ']' + f.inv + '  (' + it.text + ')');
    }
    if (DEBUG) {
      bad.push('    Background: ' + f.samples.slice(0, 8)
        .map(p => hex(p) + ' ' + ratio(blend(it.color, p, it.opacity), p).toFixed(2)).join('  '));
    }
  }
  for (const sel of ruleOrder) {
    if (selFs.get(sel).every(f => f.grouped)) continue;
    const rule = sel + '{ ' + declOf(finalRules.get(sel)) + ' }';
    if (!rules.includes(rule)) rules.push(rule);
  }
  for (const r of groupRules) if (!rules.includes(r)) rules.push(r);
  if (findings.length) withFix++;
  totalFindings += findings.length;
  report.push('v=' + v + ': ' + findings.length + ' corrections' + (bad.length ? '\n' + bad.join('\n') : ''));
}
console.log(report.join('\n'));
console.log('\nVariants with corrections: ' + withFix + ' of ' + dirs.length);
if (manual.length) console.log('Manually to decide: ' + manual.length + '\n  ' + manual.join('\n  '));
if (mode === 'fix') {
  const header = '/* ---------- Contrast corrections (automatically generated) ----------\n' +
    '   Text and surfaces that were below 4.5:1 (3:1 for large text) keep their\n' +
    '   hue and are only lightened or darkened until the limit is\n' +
    '   reached. Measured on the rendered pixels under the glyphs and generated\n' +
    '   with tools/contrast-check.mjs; regenerate after changes to a direction. */\n';
  fs.mkdirSync(path.dirname(outFile), { recursive: true });
  fs.writeFileSync(outFile, header + rules.join('\n') + '\n');
  console.log('\nRules: ' + rules.length + ' -> ' + outFile);
}
ws.close();
/* Findings make the exit code 1; REPORT_ONLY=1 keeps the old behaviour. */
if (totalFindings && !process.env.REPORT_ONLY) process.exit(1);
process.exit(0);
