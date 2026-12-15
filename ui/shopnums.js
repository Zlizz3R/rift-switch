// The numbers on the shop's item set (shopnums.rs): each { x, y, s, first, n, wr } – the icon's middle,
// its top and its size in shares of the window (x of its width, y and s of its height), its games and win
// rate (null: the price's line is under the list's bottom). The games stand over the icon, the win rate
// under its price. Positions go through .style – the window's CSP drops style="" attributes.
const box = document.getElementById('box');

const games = n => n < 1000 ? String(n) : n < 10000 ? (n / 1000).toFixed(1) + 'k' : Math.round(n / 1000) + 'k';

function draw(list) {
  const h = box.clientHeight || innerHeight, w = box.clientWidth || innerWidth;
  const els = [];
  for (const d of list) {
    const s = d.s * h, x = d.x * w, top = d.y * h;
    const g = document.createElement('div');
    g.className = 'g';
    g.textContent = games(d.n);
    g.style.left = x.toFixed(1) + 'px';
    g.style.top = (top - s * 0.18).toFixed(1) + 'px';
    g.style.fontSize = (s * 0.3).toFixed(1) + 'px';
    els.push(g);
    if (d.wr == null) continue;
    const r = document.createElement('div');
    r.className = 'w' + (d.wr >= 52 ? ' hi' : d.wr <= 48 ? ' lo' : '');
    r.textContent = Math.round(d.wr) + '%';
    r.style.left = x.toFixed(1) + 'px';
    // the price's middle is 1.34 icons under the top: one line lower
    r.style.top = (top + s * 1.7).toFixed(1) + 'px';
    r.style.fontSize = (s * 0.32).toFixed(1) + 'px';
    els.push(r);
  }
  box.replaceChildren(...els);
  return els.length > 0;
}

function show(p) {
  const any = draw(p.show && Array.isArray(p.list) ? p.list : []);
  box.classList.toggle('on', any);
}

// shopnums.html#preview: its picture in Settings – two blocks of the list with their numbers
const PREVIEW = location.hash === '#preview';
if (PREVIEW) {
  document.body.classList.add('preview');
  const ROWS = [
    ['Item 1', [[3000, 2390, 52.6], [3200, 1043, 54.7], [3000, 802, 58.1], [2800, 663, 54.6], [3000, 329, 47.1]]],
    ['Boots', [[1100, 1834, 52.4], [1100, 449, 54.8], [1200, 127, 52.8], [1250, 68, 52.9]]],
  ];
  const HUES = [200, 280, 20, 160, 40];
  const paint = () => {
    const w = innerWidth, h = innerHeight;
    // the shop's proportions in icons: rows 2.91 apart, icons 1.41, the heading 0.49 over the icons
    const s = Math.min(h / 5.2, w / 7.2), out = [], deco = [];
    ROWS.forEach(([name, items], r) => {
      const top = s * 0.75 + r * s * 2.91;
      const hd = document.createElement('div');
      hd.className = 'h';
      hd.textContent = name;
      hd.style.left = s * 0.5 + 'px';
      hd.style.top = (top - s * 0.49) + 'px';
      hd.style.fontSize = (s * 0.3) + 'px';
      deco.push(hd);
      items.forEach(([price, n, wr], i) => {
        const x = s * 0.5 + i * s * 1.41;
        const ic = document.createElement('div');
        ic.className = 'i';
        Object.assign(ic.style, { left: x + 'px', top: top + 'px', width: s + 'px', height: s + 'px',
          background: `linear-gradient(140deg, hsl(${HUES[(i + r) % 5]} 45% 38%), hsl(${HUES[(i + r) % 5]} 35% 14%))` });
        deco.push(ic);
        const p = document.createElement('div');
        p.className = 'p';
        p.textContent = price;
        Object.assign(p.style, { left: (x + s / 2) + 'px', top: (top + s * 1.34) + 'px', fontSize: (s * 0.3) + 'px' });
        deco.push(p);
        out.push({ x: (x + s / 2) / w, y: top / h, s: s / h, n, wr });
      });
    });
    document.querySelectorAll('.h, .i, .p').forEach(e => e.remove());
    deco.forEach(e => document.body.insertBefore(e, box));
    show({ show: true, list: out });
  };
  window.preview = () => paint();
  addEventListener('resize', paint);
} else {
  window.__TAURI__.event.listen('shopnums', e => show(e.payload || {}));
}
