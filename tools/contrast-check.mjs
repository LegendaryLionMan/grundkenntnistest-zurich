// Misst die Textkontraste auf den Karten und erzeugt bei Bedarf Korrekturregeln.
//   node tools/contrast-check.mjs <url> measure [dirs]     -> Bericht auf der Konsole
//   node tools/contrast-check.mjs <url> fix [dirs] [out]   -> CSS-Regeln in out schreiben
// dirs: "0,1,2" oder "all" (Standard: alle 59 Richtungen)
//
// Erfasst wird jedes Element mit eigenem Text auf allen vier Kartenseiten
// (Vorderseite, Rueckseite, Anleitungskarte, Rueckseite der Anleitungskarte) sowie
// Text in Pseudo-Elementen. Gemessen wird an den tatsaechlich gerenderten Pixeln:
// die Karte wird zweimal fotografiert, einmal mit und einmal ohne Text. Wo sich die
// beiden Bilder unterscheiden, liegt ein Glyphenpixel; dort zaehlt das Pixel des
// zweiten Bildes als Hintergrund. So zaehlen Verlaeufe, Muster, Bilder und
// Pseudo-Elemente (::before/::after) mit, und Nachbarelemente wie der Chip-Rahmen
// neben einer Zeile bleiben aussen vor. Eine Hintergrundfarbe zaehlt erst, wenn
// mindestens 2 % der Glyphenpixel (und wenigstens 12) darauf liegen.
//
// Zusaetzlich wird je Zeichen geprueft, ob es ueberhaupt sichtbar ist: ein
// Zeichen, dessen Kachel sich zwischen beiden Bildern nicht aendert, ist
// unsichtbar (gleiche Farbe wie der Hintergrund, verdeckt oder abgeschnitten).
// Solche Stellen zaehlen mit ihrem Hintergrund ebenfalls.
//
// Der Bericht nennt je Richtung die Elemente unter der WCAG-AA-Grenze (4,5:1, bei
// grosser Schrift 3:1) und die gewaehlte Korrektur. Reicht die Textfarbe nicht aus,
// wird der Traeger angepasst (die deckende Flaeche dahinter, auch ein Pseudo-
// Element); geht beides nicht, meldet das Werkzeug "manuell". Text in Pseudo-
// Elementen und Text mit einem Inline-Farbwert werden nur gemeldet, nie automatisch
// korrigiert: fuer beides muss die Quelle (CSS bzw. deck.js) angepasst werden.
// Mit CC_DEBUG=1 werden je Fundstelle die gemessenen Hintergrundfarben ausgegeben.
// Braucht einen Chrome mit Remote-Debugging auf Port 9222 (CDP_PORT ueberschreibt).
import fs from 'node:fs';

const PORT = process.env.CDP_PORT || '9222';
const DEBUG = !!process.env.CC_DEBUG;
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const base = process.argv[2];
const mode = process.argv[3] || 'measure';
const dirArg = process.argv[4] || 'all';
const outFile = process.argv[5] || 'contrast-fix.css';
const dirs = dirArg === 'all' ? Array.from({ length: 59 }, (_, i) => String(i)) : dirArg.split(',');
const VW = 1400, VH = 1800;

/* ---------- Schritt 1: Textstellen sammeln (laeuft in der Seite) ---------- */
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
  /* Selektor eines Elements relativ zur Karte; mit nth=true werden gleichnamige
     Geschwister ueber :nth-child unterschieden. */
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
  /* Deckende Flaechen hinter dem Text: das Element selbst, seine Vorfahren und
     deren Pseudo-Elemente. Die Karte selbst bleibt unveraendert (kind 'card'). */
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
  /* Rechteck eines Pseudo-Elements mit Text. Absolut positionierte Pseudo-Elemente
     lassen sich aus den berechneten Werten exakt bestimmen, inline stehende nur
     ueber die geschaetzte Textbreite. */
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
      /* Text in Pseudo-Elementen: wird nur gemeldet, nie automatisch korrigiert. */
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
    /* Gruppen: eine Regel darf nur dann fuer eine ganze Gruppe gelten, wenn der
       Gruppenselektor genau die Textelemente dieser Gruppe trifft. */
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

/* ---------- Schritt 2: Text unsichtbar machen (nur die Fuellung) ---------- */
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
/* Pseudo-Elemente lassen sich nur ueber eine Style-Regel ausblenden. */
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

/* ---------- Schritt 3: Hintergrund unter den Glyphen auswerten ---------- */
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
const evalPage = async (expr, awaitPromise = false) => {
  const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise });
  if (r.exceptionDetails) throw new Error('Seite: ' + JSON.stringify(r.exceptionDetails).slice(0, 300));
  return r.result.value;
};
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: VW, height: VH, deviceScaleFactor: 1, mobile: false });

/* ---------- Farbrechnung ---------- */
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
/* Bewegt die Helligkeit in eine Richtung, bis der schlechteste Hintergrund passt. */
function adjustText(color, samples, op, target, dir) {
  const [h, s, l0] = rgbToHsl(color);
  for (let i = 0; i <= 200; i++) {
    const l = dir > 0 ? l0 + (i / 200) * (1 - l0) : l0 - (i / 200) * l0;
    const c = hslToRgb([h, s, l]);
    if (minRatio(c, samples, op) >= target) return c;
  }
  return null;
}
/* Bewegt die Traegerfarbe vom Text weg, bis der Text passt. */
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

/* Die vier Kartenseiten; die Anleitungskarte und ihre Rueckseite werden bewusst
   getrennt angesprochen, damit eine Korrektur nicht auf die andere Seite wirkt. */
const sideSel = {
  front: '.card:not(.back):not(.rules)',
  back: '.card.back:not(.rules)',
  rules: '.card.rules:not(.back)',
  rulesback: '.card.back.rules'
};
const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
/* Traeger, dessen Farbe dem schlechtesten gemessenen Hintergrund entspricht. */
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

/* ---------- Messung je Richtung ---------- */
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
  if (!ready) { report.push('v=' + v + ': NICHT BEREIT'); continue; }
  await evalPage('window.scrollTo(0, 0)');
  const probe = JSON.parse(await evalPage('(' + probePage.toString() + ')()'));
  const items = probe.items;
  const rects = Object.values(probe.cards);
  if (!rects.length) { report.push('v=' + v + ': KEINE KARTE'); continue; }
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
    const inv = st.invisible ? '  [' + st.invisible + ' Zeichen unsichtbar]' : '';
    /* Pseudo-Text und Inline-Farbwerte werden nur gemeldet. */
    const blocked = it.pseudo ? 'Text in Pseudo-Element'
      : (it.inlineColor ? 'Inline-Farbwert (deck.js)' : '');

    let sel = null, decl = null, how = '', after = null, carrierRgb = null, newRgb = null;
    if (!blocked) {
      let fixed = adjustText(it.color, samples, it.opacity, target, dir);
      if (fixed) { how = 'Text'; after = minRatio(fixed, samples, it.opacity); sel = elem; decl = 'color:' + hex(fixed) + ';'; }
      if (!fixed && it.ownOpacity < 0.999) {
        /* Deckend heisst nur: die eigene Deckkraft faellt weg. Die Deckkraft der
           Vorfahren bleibt, sonst ist die Vorhersage zu optimistisch. */
        const ancOp = it.ownOpacity > 0 ? Math.min(1, it.opacity / it.ownOpacity) : 1;
        fixed = adjustText(it.color, samples, ancOp, target, dir);
        if (fixed) { how = 'Text, deckend'; after = minRatio(fixed, samples, ancOp); sel = elem; decl = 'color:' + hex(fixed) + '; opacity:1;'; }
      }
      /* Reihenfolge: Text in seiner Richtung, Text deckend, dann der Traeger, wenn er
         die Flaeche ist, auf der der Text steht (Chip, Platte, eigene Flaeche). Erst
         danach die Gegenrichtung beim Text und ganz zuletzt ein dekoratives Pseudo-
         Element: eine Zierform umzufaerben ist ein Eingriff in das Design. */
      const carrier = pickCarrier(it.carriers, st.worst.bg);
      const tryCarrier = (kinds) => {
        if (fixed || !carrier || !kinds.includes(carrier.kind)) return;
        const c = adjustCarrier(carrier.rgb, it.color, it.opacity, target);
        if (!c) return;
        how = 'Traeger ' + (carrier.sel || 'Karte');
        after = ratio(blend(it.color, c, it.opacity), c);
        sel = scope + ' ' + sideSel[it.side] + (carrier.sel ? ' ' + carrier.sel : '');
        decl = 'background-color:' + hex(c) + ';';
        carrierRgb = carrier.rgb; newRgb = c;
        fixed = c;
      };
      tryCarrier(['self', 'plate', 'other']);
      if (!fixed) {
        fixed = adjustText(it.color, samples, it.opacity, target, -dir);
        if (fixed) { how = 'Text, Gegenrichtung'; after = minRatio(fixed, samples, it.opacity); sel = elem; decl = 'color:' + hex(fixed) + ';'; }
      }
      tryCarrier(['pseudo']);
    }
    findings.push({ it, st, cur, inv, sel, decl, how, after, samples, carrierRgb, newRgb,
      conflict: null, blocked, grouped: false });
  }

  /* Konflikte: dieselbe Eigenschaft auf demselben Selektor mit verschiedenen
     Werten. Mehrere Stellen, die denselben Traeger in dieselbe Richtung schieben
     wollen, bekommen die staerkste Aenderung. */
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

  /* Regeln je Selektor zusammenfassen. */
  const finalRules = new Map(), ruleOrder = [], selFs = new Map();
  for (const f of findings) {
    if (!f.sel) continue;
    if (!finalRules.has(f.sel)) { finalRules.set(f.sel, new Map()); ruleOrder.push(f.sel); selFs.set(f.sel, []); }
    selFs.get(f.sel).push(f);
    const m = finalRules.get(f.sel);
    for (const p of parseDecl(f.decl)) m.set(p.k, p.v);
  }
  /* Gruppen: nur wenn der Gruppenselektor genau die Textelemente der Gruppe trifft
     und alle dieselbe Deklaration brauchen, gilt eine Regel fuer alle. */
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
        : (f.conflict ? 'Konflikt bei ' + f.conflict
          : (it.carriers.length ? 'Traeger ' + it.carriers.map(c => c.sel || 'Karte').join(', ') : 'kein Traeger'));
      manual.push('v=' + v + ' ' + it.side + ' ' + it.sel + '  ' + f.cur.toFixed(2) + ':1  ' + why + f.inv + '  (' + it.text + ')');
      bad.push(label + ' -> MANUELL' + f.inv + '  (' + it.text + ')');
    } else {
      bad.push(label + ' -> ' + f.after.toFixed(2) + '  [' + f.how + (f.grouped ? ', Gruppe' : '') + ']' + f.inv + '  (' + it.text + ')');
    }
    if (DEBUG) {
      bad.push('    Hintergrund: ' + f.samples.slice(0, 8)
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
  report.push('v=' + v + ': ' + findings.length + ' Korrekturen' + (bad.length ? '\n' + bad.join('\n') : ''));
}
console.log(report.join('\n'));
console.log('\nRichtungen mit Korrekturen: ' + withFix + ' von ' + dirs.length);
if (manual.length) console.log('Manuell zu entscheiden: ' + manual.length + '\n  ' + manual.join('\n  '));
if (mode === 'fix') {
  const header = '/* ---------- Kontrastkorrekturen (automatisch erzeugt) ----------\n' +
    '   Text und Flaechen, die unter 4,5:1 (grosse Schrift 3:1) lagen, behalten ihren\n' +
    '   Farbton und werden nur so weit aufgehellt oder abgedunkelt, dass die Grenze\n' +
    '   erreicht wird. Gemessen an den gerenderten Pixeln unter den Glyphen und erzeugt\n' +
    '   mit tools/contrast-check.mjs; nach Aenderungen an einer Richtung neu erzeugen. */\n';
  fs.writeFileSync(outFile, header + rules.join('\n') + '\n');
  console.log('\nRegeln: ' + rules.length + ' -> ' + outFile);
}
ws.close(); process.exit(0);
