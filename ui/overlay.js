// The Tab overlay (overlay.rs): down the middle of League's scoreboard, the gold difference of each row
// (lane pair, your team is the left column) and of the teams on its upper edge – from the value of the items.
// A small diamond on the line between the teams points to the side with more (blue left: yours, red
// right: theirs), the number sits right under it (the teams' total: beside it).
const box = document.getElementById('box');
// in game heights (overlay.rs board_spot): the strip starts 0.18 down and is 0.48 tall; the frame's
// upper edge is at 0.216, the rows' centres are 0.318 + 0.0696 each (measured on screenshots)
const TOP = 0.18, TALL = 0.48, EDGE = 0.216, ROW0 = 0.318, ROW = 0.0696;
const at = u => ((u - TOP) / TALL * 100).toFixed(2) + '%';
function gd(diff, mid, tot) {
  const cls = diff > 0 ? 'up' : diff < 0 ? 'down' : 'even';
  const arr = diff > 0 ? '◀' : diff < 0 ? '▶' : '•';
  // the teams' total: the number beside its diamond (under it is the kill score)
  return `<div class="dm ${cls}${tot ? ' tot' : ''}" style="top:${at(tot ? mid : mid - 0.008)}"><b>${arr}</b></div>` +
    `<div class="nb ${cls}${tot ? ' tot' : ''}" style="top:${at(tot ? mid : mid + 0.021)}">${Math.abs(diff)}</div>`;
}
function render(d) {
  box.innerHTML = (d.rows || []).slice(0, 5).map((r, i) => gd(r.diff, ROW0 + i * ROW)).join('') + gd(d.total || 0, EDGE, true);
}
window.__TAURI__.event.listen('overlay', e => {
  const p = e.payload || {};
  if (p.show && p.d) render(p.d);
  box.classList.toggle('on', !!p.show);
});
