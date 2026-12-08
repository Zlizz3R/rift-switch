// Objective timers (timers.rs): the time until a fallen inhibitor or nexus turret is back, on its spot
// on the minimap. The list comes with the game time it was read at; the seconds count on here (a
// repaint every half second). Positions are set through .style – the window's CSP drops style="" attributes.
const map = document.getElementById('map');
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
      el.className = 't' + (x.team !== p.team ? ' foe' : '') + (x.inhib ? '' : ' nt');
      el.style.left = pct(x.x);
      el.style.top = pct(x.y);
      map.appendChild(el);
      return { el, until: x.until };
    });
    state = { now: p.now || 0, at: performance.now(), items };
    paint();
  }
  map.classList.toggle('on', !!p.show);
});
