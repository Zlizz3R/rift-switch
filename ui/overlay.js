// The Tab overlay (overlay.rs): the gold difference of each lane pair and of the teams, from the
// value of the items. Blue with the arrow to the left: your side has more; red to the right: theirs.
const ICON = id => `https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/champion-icons/${id}.png`;
const box = document.getElementById('box');
function gd(diff) {
  const cls = diff > 0 ? 'up' : diff < 0 ? 'down' : 'even';
  const arr = diff > 0 ? '◀' : diff < 0 ? '▶' : '';
  return `<span class="gd ${cls}">${diff > 0 ? `<span class="arr">${arr}</span>` : ''}${Math.abs(diff).toLocaleString()}${diff < 0 ? `<span class="arr">${arr}</span>` : ''}</span>`;
}
const pic = id => (id ? `<img src="${ICON(id)}" alt="">` : '<i></i>');
function render(d) {
  box.innerHTML = `<div class="tot">${gd(d.total || 0)}</div>${(d.rows || []).map(r => `<div class="row">${pic(r.me)}${gd(r.diff)}${pic(r.foe)}</div>`).join('')}`;
}
window.__TAURI__.event.listen('overlay', e => {
  const p = e.payload || {};
  if (p.show && p.d) render(p.d);
  box.classList.toggle('on', !!p.show);
});
