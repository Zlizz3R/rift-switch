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
  ['benchKda', 'KDA (kills + assists per death)', 'KDA (Kills + Assists pro Tod)'], ['benchKp', 'Kill participation', 'Kill-Beteiligung'], null,
  ['objTimers', 'Respawn timers on the minimap', 'Respawn-Timer auf der Minimap'], ['benchAlerts', 'Objective alerts', 'Objective-Alerts'],
  ['benchTrinket', 'Trinket reminder', 'Trinket-Erinnerung']];
let opts = {};
let built = '';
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
    cells[k] = { v, o };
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
}

T.event.listen('bench-click', e => {
  const p = e.payload || {};
  const el = document.elementFromPoint(p.x * innerWidth, p.y * innerHeight);
  if (el && el.closest('#gear')) {
    const open = !menu.classList.contains('on');
    if (open) paintMenu();
    menu.classList.toggle('on', open);
    return;
  }
  const line = el && el.closest('#menu label');
  if (line) {
    const k = line.dataset.k;
    const box = line.querySelector('input');
    box.checked = !box.checked;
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
  build();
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
