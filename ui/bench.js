// The benchmarks (timers.rs, bench.rs), a slim column: CS and gold a minute, KDA and kill participation,
// "yours v the lane opponent's" (without one: the target from the stored games). Every cell is always there with a
// fixed width – a value turned off in the gear's menu leaves its cell out for good, never in passing.
// Clicks: the game keeps the mouse, so timers.rs sends a press over the window as "bench-click".
const T = window.__TAURI__;
const row = document.getElementById('col');
const menu = document.getElementById('menu');
const CELLS = [['benchCs', 'cs', 'CS/M', 1], ['benchGold', 'gold', 'G/M', 0], ['benchKda', 'kda', 'KDA', 1], ['benchKp', 'kp', 'KP', 0]];
// the menu written out (the column has the short labels); German when the app is set to it (opts.de)
const SWITCHES = [['benchCs', 'CS per minute', 'CS pro Minute'], ['benchGold', 'Gold per minute', 'Gold pro Minute'],
  ['benchKda', 'KDA (kills + assists per death)', 'KDA (Kills + Assists pro Tod)'], ['benchKp', 'Kill participation in %', 'Kill-Beteiligung in %'], null,
  ['objTimers', 'Minimap timers', 'Minimap-Timer'], ['benchAlerts', 'Objective alerts', 'Objective-Alerts'],
  ['benchTrinket', 'Trinket reminder', 'Trinket-Erinnerung']];
let opts = {};
let built = '';
// where it is, which way and how big (timers.rs BenchLayout; the menu changes it, dragging moves it)
let layout = {};
// the page's font size: the window is 40 em wide for a column, 34 for a row (timers.rs)
let horiz = false;
function fit() {
  document.documentElement.style.fontSize = (innerWidth / (horiz ? 34 : 40)) + 'px';
}
addEventListener('resize', () => { fit(); sendBox(); });
// the block's box in the window: timers.rs drags it by a press inside it
let boxSent = '';
function sendBox() {
  if (!row.classList.contains('on')) return;
  const r = row.getBoundingClientRect();
  const b = [r.left / innerWidth, r.top / innerHeight, r.width / innerWidth, r.height / innerHeight];
  const k = b.map(x => x.toFixed(4)).join();
  if (k === boxSent) return;
  boxSent = k;
  T.core.invoke('call', { ch: 'bench-box', args: b }).catch(() => {});
}
function saveLayout(l) {
  layout = l;
  T.core.invoke('call', { ch: 'set-setting', args: ['benchLayout', l] }).catch(() => {});
}
const cells = {};

function build() {
  const want = CELLS.filter(c => opts[c[0]] !== false).map(c => c[1]).join();
  if (want === built) return;
  built = want;
  row.textContent = '';
  for (const [key, k, label] of CELLS) {
    if (opts[key] === false) continue;
    const c = document.createElement('div');
    c.className = 'c ' + k;
    const b = document.createElement('b');
    b.textContent = label;
    const n = document.createElement('div');
    n.className = 'n';
    const v = document.createElement('span');
    const vs = document.createElement('i');
    vs.textContent = 'v';
    const o = document.createElement('em');
    n.append(v, vs, o);
    c.append(b, n);
    row.appendChild(c);
    cells[k] = { v, o, c, key };
  }
  const gear = document.createElement('div');
  gear.id = 'gear';
  gear.textContent = '\u2699';
  row.appendChild(gear);
}

function paintMenu() {
  menu.textContent = '';
  for (const s of SWITCHES) {
    if (!s) { menu.appendChild(document.createElement('hr')); continue; }
    const [k, en, de] = s;
    const label = opts.de ? de : en;
    const line = document.createElement('label');
    line.dataset.k = k;
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.checked = opts[k] !== false;
    line.append(box, document.createTextNode(label));
    menu.appendChild(line);
  }
  // the layout: a row instead of the column, the size, back home; how to move it
  menu.appendChild(document.createElement('hr'));
  const h = document.createElement('label');
  h.dataset.k = 'horiz';
  const hb = document.createElement('input');
  hb.type = 'checkbox';
  hb.checked = !!layout.horiz;
  h.append(hb, document.createTextNode('Horizontal'));
  menu.appendChild(h);
  const size = document.createElement('div');
  size.className = 'size';
  const pct = Math.round((layout.size || 1) * 100);
  size.append(document.createTextNode(opts.de ? 'Größe' : 'Size'));
  const less = document.createElement('b');
  less.dataset.act = 'smaller';
  less.textContent = '−';
  const val = document.createElement('span');
  val.textContent = pct + ' %';
  const more = document.createElement('b');
  more.dataset.act = 'bigger';
  more.textContent = '+';
  size.append(less, val, more);
  menu.appendChild(size);
  // always there (greyed while it is under the ping): an entry that went away once clicked looked
  // like a switch gone missing (user, 2026-12-11)
  const back = document.createElement('div');
  back.className = 'act' + (layout.x == null ? ' off' : '');
  back.dataset.act = 'home';
  back.textContent = '\u21ba ' + (opts.de ? 'Zurück unter den Ping' : 'Back under the ping');
  menu.appendChild(back);
  const tip = document.createElement('small');
  tip.textContent = opts.de ? 'Verschieben: gedrückt halten und ziehen' : 'Move: hold and drag';
  menu.appendChild(tip);
}

// hover (timers.rs sends where the mouse is – the game keeps it): the gear and the menu's entries light
// up; an entry shows what it switches – its cell here framed in gold, the timers and the alert in their
// window (timers.js, "bench-hint")
let hintKey = null;
T.event.listen('bench-hover', e => {
  const p = e.payload;
  const el = p ? document.elementFromPoint(p.x * innerWidth, p.y * innerHeight) : null;
  const gear = document.getElementById('gear');
  if (gear) gear.classList.toggle('hov', !!(el && el.closest('#gear')));
  const line = el && menu.classList.contains('on') ? el.closest('#menu label') : null;
  menu.querySelectorAll('label').forEach(l => l.classList.toggle('hov', l === line));
  const act = el && menu.classList.contains('on') ? el.closest('#menu [data-act]:not(.off)') : null;
  menu.querySelectorAll('[data-act]').forEach(a => a.classList.toggle('hov', a === act));
  const k = line ? line.dataset.k : null;
  if (k === hintKey) return;
  hintKey = k;
  for (const c of Object.values(cells)) c.c.classList.toggle('hint', c.key === k);
  T.event.emit('bench-hint', { k, de: !!opts.de }).catch(() => {});
});

T.event.listen('bench-click', e => {
  const p = e.payload || {};
  const el = document.elementFromPoint(p.x * innerWidth, p.y * innerHeight);
  if (el && el.closest('#gear')) {
    const open = !menu.classList.contains('on');
    if (open) paintMenu();
    menu.classList.toggle('on', open);
    return;
  }
  const act = el && el.closest('#menu [data-act]');
  if (act && act.classList.contains('off')) return;
  if (act) {
    const s = layout.size || 1;
    const l = Object.assign({}, layout);
    if (act.dataset.act === 'smaller') l.size = Math.max(0.6, Math.round((s - 0.1) * 10) / 10);
    if (act.dataset.act === 'bigger') l.size = Math.min(2, Math.round((s + 0.1) * 10) / 10);
    if (act.dataset.act === 'home') { delete l.x; delete l.y; }
    saveLayout(l);
    paintMenu();
    return;
  }
  const line = el && el.closest('#menu label');
  if (line) {
    const k = line.dataset.k;
    const box = line.querySelector('input');
    box.checked = !box.checked;
    if (k === 'horiz') {
      saveLayout(Object.assign({}, layout, { horiz: box.checked }));
      return;
    }
    opts[k] = box.checked;
    T.core.invoke('call', { ch: 'set-setting', args: [k, box.checked] }).catch(() => {});
    build();
    return;
  }
  // a click elsewhere closes the menu
  menu.classList.remove('on');
});

T.event.listen('bench', e => {
  const p = e.payload || {};
  const b = p.show && p.b;
  row.classList.toggle('on', !!b);
  if (!b) { menu.classList.remove('on'); return; }
  opts = b.opts || {};
  if (opts.layout && typeof opts.layout === 'object') layout = opts.layout;
  horiz = !!p.horiz;
  document.body.classList.toggle('h', horiz);
  document.body.classList.toggle('flip', !!p.flip);
  fit();
  build();
  requestAnimationFrame(sendBox);
  // before 2:00: the cells empty and a small note (the values swing too much before)
  let note = document.getElementById('wait');
  if (b.wait && !note) {
    note = document.createElement('div');
    note.id = 'wait';
    row.prepend(note);
  }
  if (note) {
    note.textContent = opts.de ? 'ab Minute 2' : 'from minute 2';
    note.hidden = !b.wait;
  }
  if (b.wait) {
    for (const c of Object.values(cells)) { c.v.textContent = '–'; c.v.className = ''; c.o.textContent = '–'; }
    return;
  }
  const t = b.t || {};
  for (const [key, k, , digits] of CELLS) {
    const c = cells[k];
    if (!c || opts[key] === false) continue;
    const v = b[k];
    c.v.textContent = typeof v === 'number' ? v.toFixed(digits) : '–';
    const goal = t[k];
    // next to an opponent every value counts (a KDA of 0 too); a target only when there is one
    if (typeof v === 'number' && typeof goal === 'number' && (b.vs || goal > 0)) {
      c.v.className = v >= goal ? 'up' : v >= goal * 0.85 ? 'near' : 'down';
      c.o.textContent = goal.toFixed(digits);
    } else {
      c.v.className = '';
      c.o.textContent = '–';
    }
  }
});
