// Objective timers (timers.rs): the time until a fallen inhibitor or nexus turret (or, on the Howling Abyss,
// a taken health relic – relics.rs) is back, or until the first voidgrubs / herald, on its spot
// on the minimap; and the cannon waves (waves.rs): the cannon minions walking their lane, and the time to
// the next ones. The list comes with the game time it was read at; the seconds count on here (a
// repaint every half second). Positions are set through .style – the window's CSP drops style="" attributes.
// timers.html#preview is the small minimap beside the cannon waves' switch in Settings (no game).
const map = document.getElementById('map');
const PREVIEW = location.hash === '#preview';
let state = null;
let tick = null;
// the cannon minions (cannons.rs): League's own round pictures. Yours are blue, theirs red, on either side
// of the map – so the minimap draws its dots
const CANNON = red => `https://raw.communitydragon.org/latest/game/assets/characters/${red ? 'sru_chaosminionsiege/hud/red_minion_classic_siege_circle' : 'sru_orderminionsiege/hud/blue_minion_classic_siege_circle'}.png`;
// where one is at a time on its path [[x, y, when there] …] – null before its start and after its end; a
// path of one point: it stands there
function along(path, now) {
  if (path.length === 1) return path[0];
  for (let i = 1; i < path.length; i++) {
    const [a, b] = [path[i - 1], path[i]];
    if (now < a[2]) return null;
    if (now < b[2]) {
      const k = (now - a[2]) / (b[2] - a[2]);
      return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
    }
  }
  return null;
}
const pct = v => (v * 100).toFixed(3) + '%';
// under a minute the seconds alone ("59", "9"), else "1:05"
const clock = s => (s < 60 ? String(s) : `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`);
let still = false; // the picture on its card in Settings: its clock stands
const gameNow = () => state.now + (still ? 0 : (performance.now() - state.at) / 1000);

// the times, twice a second: the shown second never lags more than half a second behind the game
// (written only when it changes)
function paint() {
  clearTimeout(tick);
  if (!state) return;
  const now = gameNow();
  for (const it of state.items) {
    const { el, until, mark, off, unit } = it;
    // a relic not known ("?"): no clock
    if (until == null) continue;
    const left = until - now;
    // "off": the game's own timer takes over that long before (objectives, timers.rs)
    const gone = left <= (off || 0);
    if (el.hidden !== gone) el.hidden = gone;
    if (gone) continue;
    const s = Math.ceil(left);
    if (s === it.s) continue;
    it.s = s;
    el.lastText.textContent = (mark === '~' ? mark : '') + clock(s) + (unit && s < 60 ? unit : '');
    el.classList.toggle('soon', s <= 30);
    // the last ten seconds: gold, every timer
    el.classList.toggle('last', s <= 10);
  }
  if (!still) tick = setTimeout(paint, 500);
}

// ---------- the cannons ----------
// They glide (user 2026-12-12: "as if I had a terrible frame rate" – five whole pixels a second): each
// is a layer of its own, put between the pixels too, in a loop of its own that runs only while one
// walks: 30 times a second on a big minimap (half a pixel a step), less often on a small one –
// more can't be seen, and a CSS animation would draw at the screen's full rate (240 a second here).
// Another path for one with an id (the minimap showed it elsewhere): it glides over to it, what it
// is still off by (off, from offAt on) goes in about a second.
let walkers = new Map(); // its id → { el, path, shown, off, offAt }
let step = null, lag = 0, lagAt = 0, size = 0;
const FAST = 480 / 14870; // the fastest on the way: shares of the map a second
const pace = () => Math.min(66, Math.max(33, 400 / (FAST * size * (window.devicePixelRatio || 1) || 1)));
const measure = () => { size = map.clientWidth || innerWidth; };
addEventListener('resize', () => { measure(); if (step) walk(); });

// The clock comes a little corrected now and then: what is left of that (lag) goes in about two
// seconds, so that none of them jumps.
function walkNow() {
  const t = performance.now();
  lag *= Math.exp((lagAt - t) / 700);
  lagAt = t;
  return gameNow() - lag;
}
function walk() {
  clearTimeout(step);
  step = null;
  if (!state || !walkers.size) return;
  const now = walkNow();
  let on = false;
  for (const w of walkers.values()) {
    const { el, path } = w;
    const at = along(path, now);
    const gone = !at;
    if (el.hidden !== gone) el.hidden = gone;
    const k = w.off ? Math.exp((w.offAt - performance.now()) / 350) : 0;
    if (k < 0.02) w.off = null;
    w.shown = at && [at[0] + (w.off ? w.off[0] * k : 0), at[1] + (w.off ? w.off[1] * k : 0)];
    if (at) el.style.transform = `translate(${(w.shown[0] * size).toFixed(2)}px, ${(w.shown[1] * size).toFixed(2)}px) translate(-50%, -50%)`;
    on = on || !!w.off || path.length > 1 && now < path[path.length - 1][2];
  }
  if (on && !still) step = setTimeout(walk, pace());
}

// one entry of the list as its element, with what its time needs
function entry(x, p) {
  const el = document.createElement('div');
  el.className = x.obj ? 't obj ' + x.obj + (x.spawn ? ' spawn' : '') : x.heal ? 't heal' + (x.plant ? ' plant' : '') : 't' + (x.team !== p.team ? ' foe' : '') + (x.inhib ? '' : ' nt');
  el.style.left = pct(x.x);
  el.style.top = pct(x.y);
  // the time to the next cannon outside the map (waves.rs): beside it, or under it
  if (x.out === 'side') {
    const flip = !!(p.pad && p.pad.flip);
    el.classList.add('side');
    el.classList.toggle('flip', flip);
    el.style.left = pct(flip ? 1 : 0);
  } else if (x.out === 'below') {
    el.classList.add('below');
    el.style.top = pct(1 + (p.pad ? p.pad.below : 0) / 2);
  }
  // the time to the next cannon: its picture before it
  if (x.obj === 'cnext') {
    const i = document.createElement('i');
    i.className = 'ci';
    i.style.backgroundImage = `url("${CANNON(false)}")`;
    el.appendChild(i);
  }
  // the relics (relics.rs): "~" about or at the latest, "?" unknown; one that is due shows nothing;
  // "tab": a small Tab key beside it – a hint to hold Tab (Rift Switch never presses it)
  el.lastText = el.appendChild(document.createTextNode(x.mark === '?' ? '?' : ''));
  if (x.mark === '?') el.classList.add('unk');
  if (x.tab) { const k = document.createElement('i'); k.className = 'tab'; k.textContent = 'Tab'; el.appendChild(k); }
  // (the cannons' time with its "s": a cannon and a bare "13" said little – user 2026-12-12)
  return { el, until: x.until, mark: x.mark, off: x.off, unit: x.obj === 'cnext' ? 's' : '' };
}

// The window has room beside the map and under it (timers.rs pads): the map sits in its corner, and
// every size follows the map (--u), not the window.
let pad = null;
function place() {
  const side = pad ? pad.side || 0 : 0, below = pad ? pad.below || 0 : 0;
  const s = innerWidth / (1 + side);
  document.documentElement.style.setProperty('--u', s / 100 + 'px');
  map.style.left = side && !pad.flip ? side * s + 'px' : '0px';
  map.style.bottom = below * s + 'px';
  measure();
  if (walkers.size) walk();
}
addEventListener('resize', place);

function show(p) {
  pad = p.pad || null;
  place();
  const list = p.show && Array.isArray(p.list) ? p.list : null;
  const was = state && walkers.size ? walkNow() : null;
  state = null;
  clearTimeout(tick);
  if (list) {
    const items = list.filter(x => x.obj !== 'cannon').map(x => entry(x, p));
    // a cannon already on its way keeps its element: a new list comes with every buff or tower
    const next = new Map();
    for (const x of list.filter(x => x.obj === 'cannon')) {
      const key = x.id || x.team + JSON.stringify(x.path);
      let w = walkers.get(key);
      if (w && JSON.stringify(w.path) !== JSON.stringify(x.path)) {
        w.path = x.path;
        w.from = w.shown;
      }
      if (!w) {
        const el = document.createElement('div');
        const red = x.team !== (p.team || 100);
        el.className = 'cannon' + (red ? ' red' : '');
        el.style.backgroundImage = `url("${CANNON(red)}")`;
        w = { el, path: x.path };
      }
      next.set(key, w);
    }
    walkers = next;
    state = { now: p.now || 0, at: performance.now(), items };
    // a small correction of the clock is walked off, a big one (the game stood still) is not
    const d = was === null ? 0 : gameNow() - was;
    lag = Math.abs(d) < 1.5 ? d : 0;
    lagAt = performance.now();
    for (const w of next.values()) {
      const to = w.from && along(w.path, walkNow());
      if (to) { w.off = [w.from[0] - to[0], w.from[1] - to[1]]; w.offAt = performance.now(); }
      w.from = null;
    }
    for (const el of [...map.children]) if (![...next.values()].some(w => w.el === el)) el.remove();
    map.append(...[...next.values()].map(w => w.el).filter(el => !el.parentNode), ...items.map(i => i.el));
  } else {
    walkers = new Map();
    map.textContent = '';
  }
  map.classList.toggle('on', !!p.show);
  measure();
  paint();
  walk();
}

if (PREVIEW) {
  // the top lane as it is at 1:33: both cannons leave, meet 24 s later; then from the beginning (waves.rs list at 1:40, "TOP").
  // p: { icons, time: mid | spawn | both | none }, or { objs }: the timers instead; open: is Settings (else
  // nothing runs here); rest: both cannons on their way, standing still (the card's picture)
  // Baron, two buffs and an inhibitor on the part of the map the card shows
  const OBJS = [{ obj: 'baron', x: 0.333, y: 0.297, until: 102 }, { obj: 'buff', x: 0.257, y: 0.469, until: 135 },
    { obj: 'buff', x: 0.478, y: 0.267, until: 48 }, { team: 200, inhib: true, x: 0.757, y: 0.092, until: 200 }];
  const BLUE = [[0.0773, 0.8487, 93.08], [0.0866, 0.8082, 94.43], [0.0929, 0.7843, 95.23], [0.0982, 0.7357, 96.83], [0.0843, 0.6078, 101.05], [0.079, 0.5436, 103.22], [0.0807, 0.4391, 106.74], [0.0842, 0.3387, 110.23], [0.0922, 0.2686, 112.69], [0.1065, 0.2153, 114.63], [0.137, 0.1628, 116.83], [0.1539, 0.1483, 117.63]];
  const RED = [[0.8573, 0.0781, 92.88], [0.7783, 0.0976, 95.53], [0.7319, 0.0998, 97.04], [0.6662, 0.0961, 99.18], [0.5294, 0.0824, 103.79], [0.4314, 0.084, 107.1], [0.3014, 0.0884, 111.63], [0.2348, 0.0996, 113.99], [0.18, 0.1258, 116.19], [0.1539, 0.1483, 117.43]];
  const MAP = 'https://raw.communitydragon.org/latest/game/assets/maps/info/map11/2dlevelminimap_base_baron1.png';
  let again = null, look = {};
  const round = () => {
    clearTimeout(again);
    const list = [];
    if (look.icons) list.push({ obj: 'cannon', team: 100, path: BLUE }, { obj: 'cannon', team: 200, path: RED });
    const mid = look.time === 'mid' || look.time === 'both';
    if (mid) list.push({ obj: 'cnext', out: 'side', x: 0.1984, y: 0.2367, until: 117.4 });
    if (look.time === 'spawn' || look.time === 'both') list.push({ obj: 'cnext', spawn: true, x: 0.1042, y: 0.8924, until: 180 });
    // (the time beside the map, as in the game: room for it on the left)
    show({ show: true, now: at0, team: 100, list, pad: mid ? { side: 0.2, below: 0 } : null });
    again = setTimeout(() => { at0 = 93; round(); }, (118.6 - at0) * 1000);
  };
  let at0 = 93;
  document.body.classList.add('preview');
  window.preview = (p, open, rest) => {
    map.style.backgroundImage = `url("${MAP}")`;
    still = !!rest;
    if (p && p.objs) { show(open || rest ? { show: true, now: 0, team: 100, list: OBJS } : {}); return; }
    if (rest) { clearTimeout(again); again = null; look = p || {}; at0 = 104; round(); clearTimeout(again); again = null; at0 = 93; return; }
    // (another look goes on where the cannons are)
    if (state && again) at0 = Math.min(118, gameNow());
    look = p || {};
    if (open) round();
    else { clearTimeout(again); again = null; at0 = 93; show({}); }
  };
} else {
  const T = window.__TAURI__.event;
  T.listen('timers', e => show(e.payload || {}));
  // the benchmarks' gear menu: the entry under the mouse shows what it switches, framed in gold
  T.listen('bench-hint', e => {
    const k = (e.payload || {}).k;
    map.classList.toggle('hint', k === 'objTimers');
    map.classList.toggle('hintc', k === 'cannons');
  });
}
