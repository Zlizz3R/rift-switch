// The skill hint (skillhint.rs): a gold frame around the level-up button of the skill to take next
// and a white arrow above it. The positions come as fractions of the window ({x, y, step, w, h}) and
// are set through .style – the window's CSP drops style="" attributes.
const box = document.getElementById('box');
const frame = document.getElementById('frame');
const arrow = document.getElementById('arrow');
const prio = document.getElementById('prio');
const pct = v => (v * 100).toFixed(3) + '%';
window.__TAURI__.event.listen('skillhint', e => {
  const p = e.payload || {};
  if (p.show && p.geo) {
    const g = p.geo;
    const x = g.x + p.slot * g.step;
    frame.style.left = pct(x);
    frame.style.top = pct(g.y);
    frame.style.width = pct(g.w * 1.08);
    frame.style.height = pct(g.h * 1.08);
    // the arrow: a button size above the button's centre, a little narrower than it
    arrow.style.left = pct(x);
    arrow.style.top = pct(g.y - g.h * 0.92);
    arrow.style.width = pct(g.w * 0.7);
    arrow.style.height = pct(g.h * 0.42);
    prio.textContent = (p.prio || '').split('').join(' › ');
  }
  box.classList.toggle('on', !!p.show);
});
