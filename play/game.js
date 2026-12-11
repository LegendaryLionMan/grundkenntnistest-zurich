/* ==========================================================================
   Grundkenntnistest Zürich – Quiz
   Liest dieselben Kartendaten wie das Kartenspiel (src/data/*.js, src/explain.js).
   Kein Build, keine Abhaengigkeiten, kein Login: die Runde lebt nur im Speicher.
   ========================================================================== */
(function () {
  'use strict';

  var LETTERS = ['a', 'b', 'c', 'd'];

  var CHAPTERS = {
    '1': { t: 'Demokratie und Föderalismus', s: [['1.1', 'Bund'], ['1.2', 'Kanton'], ['1.3', 'Gemeinde']] },
    '2': { t: 'Sozialstaat und Zivilgesellschaft', s: [['2.1', 'Bund'], ['2.2', 'Kanton'], ['2.3', 'Gemeinde']] },
    '3': { t: 'Geschichte', s: [['3.1', 'Bund'], ['3.2', 'Kanton']] },
    '4': { t: 'Geografie', s: [['4.1', 'Bund'], ['4.2', 'Kanton']] },
    '5': { t: 'Kultur und Alltagskultur', s: [['5.1', 'Bund'], ['5.2', 'Kanton']] }
  };

  /* ---------- Daten ---------- */
  var CARDS = (window.DECK || []).map(function (row, i) {
    var p = row.split('|');
    return {
      id: i + 1,
      section: p[0], level: p[1], q: p[2],
      opts: [p[3], p[4], p[5], p[6]],
      correct: parseInt(p[7], 10),
      isImg: p[8] === 'img',
      page: (window.PAGE_OF || [])[i] || 0,
      expl: (window.EXPLAIN_CARD && window.EXPLAIN_CARD[i + 1] != null)
        ? window.EXPLAIN[window.EXPLAIN_CARD[i + 1]] : ''
    };
  });

  /* Gebaute Fassungen (tools/build-quiz.py) legen ihre Bilder in window.QUIZ_ASSETS
     ab: Schluessel ist der Pfad der Entwicklungsfassung, Wert die fertige Adresse
     (Data-URI im Einzeldatei-Quiz, Datei im Pages-Ordner). Ohne die Tabelle gilt
     der Pfad der Entwicklungsfassung, die Seite laeuft also ohne Build. */
  function asset(path) {
    var map = window.QUIZ_ASSETS;
    return (map && map[path]) || path;
  }

  /* Mosaikband der Startkarte (im Druck die Rueckseite der Anleitungskarte). */
  var SPLASH_ART = '../src/assets/explore/mosaik/explore-mosaik-querschnitt.jpg';

  function imgSrc(card, i) {
    var n = card.id < 10 ? '00' + card.id : (card.id < 100 ? '0' + card.id : '' + card.id);
    return asset('../src/assets/source/q' + n + '_' + LETTERS[i] + '.png');
  }

  function esc(s) {
    return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;')
      .replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }

  /* ---------- Karte im Stil der gedruckten Karten ---------- */
  function pad(n) { return (n < 10 ? '0' : '') + n; }

  /* Jede Karte hat ein eigenes Banner (src/banners.js, dieselben Bilder wie im Druck). */
  function bannerSrc(c) {
    var b = window.BANNERS && window.BANNERS[c.id];
    return b ? asset('../src/' + b) : '';
  }

  function art(c) {
    var src = bannerSrc(c);
    return src ? '<div class="art" style="background-image:url(' + src + ')"></div>' : '';
  }

  function head(c) {
    return '<div class="hd">' +
      '<div class="hd-l"><div class="num">' + pad(c.id) + '<span class="tot">/' + CARDS.length + '</span></div></div>' +
      '<div class="tag">' + esc(c.section) + '<span class="lv">' + esc(c.level) + '</span></div>' +
      '</div>';
  }

  function foot(back) {
    return '<div class="ft"><span class="ch">Grundkenntnistest</span><span>' + (back ? 'Antwort' : 'Frage') + '</span></div>';
  }

  function shuffle(list) {
    var a = list.slice();
    for (var i = a.length - 1; i > 0; i--) {
      var j = Math.floor(Math.random() * (i + 1));
      var t = a[i]; a[i] = a[j]; a[j] = t;
    }
    return a;
  }

  /* ---------- Sitzung (nur im Speicher, kein Login, kein Speichern) ---------- */
  var session = {};          // id -> { right:bool, wrong:bool }
  var state = { round: [], pos: 0, answered: false };

  function touch(card, ok) {
    var s = session[card.id] || (session[card.id] = { right: false, wrong: false });
    if (ok) s.right = true; else s.wrong = true;
  }
  function failedCards() {
    return CARDS.filter(function (c) { return session[c.id] && !session[c.id].right; });
  }

  /* ---------- DOM ---------- */
  function $(id) { return document.getElementById(id); }
  var screens = { start: $('screen-start'), play: $('screen-play'), result: $('screen-result') };
  var card = $('card'), front = $('front'), back = $('back');
  var btnNext = $('btnNext'), bar = $('bar'), counter = $('counter'), progressWrap = $('progressWrap');
  var btnInfo = $('btnInfo'), infoDialog = $('infoDialog');
  var footEl = $('foot'), splash = $('splash');

  function show(name) {
    Object.keys(screens).forEach(function (k) { screens[k].hidden = (k !== name); });
    progressWrap.hidden = (name !== 'play');
    /* Das Info-Zeichen gehoert zum Startbildschirm; im Spiel und im Resultat stoert es die Leiste. */
    btnInfo.hidden = (name !== 'start');
    /* Der Hinweis im Fuss gehoert zum Startbildschirm; im Spiel und im Resultat stoert er. */
    footEl.hidden = (name !== 'start');
    window.scrollTo(0, 0);
  }

  /* ---------- Mehr erfahren ---------- */
  function closeInfo() {
    if (typeof infoDialog.close === 'function') infoDialog.close();
    else infoDialog.removeAttribute('open');
  }
  btnInfo.addEventListener('click', function () {
    if (typeof infoDialog.showModal === 'function') infoDialog.showModal();
    else infoDialog.setAttribute('open', '');
  });
  $('infoClose').addEventListener('click', closeInfo);
  /* Klick auf den abgedunkelten Hintergrund schliesst das Fenster, Klicks im Inhalt nicht. */
  infoDialog.addEventListener('click', function (e) {
    if (e.target === infoDialog) closeInfo();
  });

  /* Fortschritt zaehlt die beantworteten Karten, nicht die Position: auf der
     ersten Karte steht die Leiste sonst bei 0 Prozent. */
  function updateProgress() {
    var done = state.pos + (state.answered ? 1 : 0);
    bar.style.width = (state.round.length ? done / state.round.length * 100 : 0) + '%';
  }

  /* ---------- Startbildschirm ---------- */
  function chapterCount(n) {
    return CARDS.filter(function (c) { return c.section.charAt(0) === n; }).length;
  }

  function buildChapters() {
    var wrap = $('chapters'); wrap.innerHTML = '';
    Object.keys(CHAPTERS).forEach(function (n) {
      var ch = CHAPTERS[n];
      var label = document.createElement('label');
      label.className = 'chapter';
      label.innerHTML =
        '<input type="checkbox" value="' + n + '" checked>' +
        '<span><b>' + n + ' · ' + esc(ch.t) + '</b><small>' +
        ch.s.map(function (x) { return esc(x[0]) + ' ' + esc(x[1]); }).join(' · ') +
        '</small></span><span class="n">' + chapterCount(n) + '</span>';
      wrap.appendChild(label);
    });
    wrap.addEventListener('change', updateHint);
  }

  function selectedChapters() {
    return Array.prototype.slice.call(document.querySelectorAll('#chapters input:checked'))
      .map(function (i) { return i.value; });
  }

  function selectedCount() {
    var b = document.querySelector('.count.sel');
    return b ? parseInt(b.getAttribute('data-count'), 10) : 0;
  }

  /* 'random' (Standard) oder 'seq': der Reihe nach, wie die Karten im Satz stehen. */
  function selectedMode() {
    var b = document.querySelector('.mode.sel');
    return b ? b.getAttribute('data-mode') : 'random';
  }

  function mark(btn, on) {
    btn.classList.toggle('on', on);
    btn.setAttribute('aria-pressed', on ? 'true' : 'false');
  }

  function updateHint() {
    var sel = selectedChapters();
    var pool = CARDS.filter(function (c) { return sel.indexOf(c.section.charAt(0)) !== -1; });
    var count = selectedCount();
    var seq = selectedMode() === 'seq';
    var n = count > 0 ? Math.min(count, pool.length) : pool.length;
    $('startHint').textContent = pool.length === 0
      ? 'Bitte mindestens ein Kapitel auswählen.'
      : (count > 0 ? n + (seq ? ' Fragen in Reihenfolge' : ' zufällige Fragen') : 'Alle ' + n + ' Fragen') +
        ' aus ' + sel.length + (sel.length === 1 ? ' Kapitel' : ' Kapiteln');
    $('btnStart').disabled = pool.length === 0;
    /* "Alle auswählen" ist hervorgehoben, solange alle Kapitel markiert sind, "Keine", solange keines markiert ist. */
    var total = document.querySelectorAll('#chapters input').length;
    mark($('btnAll'), sel.length === total);
    mark($('btnNone'), sel.length === 0);
  }

  /* Auswahl aus einer Knopfgruppe: genau einer ist aktiv (Anzahl, Reihenfolge). */
  function pick(wrap, cls) {
    wrap.addEventListener('click', function (e) {
      var b = e.target.closest('.' + cls); if (!b) return;
      wrap.querySelectorAll('.' + cls).forEach(function (x) {
        x.classList.remove('sel');
        x.setAttribute('aria-pressed', 'false');
      });
      b.classList.add('sel');
      b.setAttribute('aria-pressed', 'true');
      updateHint();
    });
  }
  pick($('counts'), 'count');
  pick($('modes'), 'mode');
  $('btnAll').addEventListener('click', function () {
    document.querySelectorAll('#chapters input').forEach(function (i) { i.checked = true; }); updateHint();
  });
  $('btnNone').addEventListener('click', function () {
    document.querySelectorAll('#chapters input').forEach(function (i) { i.checked = false; }); updateHint();
  });

  /* ---------- Runde starten ---------- */
  function startRound(list) {
    state.round = list; state.pos = 0; state.answered = false;
    show('play'); renderCard();
  }

  $('btnStart').addEventListener('click', function () {
    var sel = selectedChapters();
    var pool = CARDS.filter(function (c) { return sel.indexOf(c.section.charAt(0)) !== -1; });
    if (!pool.length) return;
    var count = selectedCount();
    /* Sequenziell: die ersten N Karten der gewaehlten Kapitel in Satzreihenfolge, sonst gemischt. */
    var list = selectedMode() === 'seq' ? pool.slice() : shuffle(pool);
    startRound(count > 0 ? list.slice(0, count) : list);
  });

  /* ---------- Karte ---------- */
  /* Wende-Animation: die Karte dreht sich um die senkrechte Achse; waehrend sie
     kantensteht (90 Grad) wird die sichtbare Seite gewechselt. Es ist immer nur
     eine Flaeche sichtbar – das verhindert Ueberbleibsel aus dem 3D-Raster. */
  var face = 'front';   // logisch sichtbare Seite: 'front' oder 'back'
  var turnId = 0;   // laufende Wende; alte Zeitgeber werden so wirkungslos

  function prefersReduced() {
    return window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function showFace(which) {
    /* Explizit 'block': '' wuerde auf display:none aus game.css zurueckfallen. */
    front.style.display = (which === 'front') ? 'block' : 'none';
    back.style.display = (which === 'back') ? 'block' : 'none';
  }

  function turnCard(which) {
    turnId++;
    face = which;
    if (prefersReduced()) { showFace(which); return; }
    var tid = turnId;
    card.style.transition = '';
    card.style.transform = 'rotateY(-90deg)';
    window.setTimeout(function () {
      if (tid !== turnId) return;
      showFace(which);
      card.style.transition = 'none';
      card.style.transform = 'rotateY(90deg)';
      void card.offsetWidth;
      card.style.transition = '';
      card.style.transform = 'rotateY(0deg)';
    }, 280);
  }

  function renderCard() {
    var c = state.round[state.pos];
    state.answered = false;
    back.innerHTML = '';
    $('live').textContent = '';
    btnNext.hidden = true;
    $('flipHint').hidden = true;
    face = 'front';
    card.classList.remove('turnable');
    updateProgress();
    counter.textContent = (state.pos + 1) + ' / ' + state.round.length;

    var optsHtml;
    if (c.isImg) {
      optsHtml = '<div class="optimg">' + c.opts.map(function (o, i) {
        return '<button class="oi" data-i="' + i + '"><span class="k">' + LETTERS[i] + '</span>' +
          '<img src="' + imgSrc(c, i) + '" alt="Antwortvariante ' + LETTERS[i] + '"></button>';
      }).join('') + '</div>';
    } else {
      optsHtml = '<ul class="opts">' + c.opts.map(function (o, i) {
        return '<li><button class="opt" data-i="' + i + '"><span class="k">' + LETTERS[i] + '</span>' +
          '<span>' + esc(o) + '</span></button></li>';
      }).join('') + '</ul>';
    }

    front.innerHTML =
      head(c) +
      '<div class="qtext">' + esc(c.q) + '</div>' + optsHtml +
      foot(false) + art(c);

    /* Banner und Antwortbilder der naechsten Karte vorladen, damit beim
       Weiterblaettern nichts nachlaedt. */
    var upcoming = state.round[state.pos + 1];
    if (upcoming) {
      var upcomingSrcs = [bannerSrc(upcoming)];
      if (upcoming.isImg) {
        for (var u = 0; u < 4; u++) upcomingSrcs.push(imgSrc(upcoming, u));
      }
      upcomingSrcs.forEach(function (src) {
        if (src) { var preload = new Image(); preload.src = src; }
      });
    }

    /* Neue Karte sofort sichtbar, sanft eingeblendet. */
    turnId++;
    card.style.transition = 'none';
    card.style.transform = 'none';
    showFace('front');
    void card.offsetWidth;
    card.style.transition = '';
    if (!prefersReduced()) {
      var wrap = card.parentElement;
      wrap.classList.remove('enter');
      void wrap.offsetWidth;
      wrap.classList.add('enter');
    }
  }

  /* Klick auf die Karte: vor dem Antworten waehlt man eine Option; danach wendet die
     Karte beliebig oft zwischen Frage und Antwort. Weiter geht es nur ueber den Knopf. */
  card.addEventListener('click', function (e) {
    if (!state.answered) {
      var b = e.target.closest('[data-i]');
      if (b && front.contains(b)) answer(parseInt(b.getAttribute('data-i'), 10));
      return;
    }
    toggleCard();
  });
  /* Die Karte selbst traegt keine Rolle mehr (sie enthaelt Knoepfe); das Wenden
     hat einen eigenen, fokussierbaren Knopf. */
  $('flipHint').addEventListener('click', function () {
    if (state.answered) toggleCard();
  });

  function toggleCard() {
    var to = (face === 'front') ? 'back' : 'front';
    $('flipHint').textContent = (to === 'back')
      ? 'Karte antippen, um die Frage nochmals zu sehen'
      : 'Karte antippen, um die Antwort wieder zu sehen';
    $('live').textContent = (to === 'back') ? 'Antwort' : 'Frage';
    turnCard(to);
  }

  function answer(i) {
    if (state.answered) return;
    var c = state.round[state.pos];
    var ok = (i === c.correct);
    state.answered = true;
    touch(c, ok);

    var ansInner = function (idx) {
      return c.isImg
        ? '<img src="' + imgSrc(c, idx) + '" alt="">'
        : '<span>' + esc(c.opts[idx]) + '</span>';
    };

    back.innerHTML =
      head(c) +
      '<div class="badge ' + (ok ? 'ok">✓ Richtig' : 'bad">✕ Leider falsch') + '</div>' +
      '<div class="plate">' +
        '<div class="lbl">Richtige Antwort</div>' +
        '<div class="ans"><span class="kk">' + LETTERS[c.correct] + '</span>' + ansInner(c.correct) + '</div>' +
      '</div>' +
      (ok ? '' :
        '<div class="ex yours"><span class="exl">Deine Antwort</span>' +
        '<div class="ans wrong"><span class="kk2">' + LETTERS[i] + '</span>' + ansInner(i) + '</div></div>') +
      (c.expl ? '<div class="ex"><span class="exl">Hintergrund</span>' + esc(c.expl) + '</div>' : '') +
      foot(true) + art(c);

    $('live').textContent = (ok ? 'Richtig! ' : 'Leider falsch. ') + 'Richtige Antwort: ' +
      (c.isImg ? 'Variante ' + LETTERS[c.correct] : c.opts[c.correct]);

    /* Vorderseite: richtige und gewaehlte Option markieren, Karte wird wendbar. */
    Array.prototype.forEach.call(front.querySelectorAll('[data-i]'), function (el) {
      var idx = parseInt(el.getAttribute('data-i'), 10);
      if (idx === c.correct) el.classList.add('right');
      else if (idx === i) el.classList.add('wrong');
      el.disabled = true;
    });
    card.classList.add('turnable');
    $('flipHint').hidden = false;
    updateProgress();

    turnCard('back');
    /* Der Zeitgeber gehoert zu dieser Karte: wer vorher weiterblaettert, darf den
       Knopf auf der naechsten, unbeantworteten Karte nicht mehr sehen. */
    var tid = turnId;
    var pos = state.pos;
    window.setTimeout(function () {
      if (tid !== turnId || !state.answered || state.pos !== pos) return;
      btnNext.hidden = false;
      btnNext.textContent = (state.pos + 1 >= state.round.length) ? 'Resultat anzeigen' : 'Weiter';
      btnNext.focus({ preventScroll: true });
    }, prefersReduced() ? 0 : 280);
  }

  btnNext.addEventListener('click', function () {
    if (!state.answered) return;
    if (state.pos + 1 >= state.round.length) { renderResult(); return; }
    state.pos++; renderCard();
    window.scrollTo(0, 0);
  });

  /* ---------- Resultat ---------- */
  function renderResult() {
    var touched = CARDS.filter(function (c) { return session[c.id]; });
    var right = touched.filter(function (c) { return session[c.id].right; });
    var wrong = touched.filter(function (c) { return !session[c.id].right; });

    bar.style.width = '100%';
    counter.textContent = state.round.length + ' / ' + state.round.length;
    $('score').innerHTML =
      '<span><span class="num ok">' + right.length + '</span><br>richtig</span>' +
      '<span><span class="num bad">' + wrong.length + '</span><br>falsch</span>' +
      '<span><span class="num">' + touched.length + '</span><br>beantwortet</span>';

    /* Tabelle nach Seiten im Original-Fragenkatalog: nur die Zahlen, keine Fragenliste. */
    var byPage = {};
    touched.forEach(function (c) {
      var g = byPage[c.page] || (byPage[c.page] = { right: 0, wrong: 0, sections: [] });
      if (session[c.id].right) g.right++; else g.wrong++;
      var s = c.section + ' · ' + c.level;
      if (g.sections.indexOf(s) === -1) g.sections.push(s);
    });
    var rows = Object.keys(byPage).map(Number).sort(function (a, b) { return a - b; })
      .map(function (p) {
        var g = byPage[p];
        return '<tr><td>S. ' + p + '<small>' + esc(g.sections.join(' / ')) + '</small></td>' +
          '<td' + (g.right ? '' : ' class="zero"') + '>' + g.right + '</td>' +
          '<td' + (g.wrong ? '' : ' class="zero"') + '>' + g.wrong + '</td></tr>';
      }).join('');
    $('stats').innerHTML =
      '<tr><th>Seite</th><th>Richtig</th><th>Falsch</th></tr>' + rows;

    var retry = $('btnRetry');
    retry.textContent = 'Fehler wiederholen (' + wrong.length + ')';
    retry.disabled = wrong.length === 0;
    show('result');
    $('resultHeading').focus({ preventScroll: true });
  }

  $('btnRetry').addEventListener('click', function () {
    var list = shuffle(failedCards());
    if (list.length) startRound(list);
  });
  $('btnNew').addEventListener('click', function () {
    session = {}; state.round = []; state.pos = 0;
    show('start'); updateHint();
  });

  /* Runde beenden: mit Antworten geht es zum Resultat, ohne Antworten zurueck zur Auswahl. */
  $('btnQuit').addEventListener('click', function () {
    var done = state.pos + (state.answered ? 1 : 0);
    var touched = state.round.slice(0, done).some(function (c) { return !!session[c.id]; });
    if (touched) { renderResult(); return; }
    state.round = []; state.pos = 0; state.answered = false;
    show('start'); updateHint();
  });

  /* ---------- Tastatur: 1-4 antworten, Enter weiter ---------- */
  document.addEventListener('keydown', function (e) {
    /* Solange die Startkarte liegt, gehoeren die Tasten ihr: kein Start hinter der Karte. */
    if (splash && !splash.hidden) return;
    /* Solange das Info-Fenster offen ist, gehoeren die Tasten dem Fenster. */
    if (infoDialog.open) {
      /* Ohne showModal() schliesst Esc nicht von selbst. */
      if (e.key === 'Escape' && typeof infoDialog.showModal !== 'function') closeInfo();
      return;
    }
    if (!screens.play.hidden) {
      /* Tastenkuerzel des Browsers (Strg/Cmd/Alt + Ziffer) nicht abfangen. */
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      if (!state.answered && e.key >= '1' && e.key <= '4') {
        answer(parseInt(e.key, 10) - 1);
      } else if (state.answered && e.key === 'Enter') {
        /* Knopf mit Fokus klickt sich selbst. */
        if (e.target === btnNext || e.target === $('flipHint') || e.target === $('btnQuit')) return;
        btnNext.click();
      }
    } else if (!screens.start.hidden && e.key === 'Enter') {
      /* Enter startet nur, wenn kein Knopf den Fokus hat: sonst gilt der Knopf. */
      var tag = e.target && e.target.tagName;
      if (tag === 'BODY' || tag === 'INPUT') $('btnStart').click();
    }
  });

  /* ---------- Startkarte ---------- */
  /* Beim Oeffnen liegt die Rueckseite der Anleitungskarte da, bleibt drei Sekunden
     und blendet dann zum Auswahlmenue aus. Nichts wird gespeichert: die Karte
     erscheint bei jedem Oeffnen. */
  var SPLASH_MS = 3000, SPLASH_FADE_MS = 600;
  function regions() {
    return document.querySelectorAll('body > header, body > main, body > footer');
  }
  function hideSplash() {
    if (!splash || splash.hidden) return;
    var fade = prefersReduced() ? 0 : SPLASH_FADE_MS;
    if (fade) splash.classList.add('out');
    window.setTimeout(function () { splash.hidden = true; }, fade);
    regions().forEach(function (el) { el.inert = false; });
  }

  /* ---------- Start ---------- */
  $('deckSize').textContent = CARDS.length;
  buildChapters();
  updateHint();
  show('start');
  if (splash) {
    $('splashCount').textContent = CARDS.length;
    $('splashArt').style.backgroundImage = 'url(' + asset(SPLASH_ART) + ')';
    /* Hinter der Karte ist die Seite gesperrt: kein Klick, kein Fokus, kein Start. */
    regions().forEach(function (el) { el.inert = true; });
    window.setTimeout(hideSplash, SPLASH_MS);
    /* Erst danach gilt die Karte als vom Skript uebernommen (siehe game.css). */
    splash.classList.add('js');
  }
})();
