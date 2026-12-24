(() => {
      const fronts = [...document.querySelectorAll('.card:not(.back):not(.rules)')];
      const backs  = [...document.querySelectorAll('.card.back:not(.rules)')];
      const out = { total: fronts.length, bad: [], maxDeltaHd: 0, maxDeltaFt: 0 };
      // Compare positions RELATIVE to the respective card sheet,
      // not absolutely on the long scroll page.
      const rel = (card, sel) => {
        const f = card.querySelector('.face').getBoundingClientRect();
        const e = card.querySelector(sel).getBoundingClientRect();
        return { top: e.top - f.top, bottom: f.bottom - e.bottom, h: e.height };
      };
      fronts.forEach((f, i) => {
        const b = backs[i];
        if (!b) { out.bad.push({i:i+1, why:'no back side'}); return; }
        const fh = rel(f, '.hd'), bh = rel(b, '.hd');
        const ff = rel(f, '.ft'), bf = rel(b, '.ft');
        const dHd = Math.max(Math.abs(fh.top-bh.top), Math.abs(fh.h-bh.h));
        const dFt = Math.max(Math.abs(ff.top-bf.top), Math.abs(ff.bottom-bf.bottom), Math.abs(ff.h-bf.h));
        out.maxDeltaHd = Math.max(out.maxDeltaHd, dHd);
        out.maxDeltaFt = Math.max(out.maxDeltaFt, dFt);
        if (dHd > 0.5 || dFt > 0.5) {
          out.bad.push({ i:i+1, dHd:+dHd.toFixed(2), dFt:+dFt.toFixed(2),
                         ftFront: ff.top.toFixed(1), ftBack: bf.top.toFixed(1) });
        }
      });
      return JSON.stringify(out);
    })()
