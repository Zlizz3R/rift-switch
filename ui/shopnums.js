// The numbers on the shop's item set (shopnums.rs). The window lies over the list's visible part; the
// page holds the numbers of the whole set, one block under the other, and only moves them when the list
// is scrolled ("shopscroll" { y, ms }: how far, in shares of the window's height; ms > 0: glide there as
// League's list does after a notch of the wheel – what is left shrinks to 1/e every ms –, else jump) –
// like a page of its own, clipped by the window as the game clips its list.
// "shopnums" { show, list, y, lx, lang }: each item { x, y, s, row, n, wr } – the icon's middle, its
// top with the list at the top and its size in shares of the window (x of its width, y and s of its
// height), its block, games and win rate; lx: where the legend stands (share of the width). The games
// stand over the icon, the win rate under its price; the legend says which is which beside the list's
// first row, as a part of it (it scrolls away with it). Positions go through .style – the window's CSP drops style="" attributes.
const box = document.getElementById('box');
const list = document.getElementById('list');
const legend = document.getElementById('legend');

const games = n => n < 1000 ? String(n) : n < 10000 ? (n / 1000).toFixed(1) + 'k' : Math.round(n / 1000) + 'k';
const T = (lang, key) => (window.I18N ? I18N.t(lang || 'en', key) : key);

let cur = { list: [], y: 0, lx: 0, lang: 'en' };
// each block's icon top and size (px, list at the top)
let rows = [];

function draw() {
  const h = box.clientHeight || innerHeight, w = box.clientWidth || innerWidth;
  const els = [];
  rows = [];
  for (const d of cur.list) {
    const s = d.s * h, x = d.x * w, top = d.y * h;
    if (!rows[d.row]) rows[d.row] = { top, s };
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
  legend.children[0].textContent = T(cur.lang, 'sn.games');
  legend.children[1].textContent = T(cur.lang, 'sn.wr');
  const first = rows.find(Boolean);
  legend.classList.toggle('on', !!first);
  if (first) {
    legend.style.left = (cur.lx * w).toFixed(1) + 'px';
    legend.style.top = (first.top - first.s * 0.18).toFixed(1) + 'px';
    legend.style.height = (first.s * 1.88).toFixed(1) + 'px';
    legend.style.fontSize = (first.s * 0.26).toFixed(1) + 'px';
    els.push(legend);
  }
  list.replaceChildren(...els);
  scroll();
  return els.length > 0;
}

// the list moved: one transform (the legend is a part of it)
function scroll() {
  const h = box.clientHeight || innerHeight;
  list.style.transform = `translateY(${(-cur.y * h).toFixed(1)}px)`;
}

// a glide to where the list goes: from where the page is now, as League's list moves – from the
// moment the wheel turned (t, ms since 1970: the message comes a little later)
// LEAD: the page reaches the screen a frame after the game's list (measured on a recording at 60
// frames a second, 16.12.2026: about 10 px behind as a glide starts) – so it glides that much ahead
const LEAD = 16;
let glide = null, frame = 0;
function glideTo(y, ms, t) {
  if (!(ms > 0)) { glide = null; cur.y = y; scroll(); return; }
  const late = t > 0 ? Math.min(150, Math.max(0, Date.now() - t)) + LEAD : 0;
  const now = performance.now();
  // where the page would be by now had it started then (from where it stands now)
  const from = glide ? glide.to - (glide.to - glide.from) * Math.exp(-(now - glide.at) / glide.ms) : cur.y;
  glide = { from, to: y, at: now - late, ms };
  if (!frame) frame = requestAnimationFrame(step);
}
function step(now) {
  frame = 0;
  if (!glide) return;
  const h = box.clientHeight || innerHeight;
  cur.y = glide.to - (glide.to - glide.from) * Math.exp(-(now - glide.at) / glide.ms);
  if (Math.abs(glide.to - cur.y) * h < 0.3) { cur.y = glide.to; glide = null; }
  scroll();
  if (glide) frame = requestAnimationFrame(step);
}

// the item's own window over the list ("shoptip" { r: [x0, y0, x1, y1] } in shares of the window, or
// null): no numbers there, so it can be read – a hole cut in the page
function hole(r) {
  if (!Array.isArray(r) || r.length !== 4) { box.style.clipPath = ''; return; }
  const [x0, y0, x1, y1] = r.map(v => (Math.min(1, Math.max(0, +v || 0)) * 100).toFixed(2) + '%');
  box.style.clipPath = `polygon(evenodd, 0 0, 100% 0, 100% 100%, 0 100%, 0 0, ${x0} ${y0}, ${x0} ${y1}, ${x1} ${y1}, ${x1} ${y0}, ${x0} ${y0})`;
}

function show(p) {
  glide = null;
  hole(null);
  if (p.show && Array.isArray(p.list)) cur = { list: p.list, y: +p.y || 0, lx: +p.lx || 0, lang: p.lang || 'en' };
  else cur = { ...cur, list: [] };
  const any = draw();
  box.classList.toggle('on', any);
}

// a language file loaded later: the legend in it
document.addEventListener('rs-lang', () => { if (cur.list.length) draw(); });
addEventListener('resize', () => { if (cur.list.length) draw(); });

// shopnums.html#preview: its picture in Settings – two blocks of the list with their numbers
const PREVIEW = location.hash === '#preview';
if (PREVIEW) {
  document.body.classList.add('preview');
  const ROWS = [
    ['Item 1', [[3000, 2390, 52.6], [3200, 1043, 54.7], [3000, 802, 58.1], [2800, 663, 54.6], [3000, 329, 47.1]]],
    ['Boots', [[1100, 1834, 52.4], [1100, 449, 54.8], [1200, 127, 52.8], [1250, 68, 52.9]]],
  ];
  const HUES = [200, 280, 20, 160, 40];
  let lang = 'en';
  const paint = () => {
    const w = innerWidth, h = innerHeight;
    // the shop's proportions in icons: rows 2.91 apart, icons 1.41, the heading 0.49 over the icons
    const s = Math.min(h / 5.2, w / 8.6), out = [], deco = [];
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
        out.push({ x: (x + s / 2) / w, y: top / h, s: s / h, row: r, n, wr });
      });
    });
    document.querySelectorAll('.h, .i, .p').forEach(e => e.remove());
    deco.forEach(e => document.body.insertBefore(e, box));
    show({ show: true, list: out, y: 0, lx: (s * 0.5 + 5 * s * 1.41 + s * 0.1) / w, lang });
  };
  window.preview = l => { lang = l || 'en'; paint(); };
  addEventListener('resize', paint);
} else {
  window.__TAURI__.event.listen('shopnums', e => show(e.payload || {}));
  window.__TAURI__.event.listen('shoptip', e => hole((e.payload || {}).r));
  window.__TAURI__.event.listen('shopscroll', e => { const p = e.payload || {}; glideTo(+p.y || 0, +p.ms || 0, +p.t || 0); });
}
