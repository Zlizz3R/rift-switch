// The Baron and Elder banner (banner.rs): one for each running buff, in your team's colour or theirs, with
// the champions who still have it (who dies loses it and drops out), the exact time left and a bar
// running down, in four shapes; small, the monster's picture with a ring or a bar, in five. The list comes when
// it changes, with the game's time it was made at; the seconds count on here.
// banner.html#preview is the picture beside its switch in Settings (sample champions, no game).
const box = document.getElementById('box');
const PREVIEW = location.hash === '#preview';
const CD = 'https://raw.communitydragon.org/latest/';
const ICON = id => `${CD}plugins/rcp-be-lol-game-data/global/default/v1/champion-icons/${id}.png`;
// the round pictures, and what stands in until the cinematic ones are loaded (banner.rs art)
const ROUND = { baron: CD + 'game/assets/ux/announcements/baron_circle.png', elder: CD + 'game/assets/characters/sru_dragon_elder/hud/dragon_circle_elder.png' };
const FORMS = ['ringin', 'ringtime', 'ring', 'under', 'right'];
const BIG = ['full', 'slim', 'mirror', 'frame'];
// a big one's width in hundredths of the full one (banner.rs Look::widths has the same): compact, the
// time and as many portraits as there are, and the gold's place when it shows
const bigW = (form, n, gold) => (form === 'slim' ? 21.4 + 10.7 * Math.min(5, n) + (gold ? 17.6 : 0) : 100);
let art = {}, state = null, tick = null, mouse = null, shape = 0, late = null, small = null;
const el = (cls, ...kids) => { const x = document.createElement('div'); x.className = cls; x.append(...kids); return x; };
const url = u => `url("${u}")`;
// 2140 → "+2.1k", 850 → "+850"
const gain = g => (g < 0 ? '−' : '+') + (Math.abs(g) < 1000 ? Math.abs(Math.round(g)) : (Math.abs(g) / 1000).toFixed(1) + 'k');
const clock = s => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;

// one banner's parts; the row keeps what changes as the time runs: fill (a bar), ring, time
function build(x, mini, form, look) {
  const who = `${x.kind} ${x.mine ? 'me' : 'foe'}`;
  const row = { until: x.until, total: x.total };
  const bar = () => { row.fill = document.createElement('b'); return el('bar', row.fill); };
  if (mini) {
    const ic = el('ic');
    ic.style.backgroundImage = url(ROUND[x.kind]);
    const ring = (...kids) => (row.ring = el('rg', ic, ...kids));
    const time = () => (row.time = el('t'));
    const parts = { right: () => [bar(), ic], under: () => [ic, bar()], ring: () => [ring()], ringin: () => [ring(time())], ringtime: () => [ring(), time()] }[form]();
    row.el = el(`m ${form === 'right' ? '' : 'up '}${form} ${who}`, ...parts);
    return row;
  }
  const b = row.el = el(`b ${form} ${who}`);
  const pic = el('pic');
  pic.style.backgroundImage = url(art[x.kind] || ROUND[x.kind]);
  if (!art[x.kind]) { pic.style.backgroundSize = 'auto calc(var(--v) * 12.2)'; pic.style.backgroundPosition = 'right top'; }
  const champs = el('champs');
  const list = seen(x, look);
  const gold = !!look.gold && typeof x.gold === 'number';
  row.w = bigW(form, list.length, gold);
  b.style.setProperty('--w', row.w);
  for (const c of list) {
    const i = document.createElement('i');
    i.classList.toggle('out', !!c.out);
    i.style.backgroundImage = url(ICON(c.id));
    i.dataset.id = c.id;
    champs.append(i);
  }
  row.time = el('time');
  b.append(pic, row.time, champs);
  if (form === 'frame') {
    const svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('class', 'run');
    svg.setAttribute('viewBox', '0 0 1000 152');
    row.run = document.createElementNS(SVG, 'rect');
    for (const [k, v] of Object.entries({ x: 5.5, y: 5.5, width: 989, height: 141, pathLength: 100 })) row.run.setAttribute(k, v);
    svg.append(row.run);
    b.append(svg);
  } else b.append(bar());
  if (gold) {
    const g = el(x.gold < 0 ? 'gain less' : 'gain');
    g.textContent = gain(x.gold);
    b.append(g);
  }
  b.append(el('min'));
  return row;
}
const SVG = 'http://www.w3.org/2000/svg';
// the portraits: who has it, and where they stay, greyed out, who lost it
const seen = (x, look) => x.champs.filter(c => look.fallen || !c.out);

// twice a second, with the second's change: a bar or ring moves less than a pixel in between
function paint() {
  clearTimeout(tick);
  if (!state) return;
  const now = state.now + (performance.now() - state.at) / 1000;
  for (const r of state.rows) {
    const left = Math.max(0, r.until - now);
    r.el.hidden = left <= 0;
    r.el.style.display = left <= 0 ? 'none' : '';
    const part = Math.min(1, left / r.total) * 100;
    if (r.fill) r.fill.style.width = part.toFixed(2) + '%';
    if (r.run) r.run.setAttribute('stroke-dasharray', part.toFixed(2) + ' 100');
    if (r.ring) r.ring.style.setProperty('--p', (100 - part).toFixed(1) + '%');
    if (r.time) {
      const s = Math.ceil(left);
      if (s !== r.s) {
        r.s = s;
        r.time.textContent = clock(s);
        r.time.classList.toggle('last', s <= 10);
        r.time.classList.toggle('soon', s > 10 && s <= 30);
      }
    }
  }
  if (!PREVIEW) tick = setTimeout(paint, 500 - (now * 1000) % 500 + 5);
}

function hover() {
  const at = mouse ? document.elementFromPoint(mouse.x * innerWidth, mouse.y * innerHeight) : null;
  for (const r of state ? state.rows : []) {
    r.el.classList.toggle('hov', !!at && r.el.contains(at));
    const m = r.el.querySelector('.min');
    if (m) m.classList.toggle('hot', at === m);
  }
}

// The big one's unit: in the game from banner.rs (physical pixels), so that it keeps its size while the
// window is still changing its own; in Settings from the frame's width.
let unit = 0;
function measure() {
  const w = Math.max(0, ...(state ? state.rows : []).map(r => r.w || 0));
  if (!w) return;
  const v = unit / (window.devicePixelRatio || 1);
  box.style.setProperty('--v', (!v || Math.abs(innerWidth - v * w) < 2 ? innerWidth / w : v).toFixed(4) + 'px');
}

// Small and big change places with Tab: the page gets its new list, the window its new size a moment
// later – until that fits (width by height, "shape") nothing shows, never a small one blown up. (After
// a quarter of a second it shows anyway.)
const fits = () => !shape || Math.abs(innerWidth / innerHeight / shape - 1) < 0.08;
function fit(waited) {
  clearTimeout(late);
  const ok = waited || fits();
  box.style.visibility = ok ? '' : 'hidden';
  if (!ok) late = setTimeout(() => fit(true), 250);
}
addEventListener('resize', () => { measure(); fit(); });

// p: { show, now, mini, shape, unit, look: { form, big, gold, fallen, side, bg, colors, alpha },
//      list: [{ kind, mine, until, total, gold, champs: [{ id, out }] }] }
function show(p) {
  const list = p.show && Array.isArray(p.list) ? p.list : [];
  const look = p.look || {};
  const forms = p.mini ? FORMS : BIG, pick = p.mini ? look.form : look.big;
  const form = forms.includes(pick) ? pick : forms[0];
  const rows = list.map(x => build(x, p.mini, form, look));
  state = rows.length ? { now: p.now || 0, at: performance.now(), rows } : null;
  box.dataset.bg = look.bg || 'fade';
  box.dataset.colors = look.colors || 'br';
  box.dataset.side = look.side || 'l';
  box.style.opacity = (Number(look.alpha) || 100) / 100;
  box.replaceChildren(...rows.map(r => r.el));
  box.classList.toggle('row', !!p.mini && form !== 'right');
  box.classList.toggle('big', !p.mini);
  box.classList.toggle('on', rows.length > 0);
  unit = p.unit || 0;
  measure();
  // (a big one that stays big just gets narrower or wider: no waiting)
  shape = !p.mini && small === false ? 0 : p.shape || 0;
  small = rows.length ? !!p.mini : null;
  fit();
  paint();
  hover();
}

if (PREVIEW) {
  const SAMPLE = [{ kind: 'baron', mine: true, until: 124, total: 180, gold: 2140, champs: [86, 36, 63, 74, 40].map(id => ({ id })) },
    { kind: 'elder', mine: false, until: 64, total: 150, gold: 640, champs: [11, 105, 412, 24, 51].map((id, i) => ({ id, out: i > 2 })) }];
  // how big the two samples are, in the game's interface units (banner.rs cell: width, height, gap)
  const CELL = { big: [0.33, 0.05016, 0.00594], right: [0.1, 0.033, 0.004], under: [0.036, 0.047, 0.007], ring: [0.042, 0.042, 0.007], ringin: [0.047, 0.047, 0.007], ringtime: [0.042, 0.059, 0.007] };
  window.preview = (pictures, mini, look) => {
    art = pictures || {};
    show({ show: true, now: 0, mini, look, list: SAMPLE });
    const form = mini ? (look && CELL[look.form] ? look.form : FORMS[0]) : 'big';
    const [w, h, gap] = CELL[form];
    return form === 'big' ? [w * Math.max(...state.rows.map(r => r.w)) / 100, 2 * h + gap] : form === 'right' ? [w, 2 * h + gap] : [2 * w + gap, h];
  };
  window.preview();
} else {
  const T = window.__TAURI__.event;
  T.listen('banner', e => show(e.payload || {}));
  T.listen('banner-art', e => { art = e.payload || {}; });
  T.listen('banner-hover', e => { mouse = e.payload || null; hover(); });
}
