/* ==========================================================================
   Grundkenntnistest Zürich – card page: browser bridge (host.js)

   Loads the WebAssembly module (base64 in wasm.js), hands the card data and
   the page state to the Rust renderer and forwards DOM events to it.
   JavaScript stays limited to browser APIs, the node store, the glyph
   measurement, event wiring, font/image readiness and printing; every
   decision (which cards are shown, their order, numbers, all markup, the
   autofit factor and the state texts) is taken in Rust.

   ABI (module "cards", all strings are UTF-8 pointer + length pairs):
     imports  node(kind, id, html) · sheet_clear() · sheet_append(kind, id)
              number(kind, id, n, total) · set_fit(kind, id, face, value)
              face_count(kind, id) -> u32 · overflows(kind, id, face) -> i32
              card_attr(kind, id, name, value, present)
              attr(sel, name, value, present) · class(sel, name, on)
              text(sel, text) · option(value) · print_state(text, ready)
              ink_reset() · log(message)
     exports  memory · alloc(len) -> ptr · dealloc(ptr, len)
              init(ptr, len)  – initialisation JSON
              dispatch(ptr, len) – event JSON

   Node kinds: 0 = instruction card, 1 = front, 2 = back, 3 = instruction
   card back.
   ========================================================================== */
(function () {
  'use strict';

  var app = null;
  var decoder = new TextDecoder();
  var encoder = new TextEncoder();

  var nodes = { rules: null, rulesBack: null, fronts: {}, backs: {} };

  var sheet = document.getElementById('sheet');
  var filterSection = document.getElementById('filterSection');
  var filterLevel = document.getElementById('filterLevel');
  var optBleed = document.getElementById('optBleed');
  var optMarks = document.getElementById('optMarks');
  var optBacks = document.getElementById('optBacks');
  var btnPrint = document.getElementById('btnPrint');
  var printState = document.getElementById('printState');

  /* ------------------------------------------------------------ primitives */
  function bytes(ptr, len) {
    return new Uint8Array(app.memory.buffer, ptr, len);
  }

  function read(ptr, len) {
    return decoder.decode(bytes(ptr, len));
  }

  /* Copies a JavaScript string into WebAssembly memory and calls back. */
  function withString(text, fn) {
    var data = encoder.encode(text);
    var ptr = app.alloc(data.length);
    new Uint8Array(app.memory.buffer, ptr, data.length).set(data);
    try {
      return fn(ptr, data.length);
    } finally {
      app.dealloc(ptr, data.length);
    }
  }

  function first(selector) {
    return document.querySelector(selector);
  }

  function pad(n) {
    return (n < 10 ? '0' : '') + n;
  }

  function holder(html) {
    var t = document.createElement('template');
    t.innerHTML = html;
    return t.content.firstElementChild;
  }

  function nodeOf(kind, id) {
    if (kind === 0) { return nodes.rules; }
    if (kind === 1) { return nodes.fronts[id]; }
    if (kind === 2) { return nodes.backs[id]; }
    return nodes.rulesBack;
  }

  function faceOf(kind, id, face) {
    var card = nodeOf(kind, id);
    if (!card) { return null; }
    return card.querySelectorAll('.face')[face] || null;
  }

  function setNumber(cardEl, n, total) {
    var num = cardEl.querySelector('.num');
    if (!num) { return; }
    if (num.firstChild && num.firstChild.nodeType === 3) { num.firstChild.nodeValue = pad(n); }
    var tot = num.querySelector('.tot');
    if (tot) { tot.textContent = '/' + pad(total); }
  }

  function setPrintState(text, ready) {
    if (printState) { printState.textContent = text; }
    if (btnPrint) { btnPrint.disabled = !ready; }
  }

  /* --------------------------------------------------- glyph measurement */
  /* Vertical overflow of a text box, measured on the glyphs. The inline
     content area of a font is taller than a tight line box; only the letters
     count. Return value in px (negative = inside). Without canvas metrics
     (old browsers) the old scrollHeight measurement applies. */
  var INK = (function () {
    var ctx = document.createElement('canvas').getContext('2d');
    var fonts = {}, ok = false;
    if (ctx && ctx.measureText) {
      ctx.font = '100px serif';
      ok = typeof ctx.measureText('Hg').fontBoundingBoxAscent === 'number';
    }
    function fontOf(style, size) {
      return style.fontStyle + ' ' + style.fontWeight + ' ' + size + ' ' + style.fontFamily;
    }
    /* While a font is still loading, the canvas reports fallback metrics.
       Then the old measurement applies (return null). */
    function loaded(style) {
      if (!document.fonts) { return true; }
      if (document.fonts.status && document.fonts.status !== 'loaded') { return false; }
      return !document.fonts.check || document.fonts.check(fontOf(style, style.fontSize));
    }
    function ascent(style) {
      var key = style.fontStyle + ' ' + style.fontWeight + ' ' + style.fontFamily;
      var a = fonts[key];
      if (a === undefined) {
        ctx.font = fontOf(style, '100px');
        a = (ctx.measureText('Hg').fontBoundingBoxAscent || 0) / 100;
        fonts[key] = a;
      }
      return a * parseFloat(style.fontSize);
    }
    function transform(text, mode) {
      if (mode === 'uppercase') { return text.toUpperCase(); }
      if (mode === 'lowercase') { return text.toLowerCase(); }
      if (mode === 'capitalize') {
        return text.replace(/(^|\s)\S/g, function (m) { return m.toUpperCase(); });
      }
      return text;
    }
    function ink(style, text) {
      ctx.font = fontOf(style, style.fontSize);
      var m = ctx.measureText(transform(text, style.textTransform));
      return { asc: m.actualBoundingBoxAscent, desc: m.actualBoundingBoxDescent };
    }
    /* Characters of a text node grouped by line (only when needed). */
    function lines(node) {
      var text = node.nodeValue, out = [], range = document.createRange();
      for (var i = 0; i < text.length; i++) {
        range.setStart(node, i);
        range.setEnd(node, i + 1);
        var rc = range.getBoundingClientRect();
        if (rc.width === 0 && rc.height === 0) {
          if (out.length) { out[out.length - 1].text += text[i]; }
          continue;
        }
        var line = null;
        for (var j = 0; j < out.length; j++) {
          if (Math.abs(out[j].top - rc.top) < 1) { line = out[j]; break; }
        }
        if (!line) { line = { top: rc.top, text: '' }; out.push(line); }
        line.text += text[i];
      }
      return out;
    }
    function overflow(box) {
      if (!ok) { return null; }
      var cs = getComputedStyle(box), r = box.getBoundingClientRect();
      /* The padding box decides, as with scrollHeight: the ink may use the
         padding, but not cross the border. */
      var top = r.top + parseFloat(cs.borderTopWidth);
      var bottom = r.bottom - parseFloat(cs.borderBottomWidth);
      var worst = -1e9;
      var walker = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
      var node;
      while ((node = walker.nextNode())) {
        if (!node.nodeValue.trim()) { continue; }
        var parent = node.parentElement, ps = getComputedStyle(parent);
        if (ps.visibility !== 'visible') { continue; }
        if (!loaded(ps)) { return null; }
        var asc = ascent(ps);
        var range = document.createRange();
        range.selectNodeContents(node);
        var rects = range.getClientRects();
        if (!rects.length) { continue; }
        /* Cheap check: ink height of the whole text on the first and last line. */
        var whole = ink(ps, node.nodeValue);
        var first = rects[0], last = rects[rects.length - 1];
        var low = Math.max(top - (first.top + asc - whole.asc), (last.top + asc + whole.desc) - bottom);
        if (low <= 0.5) {
          if (low > worst) { worst = low; }
          continue;
        }
        /* Exact check: the characters that really sit on each line. */
        var perLine = lines(node);
        for (var i = 0; i < perLine.length; i++) {
          var k = ink(ps, perLine[i].text);
          var baseline = perLine[i].top + asc;
          worst = Math.max(worst, top - (baseline - k.asc), (baseline + k.desc) - bottom);
        }
      }
      return worst;
    }
    return {
      ok: ok,
      overflow: overflow,
      reset: function () { fonts = {}; }
    };
  })();

  /* Overflow of a face: the face itself and the single boxes inside it. */
  function overflows(f) {
    if (f.scrollHeight > f.clientHeight + 0.5) { return true; }
    var boxes = f.querySelectorAll('.opt, .ex, .q, .plate, .optimg');
    for (var i = 0; i < boxes.length; i++) {
      var b = boxes[i];
      var ink = INK.ok && !b.classList.contains('optimg') ? INK.overflow(b) : null;
      var tall = ink === null ? b.scrollHeight > b.clientHeight + 0.5 : ink > 0.5;
      if (tall) { return true; }
      /* Check the width too: long words would cross the card edge. */
      if (b.scrollWidth > b.clientWidth + 0.5) { return true; }
    }
    return false;
  }

  /* --------------------------------------------------------------- events */
  function dispatch(event) {
    if (!app) { return; }
    withString(JSON.stringify(event), function (ptr, len) {
      app.dispatch(ptr, len);
    });
  }

  function onFilterChange() {
    dispatch({
      type: 'change',
      section: filterSection ? filterSection.value : 'all',
      level: filterLevel ? filterLevel.value : 'all',
      backs: !!(optBacks && optBacks.checked)
    });
  }

  if (filterSection) { filterSection.addEventListener('change', onFilterChange); }
  if (filterLevel) { filterLevel.addEventListener('change', onFilterChange); }
  if (optBacks) { optBacks.addEventListener('change', onFilterChange); }
  if (optBleed) {
    optBleed.addEventListener('change', function (e) {
      dispatch({ type: 'bleed', checked: !!e.target.checked });
    });
  }
  if (optMarks) {
    optMarks.addEventListener('change', function (e) {
      dispatch({ type: 'marks', checked: !!e.target.checked });
    });
  }
  if (btnPrint) {
    btnPrint.addEventListener('click', function () { window.print(); });
  }

  /* --------------------------------------------------------------- imports */
  var imports = {
    cards: {
      node: function (kind, id, hp, hl) {
        var el = holder(read(hp, hl));
        if (kind === 0) { nodes.rules = el; }
        else if (kind === 1) { nodes.fronts[id] = el; }
        else if (kind === 2) { nodes.backs[id] = el; }
        else { nodes.rulesBack = el; }
      },
      sheet_clear: function () {
        if (sheet) { sheet.textContent = ''; }
      },
      sheet_append: function (kind, id) {
        var el = nodeOf(kind, id);
        if (sheet && el) { sheet.appendChild(el); }
      },
      number: function (kind, id, n, total) {
        var el = nodeOf(kind, id);
        if (el) { setNumber(el, n, total); }
      },
      set_fit: function (kind, id, face, vp, vl) {
        var f = faceOf(kind, id, face);
        if (f) {
          f.style.setProperty('--fit', read(vp, vl));
          void f.offsetHeight;
        }
      },
      face_count: function (kind, id) {
        var card = nodeOf(kind, id);
        return card ? card.querySelectorAll('.face').length : 0;
      },
      overflows: function (kind, id, face) {
        var f = faceOf(kind, id, face);
        return f && overflows(f) ? 1 : 0;
      },
      card_attr: function (kind, id, np, nl, vp, vl, present) {
        var el = nodeOf(kind, id);
        if (!el) { return; }
        if (present) { el.setAttribute(read(np, nl), read(vp, vl)); }
        else { el.removeAttribute(read(np, nl)); }
      },
      attr: function (sp, sl, np, nl, vp, vl, present) {
        var el = first(read(sp, sl));
        if (!el) { return; }
        if (present) { el.setAttribute(read(np, nl), read(vp, vl)); }
        else { el.removeAttribute(read(np, nl)); }
      },
      class: function (sp, sl, np, nl, on) {
        var el = first(read(sp, sl));
        if (el) { el.classList.toggle(read(np, nl), !!on); }
      },
      text: function (sp, sl, tp, tl) {
        var el = first(read(sp, sl));
        if (el) { el.textContent = read(tp, tl); }
      },
      option: function (vp, vl) {
        var value = read(vp, vl);
        var o = document.createElement('option');
        o.value = value;
        o.textContent = value;
        if (filterSection) { filterSection.appendChild(o); }
      },
      print_state: function (tp, tl, ready) {
        setPrintState(read(tp, tl), !!ready);
      },
      ink_reset: function () { INK.reset(); },
      log: function (mp, ml) { console.info('[gkt-cards] ' + read(mp, ml)); }
    }
  };

  /* --------------------------------------------------------------- images */
  function imagesLoaded() {
    var imgs = Array.prototype.slice.call(document.querySelectorAll('img'));
    return Promise.all(imgs.map(function (img) {
      if (img.complete && img.naturalWidth) { return Promise.resolve(true); }
      return new Promise(function (resolve) {
        img.addEventListener('load', function () { resolve(img.naturalWidth > 0); });
        img.addEventListener('error', function () { resolve(false); });
      });
    }));
  }

  /* Print only when everything is ready: fonts and all images. An image that
     arrives later changes the height of the picture boxes and with it the
     autofit, so the measurement is repeated after the images have loaded. */
  function settle() {
    imagesLoaded().then(function (results) {
      var failed = results.filter(function (ok) { return !ok; }).length;
      dispatch({ type: 'settle', failed: failed });
    });
  }

  /* ------------------------------------------------------------- start-up */
  function fail(error) {
    console.error('[gkt-cards] the WebAssembly module could not be started', error);
    var box = document.createElement('p');
    box.setAttribute('role', 'alert');
    box.style.cssText = 'position:fixed;left:16px;right:16px;top:16px;z-index:99;' +
      'margin:0;padding:12px 16px;border-radius:10px;background:#0d1b2a;color:#fff;' +
      'font:600 15px/1.4 system-ui,sans-serif';
    box.textContent = 'Die Karten konnten nicht gestartet werden. Bitte die Seite neu laden.';
    document.body.appendChild(box);
  }

  function base64ToBytes(text) {
    var raw = window.atob(text);
    var out = new Uint8Array(raw.length);
    for (var i = 0; i < raw.length; i++) { out[i] = raw.charCodeAt(i); }
    return out;
  }

  function payload() {
    return {
      deck: window.DECK || [],
      explain: window.EXPLAIN || [],
      explainCard: window.EXPLAIN_CARD || {},
      explainSkip: window.EXPLAIN_SKIP || [],
      banners: window.BANNERS || {},
      imgDesc: window.IMG_DESC || {},
      bodyVariant: document.body.getAttribute('data-v'),
      search: window.location.search || '',
      filterSection: filterSection ? filterSection.value : 'all',
      filterLevel: filterLevel ? filterLevel.value : 'all',
      backs: !!(optBacks && optBacks.checked)
    };
  }

  function boot() {
    var source = window.__GKT_CARDS_WASM_BASE64__;
    if (!source) { fail(new Error('wasm.js did not provide the module')); return; }
    var module;
    try { module = base64ToBytes(source); } catch (err) { fail(err); return; }
    WebAssembly.instantiate(module, imports).then(function (result) {
      app = result.instance.exports;
      try {
        withString(JSON.stringify(payload()), function (ptr, len) { app.init(ptr, len); });
      } catch (err) { fail(err); return; }
      if (document.fonts && document.fonts.ready) {
        document.fonts.ready.then(settle);
      } else {
        settle();
      }
    }, fail);
  }

  boot();
})();
