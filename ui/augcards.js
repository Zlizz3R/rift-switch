// Augment tiers on the cards (augcards.rs): one badge above each card title the app could read.
// x, y = the badge's centre, size = its height – fractions of the window (x of the width, y and size
// of the height). Positions are set through .style – the window's CSP drops style="" attributes.
const row = document.getElementById('row');
const CHAMP_ICON = 'https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/champion-icons/';

// The letter on a canvas the badge's size: the same font size on every badge, its ink (measured)
// exactly in the middle – S, A, B, C, D sit differently in a font's line box. A span where there is
// no canvas.
function letterOf(ch, px) {
  const dpr = window.devicePixelRatio || 1;
  const c = document.createElement('canvas');
  c.width = c.height = Math.max(1, Math.round(px * dpr));
  const g = c.getContext && c.getContext('2d');
  if (!g) { const s = document.createElement('span'); s.textContent = ch; return s; }
  g.scale(dpr, dpr);
  g.font = '900 ' + (px * 0.6).toFixed(1) + 'px "Segoe UI", system-ui, sans-serif';
  const m = g.measureText(ch);
  const x = px / 2 - (m.actualBoundingBoxRight - m.actualBoundingBoxLeft) / 2;
  const y = px / 2 + (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2;
  // a light edge under it, then the letter dark on the face
  g.fillStyle = 'rgba(255, 255, 255, .45)';
  g.fillText(ch, x, y + px * 0.025);
  g.fillStyle = ch === 'C' || ch === 'D' ? '#151820' : '#10141c';
  g.fillText(ch, x, y);
  return c;
}
// augcards.html#preview: its picture in Settings – three drawn cards
const PREVIEW = location.hash === '#preview';
function show(p) {
  row.textContent = '';
  if (p.show && Array.isArray(p.badges)) {
    const h = row.clientHeight || innerHeight;
    for (const b of p.badges) {
      // the gem (clipped to its shape) and beside it the champion the tier is for
      const el = document.createElement('div');
      el.className = p.champ > 0 ? 'w two' : 'w';
      const gem = document.createElement('div');
      gem.className = 'b ' + b.tier;
      // the gem's rim and face (CSS), the letter on top
      const px = Math.max(14, b.size * h);
      gem.append(document.createElement('i'), letterOf(b.tier, px));
      el.appendChild(gem);
      if (p.champ > 0) {
        // a hexagon like the gem: the rim in the tier's colour, the portrait zoomed to fill it
        const ch = document.createElement('div');
        ch.className = 'ch ' + b.tier;
        const face = document.createElement('span');
        const img = document.createElement('img');
        img.alt = '';
        img.src = CHAMP_ICON + p.champ + '.png';
        // no picture: the gem alone, centred again
        img.onerror = () => { ch.remove(); el.classList.remove('two'); };
        face.appendChild(img);
        ch.append(document.createElement('i'), face);
        el.appendChild(ch);
      }
      el.style.left = (b.x * 100).toFixed(3) + '%';
      el.style.top = (b.y * 100).toFixed(3) + '%';
      el.style.height = px.toFixed(1) + 'px';
      row.appendChild(el);
    }
  }
  row.classList.toggle('on', !!p.show);
}
if (PREVIEW) {
  document.body.classList.add('preview');
  for (const tier of ['silver', 'gold', 'prism']) {
    const card = document.createElement('div');
    card.className = 'card ' + tier;
    for (let i = 0; i < 5; i++) card.appendChild(document.createElement('i'));
    document.body.insertBefore(card, row);
  }
  const SAMPLE = { show: true, champ: 103, badges: [['B', 0.2], ['S', 0.5], ['A', 0.8]].map(([tier, x]) => ({ tier, x, y: 0.55, size: 0.15 })) };
  window.preview = () => show(SAMPLE);
  addEventListener('resize', () => { if (row.classList.contains('on')) show(SAMPLE); });
} else {
  window.__TAURI__.event.listen('augcards', e => show(e.payload || {}));
}
