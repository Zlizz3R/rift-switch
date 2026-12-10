// Augment tiers on the cards (augcards.rs): one badge above each card title the app could read.
// x, y = the badge's centre, size = its height – fractions of the window (x of the width, y and size
// of the height). Positions are set through .style – the window's CSP drops style="" attributes.
const row = document.getElementById('row');
window.__TAURI__.event.listen('augcards', e => {
  const p = e.payload || {};
  row.textContent = '';
  if (p.show && Array.isArray(p.badges)) {
    const h = row.clientHeight || innerHeight;
    for (const b of p.badges) {
      const el = document.createElement('div');
      el.className = 'b ' + b.tier;
      // the gem's rim and face (CSS), the letter on top
      const letter = document.createElement('span');
      letter.textContent = b.tier;
      el.append(document.createElement('i'), letter);
      const px = Math.max(14, b.size * h);
      el.style.left = (b.x * 100).toFixed(3) + '%';
      el.style.top = (b.y * 100).toFixed(3) + '%';
      el.style.height = px.toFixed(1) + 'px';
      el.style.fontSize = (px * 0.66).toFixed(1) + 'px';
      row.appendChild(el);
    }
  }
  row.classList.toggle('on', !!p.show);
});
