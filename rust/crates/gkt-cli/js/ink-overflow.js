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
