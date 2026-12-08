// Augment tiers on the cards (augcards.rs): one badge per card the app could read, at the card's
// centre (fractions of the window's width). Positions are set through .style – the window's CSP
// drops style="" attributes.
const row = document.getElementById('row');
window.__TAURI__.event.listen('augcards', e => {
  const p = e.payload || {};
  row.textContent = '';
  if (p.show && Array.isArray(p.tiers)) {
    p.tiers.forEach((t, i) => {
      if (!t || !p.at) return;
      const b = document.createElement('div');
      b.className = 'b ' + t;
      b.textContent = t;
      b.style.left = (p.at[i] * 100).toFixed(3) + '%';
      row.appendChild(b);
    });
  }
  row.classList.toggle('on', !!p.show);
});
