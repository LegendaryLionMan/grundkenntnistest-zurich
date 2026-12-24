/* ==========================================================================
   Grundkenntnistest Zürich – Quiz: browser bridge (host.js)

   Loads the WebAssembly module (base64 in wasm.js), hands the card data to the
   Rust core and forwards DOM events to it. JavaScript stays limited to browser
   APIs, DOM access and start-up; every decision is taken in Rust.

   ABI (module "browser", all strings are UTF-8 pointer + length pairs):
     imports  html(sel, html) · text(sel, text) · attr(sel, name, value, present)
              class(sel, name, on) · style(sel, prop, value) · focus(sel)
              listen(event) · timeout(ms, token) · media(query) -> i32
              seed() -> f64 · asset(logical, out, cap) -> usize
              preload(token, urls_json) · call(sel, method) · log(message)
     exports  memory · alloc(len) -> ptr · dealloc(ptr, len)
              init(ptr, len)  – dataset JSON
              dispatch(ptr, len) – event JSON
   ========================================================================== */
(function () {
  'use strict';

  var app = null;
  var decoder = new TextDecoder();
  var encoder = new TextEncoder();
  var registered = {};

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

  /* Built versions (tools/build-quiz.py) publish their images in
     window.QUIZ_ASSETS: key = path of the development version, value = the
     finished address. Without the table the development path is used, so the
     page also runs without a build. */
  function asset(path) {
    var map = window.QUIZ_ASSETS;
    return (map && map[path]) || path;
  }

  function dialogOpen() {
    return !!document.querySelector('dialog[open]');
  }

  function toInt(value) {
    if (value === null || value === undefined || value === '') { return null; }
    var n = parseInt(value, 10);
    return isNaN(n) ? null : n;
  }

  /* --------------------------------------------------------------- events */
  function dispatch(event) {
    if (!app) { return; }
    withString(JSON.stringify(event), function (ptr, len) {
      app.dispatch(ptr, len);
    });
  }

  function onKeydown(ev) {
    // An auto-repeated key press must not reach the application again: the
    // current quiz reacts to a fresh press only.
    if (ev.repeat) { return; }
    var target = ev.target;
    dispatch({
      type: 'key',
      key: ev.key || '',
      ctrl: !!ev.ctrlKey,
      alt: !!ev.altKey,
      meta: !!ev.metaKey,
      tag: target && target.tagName ? target.tagName : '',
      prevented: !!ev.defaultPrevented,
      dialog: dialogOpen()
    });
  }

  function onClick(ev) {
    var target = ev.target;
    var el = target && target.closest ? target.closest('[data-action]') : null;
    if (!el) { return; }
    dispatch({
      type: 'click',
      action: el.getAttribute('data-action') || '',
      i: toInt(el.getAttribute('data-i')),
      id: el.getAttribute('data-id'),
      tag: target && target.tagName ? target.tagName : '',
      self: el === target,
      dialog: dialogOpen()
    });
  }

  function listen(event) {
    if (registered[event]) { return; }
    registered[event] = true;
    if (event === 'keydown') {
      document.addEventListener('keydown', onKeydown, false);
    } else if (event === 'click') {
      document.addEventListener('click', onClick, false);
    } else {
      document.addEventListener(event, function (ev) {
        var target = ev.target;
        var el = target && target.closest ? target.closest('[data-action]') : null;
        if (!el) { return; }
        dispatch({
          type: event,
          action: el.getAttribute('data-action') || '',
          i: toInt(el.getAttribute('data-i')),
          id: el.getAttribute('data-id'),
          tag: target && target.tagName ? target.tagName : '',
          self: el === target,
          dialog: dialogOpen()
        });
      }, false);
    }
  }

  /* Loads the given logical paths and reports back once all of them decoded. */
  function preload(token, urls) {
    var pending = urls.length;
    var ok = true;
    function done() {
      pending -= 1;
      if (pending <= 0) { dispatch({ type: 'images', token: token, ok: ok }); }
    }
    if (!pending) { dispatch({ type: 'images', token: token, ok: true }); return; }
    urls.forEach(function (url) {
      var img = new Image();
      img.onload = function () {
        if (typeof img.decode === 'function') {
          img.decode().then(function () { done(); }, function () { ok = false; done(); });
        } else {
          done();
        }
      };
      img.onerror = function () { ok = false; done(); };
      img.src = asset(url);
    });
  }

  /* --------------------------------------------------------------- imports */
  var imports = {
    browser: {
      html: function (sp, sl, hp, hl) {
        var el = first(read(sp, sl));
        if (el) { el.innerHTML = read(hp, hl); }
      },
      text: function (sp, sl, tp, tl) {
        var el = first(read(sp, sl));
        if (el) { el.textContent = read(tp, tl); }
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
      style: function (sp, sl, pp, pl, vp, vl) {
        var el = first(read(sp, sl));
        if (el) { el.style.setProperty(read(pp, pl), read(vp, vl)); }
      },
      focus: function (sp, sl) {
        var el = first(read(sp, sl));
        if (el && typeof el.focus === 'function') { el.focus(); }
      },
      listen: function (ep, el) { listen(read(ep, el)); },
      timeout: function (ms, token) {
        window.setTimeout(function () { dispatch({ type: 'timeout', token: token }); }, ms);
      },
      media: function (qp, ql) {
        return window.matchMedia(read(qp, ql)).matches ? 1 : 0;
      },
      seed: function () { return Math.floor(Math.random() * 4294967296); },
      asset: function (lp, ll, out, cap) {
        var data = encoder.encode(asset(read(lp, ll)));
        if (cap >= data.length && out) {
          new Uint8Array(app.memory.buffer, out, data.length).set(data);
        }
        return data.length;
      },
      preload: function (token, up, ul) {
        var urls;
        try { urls = JSON.parse(read(up, ul)); } catch (err) { urls = []; }
        preload(token, Array.isArray(urls) ? urls : []);
      },
      call: function (sp, sl, mp, ml) {
        var el = first(read(sp, sl));
        var method = read(mp, ml);
        if (el && typeof el[method] === 'function') { el[method](); }
      },
      scroll_top: function () { window.scrollTo(0, 0); },
      log: function (mp, ml) { console.info('[gkt] ' + read(mp, ml)); }
    }
  };

  /* ------------------------------------------------------------- start-up */
  function fail(error) {
    console.error('[gkt] the WebAssembly module could not be started', error);
    var box = document.createElement('p');
    box.setAttribute('role', 'alert');
    box.style.cssText = 'position:fixed;left:16px;right:16px;top:16px;z-index:99;' +
      'margin:0;padding:12px 16px;border-radius:10px;background:#0d1b2a;color:#fff;' +
      'font:600 15px/1.4 system-ui,sans-serif';
    box.textContent = 'Das Quiz konnte nicht gestartet werden. Bitte die Seite neu laden.';
    document.body.appendChild(box);
  }

  function base64ToBytes(text) {
    var raw = window.atob(text);
    var out = new Uint8Array(raw.length);
    for (var i = 0; i < raw.length; i++) { out[i] = raw.charCodeAt(i); }
    return out;
  }

  function init() {
    var payload = {
      deck: window.DECK || [],
      explain: window.EXPLAIN || [],
      explainCard: window.EXPLAIN_CARD || {},
      explainSkip: window.EXPLAIN_SKIP || [],
      banners: window.BANNERS || {},
      imgDesc: window.IMG_DESC || {}
    };
    withString(JSON.stringify(payload), function (ptr, len) { app.init(ptr, len); });
  }

  function boot() {
    var source = window.__GKT_WASM_BASE64__;
    if (!source) { fail(new Error('wasm.js did not provide the module')); return; }
    var module;
    try { module = base64ToBytes(source); } catch (err) { fail(err); return; }
    WebAssembly.instantiate(module, imports).then(function (result) {
      app = result.instance.exports;
      try { init(); } catch (err) { fail(err); }
    }, fail);
  }

  boot();
})();
