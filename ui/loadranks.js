// Ranks on the loading screen (loadranks.rs): for each name read on a card, Solo/Duo to its left and
// Flex to its right. x, y = the name's middle, half = its half width (of the window's width), h = its
// letters' height (of the window's height). Positions go through .style – the CSP drops style="".
const all = document.getElementById('all');
window.__TAURI__.event.listen('loadranks', e => {
  const p = e.payload || {};
  all.textContent = '';
  if (p.show && Array.isArray(p.labels)) {
    const W = all.clientWidth || innerWidth, H = all.clientHeight || innerHeight;
    for (const l of p.labels) {
      const px = Math.max(11, l.h * H);
      for (const [q, cap, side] of [['solo', 'SOLO', -1], ['flex', 'FLEX', 1]]) {
        const r = l[q] || {};
        const el = document.createElement('div');
        el.className = 'r ' + q + ' ' + (r.tier || '');
        const s = document.createElement('small');
        s.textContent = cap;
        const b = document.createElement('b');
        b.textContent = r.text || '–';
        el.append(s, b);
        el.style.fontSize = (px * 1.05).toFixed(1) + 'px';
        el.style.left = ((l.x + side * l.half) * W + side * px * 0.7).toFixed(1) + 'px';
        el.style.top = (l.y * H).toFixed(1) + 'px';
        all.appendChild(el);
      }
    }
  }
  all.classList.toggle('on', !!p.show);
});
