// Objective timers (timers.rs): the time until a fallen inhibitor or nexus turret (or, on the Howling Abyss,
// a taken health relic – relics.rs) is back, or until the first voidgrubs / herald, on its spot
// on the minimap. The list comes with the game time it was read at; the seconds count on here (a
// repaint every half second). Positions are set through .style – the window's CSP drops style="" attributes.
const map = document.getElementById('map');
const strip = document.getElementById('strip');
const T = window.__TAURI__;
// the alert's own window (timers.rs ALERT_LABEL): only the alert, under the FPS line; the timers'
// window shows none (above the minimap it covered the teammates' health bars, user 2026-12-11)
const SOLO = location.hash === '#alert';
document.body.classList.toggle('solo', SOLO);
let state = null;
let tick = null;
const pct = v => (v * 100).toFixed(3) + '%';
// under a minute the seconds alone ("59", "9"), else "1:05"
const clock = s => (s < 60 ? String(s) : `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`);

function paint() {
  if (!state) return;
  const now = state.now + (performance.now() - state.at) / 1000;
  for (const { el, until, mark, off } of state.items) {
    // a relic due but not seen yet ("exp"), or not known ("?"): no clock
    if (until == null) continue;
    const left = until - now;
    // "off": the game's own timer takes over that long before (objectives, timers.rs)
    el.hidden = left <= (off || 0);
    if (!el.hidden) {
      el.firstChild.textContent = (mark === '~' ? mark : '') + clock(Math.ceil(left));
      el.classList.toggle('soon', left <= 30);
      // the last ten seconds: gold, every timer
      el.classList.toggle('last', left <= 10);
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
      // the relics (relics.rs): "~" about or at the latest, "exp" due (greyed 0), "?" unknown;
      // "tab": a small Tab key beside it – a hint to hold Tab (Rift Switch never presses it)
      el.appendChild(document.createTextNode(x.mark === 'exp' ? '0' : x.mark === '?' ? '?' : ''));
      if (x.mark === 'exp') el.classList.add('exp');
      if (x.mark === '?') el.classList.add('unk');
      if (x.tab) { const k = document.createElement('i'); k.className = 'tab'; k.textContent = 'Tab'; el.appendChild(k); }
      map.appendChild(el);
      return { el, until: x.until, mark: x.mark, off: x.off };
    });
    state = { now: p.now || 0, at: performance.now(), items };
    paint();
  }
  map.classList.toggle('on', !!p.show && !SOLO);
  if (SOLO) paintAlert(p.show ? p.alert : null);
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

// hover (timers.rs sends where the mouse is – the game keeps it): the alert's × lights up
let hovering = false;
T.event.listen('timers-hover', e => {
  const p = e.payload;
  const el = p ? document.elementFromPoint(p.x * innerWidth, p.y * innerHeight) : null;
  hovering = !!(el && el.closest('.alert'));
  const box = strip.querySelector('.alert');
  if (box) box.classList.toggle('hov', hovering);
});
// the benchmarks' gear menu: the entry under the mouse shows what it switches – the timers or the alert
// framed in gold (with an example alert when none is up)
let hint = null, hintDe = false;
T.event.listen('bench-hint', e => {
  hint = (e.payload || {}).k || null;
  hintDe = !!(e.payload || {}).de;
  map.classList.toggle('hint', hint === 'objTimers');
  strip.classList.toggle('hint', hint === 'benchAlerts');
  if (SOLO) paintAlert(lastAlert);
});
let lastAlert = null;

function paintAlert(a) {
  lastAlert = a;
  // an example while its menu entry is under the mouse
  if (!a && hint === 'benchAlerts') a = { text: hintDe ? 'Drache 1:00' : 'Dragon 1:00', key: '' };
  strip.textContent = '';
  alertKey = a ? a.key : null;
  const on = !!a && !closed.has(a.key);
  strip.classList.toggle('on', on);
  if (!on) return;
  const box = document.createElement('span');
  box.className = 'alert' + (hovering ? ' hov' : '');
  box.textContent = a.text;
  const x = document.createElement('b');
  x.id = 'x';
  x.textContent = '\u00d7';
  box.appendChild(x);
  strip.appendChild(box);
}
