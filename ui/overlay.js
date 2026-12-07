// The Tab overlay (overlay.rs): down the middle of League's scoreboard, the gold difference of each row
// (lane pair, your team is the left column) and of the teams in its header – from the value of the items.
// A small diamond on the line between the teams points to the side with more (blue left: yours, red
// right: theirs), the number sits right under it.
const box = document.getElementById('box');
// in game heights (overlay.rs board_spot): the strip starts 0.18 down and is 0.48 tall; the kill
// score is at 0.249, the rows' centres are 0.318 + 0.0696 each (measured on screenshots)
const TOP = 0.18, TALL = 0.48, KILLS = 0.249, ROW0 = 0.318, ROW = 0.0696;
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
function gd(diff, mid, tot) {
  const cls = (diff > 0 ? 'up' : diff < 0 ? 'down' : 'even') + (tot ? ' tot' : '');
  const arr = diff > 0 ? '◀' : diff < 0 ? '▶' : '•';
  // the teams' total: the diamond between the kill counts, the number on the header's lower line
  return [el('dm ' + cls, at(tot ? mid + 0.009 : mid - 0.008), `<b>${arr}</b>`),
    el('nb ' + cls, at(mid + (tot ? 0.033 : 0.021)), String(Math.abs(Math.round(diff))))];
}
function render(d) {
  const parts = (d.rows || []).slice(0, 5).flatMap((r, i) => gd(r.diff, ROW0 + i * ROW));
  box.replaceChildren(...parts, ...gd(d.total || 0, KILLS, true));
}
window.__TAURI__.event.listen('overlay', e => {
  const p = e.payload || {};
  if (p.show && p.d) render(p.d);
  box.classList.toggle('on', !!p.show);
});
