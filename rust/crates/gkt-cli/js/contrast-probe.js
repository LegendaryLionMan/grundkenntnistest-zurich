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
