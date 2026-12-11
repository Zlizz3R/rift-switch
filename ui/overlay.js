// The Tab overlay (overlay.rs): down the middle of League's scoreboard, the gold difference of each row
// (lane pair, or the two players in a row the player dragged) and, on the board's top edge, each
// team's gold with the difference between them – from the value of the items. Each difference points
// to the column with more gold, blue when that is your team and red when it is theirs – on whichever
// side you play (on the right a lead of yours showed red, user 2026-12-11); grey and "=" when even.
// How each part looks is picked in Settings › Overlays (overlay.rs LOOK_*, user 2026-12-11: every
// design so far, each part on its own): the teams' gold, their difference, a row's difference.
// overlay.html#preview is the picture beside those settings (sample numbers, no game).
const box = document.getElementById('box');
const PREVIEW = location.hash === '#preview';
// in game heights (overlay.rs board_spot): the strip starts 0.18 down and is 0.48 tall; the teams' gold
// sits on the board's top edge (0.221), the rows' centres are 0.318 + 0.0696 each (measured on
// screenshots); a row's difference hangs under its items, on the line between the teams (the right
// player's spells and the left one's trinket count stay free) – the classic diamond sat on the row
// with its number under it, as before
const TOP = 0.18, TALL = 0.48, PLATE = 0.221, ROW0 = 0.318, ROW = 0.0696, BELOW = 0.028;
const at = u => ((u - TOP) / TALL * 100).toFixed(2) + '%';
let look = { team: 'plate', diff: 'strokes', row: 'diamond' }, last = null;
// built as elements with .style set from here: the app's CSP drops style="" attributes in HTML (Tauri
// hashes the inline <style>, so 'unsafe-inline' no longer counts)
function el(cls, top, text) {
  const x = document.createElement('div');
  x.className = cls;
  if (top) x.style.top = top;
  if (text != null) x.textContent = text;
  return x;
}
// "850", "2550", "12.4k"
const num = n => { n = Math.abs(Math.round(n)); return n < 10000 ? String(n) : (n / 1000).toFixed(1) + 'k'; };
// left: how much more the left column has (below 0: the right one); mine: your team's column ('l' or
// 'r') → the side with more ('l', 'r', 'e' even) and its tone ('me', 'foe', 'e')
const sideOf = left => left > 0 ? 'l' : left < 0 ? 'r' : 'e';
const toneOf = (side, mine) => side === 'e' ? 'e' : side === mine ? 'me' : 'foe';
// a small drawn triangle pointing to the side with more, and the number on its far side
function arrowed(left, cls) {
  const side = sideOf(left);
  const x = el(cls);
  const n = el('n', null, side === 'e' ? '=' : num(left));
  if (side === 'e') x.append(n);
  else {
    const t = el('tri ' + side);
    if (side === 'l') x.append(t, n); else x.append(n, t);
  }
  return x;
}

// ---- the differences: each look draws one, centred on the line between the teams at height y
// the gem (augment tiers' style, augcards.html): a dark shape, a bright rim, a polished face
function gem(left, y, mine, big) {
  const side = sideOf(left);
  const g = el(`gem ${big ? 'tot' : 'row'} ${side} ${toneOf(side, mine)}`, at(y));
  g.append(document.createElement('i'), el('t', null, side === 'e' ? '=' : num(left)));
  return [g];
}
// the classic diamond (before 2026-12-11): a gold-rimmed diamond with an arrow in its half towards
// the side with more, the number under it
function diamond(left, y, mine, big) {
  const side = sideOf(left), tone = toneOf(side, mine);
  const shape = side === 'e' ? '<circle cx="5" cy="5" r="1.6"/>' : side === 'l' ? '<path d="M1 5 4.6 1.9 4.6 8.1Z"/>' : '<path d="M9 5 5.4 1.9 5.4 8.1Z"/>';
  const d = el(`dm ${tone}${big ? ' tot' : ''}`, at(big ? y - 0.022 : y - 0.008));
  const b = document.createElement('b');
  b.innerHTML = `<svg viewBox="0 0 10 10">${shape}</svg>`;
  d.append(b);
  return [d, el(`nb ${tone}${big ? ' tot' : ''}`, at(big ? y : y + 0.021), side === 'e' ? '=' : num(left))];
}
// the number alone, with its arrow
const plain = (left, y, mine) => { const x = arrowed(left, 'pl ' + toneOf(sideOf(left), mine)); x.style.top = at(y); return [x]; };
// a dark pill with a gold hairline
const pill = (left, y, mine) => { const x = arrowed(left, 'pill ' + toneOf(sideOf(left), mine)); x.style.top = at(y); return [x]; };
// a row's bar from the line towards the side with more, as long as the lead (2000 gold: the longest),
// the number at its end
function rowBar(left, y, mine) {
  const side = sideOf(left), tone = toneOf(side, mine);
  const x = el(`rb ${side} ${tone}`, at(y));
  if (side === 'e') { x.append(el('n', null, '=')); return [x]; }
  const len = Math.max(2, Math.min(1, Math.abs(left) / 2000) * 13);
  const bar = el('bar');
  bar.style.width = len + 'vh';
  const n = el('n', null, num(left));
  n.style[side === 'l' ? 'right' : 'left'] = len + 0.6 + 'vh';
  x.append(bar, n);
  return [x];
}
// the teams: the number between two gold strokes, with its arrow
function strokes(left, y, mine) {
  const x = el('st ' + toneOf(sideOf(left), mine), at(y));
  x.append(el('s'), arrowed(left, 'a'), el('s'));
  return [x];
}
// the teams: a tug of war – your team's share of the bar in blue (a 4000 gold lead: 90 %)
function war(left, y, mine) {
  const x = el('war', at(y));
  const share = 50 + Math.max(-40, Math.min(40, left / 100));
  const bar = el('w');
  const l = el(mine === 'l' ? 'me' : 'foe'), r = el(mine === 'l' ? 'foe' : 'me');
  l.style.width = share + '%';
  bar.append(l, r);
  x.append(el('n', null, sideOf(left) === 'e' ? '=' : num(left)), bar);
  return [x];
}
// the teams: a round gold medal, dark face
function medal(left, y, mine) {
  const x = el('medal ' + toneOf(sideOf(left), mine), at(y));
  const face = el('f');
  face.append(arrowed(left, 'a'));
  x.append(face);
  return [x];
}
// the teams: a dark banner with a gold rim, its point towards the side with more
function banner(left, y, mine) {
  const side = sideOf(left);
  const x = el(`ban ${side} ${toneOf(side, mine)}`, at(y));
  const face = el('f');
  face.append(el('n', null, side === 'e' ? '=' : num(left)));
  x.append(face);
  return [x];
}
const DIFF = { strokes, bar: war, medal, banner, gem: (l, y, m) => gem(l, y, m, true), diamond: (l, y, m) => diamond(l, y, m, true) };
const ROWS = { diamond: (l, y, m) => diamond(l, y, m, false), gem: (l, y, m) => gem(l, y, m, false), bar: rowBar, plain, pill };

// each team's gold ("38.4k", a coin beside it) on a bar on the board's top edge – gold-rimmed, dark, or
// none
function teams(d, mine) {
  if (d.blue == null || d.red == null) return [];
  const k = n => (n / 1000).toFixed(1) + 'k';
  const side = (c, n) => {
    const s = el('tg ' + c + (c === mine ? ' me' : ' foe'));
    const coin = el('coin');
    const v = document.createElement('b');
    v.textContent = k(n);
    if (c === 'l') s.append(coin, v); else s.append(v, coin);
    return s;
  };
  const p = el('plate ' + look.team, at(PLATE));
  if (look.team !== 'plain') p.append(document.createElement('i'));
  p.append(side('l', d.blue), side('r', d.red));
  return [p];
}

function render(d) {
  last = d;
  // right: your team is the right column – the differences are yours minus theirs, turned to left minus right
  const mine = d.right ? 'r' : 'l', turn = d.right ? -1 : 1;
  const row = ROWS[look.row] || ROWS.diamond, diff = DIFF[look.diff] || DIFF.strokes;
  const rows = (d.rows || []).slice(0, 5).flatMap((r, i) => {
    const mid = ROW0 + i * ROW;
    return row(turn * r.diff, look.row === 'diamond' ? mid : mid + BELOW, mine);
  });
  const total = d.blue != null && d.red != null ? d.blue - d.red : turn * (d.total || 0);
  box.replaceChildren(...rows, ...teams(d, mine), ...diff(total, PLATE, mine));
}
const setLook = l => { if (l) look = { ...look, ...l }; };

if (PREVIEW) {
  // Settings › Overlays: a board's top and its first rows, with sample numbers (overlay.html#preview)
  document.body.classList.add('preview');
  box.classList.add('on');
  window.preview = l => { setLook(l); render({ blue: 57425, red: 57200, right: false, rows: [-1625, 1000, 300, 900, -350].map(diff => ({ diff })) }); };
  window.preview();
} else {
  window.__TAURI__.event.listen('overlay', e => {
    const p = e.payload || {};
    setLook(p.look);
    if (p.show && p.d) render(p.d);
    box.classList.toggle('on', !!p.show);
  });
  // another look picked in the settings: drawn again at once
  window.__TAURI__.event.listen('overlay-look', e => { setLook(e.payload); if (last) render(last); });
}
