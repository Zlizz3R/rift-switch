// The objective alert (timers.rs spawn_alert): a big monster within a minute – "Baron spawning", its time,
// its picture and a bar or the frame running down; the look is picked in Settings (alert.rs LOOKS, the
// shapes in alert.html). The alert comes with the game's time it was made at; the seconds count on here. A click on its × closes it, and that spawn stays closed; dragging it moves it (timers.rs).
// alert.html#preview is the picture beside its switch in Settings: every monster in turn, no game.
const box = document.getElementById('a');
const PREVIEW = location.hash === '#preview';
const part = cls => box.querySelector(cls);
// the round portraits, until the big pictures (art.rs) are there
const ROUNDS = 'https://raw.communitydragon.org/latest/game/assets/ux/announcements/';
const ROUND = { infernal: 'dragon_circle_fire', mountain: 'dragon_circle_earth', ocean: 'dragon_circle_water', cloud: 'dragon_circle_air', hextech: 'dragon_circle_hextech', chemtech: 'dragon_circle_chemtech',
  dragon: 'dragon_circle', grubs: 'sru_voidgrub_circle', herald: 'sruriftherald_circle', baron: 'baron_circle' };
const round = k => (k === 'elder' ? 'https://raw.communitydragon.org/latest/game/assets/characters/sru_dragon_elder/hud/dragon_circle_elder.png' : ROUNDS + (ROUND[k] || ROUND.dragon) + '.png');
const clock = s => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
const closed = new Set();
let art = {}, state = null, tick = null, mouse = null, drawn = '', form = 'wide';

function picture() {
  if (!state) return;
  // (the pill has the round one)
  const k = state.kind, big = form === 'slim' ? null : art[k === 'dragon' ? 'infernal' : k];
  const at = big || round(k);
  if (at === drawn) return;
  drawn = at;
  part('.pic').style.backgroundImage = `url("${at}")`;
  part('.pic').classList.toggle('round', !big);
}

// with the second's change, twice a second: the bar moves a few pixels
function paint() {
  clearTimeout(tick);
  if (!state) return;
  const now = state.now + (performance.now() - state.at) / 1000;
  const left = state.until - now;
  box.classList.toggle('on', left > 0);
  if (left <= 0) return;
  const share = (Math.min(1, left / state.total) * 100).toFixed(2);
  part('.bar b').style.width = share + '%';
  part('.run .go').setAttribute('stroke-dasharray', share + ' 100');
  const s = Math.ceil(left);
  part('.time').textContent = clock(s);
  part('.time').classList.toggle('last', s <= 10);
  if (!PREVIEW) tick = setTimeout(paint, 500 - (now * 1000) % 500 + 5);
}

const MOST = { slim: 0.54, compact: 0.6 };
// long words (other languages) smaller, so that they end before the picture or the window's edge
function fit() {
  const el = part('.name'), most = innerWidth * (MOST[form] || 0.48);
  el.style.fontSize = '';
  const w = el.scrollWidth;
  if (w > most) el.style.fontSize = ((form === 'slim' ? 5.8 : 6) * most / w).toFixed(2) + 'vw';
  sendBox();
}
// where the alert is in its window: timers.rs takes a press inside it and keeps it whole in the game
let boxSent = '';
function sendBox() {
  if (PREVIEW || !state) return;
  const r = box.getBoundingClientRect();
  const b = [r.left / innerWidth, r.top / innerHeight, r.width / innerWidth, r.height / innerHeight];
  const k = b.map(x => x.toFixed(3)).join();
  if (k === boxSent) return;
  boxSent = k;
  window.__TAURI__.core.invoke('call', { ch: 'alert-box', args: b }).catch(() => {});
}

// p: { show, now, alert: { kind, name, until, total, key }, look: { form, side } }
function show(p) {
  const a = p.show && p.alert && !closed.has(p.alert.key) ? p.alert : null;
  state = a ? { ...a, now: p.now || 0, at: performance.now() } : null;
  const hint = box.classList.contains('hint');
  if (p.look) { form = p.look.form || 'wide'; document.body.className = p.look.side || ''; }
  box.className = a ? a.kind + ' ' + form + (hint ? ' hint' : '') : hint ? 'hint' : '';
  if (!a) { clearTimeout(tick); return; }
  part('.name').textContent = a.name;
  picture();
  paint();
  fit();
  hover();
}
const over = at => { const e = at ? document.elementFromPoint(at.x * innerWidth, at.y * innerHeight) : null; return !!e && box.contains(e); };
function hover() { box.classList.toggle('hov', !!state && over(mouse)); }
// the window got its size after the first words were in it
addEventListener('resize', () => { if (state) fit(); });

if (PREVIEW) {
  const KINDS = ['infernal', 'mountain', 'cloud', 'ocean', 'hextech', 'chemtech', 'elder', 'grubs', 'herald', 'baron'];
  let i = 0, next = null, names = {}, look = null;
  const one = () => { const k = KINDS[i % KINDS.length]; show({ show: true, now: 0, look, alert: { kind: k, name: names[k] || k, until: 42 - i % KINDS.length * 3, total: 60, key: k } }); };
  // from Settings: the pictures, what each says { kind: text }, the look picked { form }, and whether
  // Settings is open – closed, nothing runs here
  window.preview = (pictures, list, picked, open) => {
    art = pictures || {};
    names = list || {};
    look = { form: 'compact', side: 'c', ...picked };
    one();
    clearInterval(next);
    next = open ? setInterval(() => { i++; one(); }, 2200) : null;
  };
} else {
  const T = window.__TAURI__.event;
  T.listen('alert', e => show(e.payload || {}));
  T.listen('alert-art', e => { art = { ...art, ...e.payload }; picture(); });
  T.listen('alert-hover', e => { mouse = e.payload || null; hover(); });
  T.listen('alert-click', e => {
    if (!state) return;
    mouse = e.payload;
    hover();
    const hit = document.elementFromPoint(mouse.x * innerWidth, mouse.y * innerHeight);
    if (hit && hit.closest('.x')) { closed.add(state.key); show({}); }
  });
  // the benchmarks' gear menu: its entry under the mouse
  T.listen('bench-hint', e => box.classList.toggle('hint', (e.payload || {}).k === 'benchAlerts'));
}
