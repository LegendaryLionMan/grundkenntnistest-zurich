/* ==========================================================================
   Grundkenntnistest Zürich — Karten-Renderer
   Rohformat je Karte (Pipe-getrennt, 8 oder 9 Felder):
     0 = Abschnitt   1 = Ebene   2 = Frage
     3..6 = Antwort a,b,c,d        7 = Index der richtigen Antwort (0-3)
     8 = optional: "img" -> Bildfrage
   ========================================================================== */
(function () {
  'use strict';

  var LETTERS = ['a', 'b', 'c', 'd'];

  /* ---------------------------------------------------------------- parse */
  /* raw row: section|level|q|a|b|c|d|idx[|img] */
  function parse2() {
    return window.DECK.map(function (row, i) {
      var p = row.split('|');
      var opts = [p[3], p[4], p[5], p[6]];
      var idx = parseInt(p[7], 10);
      var isImg = p[8] === 'img';
      return {
        n: i + 1,
        /* id = feste Kartennummer im gesamten Satz; n wird beim Filtern neu vergeben */
        id: i + 1,
        section: p[0], level: p[1], q: p[2],
        opts: opts,
        correct: idx,
        isImg: isImg,
        letter: LETTERS[idx],
        expl: window.explainFor ? window.explainFor(p[2]) : ''
      };
    });
  }

  /* ----------------------------------------------------------------- html */
  function esc(s) {
    return String(s)
      .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function marks() {
    return '<div class="marks">' +
      '<i class="mv h tl-h"></i><i class="mv v tl-v"></i>' +
      '<i class="mv h tr-h"></i><i class="mv v tr-v"></i>' +
      '<i class="mv h bl-h"></i><i class="mv v bl-v"></i>' +
      '<i class="mv h br-h"></i><i class="mv v br-v"></i>' +
      '</div>';
  }

  function head(c) {
    return '<div class="hd">' +
      '<div class="hd-l">' +
        '<div class="num">' + pad(c.n) + '<span class="tot">/' + pad(c.total) + '</span></div>' +
      '</div>' +
      '<div class="tag">' + esc(c.section) + '<span class="lv">' + esc(c.level) + '</span></div>' +
      '</div>';
  }
  function pad(n) { return (n < 10 ? '0' : '') + n; }

  function foot(c, back) {
    return '<div class="ft">' +
      '<span class="ch">Grundkenntnistest</span>' +
      '<span>' + (back ? 'Antwort' : 'Frage') + '</span>' +
      '</div>';
  }

  function optList(c, back) {
    var out = '<ul class="opts">';
    c.opts.forEach(function (o, i) {
      var hit = back && i === c.correct;
      out += '<li class="opt' + (hit ? ' correct' : '') + '">' +
        '<span class="k">' + LETTERS[i] + '</span>' +
        '<span>' + esc(o) + '</span></li>';
    });
    return out + '</ul>';
  }

  function imgNote(c) {
    return c.isImg
      ? '<div class="imgflag"><b>Bildfrage.</b> Die Antwortmöglichkeiten sind im PDF ' +
        'Abbildungen — Original-PDF beachten.</div>'
      : '';
  }

  /* KI-generierte Grafikbaender, ein Satz pro Kapitel. Kapitel 1-5, Rest = Querschnitt.
     Satz "band" gehoert zum Grunddesign, die weiteren zu den Richtungen 51-58. */
  var ART_SETS = {
    band: {
      '1': 'assets/band/bg-01-demokratie-band.jpg',
      '2': 'assets/band/bg-02-sozialstaat-band.jpg',
      '3': 'assets/band/bg-03-geschichte-band.jpg',
      '4': 'assets/band/bg-04-geografie-band.jpg',
      '5': 'assets/band/bg-05-kultur-band.jpg',
      'x': 'assets/band/bg-06-querschnitt-band.jpg'
    },
    linolschnitt: {
      1: 'assets/explore/linolschnitt/explore-linolschnitt-demokratie.jpg',
      2: 'assets/explore/linolschnitt/explore-linolschnitt-sozialstaat.jpg',
      3: 'assets/explore/linolschnitt/explore-linolschnitt-geschichte.jpg',
      4: 'assets/explore/linolschnitt/explore-linolschnitt-geografie.jpg',
      5: 'assets/explore/linolschnitt/explore-linolschnitt-kultur.jpg',
      'x': 'assets/explore/linolschnitt/explore-linolschnitt-querschnitt.jpg'
    },
    aquarell: {
      1: 'assets/explore/aquarell/explore-aquarell-demokratie.jpg',
      2: 'assets/explore/aquarell/explore-aquarell-sozialstaat.jpg',
      3: 'assets/explore/aquarell/explore-aquarell-geschichte.jpg',
      4: 'assets/explore/aquarell/explore-aquarell-geografie.jpg',
      5: 'assets/explore/aquarell/explore-aquarell-kultur.jpg',
      'x': 'assets/explore/aquarell/explore-aquarell-querschnitt.jpg'
    },
    risographie: {
      1: 'assets/explore/risographie/explore-risographie-demokratie.jpg',
      2: 'assets/explore/risographie/explore-risographie-sozialstaat.jpg',
      3: 'assets/explore/risographie/explore-risographie-geschichte.jpg',
      4: 'assets/explore/risographie/explore-risographie-geografie.jpg',
      5: 'assets/explore/risographie/explore-risographie-kultur.jpg',
      'x': 'assets/explore/risographie/explore-risographie-querschnitt.jpg'
    },
    papierschnitt: {
      1: 'assets/explore/papierschnitt/explore-papierschnitt-demokratie.jpg',
      2: 'assets/explore/papierschnitt/explore-papierschnitt-sozialstaat.jpg',
      3: 'assets/explore/papierschnitt/explore-papierschnitt-geschichte.jpg',
      4: 'assets/explore/papierschnitt/explore-papierschnitt-geografie.jpg',
      5: 'assets/explore/papierschnitt/explore-papierschnitt-kultur.jpg',
      'x': 'assets/explore/papierschnitt/explore-papierschnitt-querschnitt.jpg'
    },
    bauhaus: {
      1: 'assets/explore/bauhaus/explore-bauhaus-demokratie.jpg',
      2: 'assets/explore/bauhaus/explore-bauhaus-sozialstaat.jpg',
      3: 'assets/explore/bauhaus/explore-bauhaus-geschichte.jpg',
      4: 'assets/explore/bauhaus/explore-bauhaus-geografie.jpg',
      5: 'assets/explore/bauhaus/explore-bauhaus-kultur.jpg',
      'x': 'assets/explore/bauhaus/explore-bauhaus-querschnitt.jpg'
    },
    kupferstich: {
      1: 'assets/explore/kupferstich/explore-kupferstich-demokratie.jpg',
      2: 'assets/explore/kupferstich/explore-kupferstich-sozialstaat.jpg',
      3: 'assets/explore/kupferstich/explore-kupferstich-geschichte.jpg',
      4: 'assets/explore/kupferstich/explore-kupferstich-geografie.jpg',
      5: 'assets/explore/kupferstich/explore-kupferstich-kultur.jpg',
      'x': 'assets/explore/kupferstich/explore-kupferstich-querschnitt.jpg'
    },
    scherenschnitt: {
      1: 'assets/explore/scherenschnitt/explore-scherenschnitt-demokratie.jpg',
      2: 'assets/explore/scherenschnitt/explore-scherenschnitt-sozialstaat.jpg',
      3: 'assets/explore/scherenschnitt/explore-scherenschnitt-geschichte.jpg',
      4: 'assets/explore/scherenschnitt/explore-scherenschnitt-geografie.jpg',
      5: 'assets/explore/scherenschnitt/explore-scherenschnitt-kultur.jpg',
      'x': 'assets/explore/scherenschnitt/explore-scherenschnitt-querschnitt.jpg'
    },
    mosaik: {
      1: 'assets/explore/mosaik/explore-mosaik-demokratie.jpg',
      2: 'assets/explore/mosaik/explore-mosaik-sozialstaat.jpg',
      3: 'assets/explore/mosaik/explore-mosaik-geschichte.jpg',
      4: 'assets/explore/mosaik/explore-mosaik-geografie.jpg',
      5: 'assets/explore/mosaik/explore-mosaik-kultur.jpg',
      'x': 'assets/explore/mosaik/explore-mosaik-querschnitt.jpg'
    },
  };

  /* Welche Designrichtung welchen Grafiksatz benutzt. */
  var VARIANT_ART = {
    '51': 'linolschnitt', '52': 'aquarell', '53': 'risographie',
    '54': 'papierschnitt', '55': 'bauhaus',
    '56': 'kupferstich', '57': 'scherenschnitt', '58': 'mosaik'
  };

  /* Richtungen mit einem eigenen Banner pro Karte (assets/banners/).
     Die Zuordnung Karte -> Datei steht in banners.js (window.BANNERS). */
  var PER_CARD = { '58': true };

  function artSet() {
    var v = document.body.getAttribute('data-v') || '';
    return ART_SETS[VARIANT_ART[v]] || ART_SETS.band;
  }

  /* Grafik fuer die Minikarten der Anleitung: in Richtung 58 das Banner
     einer echten Karte, damit sich die Minikarte vom Band dahinter abhebt. */
  function miniArt() {
    var v = document.body.getAttribute('data-v') || '';
    if (PER_CARD[v] && window.BANNERS && window.BANNERS[1]) return window.BANNERS[1];
    return artSet().x;
  }

  function artFor(c, i) {
    var set = artSet();
    var v = document.body.getAttribute('data-v') || '';
    if (PER_CARD[v] && window.BANNERS && c.id && window.BANNERS[c.id]) {
      return '<div class="art" style="background-image:url(' + window.BANNERS[c.id] + ')"></div>';
    }
    var ch = (c.section || 'x').split('.')[0];
    var url = set[ch] || set.x;
    /* Nur der alte Satz wird abwechselnd gespiegelt; die neuen Saetze bleiben
       in Leserichtung, damit Panoramen nicht zerschnitten wirken. */
    var mirror = (set === ART_SETS.band && (i % 2)) ? 'transform:scaleX(-1);' : '';
    return '<div class="art" style="background-image:url(' + url + ');' + mirror + '"></div>';
  }

  /* --------------------------------------------------------------- faces */
  function front(c, i) {
    return '<div class="card">' + marks() +
      '<div class="face">' +
        artFor(c, i) +
        head(c) +
        '<div class="q">' + esc(c.q) + '</div>' +
        imgNote(c) +
        optList(c, false) +
        foot(c, false) +
      '</div></div>';
  }

  /* Rueckseite: keine Wiederholung der Frage, sondern die richtige Antwort
     und ein kurzer Sachtext aus der Lernbroschüre.                       */
  function back(c, i) {
    var ex = c.expl || '';
    return '<div class="card back">' + marks() +
      '<div class="face">' +
        artFor(c, i) +
        head(c) +
        '<div class="plate">' +
          '<div class="lbl">Richtige Antwort</div>' +
          '<div class="ans"><span class="kk">' + c.letter + '</span>' + esc(c.opts[c.correct]) + '</div>' +
        '</div>' +
        (ex
          ? '<div class="ex"><span class="exl">Hintergrund</span>' + esc(ex) + '</div>'
          : '') +
        foot(c, true) +
      '</div></div>';
  }

  /* ----------------------------------------------------- instruction card */
  function rules() {
    return '<div class="card rules">' + marks() +
      '<div class="face">' +
        '<div class="art" style="background-image:url(' + artSet().x + ')"></div>' +
        '<div class="hd">' +
          '<div class="hd-l"><div class="num">00</div></div>' +
          '<div class="tag">Spielanleitung<span class="lv">Kurz erklärt</span></div>' +
        '</div>' +


        '<div class="demo">' +
          '<div class="demo-card">' +
            '<div class="dc-hd"><span>Frage</span></div>' +
            '<div class="dc-body">?</div>' +
            '<div class="dc-art" style="background-image:url(' + miniArt() + ')"></div>' +
          '</div>' +
          '<div class="demo-arrow">&#8594;</div>' +
          '<div class="demo-card">' +
            '<div class="dc-hd"><span>Lösung</span></div>' +
            '<div class="dc-body dc-plate">&#10003;</div>' +
            '<div class="dc-art" style="background-image:url(' + miniArt() + ')"></div>' +
          '</div>' +
        '</div>' +

        '<h3>Spielablauf</h3>' +
        '<ol class="steps">' +
          '<li><span>1</span>Karten mischen</li>' +
          '<li><span>2</span>Frage vorlesen</li>' +
          '<li><span>3</span>Umdrehen, prüfen</li>' +
          '<li><span>4</span>Richtig = 1 Punkt.</li>' +
        '</ol>' +

        '<h3>Modi</h3>' +
        '<p class="modes"><b>Einzel:</b> falsche Karte zurück in den Stapel. ' +
        '<b>Team:</b> zwei Teams, Punkte addieren.</p>' +

        '<h3>Bereiche</h3>' +
        '<div class="areas">' +
          '<div><span>1</span>Demokratie &amp; Föderalismus</div>' +
          '<div><span>2</span>Sozialstaat &amp; Zivilgesellschaft</div>' +
          '<div><span>3</span>Geschichte</div>' +
          '<div><span>4</span>Geografie</div>' +
          '<div><span>5</span>Kultur &amp; Alltagskultur</div>' +
        '</div>' +

        '<div class="ft"><span class="ch">Grundkenntnistest</span><span>Kanton Zürich</span></div>' +
      '</div></div>';
  }

  /* Rückseite der Anleitungskarte — hält den Duplex-Ausgleich. */
  function rulesBack() {
    var v = document.body.getAttribute('data-v') || '';
    /* Richtung 58 traegt das Grafikband auch auf der Rueckseite der
       Anleitungskarte, damit die Fusszeile auf beiden Seiten gleich sitzt. */
    var band = (v === '58')
      ? '<div class="art" style="background-image:url(' + artSet().x + ')"></div>'
      : '';
    return '<div class="card back rules">' + marks() +
      '<div class="face">' + band +
        '<div class="rb">' +
        '<div style="width:14mm; height:14mm; background:var(--red); display:flex; ' +
          'align-items:center; justify-content:center; color:#fff; font-size:22pt; ' +
          'font-weight:700; margin-bottom:6mm">✚</div>' +
        '<div style="font-size:13pt; font-weight:700; line-height:1.1; letter-spacing:-.02em">' +
          'Grundkenntnistest<br>Zürich</div>' +
        '<div style="width:26mm; height:1.4mm; background:var(--red); margin:4mm 0 3mm"></div>' +
        '<div style="font-size:5.8pt; letter-spacing:.14em; text-transform:uppercase; ' +
          'color:var(--grey-60)">Kanton Zürich<br>' +
          'Einbürgerungsverfahren · ' + ALL.length + ' Fragen</div>' +
        '</div>' +
        '<div class="ft rbf"><span class="ch">Grundkenntnistest</span><span>Anleitung</span></div>' +
      '</div></div>';
  }

  /* ----------------------------------------------------------------- run */
  var ALL = parse2();
  var sheet = document.getElementById('sheet');
  var elCount = document.getElementById('count');

  function visible() {
    var fs = document.getElementById('filterSection').value;
    var fl = document.getElementById('filterLevel').value;
    return ALL.filter(function (c) {
      if (fs !== 'all' && c.section !== fs) return false;
      if (fl !== 'all' && c.level !== fl) return false;
      return true;
    });
  }

  function renumber(list) {
    return list.map(function (c, i) {
      var o = Object.create(c);
      o.n = i + 1;
      o.total = list.length;
      return o;
    });
  }

  /* Ueberlauf pruefen: die Karte selbst, aber auch die einzelnen Kaestchen.
     Die Optionen dehnen sich mit flex:1 und schrumpfen dabei optisch, ohne
     dass die Karte groesser wird — ohne diese Pruefung bliebe Text abgeschnitten. */
  function overflows(f) {
    if (f.scrollHeight > f.clientHeight + 0.5) return true;
    var boxes = f.querySelectorAll('.opt, .ex, .q, .plate');
    for (var i = 0; i < boxes.length; i++) {
      var b = boxes[i];
      if (b.scrollHeight > b.clientHeight + 0.5) return true;
    }
    return false;
  }

  /* Shrink text until every card face fits inside the trim area.
     Front and back of one card always get the SAME factor, so header and
     footer stay on exactly the same line on both sides. */
  function autofit() {
    var cards = document.querySelectorAll('.card');
    var tight = 0;
    for (var c = 0; c < cards.length; c++) {
      var faces = cards[c].querySelectorAll('.face');
      if (!faces.length) continue;
      // kleinsten Faktor bestimmen, der für BEIDE Seiten reicht
      var fit = 1;
      for (var f = 0; f < faces.length; f++) {
        faces[f].style.setProperty('--fit', 1);
        void faces[f].offsetHeight;
        var guard = 0;
        while (overflows(faces[f]) && guard < 40) {
          fit = Math.round((fit - 0.025) * 100) / 100;
          if (fit < 0.55) break;
          faces[f].style.setProperty('--fit', fit);
          void faces[f].offsetHeight;
          guard++;
        }
      }
      for (var g = 0; g < faces.length; g++) {
        faces[g].style.setProperty('--fit', fit);
      }
      if (fit < 1) tight++;
    }
    return tight;
  }

  function render() {
    var list = renumber(visible());
    if (LIMIT > 0) list = list.slice(0, LIMIT);
    var html = '';
    html += rules();
    list.forEach(function (c, i) { html += front(c, i); });
    if (document.getElementById('optBacks').checked) {
      list.forEach(function (c, i) { html += back(c, i); });
      html += rulesBack();
    }
    sheet.innerHTML = html;
    elCount.textContent = list.length + ' Fragenkarten + 1 Anleitungskarte';
    var tc = document.getElementById('totalCards');
    if (tc) tc.textContent = ALL.length;
    autofit();
    /* Wichtig: beim ersten Durchlauf sind die Schriften evtl. noch nicht
       geladen (font-display:swap). Erst danach stimmen die Zeilenhoehen.
       Sonst misst der Autofit die Ersatzschrift und der Text schneidet ab. */
    if (document.fonts && document.fonts.ready) {
      document.fonts.ready.then(function () {
        autofit();
        document.body.setAttribute('data-fitted', '1');
      });
    }
  }

  /* ------------------------------------------------------------ controls */
  var sections = {};
  ALL.forEach(function (c) { sections[c.section] = true; });
  var sel = document.getElementById('filterSection');
  Object.keys(sections).sort().forEach(function (s) {
    var o = document.createElement('option');
    o.value = s; o.textContent = s;
    sel.appendChild(o);
  });

  sel.addEventListener('change', render);
  document.getElementById('filterLevel').addEventListener('change', render);
  document.getElementById('optBacks').addEventListener('change', render);

  document.getElementById('optBleed').addEventListener('change', function (e) {
    document.body.classList.toggle('no-bleed', !e.target.checked);
  });
  document.getElementById('optMarks').addEventListener('change', function (e) {
    document.body.classList.toggle('crop', e.target.checked);
  });
  document.getElementById('btnPrint').addEventListener('click', function () {
    window.print();
  });

  /* ?v=1..50 — Designrichtung wählen. Standard ist 28 (Velo) und steht
     als data-v bereits in index.html. ?v=0 zeigt das Grunddesign. */
  var qs = new URLSearchParams(location.search);
  if (qs.get('v') === '0') document.body.removeAttribute('data-v');
  else if (qs.get('v')) document.body.setAttribute('data-v', qs.get('v'));

  /* ?n=N — nur die ersten N Karten (Entwurfsprüfung) */
  var LIMIT = parseInt(qs.get('n'), 10);

  document.body.classList.add('crop');
  render();
})();