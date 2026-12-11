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
    // slot 4: the trinket (its charges are full), smaller and further right
    const trinket = p.slot === 4;
    const x = trinket ? g.tx : g.x + p.slot * g.step;
    const w = trinket ? g.tw : g.w;
    const h = trinket ? g.th : g.h;
    const y = trinket ? g.ty : g.y;
    frame.style.left = pct(x);
    frame.style.top = pct(y);
    frame.style.width = pct(w * 1.08);
    frame.style.height = pct(h * 1.08);
    // the arrow: a button size above the button's centre, a little narrower than it
    arrow.style.left = pct(x);
    arrow.style.top = pct(y - h * 0.92);
    arrow.style.width = pct(w * 0.7);
    arrow.style.height = pct(h * 0.42);
    // the priority above R (not with the trinket)
    // "Lv1 Q · Max: Q › E › W" (the first point, then the max order; the whole order where it counts)
    prio.textContent = trinket ? '' : (p.prio || '');
    prio.style.left = pct(g.x + 3 * g.step);
  }
  box.classList.toggle('on', !!p.show);
});
