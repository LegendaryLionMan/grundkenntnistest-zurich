(() => {
    const cards = [...document.querySelectorAll('.card')];
    const boxes = ['.opt', '.ex', '.q', '.plate', '.optimg'];
    const over = [];
    /* Boxes whose inline content area is taller than the line box without a
       glyph leaving the box: reported, but not a finding. */
    const metric = [];
    cards.forEach((c, i) => {
      const f = c.querySelector('.face');
      if (!f) return;
      if (f.scrollHeight > f.clientHeight + 0.5) over.push({ i: i + 1, cls: c.className, what: 'face', px: f.scrollHeight - f.clientHeight });
      boxes.forEach(sel => {
        c.querySelectorAll(sel).forEach(b => {
          const metricTall = b.scrollHeight > b.clientHeight + 0.5;
          if (sel === '.optimg') {
            if (metricTall) over.push({ i: i + 1, cls: c.className, what: sel + ' tall', px: b.scrollHeight - b.clientHeight });
          } else {
            const ink = window.__inkOverflow(b);
            if (ink > 0.5) over.push({ i: i + 1, cls: c.className, what: sel + ' ink', px: Math.round(ink * 100) / 100 });
            else if (metricTall) metric.push({ i: i + 1, what: sel, px: b.scrollHeight - b.clientHeight });
          }
          if (b.scrollWidth > b.clientWidth + 0.5) over.push({ i: i + 1, cls: c.className, what: sel + ' wide', px: b.scrollWidth - b.clientWidth });
        });
      });
    });
    const arts = [...new Set([...document.querySelectorAll('.art')].map(a => getComputedStyle(a).backgroundImage))];
    const back = document.querySelector('.card.back .face');
    const plate = document.querySelector('.card.back .plate');
    return JSON.stringify({
      dataV: document.body.getAttribute('data-v'),
      cards: cards.length,
      bannerCount: arts.length,
      banners: arts.map(u => u.replace(/^url\("?/, '').replace(/"?\)$/, '').split('/').pop()),
      overflow: over,
      metricOverflow: metric.length,
      backBg: back ? getComputedStyle(back).backgroundColor : null,
      backColor: back ? getComputedStyle(back).color : null,
      plateBg: plate ? getComputedStyle(plate).backgroundColor : null
    });
  })()
