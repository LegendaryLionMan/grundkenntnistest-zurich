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
