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

  /* Reviewed descriptions of the twelve answer images (src/img-desc.js): they
     say what is visible and never name the answer. */
  function imgAlt(card, i) {
    var set = (window.IMG_DESC || {})[card.id];
    return (set && set[LETTERS[i]]) || ('Antwortvariante ' + LETTERS[i]);
  }

  /* Picture questions: an answer is recorded only once all four option images
     are decoded. Until then the buttons stay disabled. */
  function imagesReady() {
    var imgs = front.querySelectorAll('.optimg .oi img');
    for (var i = 0; i < imgs.length; i++) {
      if (!imgs[i].complete || !imgs[i].naturalWidth) return false;
    }
    return true;
  }

  /* Shows the loading state, enables the options when the images are there and
     offers a retry when a download failed. */
  var imgId = 0;
  /* True, sobald ein Ladeversuch der Antwortbilder gescheitert ist. */
  var imgFailed = false;
  function prepareImages() {
    var mine = ++imgId;
    imgFailed = false;
    var box = $('imgState');
    var buttons = front.querySelectorAll('.optimg .oi');
    var imgs = front.querySelectorAll('.optimg .oi img');
    if (!box || !imgs.length) return;
    var pending = imgs.length, failed = false;

    function setState(text, retry) {
      if (mine !== imgId) return;
      box.textContent = text;
      box.hidden = !text;
      if (!retry) return;
      var again = document.createElement('button');
      again.type = 'button';
      again.className = 'ghost small';
      again.textContent = 'Erneut versuchen';
      /* A new card front starts a new download. */
      again.addEventListener('click', function () { renderCard(); });
      box.appendChild(again);
    }

    setState('Antwortbilder werden geladen …', false);
    Array.prototype.forEach.call(imgs, function (img) {
      var done = function (ok) {
        if (mine !== imgId) return;
        if (!ok) failed = true;
        if (--pending > 0) return;
        if (failed) { imgFailed = true; setState('Die Antwortbilder konnten nicht geladen werden.', true); return; }
        Array.prototype.forEach.call(buttons, function (b) { b.disabled = false; });
        setState('', false);
      };
      if (img.complete && img.naturalWidth) { done(true); return; }
      img.addEventListener('load', function () { done(img.naturalWidth > 0); });
      img.addEventListener('error', function () { done(false); });
    });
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
    /* In einer offiziellen Runde traegt eine Bildfrage vor dem Antworten kein
       Banner: es koennte die gesuchte Antwort zeigen. */
    if (state.official && c.isImg && !state.answered) return '';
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

  /* ---------- Runde (nur im Speicher, kein Login, kein Speichern) ---------- */
  /* results: Antworten der laufenden Runde (id -> richtig/falsch), pick: gewaehlte Option der
     aktuellen Karte, finished: true, sobald die letzte Karte beantwortet ist. */
  var state = { round: [], pos: 0, answered: false, pick: null, finished: false, results: {}, official: false };

  /* Die falsch beantworteten Karten der laufenden Runde. */
  function failedCards() {
    return state.round.filter(function (c) { return state.results[c.id] === false; });
  }

  /* ---------- DOM ---------- */
  function $(id) { return document.getElementById(id); }
  var screens = { start: $('screen-start'), play: $('screen-play'), result: $('screen-result') };
  var card = $('card'), front = $('front'), back = $('back');
  var btnNext = $('btnNext'), bar = $('bar'), counter = $('counter'), progressWrap = $('progressWrap');
  var playRow = $('playRow'), deckWrap = $('deckWrap'), btnQuit = $('btnQuit');
  var btnInfo = $('btnInfo'), infoDialog = $('infoDialog');
  var footEl = $('foot'), splash = $('splash');

  function show(name) {
    navId++;
    Object.keys(screens).forEach(function (k) { screens[k].hidden = (k !== name); });
    /* Im Spiel zeigt die Zeile den Fortschritt, sonst die Zahl der Fragen. */
    progressWrap.hidden = (name !== 'play');
    /* In einer offiziellen Runde gibt es keinen Zwischenstand: die Leiste ist nur Anzeige. */
    progressWrap.disabled = state.official;
    deckWrap.hidden = (name === 'play');
    /* Der Hinweis im Fuss gehoert zum Startbildschirm; im Spiel und im Resultat stoert er. */
    footEl.hidden = (name !== 'start');
    updateResume();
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

  /* 'seq' (Standard) oder 'random': der Reihe nach, wie die Karten im Satz stehen. */
  function selectedMode() {
    var b = document.querySelector('.mode.sel');
    return b ? b.getAttribute('data-mode') : 'seq';
  }

  function mark(btn, on) {
    btn.classList.toggle('on', on);
    btn.setAttribute('aria-pressed', on ? 'true' : 'false');
  }

  /* "Offiziell": 50 Fragen, davon 35 aus Bund, 10 aus Kanton und 5 aus Gemeinde, jeweils zufaellig. */
  var OFFICIAL_COUNT = 50;
  var OFFICIAL_MIX = [['BUND', 35], ['KANTON', 10], ['GEMEINDE', 5]];

  function isOfficial() {
    var b = document.querySelector('.count.sel');
    return !!(b && b.hasAttribute('data-official'));
  }

  /* Stellt die Runde wie im offiziellen Test zusammen. Fehlen Karten (abgewaehlte Kapitel),
     wird die Luecke mit den uebrigen Karten der Auswahl gefuellt. */
  function officialList(pool) {
    var list = [];
    OFFICIAL_MIX.forEach(function (m) {
      var group = shuffle(pool.filter(function (c) { return c.level === m[0]; }));
      list = list.concat(group.slice(0, m[1]));
    });
    if (list.length < OFFICIAL_COUNT) {
      var rest = shuffle(pool.filter(function (c) { return list.indexOf(c) === -1; }));
      list = list.concat(rest.slice(0, OFFICIAL_COUNT - list.length));
    }
    return list;
  }

  function deckOrder(list) {
    return list.slice().sort(function (a, b) { return a.id - b.id; });
  }

  function updateHint() {
    var sel = selectedChapters();
    var pool = CARDS.filter(function (c) { return sel.indexOf(c.section.charAt(0)) !== -1; });
    var count = selectedCount();
    var seq = selectedMode() === 'seq';
    var n = count > 0 ? Math.min(count, pool.length) : pool.length;
    var text;
    if (pool.length === 0) {
      text = 'Bitte mindestens ein Kapitel auswählen.';
    } else if (isOfficial()) {
      var mixed = officialList(pool);
      text = mixed.length === OFFICIAL_COUNT
        ? '50 Fragen wie im offiziellen Test: 35 Bund, 10 Kanton, 5 Gemeinde'
        : mixed.length + ' Fragen (offizielle Mischung nicht möglich)';
    } else {
      text = (count > 0 ? n + (seq ? ' Fragen in Reihenfolge' : ' zufällige Fragen') : 'Alle ' + n + ' Fragen') +
        ' aus ' + sel.length + (sel.length === 1 ? ' Kapitel' : ' Kapiteln');
    }
    $('startHint').textContent = text;
    $('btnStart').disabled = pool.length === 0;
    /* "Alle auswählen" ist hervorgehoben, solange alle Kapitel markiert sind, "Keine", solange keines markiert ist. */
    var total = document.querySelectorAll('#chapters input').length;
    mark($('btnAll'), sel.length === total);
    mark($('btnNone'), sel.length === 0);
  }

  /* Auswahl aus einer Knopfgruppe: genau einer ist aktiv (Anzahl, Reihenfolge). */
  function select(wrap, cls, btn) {
    wrap.querySelectorAll('.' + cls).forEach(function (x) {
      x.classList.remove('sel');
      x.setAttribute('aria-pressed', 'false');
    });
    btn.classList.add('sel');
    btn.setAttribute('aria-pressed', 'true');
  }

  function pick(wrap, cls) {
    wrap.addEventListener('click', function (e) {
      var b = e.target.closest('.' + cls); if (!b) return;
      select(wrap, cls, b);
      updateHint();
    });
  }

  /* "Offiziell" sperrt die uebrige Auswahl: 50 Fragen, zufaellige Reihenfolge und alle Kapitel
     sind dann fest eingestellt. Ein zweiter Klick auf "Offiziell" hebt die Sperre auf und
     stellt die Auswahl davor wieder her. */
  var officialPrev = null;

  function lockStart(off) {
    document.querySelectorAll('#counts .count:not(.official), #modes .mode, #chapters input, #btnAll, #btnNone')
      .forEach(function (el) { el.disabled = off; });
  }

  function setOfficial(on) {
    if (on) {
      if (!officialPrev) {
        officialPrev = {
          count: document.querySelector('#counts .count.sel'),
          mode: document.querySelector('#modes .mode.sel'),
          chapters: Array.prototype.map.call(document.querySelectorAll('#chapters input'), function (i) { return i.checked; })
        };
      }
      select($('counts'), 'count', document.querySelector('.count.official'));
      select($('modes'), 'mode', document.querySelector('.mode[data-mode=random]'));
      document.querySelectorAll('#chapters input').forEach(function (i) { i.checked = true; });
      lockStart(true);
      return;
    }
    lockStart(false);
    if (officialPrev) {
      if (officialPrev.count) select($('counts'), 'count', officialPrev.count);
      if (officialPrev.mode) select($('modes'), 'mode', officialPrev.mode);
      document.querySelectorAll('#chapters input').forEach(function (i, n) { i.checked = officialPrev.chapters[n]; });
    } else {
      select($('counts'), 'count', document.querySelector('.count[data-count="0"]'));
    }
    officialPrev = null;
  }

  $('counts').addEventListener('click', function (e) {
    var b = e.target.closest('.count'); if (!b) return;
    if (b.hasAttribute('data-official')) { setOfficial(!isOfficial()); updateHint(); return; }
    select($('counts'), 'count', b);
    updateHint();
  });
  pick($('modes'), 'mode');
  $('btnAll').addEventListener('click', function () {
    document.querySelectorAll('#chapters input').forEach(function (i) { i.checked = true; }); updateHint();
  });
  $('btnNone').addEventListener('click', function () {
    document.querySelectorAll('#chapters input').forEach(function (i) { i.checked = false; }); updateHint();
  });

  /* ---------- Runde starten ---------- */
  function startRound(list, official) {
    state.round = list; state.pos = 0; state.answered = false;
    state.pick = null; state.finished = false; state.results = {};
    state.official = !!official;
    show('play'); renderCard();
  }

  $('btnStart').addEventListener('click', function () {
    var sel = selectedChapters();
    var pool = CARDS.filter(function (c) { return sel.indexOf(c.section.charAt(0)) !== -1; });
    if (!pool.length) return;
    var count = selectedCount();
    if (isOfficial()) {
      /* Offiziell: 35 Bund, 10 Kanton, 5 Gemeinde, jeweils zufaellig gezogen. */
      var mixed = officialList(pool);
      startRound(selectedMode() === 'seq' ? deckOrder(mixed) : shuffle(mixed), true);
      return;
    }
    /* Sequenziell: die ersten N Karten der gewaehlten Kapitel in Satzreihenfolge, sonst gemischt. */
    var list = selectedMode() === 'seq' ? pool.slice() : shuffle(pool);
    startRound(count > 0 ? list.slice(0, count) : list, false);
  });

  /* ---------- Karte ---------- */
  /* Wende-Animation: die Karte dreht sich um die senkrechte Achse; waehrend sie
     kantensteht (90 Grad) wird die sichtbare Seite gewechselt. Es ist immer nur
     eine Flaeche sichtbar – das verhindert Ueberbleibsel aus dem 3D-Raster. */
  var face = 'front';   // logisch sichtbare Seite: 'front' oder 'back'
  var turnId = 0;   // laufende Wende; alte Zeitgeber werden so wirkungslos
  var navId = 0;   // laufende Karte, Runde oder Ansicht; alte Zeitgeber werden so wirkungslos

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
    navId++;
    state.answered = false;
    state.pick = null;
    back.innerHTML = '';
    $('live').textContent = 'Frage ' + (state.pos + 1) + ' von ' + state.round.length + '.';
    btnNext.hidden = true;
    /* In einer offiziellen Runde fuehrt kein Knopf zum Zwischenstand. */
    btnQuit.hidden = state.official;
    playRow.hidden = true;
    $('flipHint').hidden = true;
    face = 'front';
    /* Offizielle Runde: die Optionen reagieren ohne Uebergaenge (siehe game.css). */
    front.classList.toggle('official', state.official);
    card.classList.remove('turnable');
    updateProgress();
    counter.textContent = (state.pos + 1) + ' / ' + state.round.length;

    var optsHtml;
    if (c.isImg) {
      optsHtml = '<div class="optimg">' + c.opts.map(function (o, i) {
        return '<button class="oi" data-i="' + i + '" disabled><span class="k">' + LETTERS[i] + '</span>' +
          '<img src="' + imgSrc(c, i) + '" alt="' + esc(imgAlt(c, i)) + '"></button>';
      }).join('') + '</div>' +
        '<p class="imgstate" id="imgState" role="status"></p>';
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
    if (c.isImg) prepareImages();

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
    /* Offiziell bleibt die Wahl bis "Weiter" aenderbar: die Optionen bleiben aktiv. */
    var b = e.target.closest('[data-i]');
    if (b && front.contains(b) && (!state.answered || state.official)) {
      answerWhenReady(parseInt(b.getAttribute('data-i'), 10));
      return;
    }
    if (!state.answered) return;
    /* Offiziell: es gibt keine Antwortseite, die Karte bleibt auf der Frage. */
    if (state.official) return;
    toggleCard();
  });
  /* Die Karte selbst traegt keine Rolle mehr (sie enthaelt Knoepfe); das Wenden
     hat einen eigenen, fokussierbaren Knopf. */
  $('flipHint').addEventListener('click', function () {
    if (state.answered && !state.official) toggleCard();
  });

  function toggleCard() {
    var to = (face === 'front') ? 'back' : 'front';
    $('live').textContent = (to === 'back') ? 'Antwort' : 'Frage';
    turnCard(to);
  }

  /* Zeigt die Knopfzeile unter der Karte: "Weiter" oder "Resultat anzeigen". */
  function showNext() {
    var last = (state.pos + 1 >= state.round.length);
    playRow.hidden = false;
    btnNext.hidden = false;
    btnNext.textContent = last ? 'Resultat anzeigen' : 'Weiter';
    /* Auf der letzten Karte gibt es nichts mehr zu beenden: nur noch das Resultat.
       In einer offiziellen Runde gibt es gar keinen Zwischenstand. */
    btnQuit.hidden = last || state.official;
    btnNext.focus({ preventScroll: true });
  }

  /* Bildfrage: eine Wahl, die vor dem Laden der vier Antwortbilder getroffen wurde, wird
     ausgefuehrt, sobald die Bilder da sind. Ohne dieses Warten ginge ein Tastendruck waehrend
     des Ladens ins Leere. Eine neuere Wahl ersetzt die aeltere; eine neue Karte bricht ab. */
  var pendingPick = null;
  function answerWhenReady(pick) {
    var c = state.round[state.pos];
    if (!c || !c.isImg || imagesReady()) { answer(pick); return; }
    pendingPick = pick;
    var mine = navId;
    (function wait() {
      /* Eine neue Karte oder ein fehlgeschlagener Download beendet das Warten. */
      if (mine !== navId || pendingPick !== pick || imgFailed) return;
      if (imagesReady()) { pendingPick = null; answer(pick); return; }
      window.setTimeout(wait, 50);
    })();
  }

  /* Offizielle Runde: die Wahl wird markiert und gespeichert, aber nicht bewertet.
     Bis "Weiter" laesst sich eine andere Option waehlen; die gespeicherte Antwort wird
     dabei ersetzt. Verraten wird nichts: markiert wird immer nur die eigene Wahl. */
  function officialPick(i) {
    var c = state.round[state.pos];
    var first = !state.answered;
    state.answered = true;
    state.pick = i;
    state.results[c.id] = (i === c.correct);
    Array.prototype.forEach.call(front.querySelectorAll('[data-i]'), function (el) {
      var on = (parseInt(el.getAttribute('data-i'), 10) === i);
      el.classList.toggle('chosen', on);
      el.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
    $('live').textContent = 'Antwort ' + LETTERS[i] + ' gewaehlt. Die Wahl laesst sich bis zu «Weiter» aendern.';
    updateProgress();
    if (first) showNext();
  }

  function answer(i) {
    var c = state.round[state.pos];
    /* Bildfrage: ohne die vier Antwortbilder gibt es keine Antwort. */
    if (c.isImg && !imagesReady()) return;
    if (state.official) { officialPick(i); return; }
    if (state.answered) return;
    var ok = (i === c.correct);
    state.answered = true;
    state.pick = i;
    state.results[c.id] = ok;


    var ansInner = function (idx) {
      return c.isImg
        ? '<img src="' + imgSrc(c, idx) + '" alt="' + esc(imgAlt(c, idx)) + '">'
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
      (c.isImg ? 'Variante ' + LETTERS[c.correct] + ': ' + imgAlt(c, c.correct) : c.opts[c.correct]);

    /* Vorderseite: richtige und gewaehlte Option markieren, Karte wird wendbar. */
    Array.prototype.forEach.call(front.querySelectorAll('[data-i]'), function (el) {
      var idx = parseInt(el.getAttribute('data-i'), 10);
      if (idx === c.correct) el.classList.add('right');
      else if (idx === i) el.classList.add('wrong');
      el.disabled = true;
    });
    /* Ein deaktiviertes Bedienelement kann den Fokus nicht behalten. */
    if (document.activeElement && document.activeElement.disabled) document.activeElement.blur();
    card.classList.add('turnable');
    $('flipHint').hidden = false;
    updateProgress();

    turnCard('back');
    /* Der Zeitgeber gehoert zu dieser Karte: wer vorher weiterblaettert, darf den
       Knopf auf der naechsten, unbeantworteten Karte nicht mehr sehen. Wenden
       (turnId) hebt ihn nicht auf: nur eine neue Karte, Runde oder Ansicht (navId). */
    var nid = navId;
    var pos = state.pos;
    window.setTimeout(function () {
      if (nid !== navId || !state.answered || state.pos !== pos) return;
      showNext();
    }, prefersReduced() ? 0 : 280);
  }

  btnNext.addEventListener('click', function () {
    if (!state.answered) return;
    if (state.pos + 1 >= state.round.length) { state.finished = true; renderResult(); return; }
    state.pos++; renderCard();
    window.scrollTo(0, 0);
  });

  /* ---------- Resultat und Zwischenstand ---------- */
  /* Zahlen der laufenden Runde: nur Karten, die in dieser Runde beantwortet wurden. */
  function roundStats() {
    var right = 0, wrong = 0;
    state.round.forEach(function (c) {
      var r = state.results[c.id];
      if (r === true) right++; else if (r === false) wrong++;
    });
    var total = state.round.length;
    return { total: total, right: right, wrong: wrong, touched: right + wrong, open: total - right - wrong };
  }

  function pct(n, total) { return total ? (n / total * 100) : 0; }

  /* Anteil richtiger Antworten in ganzen Prozent, abgerundet. Mit ganzen Zahlen gerechnet:
     29 / 50 * 100 ergibt in Gleitkomma 57.99999999999999 und wuerde 57 Prozent zeigen. */
  function sharePct(right, total) { return total ? Math.floor(right * 100 / total) : 0; }

  /* ---------- Urteil nach einer Runde "Offiziell" ---------- */
  /* Ab 60 Prozent richtiger Antworten gilt die Runde als bestanden. */
  var PASS_MARK = 60;
  var TELL_ART = { pass: 'assets/tell-pass.jpg', fail: 'assets/tell-fail.jpg' };
  var CONFETTI = ['#C9A227', '#FFFFFF', '#2E7D32', '#C62828', '#1F3A6E'];

  /* Partikel fuer die Animation: Konfetti und Feuerwerk beim Bestehen, Regen beim Durchfallen. */
  function fxHtml(kind) {
    var html = '';
    var i;
    if (kind === 'pass') {
      for (i = 0; i < 24; i++) {
        html += '<i class="cf" style="left:' + (i * 4.2 + 2).toFixed(1) + '%;--x:' + ((i * 37) % 41 - 20) + 'px;--r:' +
          ((i * 53) % 720) + 'deg;--d:' + (2.8 + (i % 5) * 0.35).toFixed(2) + 's;--t:' + ((i % 7) * 0.28).toFixed(2) +
          's;background:' + CONFETTI[i % CONFETTI.length] + '"></i>';
      }
      [[26, 30], [72, 24], [50, 44]].forEach(function (b, n) {
        for (var k = 0; k < 10; k++) {
          var a = k / 10 * Math.PI * 2;
          html += '<i class="fw" style="--cx:' + b[0] + '%;--cy:' + b[1] + '%;--dx:' + Math.round(Math.cos(a) * 62) +
            'px;--dy:' + Math.round(Math.sin(a) * 62) + 'px;--t:' + (n * 0.55).toFixed(2) + 's;background:' +
            CONFETTI[(k + n) % CONFETTI.length] + '"></i>';
        }
      });
    } else {
      for (i = 0; i < 22; i++) {
        html += '<i class="rn" style="left:' + (i * 4.6 + 1).toFixed(1) + '%;--x:' + (-8 - (i % 4) * 3) + 'px;--d:' +
          (0.95 + (i % 4) * 0.18).toFixed(2) + 's;--t:' + ((i % 6) * 0.17).toFixed(2) + 's"></i>';
      }
    }
    return html;
  }

  /* Zaehlt die Prozentzahl hoch; ohne Bewegung steht sie sofort da. */
  var countId = 0;
  function countUp(el, to) {
    countId++;
    var mine = countId;
    if (prefersReduced()) { el.textContent = to; return; }
    var start = null, dur = 1400;
    function step(ts) {
      if (mine !== countId) return;
      if (start === null) start = ts;
      var k = Math.min(1, (ts - start) / dur);
      el.textContent = Math.round(to * (1 - Math.pow(1 - k, 3)));
      if (k < 1) window.requestAnimationFrame(step); else el.textContent = to;
    }
    window.requestAnimationFrame(step);
  }

  /* "Runde fortsetzen" erscheint im Startmenue, solange eine Runde offen ist. */
  function updateResume() {
    var open = state.round.length > 0 && !state.finished;
    $('btnResume').hidden = !open;
    if (!open) return;
    var s = roundStats();
    $('resumeInfo').textContent = 'Frage ' + (state.pos + 1) + ' von ' + s.total + ' · ' + s.touched + ' beantwortet';
  }

  /* Runde fortsetzen: die Karte wird neu aufgebaut; eine schon gegebene Antwort erscheint wieder. */
  function resumeRound() {
    var pick = state.pick;
    show('play');
    renderCard();
    if (pick === null) return;
    answerWhenReady(pick);
  }

  function renderResult() {
    var s = roundStats();
    var failed = failedCards();

    if (state.finished) {
      bar.style.width = '100%';
      counter.textContent = s.total + ' / ' + s.total;
    }
    /* Die Zeile zeigt die Zahl der Fragen dieser Runde. */
    $('deckSize').textContent = s.total;
    $('resultHeading').textContent = state.finished ? 'Resultat' : 'Zwischenstand';

    /* Anteil richtiger Antworten: steht immer auf dem Resultat, unabhaengig von der Auswahl.
       Abgerundet, damit nie 60 Prozent dastehen, wenn die Runde knapp darunter liegt. */
    var share = sharePct(s.right, s.total);
    $('pctLine').innerHTML = '<b>' + Math.floor(share) + ' %</b> der Fragen richtig';

    /* Das Quadrat mit Wilhelm Tell erscheint nur nach einer Runde "Offiziell" und nur im Endresultat. */
    var verdict = $('verdict');
    var showVerdict = state.official && state.finished;
    verdict.hidden = !showVerdict;
    if (showVerdict) {
      var passed = share >= PASS_MARK;
      verdict.className = 'verdict ' + (passed ? 'pass' : 'fail');
      $('verdictArt').style.backgroundImage = 'url(' + asset(TELL_ART[passed ? 'pass' : 'fail']) + ')';
      $('verdictArt').setAttribute('aria-label', passed
        ? 'Wilhelm Tell mit erhobener Armbrust' : 'Wilhelm Tell, der Pfeil steckt in der Mauer neben dem Apfel');
      $('verdictFx').innerHTML = fxHtml(passed ? 'pass' : 'fail');
      $('verdictLabel').textContent = passed ? 'Bestanden' : 'Nicht bestanden';
      $('verdictNote').textContent = s.right + ' von ' + s.total + ' Fragen richtig · ' + PASS_MARK + ' % nötig';
      countUp($('verdictPct'), Math.floor(share));
    }

    /* Eine Balken: richtig, falsch und offen, darunter die Zahlen. */
    $('chart').innerHTML =
      '<div class="track" role="img" aria-label="' + s.right + ' richtig, ' + s.wrong + ' falsch, ' +
        s.open + ' offen von ' + s.total + ' Fragen">' +
        '<i class="seg ok" style="width:' + pct(s.right, s.total) + '%"></i>' +
        '<i class="seg bad" style="width:' + pct(s.wrong, s.total) + '%"></i>' +
        '<i class="seg open" style="width:' + pct(s.open, s.total) + '%"></i>' +
      '</div>' +
      '<ul class="legend">' +
        '<li><span class="dot ok"></span><b>' + s.right + '</b> richtig</li>' +
        '<li><span class="dot bad"></span><b>' + s.wrong + '</b> falsch</li>' +
        '<li><span class="dot open"></span><b>' + s.open + '</b> offen</li>' +
      '</ul>' +
      '<p class="sum"><b>' + s.touched + '</b> von <b>' + s.total + '</b> Fragen beantwortet</p>';

    /* Tabelle nach Abschnitt: eine Zeile pro Abschnitt, am Schluss das Total. */
    var groups = {};
    state.round.forEach(function (c) {
      var r = state.results[c.id];
      if (r === undefined) return;
      var key = c.section + ' ' + c.level;
      var g = groups[key];
      if (!g) {
        var parts = c.section.split('.');
        g = groups[key] = {
          label: key, right: 0, wrong: 0,
          sort: parseInt(parts[0], 10) * 100 + parseInt(parts[1] || '0', 10)
        };
      }
      if (r) g.right++; else g.wrong++;
    });
    var rows = Object.keys(groups).map(function (k) { return groups[k]; })
      .sort(function (a, b) { return a.sort - b.sort; })
      .map(function (g) {
        return '<tr><td>' + esc(g.label) + '</td>' +
          '<td' + (g.right ? '' : ' class="zero"') + '>' + g.right + '</td>' +
          '<td' + (g.wrong ? '' : ' class="zero"') + '>' + g.wrong + '</td></tr>';
      }).join('');
    $('stats').innerHTML =
      '<tr><th>Abschnitt</th><th>Richtig</th><th>Falsch</th></tr>' + rows +
      '<tr class="sum"><td>Total</td>' +
      '<td' + (s.right ? '' : ' class="zero"') + '>' + s.right + '</td>' +
      '<td' + (s.wrong ? '' : ' class="zero"') + '>' + s.wrong + '</td></tr>';

    /* Reihenfolge der Knoepfe: im Zwischenstand "Neue Runde" links und "Runde fortsetzen" rechts,
       im Endresultat "Fehler wiederholen" links und "Neue Runde" rechts. */
    var row = $('resultRow');
    if (state.finished) { row.appendChild($('btnRetry')); row.appendChild($('btnNew')); }
    else { row.appendChild($('btnNew')); row.appendChild($('btnResumeResult')); }

    var retry = $('btnRetry');
    retry.textContent = 'Fehler wiederholen (' + failed.length + ')';
    retry.disabled = failed.length === 0;
    /* Im Zwischenstand gibt es nur weiter oder neu: "Fehler wiederholen" wuerde die offenen Karten verwerfen. */
    retry.hidden = !state.finished;
    $('btnResumeResult').hidden = state.finished;
    /* Ohne Antworten bleibt die Tabelle leer: dann nur der Hinweis. */
    var empty = (s.touched === 0);
    $('statsHeading').hidden = empty;
    $('stats').hidden = empty;
    $('statsHint').textContent = empty ? 'Noch keine Frage beantwortet.' : 'Abschnitte wie auf den Karten';
    show('result');
    $('resultHeading').focus({ preventScroll: true });
  }

  $('btnRetry').addEventListener('click', function () {
    var list = shuffle(failedCards());
    if (list.length) startRound(list, false);
  });
  /* Zurueck zur Auswahl. Mit keep bleibt die Runde offen und kann fortgesetzt werden. */
  function toStart(keep) {
    if (!keep) {
      state.round = []; state.pos = 0; state.answered = false;
      state.pick = null; state.finished = false; state.results = {};
      state.official = false;
      /* Nach einer offiziellen Runde ist die Auswahl wieder frei. */
      if (isOfficial()) setOfficial(false);
    }
    $('deckSize').textContent = CARDS.length;
    show('start'); updateHint();
  }

  $('btnNew').addEventListener('click', function () { toStart(false); });
  $('btnResume').addEventListener('click', resumeRound);
  $('btnResumeResult').addEventListener('click', resumeRound);

  /* Runde beenden: zeigt den Zwischenstand; die Runde laeuft weiter und kann fortgesetzt werden. */
  btnQuit.addEventListener('click', function () {
    if (state.official) return;
    renderResult();
  });

  /* Die Fortschrittsleiste oeffnet den Zwischenstand, ohne die Runde zu beenden.
     In einer offiziellen Runde gibt es keinen Zwischenstand. */
  progressWrap.addEventListener('click', function () {
    if (screens.play.hidden || state.official) return;
    renderResult();
  });

  /* Der Titel fuehrt zurueck zur Auswahl, ohne die Runde zu verlieren. */
  $('brand').addEventListener('click', function (e) {
    if (e.target.closest('#progressWrap')) return;
    e.preventDefault();
    toStart(true);
  });

  /* ---------- Tastatur: 1-4 antworten, Enter weiter ---------- */
  document.addEventListener('keydown', function (e) {
    /* Solange die Startkarte liegt, gehoeren die Tasten ihr: kein Start hinter der Karte. */
    if (splash && !splash.hidden) return;
    /* Solange ein Fenster offen ist, gehoeren die Tasten dem Fenster: kein
       Antworten und kein Weiter hinter dem Dialog, auch nicht beim Installationsdialog. */
    if (document.querySelector('dialog[open]')) {
      /* Ohne showModal() schliesst Esc nicht von selbst. */
      if (e.key === 'Escape' && infoDialog.open && typeof infoDialog.showModal !== 'function') closeInfo();
      return;
    }
    if (!screens.play.hidden) {
      /* Tastenkuerzel des Browsers (Strg/Cmd/Alt + Ziffer) nicht abfangen. */
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      /* Offiziell laesst sich die Wahl bis "Weiter" auch mit den Zifferntasten aendern. */
      if ((!state.answered || state.official) && e.key >= '1' && e.key <= '4') {
        answerWhenReady(parseInt(e.key, 10) - 1);
      } else if (state.answered && e.key === 'Enter' && !e.repeat && !e.defaultPrevented) {
        /* Enter gehoert dem fokussierten Bedienelement: nur ohne Fokus geht es weiter. */
        var t = e.target;
        if (t === document.body || t === document.documentElement || !t) btnNext.click();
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
