// The skill hint (skillhint.rs): a gold frame around the level-up button of the skill to take next
// and a white arrow above it. The positions come as fractions of the window ({x, y, step, w, h}) and
// are set through .style – the window's CSP drops style="" attributes.
const box = document.getElementById('box');
const frame = document.getElementById('frame');
const arrow = document.getElementById('arrow');
const prio = document.getElementById('prio');
// skillhint.html#preview: its picture in Settings – an ability bar, no game
const PREVIEW = location.hash === '#preview';
const pct = v => (v * 100).toFixed(3) + '%';
function show(p) {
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
}
if (PREVIEW) {
  const ICONS = 'https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/assets/characters/ahri/hud/icons2d/icons_ahri_';
  const WARD = 'https://raw.communitydragon.org/latest/game/assets/items/icons2d/3340_class_t1_wardingtotem.png';
  // the bar in a 16:9 picture: the level-up buttons, the skills under them, the trinket beside them
  const GEO = { x: 0.16, y: 0.42, step: 0.16, w: 0.075, h: 0.075 * 16 / 9, tx: 0.84, ty: 0.71, tw: 0.11, th: 0.11 * 16 / 9 };
  const put = (cls, x, y, w, bg, text) => {
    const el = document.createElement('i');
    el.className = cls;
    el.textContent = text || '';
    if (bg) el.style.backgroundImage = `url("${bg}")`;
    el.style.left = pct(x); el.style.top = pct(y); el.style.width = pct(w); el.style.height = pct(w * 16 / 9);
    document.body.insertBefore(el, box);
  };
  document.body.classList.add('preview');
  ['q', 'w', 'e', 'r'].forEach((k, i) => {
    put('skill', GEO.x + i * GEO.step, 0.71, 0.135, ICONS + k + '.png', k.toUpperCase());
    if (i < 3) put('up', GEO.x + i * GEO.step, GEO.y, GEO.w, '', '+');
  });
  put('skill', GEO.tx, GEO.ty, GEO.tw, WARD, '4');
  // o: { trinket }; open: it pulses (else it stands still)
  window.preview = (o, open) => {
    document.body.classList.toggle('still', !open);
    document.body.classList.toggle('trinket', !!(o && o.trinket));
    show({ show: true, slot: o && o.trinket ? 4 : 0, geo: GEO, prio: 'Max: Q › E › W' });
  };
} else {
  window.__TAURI__.event.listen('skillhint', e => show(e.payload || {}));
}
