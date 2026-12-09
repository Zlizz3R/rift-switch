// Objective timers (timers.rs): the time until a fallen inhibitor or nexus turret (or, on the Howling Abyss,
// a taken health relic – relics.rs) is back, or until the first voidgrubs / herald, on its spot
// on the minimap. The list comes with the game time it was read at; the seconds count on here (a
// repaint every half second). Positions are set through .style – the window's CSP drops style="" attributes.
const map = document.getElementById('map');
const bench = document.getElementById('bench');
const menu = document.getElementById('menu');
const T = window.__TAURI__;
let state = null;
let tick = null;
const pct = v => (v * 100).toFixed(3) + '%';
const clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

function paint() {
  if (!state) return;
  const now = state.now + (performance.now() - state.at) / 1000;
  for (const { el, until } of state.items) {
    const left = until - now;
    el.hidden = left <= 0;
    if (left > 0) {
      el.textContent = clock(Math.ceil(left));
      el.classList.toggle('soon', left <= 30);
    }
  }
  // twice a second: the shown second never lags more than half a second behind the game
  tick = setTimeout(paint, 500);
}

window.__TAURI__.event.listen('timers', e => {
  const p = e.payload || {};
  clearTimeout(tick);
  map.textContent = '';
  state = null;
  if (p.show && Array.isArray(p.list)) {
    const items = p.list.map(x => {
      const el = document.createElement('div');
      el.className = x.obj ? 't obj ' + x.obj : x.heal ? 't heal' + (x.plant ? ' plant' : '') : 't' + (x.team !== p.team ? ' foe' : '') + (x.inhib ? '' : ' nt');
      el.style.left = pct(x.x);
      el.style.top = pct(x.y);
      map.appendChild(el);
      return { el, until: x.until };
    });
    state = { now: p.now || 0, at: performance.now(), items };
    paint();
  }
  map.classList.toggle('on', !!p.show);
  paintBench(p.show && p.bench, !!p.flip);
});

// The benchmark strip: CS and gold a minute, KDA and level, each next to the lane opponent's (or,
// without one, a target: the top quarter of the stored games on the champion and position). The gear
// switches them (and the minimap timers) on and off – settings benchCs … benchLvl, objTimers.
const SWITCHES = [['benchCs', 'CS'], ['benchGold', 'Gold'], ['benchKda', 'KDA'], ['benchKp', 'KP'], ['benchLvl', 'LVL'], null, ['objTimers', 'Timer'], ['benchAlerts', 'Alerts'], ['benchTrinket', 'Trinket']];
let opts = {};

// a click the game kept (timers.rs saw the button go down over the window): clicked here
T.event.listen('timers-click', e => {
  const p = e.payload || {};
  const el = document.elementFromPoint(p.x * innerWidth, p.y * innerHeight);
  if (!el) return;
  const target = el.closest('label, button') || el;
  target.click();
});

T.event.listen('timers-hover', e => {
  document.body.classList.toggle('hover', !!e.payload);
  if (!e.payload) menu.classList.remove('on');
});

function paintMenu(flip) {
  menu.textContent = '';
  menu.classList.toggle('flip', flip);
  menu.style.top = bench.offsetHeight + 'px';
  for (const s of SWITCHES) {
    if (!s) { menu.appendChild(document.createElement('hr')); continue; }
    const [k, label] = s;
    const row = document.createElement('label');
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.checked = opts[k] !== false;
    box.addEventListener('change', () => {
      opts[k] = box.checked;
      T.core.invoke('call', { ch: 'set-setting', args: [k, box.checked] }).catch(() => {});
    });
    row.append(box, document.createTextNode(label));
    menu.appendChild(row);
  }
}

function paintBench(b, flip) {
  bench.textContent = '';
  bench.classList.toggle('on', !!b);
  bench.classList.toggle('flip', flip);
  if (!b) return;
  opts = b.opts || {};
  const gear = document.createElement('button');
  gear.id = 'gear';
  gear.textContent = '⚙';
  gear.addEventListener('click', () => {
    const open = !menu.classList.contains('on');
    if (open) paintMenu(flip);
    menu.classList.toggle('on', open);
  });
  if (flip) bench.appendChild(gear);
  if (b.alert && opts.benchAlerts !== false) {
    const a = document.createElement('span');
    a.className = 'alert ' + (b.alert.ours ? 'ours' : 'foe');
    a.textContent = b.alert.text;
    bench.appendChild(a);
  }
  if (b.trinket && opts.benchTrinket !== false) {
    const tr = document.createElement('span');
    tr.className = 'trinket';
    tr.textContent = 'Trinket!';
    bench.appendChild(tr);
  }
  const t = b.t || {};
  for (const [label, k, digits, key] of [['CS', 'cs', 1, 'benchCs'], ['Gold', 'gold', 0, 'benchGold'], ['KDA', 'kda', 1, 'benchKda'], ['KP', 'kp', 0, 'benchKp'], ['LVL', 'lvl', 0, 'benchLvl']]) {
    const v = b[k];
    if (typeof v !== 'number' || opts[key] === false) continue;
    const box = document.createElement('span');
    const name = document.createElement('b');
    name.textContent = label;
    const val = document.createElement('span');
    val.textContent = v.toFixed(digits);
    if (typeof t[k] === 'number' && t[k] > 0) {
      val.className = v >= t[k] ? 'up' : v >= t[k] * 0.85 ? 'near' : 'down';
      const goal = document.createElement('i');
      goal.textContent = '/ ' + t[k].toFixed(digits);
      box.append(name, val, goal);
    } else {
      box.append(name, val);
    }
    bench.appendChild(box);
  }
  if (!flip) bench.appendChild(gear);
}
