// Objective timers (timers.rs): the time until a fallen inhibitor or nexus turret (or, on the Howling Abyss,
// a taken health relic – relics.rs) is back, or until the first voidgrubs / herald, on its spot
// on the minimap. The list comes with the game time it was read at; the seconds count on here (a
// repaint every half second). Positions are set through .style – the window's CSP drops style="" attributes.
const map = document.getElementById('map');
const strip = document.getElementById('strip');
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
  strip.classList.toggle('flip', !!p.flip);
  paintAlert(p.show ? p.alert : null);
});

// The alert strip above the minimap: a big monster within a minute ("Drache 0:42"), with a × to
// close it (that spawn stays closed). Fixed width and tabular digits: nothing moves as it counts.
const closed = new Set();
let alertKey = null;

T.event.listen('timers-click', e => {
  const p = e.payload || {};
  const el = document.elementFromPoint(p.x * innerWidth, p.y * innerHeight);
  // anywhere on the alert closes it (the × alone is a small target)
  if (el && el.closest('.alert') && alertKey) {
    closed.add(alertKey);
    paintAlert(null);
  }
});

function paintAlert(a) {
  strip.textContent = '';
  alertKey = a ? a.key : null;
  const on = !!a && !closed.has(a.key);
  strip.classList.toggle('on', on);
  if (!on) return;
  const box = document.createElement('span');
  box.className = 'alert';
  box.textContent = a.text;
  const x = document.createElement('b');
  x.id = 'x';
  x.textContent = '\u00d7';
  box.appendChild(x);
  strip.appendChild(box);
}
