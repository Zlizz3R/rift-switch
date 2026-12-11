// The Tab overlay (overlay.rs): down the middle of League's scoreboard, the gold difference of each row
// (lane pair, or the two players in a row the player dragged) and,
// on a plate on the board's top edge, each team's gold with the difference between them – from the value
// of the items. Each difference is a gem pointing to the column with more gold, blue when that is
// your team and red when it is theirs – on whichever side you play (on the right a lead of yours
// showed red, user 2026-12-11); grey and "=" when even.
const box = document.getElementById('box');
// in game heights (overlay.rs board_spot): the strip starts 0.18 down and is 0.48 tall; the plate sits on
// the board's top edge (0.221), the rows' centres are 0.318 + 0.0696 each (measured on screenshots); a
// row's gem hangs under its items, on the line between the teams (the right player's spells and the
// left one's trinket count stay free)
const TOP = 0.18, TALL = 0.48, PLATE = 0.221, ROW0 = 0.318, ROW = 0.0696, BELOW = 0.028;
const at = u => ((u - TOP) / TALL * 100).toFixed(2) + '%';
// built as elements with .style set from here: the app's CSP drops style="" attributes in HTML (Tauri
// hashes the inline <style>, so 'unsafe-inline' no longer counts)
function el(cls, top) {
  const x = document.createElement('div');
  x.className = cls;
  if (top) x.style.top = top;
  return x;
}
// "850", "2550", "12.4k"
const num = n => { n = Math.abs(Math.round(n)); return n < 10000 ? String(n) : (n / 1000).toFixed(1) + 'k'; };
// a difference as a gem; left: how much more the left column has (below 0: the right one); mine: your
// team's column ('l' or 'r')
function gem(left, cls, top, mine) {
  const side = left > 0 ? 'l' : left < 0 ? 'r' : 'e';
  const tone = side === 'e' ? '' : side === mine ? ' me' : ' foe';
  const g = el(`gem ${cls} ${side}${tone}`, top);
  const t = document.createElement('span');
  t.textContent = side === 'e' ? '=' : num(left);
  g.append(document.createElement('i'), t);
  return g;
}
// each team's gold on the plate ("38.4k", a coin beside it), the difference in its middle
function plate(d) {
  const mine = d.right ? 'r' : 'l';
  if (d.blue == null || d.red == null) return [gem((d.right ? -1 : 1) * (d.total || 0), 'tot', at(PLATE), mine)];
  const k = n => (n / 1000).toFixed(1) + 'k';
  const p = el('plate', at(PLATE));
  const side = (c, n) => {
    const s = el('tg ' + c + (c === mine ? ' me' : ' foe'));
    const coin = el('coin');
    const v = document.createElement('b');
    v.textContent = k(n);
    if (c === 'l') s.append(coin, v); else s.append(v, coin);
    return s;
  };
  p.append(document.createElement('i'), side('l', d.blue), side('r', d.red));
  return [p, gem(d.blue - d.red, 'tot', at(PLATE), mine)];
}
function render(d) {
  // right: your team is the right column – the rows' differences are yours minus theirs
  const mine = d.right ? 'r' : 'l';
  const rows = (d.rows || []).slice(0, 5).map((r, i) => gem((d.right ? -1 : 1) * r.diff, 'row', at(ROW0 + i * ROW + BELOW), mine));
  box.replaceChildren(...rows, ...plate(d));
}
window.__TAURI__.event.listen('overlay', e => {
  const p = e.payload || {};
  if (p.show && p.d) render(p.d);
  box.classList.toggle('on', !!p.show);
});
