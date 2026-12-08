import fs from 'node:fs';
import path from 'node:path';

const DATA_DIR = process.argv[2];
const OUT = process.argv[3];
const FILES = ['00-core.js','01-demokratie-bund.js','02-demokratie-kanton.js','04-sozialstaat-bund-a.js','05-sozialstaat-bund-b.js','08-geschichte-bund-b-kanton.js','09-geografie-bund.js','11-kultur-bund.js'];

const norm = s => String(s).toLowerCase().replace(/ä/g,'ae').replace(/ö/g,'oe').replace(/ü/g,'ue').replace(/ß/g,'ss');

/* Deutsches Stichwort -> englisches Motiv. Reihenfolge = Prioritaet. */
const G = 1;
const MAP = [
  ['bundesrat','a federal council chamber with seven seats'],
  ['staenderat','the Council of States chamber with cantonal flags'],
  ['nationalrat','the National Council chamber with rows of seats'],
  ['bundesversammlung','a parliament building with a dome'],
  ['parlament','a parliament building with a dome'],
  ['volksinitiative','a signature sheet with collected signatures'],
  ['referendum','a ballot box with a red and white flag'],
  ['abstimmung',G,'a ballot box with ballot papers'],
  ['abstimmen',G,'a ballot box with ballot papers'],
  ['stimmen',G,'a hand dropping a ballot into a ballot box'],
  ['stimmbuerger','a hand dropping a ballot into a ballot box'],
  ['wahlrecht','a ballot paper and a pencil'],
  ['waehlen',G,'a ballot box and a ballot paper'],
  ['wahl',G,'a ballot box and a ballot paper'],
  ['grundrecht','a scroll of rights with a balance scale'],
  ['bundesverfassung','an open constitution book with a seal'],
  ['verfassung','an open constitution book with a seal'],
  ['gesetz',G,'a law book with a gavel'],
  ['bundesgericht','a courthouse with scales of justice'],
  ['gericht','a courthouse with scales of justice'],
  ['polizei','a police station with a patrol car'],
  ['gemeinde',G,'a small town hall with a flag'],
  ['kanton',G,'a map of cantons with borders'],
  ['stadt',G,'a city skyline with a tram'],
  ['regierung',G,'a government building with a flag'],
  ['partei',G,'a row of party banners and a ballot'],
  ['demokratie','a crowd of citizens raising hands'],
  ['neutral','a white flag and a dove of peace'],
  ['militaer','a soldier with a rifle and a shield'],
  ['armee','a soldier with a rifle and a shield'],
  ['frauenstimmrecht','a woman casting a ballot'],
  ['gleichberechtigung','a woman and a man side by side at a ballot box'],
  ['frauen','a woman speaking at a podium'],
  ['frau',G,'a woman speaking at a podium'],
  ['maenner','a man and a woman side by side'],
  ['mann',G,'a man and a woman side by side'],
  ['krankenkasse','a health insurance card and a stethoscope'],
  ['krankenversicherung','a health insurance card and a stethoscope'],
  ['gesundheit','a hospital building with a cross'],
  ['spital','a hospital building with a cross'],
  ['altersvorsorge','an elderly person with a pension piggy bank'],
  ['alters','an elderly person with a pension piggy bank'],
  ['rente','an elderly person with a pension piggy bank'],
  ['ahv','an elderly person with a pension piggy bank'],
  ['invalidenversicherung','a wheelchair user and a supporting hand'],
  ['arbeitslos','a workplace with a briefcase and a handshake'],
  ['arbeitsplatz','a workplace with a briefcase and a handshake'],
  ['arbeitnehmer','a worker with a briefcase'],
  ['arbeitgeber','a handshake over a desk'],
  ['arbeit',G,'a worker with a briefcase'],
  ['gewerkschaft','a group of workers with banners'],
  ['mutterschaft','a mother with a newborn baby'],
  ['kinder',G,'a child with a school bag'],
  ['kind',G,'a child with a school bag'],
  ['eltern','a family with two parents and a child'],
  ['familie','a family with two parents and a child'],
  ['miete','an apartment building with a key'],
  ['wohnung','an apartment building with a key'],
  ['steuer','a tax form with coins and a calculator'],
  ['sozialhilfe','a helping hand at a support desk'],
  ['ausbildung','a schoolhouse with a bell and a book'],
  ['schule','a schoolhouse with a bell and a book'],
  ['primarschule','a schoolhouse with a bell and a book'],
  ['ferien','a calendar with a sun and a suitcase'],
  ['versicherung','an insurance document with a shield'],
  ['landesstreik','a workers demonstration with banners'],
  ['krieg','a cannon and a helmet'],
  ['frieden','a dove of peace over a field'],
  ['kolonial','a sailing ship on a sea route map'],
  ['gruendung','a founding document with a seal and a quill'],
  ['bundesstaat','a founding document with a seal and a quill'],
  ['reformation','a church with a printing press'],
  ['zwingli','a church with a printing press'],
  ['tell','a medieval crossbow and an apple'],
  ['sonderbund','a nineteenth century battle with flags'],
  ['europa','a map of Europe with stars'],
  ['internationale','a globe with a laurel wreath'],
  ['uno','a globe with a laurel wreath'],
  ['weltkrieg','a trench with a helmet and a poppy'],
  ['jahrhundert','an hourglass beside an old book'],
  ['alpen','a mountain range with snow peaks'],
  ['gebirge','a mountain range with snow peaks'],
  ['see','a lake with a sailing boat'],
  ['fluss','a river with a stone bridge'],
  ['limmat','a river with a stone bridge'],
  ['rhein','a river with a stone bridge'],
  ['karte','a topographic map with contour lines'],
  ['grenze','a border stone on a map'],
  ['bevoelkerung',G,'a crowd of people and a population chart'],
  ['einwohner',G,'a crowd of people and a population chart'],
  ['winterthur','a city skyline with a clock tower'],
  ['bern','a federal city with an arcaded street'],
  ['genf','a lakeside city with a fountain'],
  ['tessin','a southern valley with a lake and palm trees'],
  ['gallen','an abbey with a baroque library'],
  ['bahn','a railway viaduct with a train'],
  ['zug','a railway viaduct with a train'],
  ['tram','a tram on a city street'],
  ['flughafen','an airport with an airplane'],
  ['energie','a dam and a power plant'],
  ['wasserkraft','a dam and a power plant'],
  ['klima','a glacier and a thermometer'],
  ['landwirtschaft','a farm with a barn and wheat fields'],
  ['sprache','speech bubbles with different letters'],
  ['deutsch','speech bubbles with different letters'],
  ['franz','speech bubbles with different letters'],
  ['italienisch','speech bubbles with different letters'],
  ['raetoromanisch','speech bubbles with different letters'],
  ['kirche','a church with a stained glass window'],
  ['religion','a church with a stained glass window'],
  ['feiertag','a flag and fireworks over a village'],
  ['nationalfeiertag','a flag and fireworks over a village'],
  ['zirkus','a circus tent with a performer'],
  ['medien','a newspaper, a radio and a screen'],
  ['internet','a laptop with a globe'],
  ['kunst','a museum facade with a framed painting'],
  ['museum','a museum facade with a framed painting'],
  ['musik','a concert hall with musical notes'],
  ['sport','a stadium with a ball'],
  ['fussball','a stadium with a ball'],
  ['kreuz','a red cross on a white shield'],
  ['tracht','traditional costumes with a flag'],
  ['kaese','a cheese wheel and a chocolate bar'],
  ['schokolade','a cheese wheel and a chocolate bar'],
  ['uhr','a pocket watch with gears'],
  ['geld',G,'a stack of coins and a banknote'],
  ['franken',G,'a stack of coins and a banknote'],
  ['bank','a bank building with columns'],
  ['nationalbank','a bank building with columns'],
  ['zins','a chart with rising and falling lines'],
  ['inflation','a chart with rising and falling lines'],
  ['konjunktur','a chart with rising and falling lines'],
  ['wohn','an apartment building with a key'],
  ['auslaender',G,'a passport and a border gate'],
  ['einbuergerung',G,'a passport and a border gate'],
  ['asyl',G,'a passport and a border gate'],
  ['buerger',G,'a passport and a ballot paper'],
  ['pflichten',G,'a checklist with a pen'],
  ['rechte',G,'a scroll of rights with a balance scale'],
  ['verboten',G,'a prohibition sign and a law book'],
  ['gewalt',G,'a shield and a dove of peace'],
  ['schutz',G,'a shield and a helping hand'],
  ['verein',G,'a club house with a flag'],
  ['zusammenschluss',G,'several hands joining together'],
  ['mehrheit',G,'a crowd with a raised majority of hands'],
  ['minderheit',G,'a small group among a larger crowd'],
  ['sitz',G,'a row of seats in a chamber'],
  ['mitglied',G,'a group of members with badges'],
  ['aufgabe',G,'a clipboard with a task list'],
  ['organisation',G,'an organisation chart with connected boxes'],
  ['zustaendig',G,'a signpost with several directions'],
  ['welt',G,'a globe with meridians'],
  ['land',G,'a rural landscape with a village'],
  ['jahr',G,'a calendar page'],
  ['jahre',G,'a calendar page'],
  ['seit',G,'a calendar page'],
  ['bundes',G,'a federal building with a flag'],
  ['bundesebene',G,'a federal building with a flag'],
  ['volk',G,'a crowd of citizens'],
  ['personen',G,'a group of people standing together'],
  ['person',G,'a single person standing'],
  ['menschen',G,'a crowd of people'],
  ['viele',G,'a crowd of people']
];

try { const extra = JSON.parse(fs.readFileSync(path.join(DATA_DIR, '..', '..', 'tools', 'banner-motifs-extra.json'), 'utf8')); for (const p of extra) MAP.push([p[0], p[1]]); } catch (e) { console.log('keine Zusatzmotive:', e.message); }

const FALLBACK = {
  '1': 'a domed parliament building, a ballot box with ballot papers, a raised hand, a speaker at a podium, and a crowd of citizens',
  '2': 'a row of people of different generations holding hands, a family with a child, a helping hand reaching out, a hospital building and a schoolhouse',
  '3': 'a medieval town with towers and a city wall, an old stone bridge over a river, a horse-drawn cart, a cannon and a historical banner',
  '4': 'a mountain range with snow peaks, a lake with a sailing boat, contour lines of a topographic map, a compass rose and a railway viaduct',
  '5': 'a concert hall, a museum facade, a church with a stained glass window, traditional costumes and a festival tent',
  'x': 'a red and white flag, a map of Switzerland, a clock tower, an open book and a compass rose'
};

const STYLE = 'Roman-style mosaic illustration made of small square tesserae in deep blue, gold and white with visible grout lines, geometric decorative borders, antique mosaic character.';
const COMP = 'Wide panoramic horizontal banner composition. The motifs are spread evenly across the full width and sit in the vertical middle of the frame, with calm empty background above and below so the banner can be cropped to a thinner strip. The illustration is purely pictorial, consisting only of drawn motifs and background.';

const cards = [];
for (const f of FILES) {
  const w = { DECK: [] };
  new Function('window', fs.readFileSync(path.join(DATA_DIR, f), 'utf8'))(w);
  for (const line of w.DECK) cards.push({ file: f, line });
}

const out = [];
let matched = 0, fallback = 0;
cards.forEach((c, i) => {
  const n = i + 1;
  const parts = String(c.line).split('|');
  const section = parts[0] || '';
  const question = parts[2] || '';
  const chapter = (section.split('.')[0] || 'x');
  const q = norm(question);
  const hits = [];
  const used = [];
  const ordered = MAP.slice().sort((a, b) => b[0].length - a[0].length);
  for (const entry of ordered) {
    const stem = entry[0];
    const from = q.indexOf(stem);
    if (from < 0) continue;
    const to = from + stem.length;
    if (used.some(([a, b]) => from < b && to > a)) continue;
    used.push([from, to]);
    hits.push({ pos: from, motif: entry[entry.length - 1], generic: entry.length > 2 });
  }
  hits.sort((a, b) => a.pos - b.pos);
  const specific = hits.filter(h => !h.generic);
  const loose = hits.filter(h => h.generic);
  const pick = (list, max) => {
    const out = [];
    const seen = new Set();
    for (const h of list) {
      if (out.length >= max) break;
      const key = h.motif.split(' ').slice(0, 2).join(' ');
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(h.motif);
    }
    return out;
  };
  let motifs = pick(specific, 3);
  if (motifs.length === 0) motifs = pick(loose, 2);
  let subject;
  if (motifs.length === 0) {
    subject = FALLBACK[chapter] || FALLBACK.x;
    fallback++;
  } else {
    subject = motifs.join(', ');
    matched++;
  }
  out.push({
    n,
    section,
    chapter,
    question,
    motifs: motifs.length ? motifs : ['(Kapitel-Motive)'],
    prompt: STYLE + ' Subject: ' + subject + '. ' + COMP,
    output_file: 'banner-' + String(n).padStart(3, '0')
  });
});

fs.writeFileSync(OUT, JSON.stringify(out, null, 1));
console.log('Karten:', out.length, '| mit Stichwort:', matched, '| Kapitel-Fallback:', fallback);
for (const k of [1, 43, 141, 211, 295, 309]) {
  const c = out[k - 1];
  console.log('---', c.n, '[' + c.section + ']', c.question.slice(0, 80));
  console.log('   ', c.prompt.slice(STYLE.length + 9, STYLE.length + 9 + 160));
}