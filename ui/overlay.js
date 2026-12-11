// The Tab overlay (overlay.rs): down the middle of League's scoreboard, the gold difference of each row
// (lane pair, or the two players in a row the player dragged; blue is the left column, red the right) and of
// the teams in its header, with each team's gold beside it – from the value of the items.
// A small diamond on the line between the teams points to the side with more (blue left: yours, red
// right: theirs), the number sits right under it.
const box = document.getElementById('box');
// in game heights (overlay.rs board_spot): the strip starts 0.18 down and is 0.48 tall; the teams'
// total goes just above the kill score (0.249), the rows' centres are 0.318 + 0.0696 each (measured on screenshots)
const TOP = 0.18, TALL = 0.48, TOTAL = 0.200, ROW0 = 0.318, ROW = 0.0696;
const at = u => ((u - TOP) / TALL * 100).toFixed(2) + '%';
// built as elements with .style set from here: the app's CSP drops style="" attributes in HTML (Tauri
// hashes the inline <style>, so 'unsafe-inline' no longer counts)
function el(cls, top, html) {
  const x = document.createElement('div');
  x.className = cls;
  x.style.top = top;
  x.innerHTML = html;
  return x;
}
// right: your team is the right column (red side) – the diamond points to the column with more gold
function gd(diff, mid, tot, right) {
  const cls = (diff > 0 ? 'up' : diff < 0 ? 'down' : 'even') + (tot ? ' tot' : '');
  // drawn, not a text arrow: in the half of the diamond on the side with more gold, pointing there
  const leftMore = right ? diff < 0 : diff > 0;
  const shape = diff === 0 ? '<circle cx="5" cy="5" r="1.6"/>' : leftMore ? '<path d="M1 5 4.6 1.9 4.6 8.1Z"/>' : '<path d="M9 5 5.4 1.9 5.4 8.1Z"/>';
  const arr = `<svg viewBox="0 0 10 10">${shape}</svg>`;
  // the teams' total: diamond and number above the kill score
  return [el('dm ' + cls, at(tot ? mid : mid - 0.008), `<b>${arr}</b>`),
    el('nb ' + cls, at(mid + (tot ? 0.025 : 0.021)), String(Math.abs(Math.round(diff))))];
}
// each team's gold on the difference's line: blue left, red right ("38.4k")
function teams(d) {
  if (d.blue == null || d.red == null) return [];
  const k = n => (n / 1000).toFixed(1) + 'k';
  return [['blue', '14%', d.blue], ['red', '86%', d.red]].map(([c, x, n]) => {
    const e = el('nb tg ' + c, at(TOTAL + 0.025), k(n));
    e.style.left = x;
    return e;
  });
}
function render(d) {
  const parts = (d.rows || []).slice(0, 5).flatMap((r, i) => gd(r.diff, ROW0 + i * ROW, false, d.right));
  box.replaceChildren(...parts, ...gd(d.total || 0, TOTAL, true, d.right), ...teams(d));
}
window.__TAURI__.event.listen('overlay', e => {
  const p = e.payload || {};
  if (p.show && p.d) render(p.d);
  box.classList.toggle('on', !!p.show);
});
