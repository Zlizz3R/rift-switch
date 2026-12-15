// A friend request in League with one click (user 2026-12-12: "add people in game at once"): a button at
// other players – the Live cards, the lobby, the game tables, the player page (riot.rs friend_add).
// Not at your own accounts, friends and players whose name League hides; only while League is open. It
// stands right beside the name (user 2026-12-12). A click on a name in the Overview copies it whole.
const FRIENDS = { friends: new Set(), asked: new Set(), at: 0, busy: new Set() };
const FR_ICON = '<svg viewBox="0 0 24 24"><circle cx="9.5" cy="8" r="3.6"/><path d="M3 19.5c.5-3.8 3-5.8 6.5-5.8 1.6 0 3 .4 4 1.2M18 13.5v6.4M14.8 16.7h6.4"/></svg>';
const FR_SENT = '<svg viewBox="0 0 24 24"><circle cx="9.5" cy="8" r="3.6"/><path d="M3 19.5c.5-3.8 3-5.8 6.5-5.8 1.2 0 2.2.2 3 .6M14.5 17.2l2.5 2.5 4.5-5"/></svg>';

// League's friends and the requests already sent; asked again after a minute
async function loadFriends() {
  if (Date.now() - FRIENDS.at < 60000) return;
  FRIENDS.at = Date.now();
  const r = await api.friends();
  if (!r || !Array.isArray(r.friends)) return;
  FRIENDS.friends = new Set(r.friends);
  FRIENDS.asked = new Set(r.asked);
  frRefresh();
}
// the button: a small picture in a row, `wide` with its words (the player page)
function friendBtn(p, wide = false) {
  if (!p || !p.puuid || !p.gameName || !(S.live && S.live.clientUp) || (S.accounts || []).some(a => a.puuid === p.puuid)) return '';
  loadFriends();
  return `<button class="fr-add${wide ? ' chip' : ''}" data-fr="${esc(p.puuid)}"${frLook(p.puuid, wide)}</button>`;
}
// the rest of its tag and what is in it: hidden at a friend, a tick once asked
function frLook(id, wide) {
  const asked = FRIENDS.asked.has(id), txt = esc(t(asked ? 'fr.sent' : 'fr.add'));
  return `${FRIENDS.friends.has(id) ? ' hidden' : ''}${asked || FRIENDS.busy.has(id) ? ' disabled' : ''} title="${txt}">${asked ? FR_SENT : FR_ICON}${wide ? txt : ''}`;
}
// the buttons on the page, without drawing the page again
function frRefresh() {
  document.querySelectorAll('[data-fr]').forEach(b => {
    const box = document.createElement('div');
    box.innerHTML = `<button class="${b.className}" data-fr="${esc(b.dataset.fr)}"${frLook(b.dataset.fr, b.classList.contains('chip'))}</button>`;
    b.replaceWith(box.firstChild);
  });
}
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-fr]');
  if (!b) return;
  e.stopPropagation();
  e.preventDefault();
  const id = b.dataset.fr;
  if (FRIENDS.busy.has(id)) return;
  FRIENDS.busy.add(id);
  frRefresh();
  const r = (await api.friendAdd(id)) || {};
  FRIENDS.busy.delete(id);
  if (r.ok) FRIENDS[r.now === 'friends' ? 'friends' : 'asked'].add(id);
  frRefresh();
  toast(t(r.ok ? (r.now === 'friends' ? 'fr.friends' : 'fr.sent') : r.why === 'noClient' ? 'fr.noClient' : 'fr.failed'), !r.ok);
}, true);

// ---- a name in the Overview (match history, a game's table, the player page): a click copies
// "Name#TAG" (user 2026-12-12); the champion's picture and the ranks beside it open the player page.
// An own account's name hidden in streamer mode isn't given away.
function copyId(puuid, name, tag) {
  if (!name || (hides('name') && (S.accounts || []).some(a => a.puuid === puuid))) return '';
  return ` data-cp="${esc(name + (tag ? '#' + tag : ''))}"`;
}
// Windows copies it (the background part): the WebView's own clipboard calls failed in the app without a
// word (user 2026-12-15) – they stay only as the way back
async function copyText(text) {
  try { if (await api.copyText(text) === true) return true; } catch { /* the WebView's ways */ }
  try { await navigator.clipboard.writeText(text); return true; } catch { /* the old way */ }
  const x = document.createElement('textarea');
  x.value = text;
  x.style.position = 'fixed';
  x.style.opacity = '0';
  document.body.appendChild(x);
  x.select();
  let ok = false;
  try { ok = document.execCommand('copy'); } catch { /* not allowed */ }
  x.remove();
  return ok;
}
document.addEventListener('click', async e => {
  const n = e.target.closest('[data-cp]');
  if (!n || e.target.closest('[data-fr]')) return;
  e.stopPropagation();
  const ok = await copyText(n.dataset.cp);
  toast(ok ? t('pl.copied', { id: n.dataset.cp }) : t('pl.copyFailed'), !ok);
}, true);
// the match history's names get their button once the mouse is on them (ten names in each of up to
// 2000 rows); it comes on the name's free side, so the name stays where it is
document.addEventListener('mouseover', e => {
  const n = e.target.closest && e.target.closest('.mh-c.nm[data-player]');
  if (!n || n.querySelector('[data-fr]')) return;
  n.insertAdjacentHTML(n.classList.contains('l') ? 'afterbegin' : 'beforeend', friendBtn(JSON.parse(n.dataset.player)));
});
