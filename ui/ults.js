// The seconds left on the teammates' ultimate dials (ults.rs): each { x, y, r, left } – the dial's
// middle and size in shares of the window (x of its width, y and r of its height), the seconds left when
// it was sent. The numbers count down here between two looks; none at 0. Positions go through .style –
// the window's CSP drops style="" attributes.
const box = document.getElementById('box');
let list = [], got = 0, tick = null, drawn = null;

// looked at 4 times a second, drawn only when a number or a place changed (no GPU: every redraw costs
// the CPU during the game)
function draw() {
  const gone = (performance.now() - got) / 1000;
  const h = box.clientHeight || innerHeight, w = box.clientWidth || innerWidth;
  const now = [];
  for (const d of list) {
    const s = Math.ceil(d.left - gone);
    if (s < 1) continue;
    // as big as the dial lets it be: three digits a little smaller
    now.push([s, (d.x * w).toFixed(1), (d.y * h).toFixed(1), (d.r * h * (s >= 100 ? 0.95 : 1.25)).toFixed(1)]);
  }
  const key = now.join('|');
  if (key === drawn) return now.length > 0;
  drawn = key;
  box.replaceChildren(...now.map(([s, x, y, size]) => {
    const el = document.createElement('div');
    el.className = 'n';
    el.textContent = s;
    el.style.left = x + 'px';
    el.style.top = y + 'px';
    el.style.fontSize = size + 'px';
    return el;
  }));
  return now.length > 0;
}

function show(p) {
  clearInterval(tick);
  list = p.show && Array.isArray(p.list) ? p.list : [];
  got = performance.now();
  const any = draw();
  box.classList.toggle('on', any);
  if (any) tick = setInterval(() => { if (!draw()) clearInterval(tick); }, 250);
}

// ults.html#preview: its picture in Settings – four portraits, their dials up, on cooldown and not learned;
// with the mouse over the card the wedges grow and the seconds run
const PREVIEW = location.hash === '#preview';
if (PREVIEW) {
  document.body.classList.add('preview');
  // [x, the whole cooldown, seconds left] – none: up; 0: not learned
  const DIALS = [[0.14, 120, 74], [0.38, 0], [0.62, 40, 13], [0.86, null]];
  const dials = DIALS.map(([x, whole]) => {
    const p = document.createElement('div');
    p.className = 'p';
    p.style.left = x * 100 + '%';
    const d = document.createElement('div');
    d.className = 'd' + (whole === null ? ' up' : '');
    p.appendChild(d);
    document.body.insertBefore(p, box);
    return d;
  });
  let at = 0, run = null;
  const paint = () => {
    const h = innerHeight, w = innerWidth;
    const out = [];
    DIALS.forEach(([x, whole, left], i) => {
      if (!whole) return;
      const now = ((left - at) % whole + whole) % whole || whole;
      const over = (1 - now / whole) * 360;
      dials[i].style.background = `conic-gradient(#0b3a55 0 ${over.toFixed(1)}deg, #020203 0)`;
      const r = dials[i].getBoundingClientRect();
      out.push({ x: (r.left + r.width / 2) / w, y: (r.top + r.height / 2) / h, r: r.height / 2 / h * 0.8, left: now });
    });
    show({ show: true, list: out });
  };
  window.preview = hot => {
    clearInterval(run);
    if (hot) run = setInterval(() => { at += 1; paint(); }, 1000);
    paint();
  };
  addEventListener('resize', paint);
} else {
  window.__TAURI__.event.listen('ults', e => show(e.payload || {}));
}
