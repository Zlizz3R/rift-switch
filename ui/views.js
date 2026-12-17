// Views on top of renderer.js: appearance, the auto-accept switch, the right detail panel,
// and the Live / Tools pages. Uses the globals of renderer.js (S, t, $, esc, api, …).

// ---------- appearance: system / light / dark (dark by default) ----------
const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
function applyTheme() {
  const pref = (S.settings && S.settings.theme) || 'dark';
  const theme = pref === 'system' ? (darkQuery.matches ? 'dark' : 'light') : pref;
  document.documentElement.dataset.theme = theme;
  $('themeSelect').value = pref;
}
darkQuery.addEventListener('change', applyTheme);
$('themeSelect').onchange = () => {
  S.settings = { ...S.settings, theme: $('themeSelect').value };
  applyTheme();
  api.setSetting('theme', $('themeSelect').value);
};

// ---------- auto-accept in the title bar ----------
$('aaToggle').onchange = () => {
  S.settings = { ...S.settings, autoAccept: $('aaToggle').checked };
  api.setSetting('autoAccept', $('aaToggle').checked);
};

// ---------- pages: Accounts / Overview / Collection / Live / Tools / Settings ----------
let view = 'accounts';
// back / forward like a browser: every page shown (a player page with its player) is a step
const navh = { list: [{ v: 'accounts' }], at: 0 };
const navSame = (a, b) => a && b && a.v === b.v && (a.v !== 'player' || (a.p && b.p && a.p.puuid === b.p.puuid));
function navButtons() {
  $('navBack').disabled = navh.at <= 0;
  $('navFwd').disabled = navh.at >= navh.list.length - 1;
}
function navGo(d) {
  const i = navh.at + d;
  if (i < 0 || i >= navh.list.length) return;
  navh.at = i;
  const e = navh.list[i];
  if (e.v === 'player') openPlayer(e.p, true); else showView(e.v, { back: true });
  navButtons();
}
$('navBack').onclick = () => navGo(-1);
$('navFwd').onclick = () => navGo(1);
// the mouse's side buttons and Alt+← / Alt+→
window.addEventListener('mouseup', e => { if (e.button === 3 || e.button === 4) { e.preventDefault(); navGo(e.button === 3 ? -1 : 1); } });
document.addEventListener('keydown', e => {
  if (!e.altKey || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
  e.preventDefault();
  navGo(e.key === 'ArrowLeft' ? -1 : 1);
});
// o: { back: shown by the arrows (no new step), p: the player of the player page, tab: an
// Overview tab to open }. The match history is a tab of the Overview: 'matches' opens it there.
function showView(v, o = {}) {
  if (v === 'matches') { v = 'dash'; o = { ...o, tab: 'matches' }; }
  if (!o.back) {
    const step = v === 'player' ? { v, p: o.p } : { v };
    if (!navSame(navh.list[navh.at], step)) {
      navh.list = navh.list.slice(0, navh.at + 1).concat(step).slice(-50);
      navh.at = navh.list.length - 1;
    }
    navButtons();
  }
  view = v;
  if (v === 'tools') { fillClientLang(); if (typeof loadAcctCards === 'function') loadAcctCards(); }
  if (v === 'stream' && typeof loadSt === 'function') loadSt();
  openDrawer(false); openSettings(v === 'settings');
  $('viewPlayer').hidden = v !== 'player';
  $('viewAccounts').hidden = v !== 'accounts';
  $('viewLive').hidden = v !== 'live';
  $('viewDash').hidden = v !== 'dash';
  $('viewColl').hidden = v !== 'coll';
  $('viewTools').hidden = v !== 'tools';
  $('viewStream').hidden = v !== 'stream';
  $('detail').hidden = v !== 'accounts';
  $('navAccounts').classList.toggle('active', v === 'accounts');
  $('navLive').classList.toggle('active', v === 'live');
  // the player page is the Overview of another player
  $('navDash').classList.toggle('active', v === 'dash' || v === 'player');
  // the player search sits in the head of the Overview and of the player page
  const slot = $(v === 'player' ? 'plSearchSlot' : 'ovSearchSlot');
  if (slot && $('plSearchBox') && $('plSearchBox').parentNode !== slot) slot.appendChild($('plSearchBox'));
  $('navColl').classList.toggle('active', v === 'coll');
  $('navTools').classList.toggle('active', v === 'tools');
  $('navStream').classList.toggle('active', v === 'stream');
  if (typeof pageArt === 'function') pageArt(v);
  if (v === 'live') pollLive(true);
  if (v === 'dash') { loadDash(); if (typeof showDashTab === 'function') showDashTab(o.tab || dashTab()); }
  if (v === 'coll') { renderColl(); loadColl(); }
}
$('navAccounts').onclick = () => showView('accounts');
// tiles / small tiles / list
document.querySelector('.layout-seg').addEventListener('click', e => {
  const b = e.target.closest('[data-layout]');
  if (!b) return;
  S.settings = { ...S.settings, layout: b.dataset.layout };
  render();
  api.setSetting('layout', b.dataset.layout);
});
$('navLive').onclick = () => showView('live');
$('navDash').onclick = () => showView('dash');
$('navColl').onclick = () => showView('coll');
$('navTools').onclick = () => showView('tools');
$('navStream').onclick = () => showView('stream');
$('navSettings').onclick = () => showView('settings');
// Settings → In game: the game settings and item sets of the Tools page
document.querySelectorAll('[data-ingame]').forEach(btn => btn.onclick = () => {
  showView('tools');
  $(btn.dataset.ingame).scrollIntoView({ block: 'start', behavior: 'smooth' });
});

// ---------- several accounts at once ----------
let picked = new Set(), lastPick = null;
// Ctrl+click: add/remove one tile; Shift+click: every tile between the last picked one and this one
function pickTile(id, range) {
  if (!picked.size && selectedId && selectedId !== id) picked.add(selectedId);   // the open one counts
  const order = [...document.querySelectorAll('#board .tile[data-id]')].map(x => x.dataset.id);
  if (range && (lastPick || selectedId) && order.includes(lastPick || selectedId)) {
    const [i, j] = [order.indexOf(lastPick || selectedId), order.indexOf(id)].sort((x, y) => x - y);
    order.slice(i, j + 1).forEach(x => picked.add(x));
  } else if (picked.has(id)) picked.delete(id);
  else picked.add(id);
  lastPick = id;
  if (picked.size === 1) { selectedId = [...picked][0]; picked.clear(); }
  render();
}
function pickedAccounts() { return S.accounts.filter(a => picked.has(a.puuid)); }
function clearPicks() { if (picked.size) { picked.clear(); lastPick = null; render(); } }
document.addEventListener('keydown', e => { if (e.key === 'Escape' && picked.size && !document.querySelector('.overlay:not([hidden])')) clearPicks(); });
// a short text (note) – resolves to the text, or null when cancelled
function askText(title, placeholder, max) {
  return new Promise(res => {
    $('textTitle').textContent = title;
    $('textIn').value = '';
    $('textIn').placeholder = placeholder || '';
    $('textIn').maxLength = max || 64;
    $('textBox').hidden = false;
    $('textIn').focus();
    const done = v => { $('textBox').hidden = true; $('textForm').onsubmit = $('textCancel').onclick = null; res(v); };
    $('textForm').onsubmit = e => { e.preventDefault(); done($('textIn').value.trim()); };
    $('textCancel').onclick = () => done(null);
  });
}

// drawing a box over the board (mouse held on an empty spot) picks every tile it covers by more
// than half; Ctrl/Shift keep the tiles picked before
let box = null;
$('board').addEventListener('mousedown', e => {
  if (e.button !== 0 || e.target.closest('.tile, button, input, select, a, [data-cat-name], [data-cat-toggle], [data-cat-more]')) return;
  e.preventDefault();
  const el = document.createElement('div');
  el.className = 'select-box';
  document.body.appendChild(el);
  box = { x: e.clientX, y: e.clientY, el, keep: e.ctrlKey || e.metaKey || e.shiftKey, hits: [] };
});
document.addEventListener('mousemove', e => {
  if (!box) return;
  const r = { l: Math.min(box.x, e.clientX), t: Math.min(box.y, e.clientY), r: Math.max(box.x, e.clientX), b: Math.max(box.y, e.clientY) };
  Object.assign(box.el.style, { left: r.l + 'px', top: r.t + 'px', width: r.r - r.l + 'px', height: r.b - r.t + 'px' });
  box.hits = [];
  for (const tl of document.querySelectorAll('#board .tile[data-id]')) {
    const q = tl.getBoundingClientRect();
    const w = Math.max(0, Math.min(r.r, q.right) - Math.max(r.l, q.left)), h = Math.max(0, Math.min(r.b, q.bottom) - Math.max(r.t, q.top));
    const hit = q.width > 0 && q.height > 0 && w > 0 && h > 0;
    tl.classList.toggle('box-hit', hit);
    if (hit) box.hits.push(tl.dataset.id);
  }
});
document.addEventListener('mouseup', () => {
  if (!box) return;
  const { el, hits, keep } = box;
  box = null;
  el.remove();
  document.querySelectorAll('.box-hit').forEach(x => x.classList.remove('box-hit'));
  if (!hits.length) return;
  if (!keep) picked.clear();
  hits.forEach(id => picked.add(id));
  lastPick = hits[hits.length - 1];
  if (picked.size === 1) { selectedId = [...picked][0]; picked.clear(); }
  render();
});

// all picked tiles into one category (one save)
// several accounts on one site: op.gg's multi-search (5 Riot IDs of one server), else a tab each
function openMany(list, site) {
  const named = list.filter(x => !x.placeholder && x.gameName && x.tagLine);
  if (!named.length) return;
  if (site === 'multi') {
    if (named.length > 5) toast(t('multi.first5'));
    return api.openMulti(named[0].region || 'euw', named.slice(0, 5).map(x => x.gameName + '#' + x.tagLine));
  }
  named.forEach(x => openSite(x, site));
}
function moveMany(ids, cat) {
  const set = new Set(ids);
  const list = S.accounts.map(a => ({ puuid: a.puuid, category: set.has(a.puuid) ? cat : catOf(a) }));
  arrange(list);
}
function renderMulti() {
  const list = pickedAccounts();
  document.querySelectorAll('.tile.selected, .tile.picked').forEach(el => el.classList.remove('selected', 'picked'));
  list.forEach(a => document.querySelector(`.tile[data-id="${CSS.escape(a.puuid)}"]`)?.classList.add('picked'));
  const ic = p => `<svg viewBox="0 0 24 24">${p}</svg>`;
  $('detail').innerHTML = `
    <div class="m-head"><h2>${t('multi.title', { n: list.length })}</h2><span class="info" title="${esc(t('multi.hint'))}">?</span></div>
    <div class="m-list">${list.map(a => `<div class="m-acc"><span class="m-av">${a.iconId != null && !hides('icon') ? `<img src="${iconUrl(a.iconId)}" alt="">` : ''}</span><span>${esc(dispName(a))}</span></div>`).join('')}</div>
    <div class="d-actions m-actions">
      <button data-m="note">${ic('<path d="M4 20h4L19 9l-4-4L4 16z"/>')}<span>${t('d.edit')}</span></button>
      <button data-m="move">${ic('<path d="M3 7h7l2 2h9v10H3z"/><path d="M12 13h5M15 11l2 2-2 2"/>')}<span>${t('d.move')}</span></button>
      <button data-m="open">${ic('<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>')}<span>${t('menu.openWith')}</span></button>
      <button data-m="remove" class="danger">${ic('<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>')}<span>${t('menu.remove')}</span></button>
    </div>
    <button class="btn wide m-clear" data-m="clear">${t('multi.clear')}</button>`;
}

// ---------- right detail panel ----------
let selectedId = null;
let detailData = { id: null, hist: [], est: {} };
function selectAccount(id) {
  selectedId = id;
  render();
}
function selected() {
  return S.accounts.find(a => a.puuid === selectedId) || S.accounts.find(a => a.puuid === S.active) || S.accounts[0];
}
// Riot's own decay counter (signed-in account only); fallback: our inactivity guess
function decayText(a) {
  const dc = decayInfo(a);
  if (dc) return (dc.days <= 0 ? t('tile.decayNow') : t(dc.est ? 'tile.decayEst' : 'tile.decayIn', { d: dc.days })) + ' (' + dc.q + ')';
  const idle = decayWarning(a);
  return idle ? t('d.inactive', { d: idle }) : '';
}
async function loadDetailChart(a) {
  const key = a && a.puuid + '|' + (a.historyLen || 0) + '|' + ((a.rankedGames || []).length);
  if (!a || a.placeholder || detailData.key === key) return;
  detailData = { id: a.puuid, key, hist: detailData.id === a.puuid ? detailData.hist : [], est: detailData.id === a.puuid ? detailData.est : {} };
  const [hist, games] = await Promise.all([api.getHistory(a.puuid), api.rankedGames(a.puuid)]);
  if (detailData.id !== a.puuid) return;
  detailData = { id: a.puuid, key, hist, est: lpEstimate(a, games, hist) };
  renderDetail();
}
// what the profile window showed about the account, now in the panel: Blue Essence, RP, honor,
// champions, skins, mastery score (from the last Load; the wallet hidden in streamer mode)
function detailAccountHtml(a) {
  const p = a.profile || {};
  if (a.placeholder || !p.at) return '';
  const cell = (label, v) => (v == null ? '' : `<div><b>${v}</b><span>${esc(label)}</span></div>`);
  const wallet = v => (v == null ? null : hides('wallet') ? '•••' : num(v));
  const cells = [cell(t('p.be'), wallet(p.be)), cell(t('p.rp'), wallet(p.rp)), cell(t('p.champs'), p.champs == null ? null : num(p.champs)),
    cell(t('p.skins'), p.skins == null ? null : num(p.skins)), cell(t('p.honor'), p.honor == null ? null : t('p.honorLvl', { n: p.honor })),
    cell(t('p.mastery'), p.masteryScore == null ? null : num(p.masteryScore))].filter(Boolean);
  return cells.length ? `<div class="d-acct" title="${esc(t('p.asOf', { date: fmtDate(p.at) }))}">${cells.join('')}</div>` : '';
}
function renderDetail() {
  // picked tiles that no longer exist (removed) drop out
  for (const id of [...picked]) if (!S.accounts.some(a => a.puuid === id)) picked.delete(id);
  if (picked.size > 1) return renderMulti();
  document.querySelectorAll('.tile.picked').forEach(el => el.classList.remove('picked'));
  const a = selected();
  const box = $('detail');
  if (!a) { box.innerHTML = `<div class="d-empty">${t('empty.text')}</div>`; return; }
  selectedId = a.puuid;
  document.querySelectorAll('.tile.selected').forEach(el => el.classList.remove('selected'));
  document.querySelector(`.tile[data-id="${CSS.escape(a.puuid)}"]`)?.classList.add('selected');
  const signedIn = a.puuid === S.active && S.live && S.live.puuid === a.puuid;
  const st = !a.placeholder && rankedStatus(a);
  const dec = !a.placeholder ? decayText(a) : '';
  const dci = !a.placeholder && decayInfo(a), decClose = !dci || dci.days <= 7;
  const ranks = QUEUES.filter(([k]) => a[k] || k === 'solo' || k === 'flex');
  const ic = (p) => `<svg viewBox="0 0 24 24">${p}</svg>`;
  box.innerHTML = `
    <div class="d-head">
      <div class="avatar sm">${a.iconId != null && !hides('icon') ? `<img src="${iconUrl(a.iconId)}" alt="">` : '<div class="ph"></div>'}${a.level && !hides('level') ? `<span class="level">${a.level}</span>` : ''}</div>
      <div class="d-names">
        <h2>${esc(dispName(a))}</h2>
        <div class="p-sub">${dispTag(a) ? esc(dispName(a)) + '#' + esc(dispTag(a)) + ' · ' : ''}${esc(regionLabel(a.region))}${a.note && !hides('note') ? ' · <span class="gold">' + esc(a.note) + '</span>' : ''}</div>
      </div>
    </div>
    ${a.placeholder ? `<div class="chart-empty">${t('tile.firstLogin')}</div>` : `
    ${hides('ranks') ? `<div class="chart-empty">${t('stream.ranksHidden')}</div>` : `<div class="ranks">${ranks.map(([k, n]) => rankRow(n, a[k], true, placingText(a, k))).join('')}</div>`}
    <div class="d-lines">
      <div>${ic('<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>')}${t('p.lastPlayed', { ago: ago(a.lastPlayed) })}</div>
      ${dec ? `<div class="${decClose ? 'warn' : ''}">${ic('<path d="M12 3l9 16H3z"/><path d="M12 10v4M12 17h0"/>')}${esc(dec)}</div>` : ''}
      ${st && st.ready === false ? `<div class="warn">${ic('<circle cx="12" cy="12" r="9"/><path d="M8 8l8 8"/>')}${t('rk.notReady')}</div>` : ''}
      ${(a.oldNames || []).length && !hides('name') ? `<div title="${esc(a.oldNames.map(o => `${o.n} · ${fmtDate(o.t)}`).join('\n'))}">${ic('<path d="M4 12a8 8 0 1 0 3-6.2M4 4v4h4"/>')}${esc(t('p.oldNames', { names: a.oldNames.slice(0, 3).map(o => o.n).join(', ') }))}</div>` : ''}
    </div>
    ${detailAccountHtml(a)}
    ${hides('ranks') ? '' : `<div class="d-chart">${detailData.id === a.puuid ? historyChart(detailData.hist, detailData.est, true) : ''}</div>`}
    <div class="d-last" data-last="${esc(a.puuid)}">${lastOf.has(a.puuid) && lastOf.get(a.puuid).g ? `<span class="d-sec-t">${t('last.title')}</span>${gameRowShort(lastOf.get(a.puuid).g)}` : ''}</div>`}
    ${a.placeholder ? '' : `<div class="d-load"><button class="btn load-btn" data-loadall="${esc(a.puuid)}"></button></div>`}
    <button class="btn gold d-switch" id="dSwitch" title="${esc(t('d.hint'))}" ${signedIn ? 'disabled' : ''}>${ic('<path d="M7 4l12 8-12 8z"/>')}${signedIn ? t('d.signedIn') : t('d.switch')}</button>
    <div class="d-actions">
      ${a.placeholder ? '' : `<button data-d="overview">${ic('<path d="M3 20h18"/><path d="M4 16l5-5 4 3 7-8"/>')}<span>${t('d.overview')}</span></button>`}
      <button data-d="login">${ic('<circle cx="8" cy="15" r="4"/><path d="M11 12l9-9M17 6l3 3"/>')}<span>${t('d.login')}</span></button>
      ${a.placeholder ? '' : `<button data-d="open">${ic('<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>')}<span>${t('menu.openWith')}</span></button>`}
      <button data-d="note">${ic('<path d="M4 20h4L19 9l-4-4L4 16z"/>')}<span>${t('d.edit')}</span></button>
      <button data-d="move">${ic('<path d="M3 7h7l2 2h9v10H3z"/><path d="M12 13h5M15 11l2 2-2 2"/>')}<span>${t('d.move')}</span></button>
      <button data-d="remove" class="danger">${ic('<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>')}<span>${t('menu.remove')}</span></button>
    </div>
`;
  loadDetailChart(a);
  if (!a.placeholder) loadLastGame(a.puuid);
  if (typeof refreshLoadBtns === 'function') refreshLoadBtns();
}
// the newest stored game of one account (for the panel); asked again when the match history changes
const lastOf = new Map();   // puuid -> { id, g }
async function loadLastGame(puuid, again) {
  const had = lastOf.get(puuid);
  if (had && !again) return;
  lastOf.set(puuid, had || { id: null, g: null });
  const d = await api.matches({ puuid, queue: null });
  const row = d && d.index && d.index[0];
  if (!row || (had && had.id === row[0])) return;
  const [g] = (await api.matchesGet([row[0]])) || [];
  if (!g) return;
  lastOf.set(puuid, { id: row[0], g: { ...g, owners: row.slice(3) } });
  const box = document.querySelector(`#detail [data-last="${CSS.escape(puuid)}"]`);
  if (box && typeof gameRowShort === 'function') box.innerHTML = `<span class="d-sec-t">${t('last.title')}</span>${gameRowShort(lastOf.get(puuid).g)}`;
}
api.onMatchesChanged(() => { const a = selected(); if (a && !a.placeholder) loadLastGame(a.puuid, true); });
$('detail').addEventListener('click', async e => {
  const m = e.target.closest('[data-m]');
  if (m && picked.size > 1) {
    const list = pickedAccounts();
    const what = m.dataset.m;
    if (what === 'clear') return clearPicks();
    if (what === 'note') {
      // one note for all of them (empty = remove)
      const n = await askText(t('multi.noteTitle', { n: list.length }), t('menu.notePh'), 24);
      if (n === null) return;
      for (const x of list) await api.setNote(x.puuid, n);
      return toast(t('multi.noteDone', { n: list.length }));
    }
    if (what === 'open') {
      // op.gg multi-search first, then every site (one tab per account)
      e.stopPropagation();
      openSiteMenu(m, `<button data-site="multi">${esc(t('multi.opgg'))}</button><div class="menu-sep"></div>`
        + SITES.map(([k, n]) => `<button data-site="${k}">${n}</button>`).join(''), { many: list.map(x => x.puuid) });
      return;
    }
    if (what === 'remove') {
      if (await confirmBox(t('multi.removeTitle', { n: list.length }), t('menu.removeText'), t('menu.remove'), t('mh.clearWarn'))) {
        for (const x of list) await api.remove(x.puuid);
        picked.clear();
      }
      return;
    }
    if (what === 'move') {
      e.stopPropagation();
      const targets = [['', t('cat.none')], ...cats().map(c => [c.id, c.name])];
      openSiteMenu(m, targets.map(([cid, n]) => `<button data-cat="${esc(cid)}">${esc(n)}</button>`).join(''), { many: list.map(x => x.puuid) });
    }
    return;
  }
  const a = selected();
  if (!a) return;
  if (e.target.closest('#dSwitch')) return switchTo(a.puuid);
  const btn = e.target.closest('[data-d]');
  if (!btn) return;
  const act = btn.dataset.d;
  if (act === 'move' || act === 'open') e.stopPropagation();
  if (act === 'overview') openOverviewOf(a.puuid);
  // Login: edit the saved login, or copy its name / password (a small menu)
  if (act === 'login') {
    e.stopPropagation();
    openSiteMenu(btn, `<button data-lg="edit">${esc(t('menu.login'))}</button>` + (a.hasCred ? `<div class="menu-sep"></div><button data-pcopy="user">${esc(t('p.copyUser'))}</button>`
      + `<button data-pcopy="pass" title="${esc(t('p.copyPassT'))}">${esc(t('p.copyPass'))}</button>` : ''), { id: a.puuid });
  }
  if (act === 'open') openSiteMenu(btn, SITES.map(([k, n]) => `<button data-site="${k}">${n}</button>`).join(''), { id: a.puuid });
  if (act === 'note') editNote(a.puuid);
  if (act === 'move') {
    // categories to move this account to (the panel's small menu)
    const here = catOf(a);
    const targets = cats().filter(c => c.id !== here).map(c => [c.id, c.name]);
    if (here) targets.unshift(['', t('cat.none')]);
    openSiteMenu(btn, targets.length ? targets.map(([cid, n]) => `<button data-cat="${esc(cid)}">${esc(n)}</button>`).join('')
      : `<div class="menu-label">${t('d.noCats')}</div>`, { id: a.puuid });
  }
  if (act === 'remove' && await confirmBox(t('menu.removeTitle', { name: dispName(a) }), t('menu.removeText'), t('menu.remove'))) api.remove(a.puuid);
});

const siteMenu = document.createElement('div');
siteMenu.className = 'menu'; siteMenu.id = 'siteMenu'; siteMenu.hidden = true;
document.body.appendChild(siteMenu);
// The small menu under a button, always for what it is opened for alone: one account (`id`), several
// (`many`: puuids) or a player. A menu closed without a pick kept its accounts, and the next one – of
// another account – moved or opened those (review 2026-12-12).
function openSiteMenu(btn, html, { id = '', many = null, player = null }) {
  siteMenu.innerHTML = html;
  siteMenu.dataset.id = id;
  siteMenu.dataset.many = many ? JSON.stringify(many) : '';
  siteMenu.dataset.player = player ? JSON.stringify(player) : '';
  const r = btn.getBoundingClientRect();
  siteMenu.hidden = false;
  siteMenu.style.left = Math.min(r.left, innerWidth - siteMenu.offsetWidth - 8) + 'px';
  siteMenu.style.top = Math.min(r.bottom + 4, innerHeight - siteMenu.offsetHeight - 8) + 'px';
}
siteMenu.addEventListener('click', e => {
  const b = e.target.closest('[data-site]');
  const c = e.target.closest('[data-cat]');
  const a = S.accounts.find(x => x.puuid === siteMenu.dataset.id);
  // the panel's Login menu
  const lg = e.target.closest('[data-lg], [data-pcopy]');
  if (lg && a) {
    siteMenu.hidden = true;
    return lg.dataset.pcopy ? copyLogin(a.puuid, lg.dataset.pcopy) : openCred(a.puuid);
  }
  const p = siteMenu.dataset.player ? JSON.parse(siteMenu.dataset.player) : null;
  const many = siteMenu.dataset.many ? JSON.parse(siteMenu.dataset.many) : null;
  siteMenu.hidden = true;
  if (c && many) return moveMany(many, c.dataset.cat || '');
  if (b && many) return openMany(many.map(id => S.accounts.find(x => x.puuid === id)).filter(Boolean), b.dataset.site);
  if (b && p) openSite(p, b.dataset.site);
  else if (b && a) openSite(a, b.dataset.site);
  if (c && a) moveTo(a.puuid, c.dataset.cat || '');
});
document.addEventListener('click', e => { if (!e.target.closest('#siteMenu')) siteMenu.hidden = true; });

// ---------- Tools ----------
document.querySelectorAll('[data-tool]:not([data-tool="reloadUx"])').forEach(b => b.onclick = async () => {
  const what = b.dataset.tool;
  if (what === 'fixVanguard') return fixVanguard(b);
  if (['closeAll', 'restart', 'clearCache'].includes(what) && RISKY.includes(S.live && S.live.phase)) {
    if (!(await guardRunningGame())) return;
  }
  b.classList.add('busy');
  const r = await api.tool(what);
  b.classList.remove('busy');
  toast(r && r.ok ? t('tools.done') : t('tools.failed'), !(r && r.ok));
});

// League's own language (Tools): the languages League has, the one set now; League must be closed
async function fillClientLang() {
  const r = await api.clientLanguage();
  const sel = $('clientLang');
  if (!sel || !r || !Array.isArray(r.list)) return;
  let names = null;
  try { names = new Intl.DisplayNames([locale()], { type: 'language' }); } catch { /* codes only */ }
  const label = l => { try { return (names && names.of(l.replace('_', '-'))) || l; } catch { return l; } };
  sel.innerHTML = r.list.map(l => ({ l, n: label(l) })).sort((a, b) => a.n.localeCompare(b.n, locale()))
    .map(x => `<option value="${esc(x.l)}"${x.l === r.current ? ' selected' : ''}>${esc(x.n)}</option>`).join('');
}
$('clientLangSet').onclick = async () => {
  const sel = $('clientLang');
  if (!sel.value) return;
  const r = await api.setClientLanguage(sel.value);
  if (r && r.ok) return toast(t('tools.langDone', { lang: sel.selectedOptions[0].textContent }));
  toast(t({ leagueOpen: 'tools.langOpen', notFound: 'tools.langNone' }[r && r.why] || 'tools.langFailed'), true);
};
// champion select: a random owned skin (and chroma) of the picked champion
document.addEventListener('click', async e => {
  const b = e.target.closest('#rndSkin');
  if (!b) return;
  b.disabled = true;
  const r = await api.randomSkin();
  b.disabled = false;
  if (r && r.ok) return toast(t(r.chroma ? 'skin.setChroma' : 'skin.set', { skin: r.skin, chroma: r.chroma }));
  toast(t({ noChamp: 'skin.noChamp', noSkins: 'skin.noSkins' }[r && r.why] || 'skin.failed'), true);
});

// ---------- Live: lobby check, champ select helper, Clash ----------
let liveData = null, liveTimer = null, champs = [];
// place: enemies put on a lane by hand in the lane table ({ champion id: role }) – for this champ
// select and the game after it
let helper = { enemy: 0, load: null, place: {} };
const champById = id => champs.find(c => c.id === id);
// typed name -> champion (ignores case, spaces and apostrophes: "kai sa" finds Kai'Sa)
const norm = s => String(s || '').toLowerCase().replace(/[^a-z0-9]/g, '');
const champByName = s => { const n = norm(s); return n ? champs.find(c => norm(c.name) === n || norm(c.alias) === n) || champs.find(c => norm(c.name).startsWith(n)) : null; };
const champIcon = id => `${CDRAGON}/rcp-be-lol-game-data/global/default/v1/champion-icons/${id}.png`;
function pool() {
  const p = S.settings && S.settings.champPool;
  return Array.isArray(p) ? p : [];   // empty until the user adds their own champions
}
function savePool(p) { S.settings = { ...S.settings, champPool: p }; api.setSetting('champPool', p); }

let liveRun = 0;
let champsLoading = false;
// a push while a look is under way: one more right after it (not one each: the client answers
// slowly while the scout reads the players' games)
let liveBusy = false, liveAgain = false;
function pollLiveSoon() {
  if (view !== 'live') return;
  if (liveBusy) { liveAgain = true; return; }
  pollLive();
}
async function pollLive() {
  clearTimeout(liveTimer);
  const run = ++liveRun;              // a newer call replaces this loop
  if (view !== 'live') return;
  // the page stands at once; the champion list never holds up the live data
  if (!liveData) renderLive();
  if (!champs.length && !champsLoading) {
    champsLoading = true;
    api.champions().then(c => { champsLoading = false; if (Array.isArray(c) && c.length) { champs = c; if (view === 'live') renderLive(); } });
  }
  try {
    liveBusy = true;
    let d;
    try { d = await api.live(); } finally { liveBusy = false; }
    // the bench's waits count from here
    if (d && d.champSelect) d.champSelect.benchAt = Date.now();
    if (run !== liveRun || view !== 'live') return;
    // a game just ended: look for it right away
    const ended = liveData && ['InProgress', 'GameStart', 'Reconnect', 'WaitingForStats', 'PreEndOfGame'].includes(liveData.phase) && d && !['InProgress', 'GameStart', 'Reconnect'].includes(d.phase);
    liveData = d;
    renderLive();
    if (typeof loadPostgame === 'function') loadPostgame(ended);
  } catch (e) { console.warn('live', e); }
  // in game the page changes little (the cards update on their own): every 15 s, else every 3 s
  const inGame = liveData && ['InProgress', 'Reconnect'].includes(liveData.phase);
  // a push came during this look: the next one at once
  const again = liveAgain;
  liveAgain = false;
  if (run === liveRun) liveTimer = setTimeout(pollLive, again ? 0 : inGame ? 15000 : 3000);
}
// the client's phase changed (its event reaches the state at once): Live reads again right away –
// the end screen's numbers stand the moment the game is over, not up to 15 s later
let livePhaseSeen = '';
// champion select: another champion picked or hovered on either team, the bench or a trade – read
// again at once (instead of up to 3 s and a slow look later)
if (api.onCsChamp) api.onCsChamp(q => { if (typeof aramQuick === 'function') aramQuick(q); pollLiveSoon(); });
api.onState(s => {
  const ph = (s && s.live && s.live.phase) || '';
  if (ph === livePhaseSeen) return;
  livePhaseSeen = ph;
  if (view === 'live' && liveData && liveData.phase !== ph) pollLive();
});
// one queue's rank, labelled: "SOLO/DUO  Gold II · 45 LP  · 54% (120)"
function queueRank(label, r) {
  if (!r) return `<div class="q-rank none"><span class="q-l">${label}</span><span>${t('tile.unranked')}</span></div>`;
  const games = r.wins + r.losses;
  const wr = r.wl !== false && games ? ` · ${Stats.winPct(r.wins, games)}%` : r.wins ? ` · ${t('tile.wins', { n: r.wins })}` : '';
  const tip = r.wl !== false && games ? t('tile.wlTitle', { w: r.wins, l: r.losses }) : t('tile.wlUnknown');
  return `<div class="q-rank" title="${esc(tip)}"><span class="q-l">${label}</span><img src="${crestUrl(r.tier)}" alt="">
    <span><b>${tierName(r.tier)}${APEX.includes(r.tier) ? '' : ' ' + r.division}</b> · ${r.lp} LP<i>${wr}</i></span></div>`;
}
// a position the client names (lobby: "UTILITY", champ select: "utility", "FILL") -> role key or ''
const LIVE_POS = { top: 'top', jungle: 'jungle', middle: 'mid', mid: 'mid', bottom: 'bot', bot: 'bot', utility: 'support', support: 'support', fill: 'fill' };
const livePos = p => LIVE_POS[String((p && p.position) || '').toLowerCase()] || '';
// the shown name of it: Riot's "Utility" is Support everywhere
const livePosName = p => { const r = livePos(p); return r ? t('pos.' + r) : ''; };
// teammates in the order of the positions (top … support), fill and unknown last; the rest stays as it came
function byLivePos(list) {
  const order = [...Stats.POSITIONS, 'fill'];
  const rank = p => { const i = order.indexOf(livePos(p)); return i < 0 ? order.length : i; };
  return (list || []).map((p, i) => ({ p, i })).sort((a, b) => rank(a.p) - rank(b.p) || a.i - b.i).map(x => x.p);
}
// a player's name as shown: an own account's is hidden in streamer mode (its note or "Account 3")
function shownPlayer(puuid, name, tag) {
  const a = hides('name') && puuid && S.accounts.find(x => x.puuid === puuid);
  return a ? { name: dispName(a), tag: '' } : { name: name || '?', tag: tag || '' };
}
function playerRow(p) {
  const who = shownPlayer(p.puuid, p.gameName, p.tagLine);
  return `<div class="p-row${p.puuid && liveData && p.puuid === liveData.me ? ' me' : ''}">
    ${p.championId ? `<img class="ch" src="${champIcon(p.championId)}" alt="">` : p.iconId != null ? `<img class="ch round" src="${iconUrl(p.iconId)}" alt="">` : '<span class="ch"></span>'}
    <div class="p-name"${p.puuid ? ` data-player="${esc(JSON.stringify({ puuid: p.puuid, gameName: p.gameName, tagLine: p.tagLine }))}" title="${esc(t('pl.open'))}"` : ''}><span class="nm-line"><b>${esc(who.name)}</b>${friendBtn(p)}</span><small>${who.tag ? '#' + esc(who.tag) : ''}${livePosName(p) ? ' · ' + esc(livePosName(p)) : ''}</small>${pnoteLine(p, 'inline')}</div>
    <div class="p-ranks">${queueRank('Solo/Duo', p.solo)}${queueRank('Flex', p.flex)}</div>
    ${pnoteAddBtn(p, true)}${p.gameName ? `<button class="chip" data-opgg="${esc(p.gameName + '#' + p.tagLine)}">op.gg</button>` : ''}
  </div>`;
}
// the own accounts that matter on the Live page: the signed-in one and any in the lobby, champion
// select or the game – another account's penalty is no concern here (its tile shows it)
function liveAccounts() {
  const d = liveData || {};
  const ids = new Set([S.live && S.live.puuid, d.me].filter(Boolean));
  const add = list => (list || []).forEach(p => p && p.puuid && ids.add(p.puuid));
  if (d.lobby) add(d.lobby.members);
  if (d.champSelect) add(d.champSelect.allies);
  if (d.inGame) { add(d.inGame.teamOne); add(d.inGame.teamTwo); }
  return (S.accounts || []).filter(a => ids.has(a.puuid));
}
// their known penalties (from each one's own last login) that haven't run out
function activePenalties() {
  const now = Date.now();
  const out = [];
  for (const a of liveAccounts()) {
    const list = (a.penalties && a.penalties.list) || [];
    for (const p of list) if (isPenalty(p.code) && !(a.lowPrio && /lowpriority/i.test(p.code)) && (!p.until || p.until > now)) out.push({ a, p, asOf: a.penalties.at });
    if (a.lowPrio) out.push({ a, p: { code: 'LowPriorityQueue', low: a.lowPrio }, asOf: a.lowPrio.at });
  }
  return out.sort((x, y) => (x.p.until || Infinity) - (y.p.until || Infinity));
}
// one penalty: what it is, and the time left (or the low priority queue's games and wait)
const penLeftHtml = (p, asOf) => (p.low && typeof p.low === 'object' ? `<span class="pen-left">${esc(lowPrioText(p.low) || t('pen.noEnd'))}</span>`
  : p.until ? `<span class="pen-left" data-until="${p.until}">${esc(p.until - Date.now() < 86400000 ? t('pen.left', { t: leftText(p.until) }) : leftText(p.until))}</span>`
  : p.low ? `<span class="pen-left">${esc(t('pen.perGame', { m: Math.max(1, Math.round(p.low / 60)) }))}</span>`
  : `<span class="pen-left none"${asOf ? ` title="${esc(t('pen.asOf', { date: fmtDate(asOf) }))}"` : ''}>${t('pen.noEnd')}</span>`);
// the lobby's members: their penalties sit on their own rows (see lobbyHtml)
const lobbyIds = () => new Set((((liveData || {}).lobby || {}).members || []).map(m => m.puuid).filter(Boolean));
function penaltiesHtml() {
  const inLobby = lobbyIds();
  const list = activePenalties().filter(x => !inLobby.has(x.a.puuid));
  if (!list.length) return '';
  return `<div class="live-card pen-card"><div class="lc-head"><h3>${t('pen.title')} <span class="info" title="${esc(t('pen.note'))}">?</span></h3></div>
    ${list.map(({ a, p, asOf }) => `<div class="pen-row">
      <span class="pen-av">${a.iconId != null && !hides('icon') ? `<img src="${iconUrl(a.iconId)}" alt="">` : ''}</span>
      <div class="pen-name"><b>${esc(dispName(a))}</b><small>${esc(reasonText({ code: p.code, args: p.args }))}</small></div>
      ${penLeftHtml(p, asOf)}
    </div>`).join('')}
</div>`;
}
// the lobby: each member's row, and right under it whatever keeps them (and so the lobby) waiting –
// the client's own word for the party, and for the own accounts what their last login knew
function lobbyHtml(members) {
  const pens = activePenalties();
  const rows = byLivePos(members).map(m => {
    const list = pens.filter(x => x.a.puuid === m.puuid).map(x => ({ p: x.p, asOf: x.asOf }));
    for (const p of m.penalties || []) {
      const low = /lowpriority/i.test(p.code);
      if (!list.some(x => x.p.code === p.code || (low && /lowpriority/i.test(x.p.code)))) list.push({ p, asOf: 0 });
    }
    const row = playerRow(m);
    if (!list.length) return row;
    return `<div class="p-pen-wrap">${row.replace('class="p-row', 'class="p-row has-pen')}<div class="p-pens">${list.map(({ p, asOf }) =>
      `<div class="p-pen"><span>${esc(reasonText({ code: p.code, args: p.args }))}</span>${penLeftHtml(p, asOf)}</div>`).join('')}</div></div>`;
  });
  const n = rows.filter(r => r.startsWith('<div class="p-pen-wrap')).length;
  return `<div class="live-card"><div class="lc-head"><h3>${t('live.lobby')}</h3>${n ? `<span class="pen-badge">${esc(t('pen.title'))}: ${n}</span>` : ''}${uxFixHtml()}</div>${rows.join('')}</div>`;
}
// League's window out of step (lobby search, accept button, "Something went wrong" in champ select):
// rebuilt from the client's state – lobby, queue and champ select go on (login.rs "reloadUx")
const uxFixHtml = () => `<button class="btn small ux-fix" data-uxfix title="${esc(t('tools.reloadUxT'))}">${esc(t('live.uxFix'))}</button>`;
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-uxfix], [data-tool="reloadUx"]');
  if (!b || b.disabled) return;
  e.stopImmediatePropagation();
  b.disabled = true;
  const r = await api.tool('reloadUx');
  b.disabled = false;
  toast(t(r && r.ok ? 'tools.uxDone' : r && r.why === 'inGame' ? 'is.why.inGame' : 'tools.failed'), !(r && r.ok));
}, true);
// running countdowns (live page, title bar) tick every second while there is one
setInterval(() => {
  for (const el of document.querySelectorAll('[data-until]')) {
    const u = Number(el.dataset.until);
    // written only when it changed (each write makes the page lay out and draw again)
    const s = u <= Date.now() ? '✓' : el.dataset.fmt === 'wait' ? t('pen.wait', { t: leftText(u) })
      : u - Date.now() < 86400000 ? t('pen.left', { t: leftText(u) }) : leftText(u);
    if (el.textContent !== s) el.textContent = s;
  }
}, 1000);

function renderLive(force) {
  if (typeof pageArt === 'function') pageArt('live');
  // a name being typed in the helper stays (a box just ticked doesn't hold the page up)
  const typed = document.activeElement;
  const typing = !!(typed && typed.matches && typed.matches('#liveBody input:not([type="checkbox"])'));
  if (!force && typing) return;
  // an enemy being dragged in the lane table: the page stays as it is until the drop
  if (helper.dragging) return;
  const d = liveData || {};
  $('liveSub').textContent = !d.clientUp ? t('app.closed') : phaseName(d.phase);
  // a game on: the board (scout-view.js) has the page's whole top – the title and status above it go
  $('viewLive').classList.toggle('lv-game', !!(d.inGame && (d.inGame.teamOne.length || d.inGame.teamTwo.length)));
  const parts = [];
  const pens = penaltiesHtml();
  // a game on: the ten players first (all of them on screen), the penalties below
  if (pens && !d.inGame) parts.push(pens);
  if (d.clash && d.clash.opponents && d.clash.opponents.length) {
    const ids = d.clash.opponents.filter(o => o.gameName).map(o => o.gameName + '#' + o.tagLine);
    parts.push(`<div class="live-card"><div class="lc-head"><h3>${t('live.clash')} – ${esc(d.clash.teamName || '')} ${d.clash.teamTag ? '[' + esc(d.clash.teamTag) + ']' : ''}</h3>
      <button class="btn gold ext-btn" id="clashAll" data-ids="${esc(ids.join('|'))}"><svg viewBox="0 0 24 24"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>${t('live.multiOpgg')}</button></div>
      ${d.clash.opponents.map(playerRow).join('')}</div>`);
  }
  // a game on (loading screen and after): the ten players as cards (scout-view.js)
  if (d.inGame && (d.inGame.teamOne.length || d.inGame.teamTwo.length)) parts.push(scoutBoardHtml(d));
  if (pens && d.inGame) parts.push(pens);
  if (d.lobby && d.lobby.members.length) {
    parts.push(lobbyHtml(d.lobby.members));
  }
  let csCard = '';
  if (d.champSelect) {
    const cs = d.champSelect;
    // a new champ select: the enemy chosen by hand in the last one (or before) is gone
    if (!helper.inCs) { helper.inCs = true; helper.place = {}; helper.lane = ''; if (!helper.autoEnemy) helper.enemy = 0; }
    csCard = (`<div class="live-card"><div class="lc-head"><h3>${t('live.champSelect')}</h3>${uxFixHtml()}</div>
      ${byLivePos(cs.allies).map(playerRow).join('')}
      ${cs.hiddenNames ? `<p class="fine">${t('live.hidden')}</p>` : ''}
      ${cs.enemies.some(e => e.championId) ? `<div class="enemy-row">${t('live.enemies')}: ${cs.enemies.filter(e => e.championId).map(e => `<img class="ch" title="${esc((champById(e.championId) || {}).name || '')}" src="${champIcon(e.championId)}" alt="">`).join('')}</div>` : ''}
      ${dmgMixHtml([{ label: t('live.enemies'), champs: cs.enemies.map(e => ({ puuid: '', champ: e.championId })) }, { label: t('live.allies'), champs: cs.allies.map(a => ({ puuid: a.puuid, champ: a.championId })) }])}
    </div>`);
    // a new champ select ends the post-game overview
    if (typeof pg !== 'undefined' && pg.game) pg.closedId = String(pg.game.id);
    // enemy laner known? (same position) -> preselect for the helper
    const opp = enemyPicks().find(p => p.laner);
    if (opp && (!helper.enemy || (helper.autoEnemy && helper.enemy !== opp.id))) { helper.enemy = opp.id; helper.autoEnemy = true; }
    else if (!opp && helper.autoEnemy && helper.enemy) helper.enemy = 0;
  } else {
    helper.inCs = false;
    if (helper.autoEnemy && !d.inGame) { helper.enemy = 0; helper.autoEnemy = false; }
  }
  const post = !d.champSelect && !d.inGame && typeof postgameHtml === 'function' ? postgameHtml() : '';
  if (post) parts.push(post);
  // no game, no post-game overview: the last game, small
  const last = !post && liveData && !d.champSelect && !d.inGame && typeof lastGameHtml === 'function' ? lastGameHtml() : '';
  if (last) parts.push(last);
  if (!liveData) parts.push(`<div class="live-card"><p class="fine">${t('live.loading')}</p></div>`);
  else if (!post && !last && !csCard && (!parts.length || (parts.length === 1 && pens))) parts.push(`<div class="live-card"><p class="fine">${t('live.nothing')}</p></div>`);
  // champ select: the helper and the builds to the right of the ten players (below on a narrow window)
  // ARAM: no lanes, no laner – no helper (its random skin is on the win rates card)
  const aram = csCard && d.champSelect.mode === 'aram';
  // (in ARAM the win rates come first: the players' card under them grows and shrinks)
  if (csCard) parts.push(`<div class="cs-split"><div class="cs-left">${aram ? aramRatesHtml(d.champSelect) + csCard : csCard + helperByPhase(d)}</div><div class="cs-right">${typeof buildsHtml === 'function' ? buildsHtml() : ''}</div></div>`);
  else parts.push(helperByPhase(d));
  // out of a game and champ select (no post-game table): the left half, where champ select puts the
  // same cards – nothing to move later (user 2026-12-16: full width before, half once it started)
  const half = liveData && !csCard && !d.inGame && !post;
  // keep focus/scroll of the helper's inputs: only replace when something changed
  const html = half ? `<div class="cs-split"><div class="cs-left">${parts.join('')}</div><div class="cs-right"></div></div>` : parts.join('');
  if ($('liveBody').dataset.html !== html) {
    // (drawn again by force while a name is typed: the letters and the cursor go into the new field)
    const keep = typing && typed.id && typed.value !== typed.defaultValue ? { id: typed.id, v: typed.value, at: typed.selectionStart } : null;
    $('liveBody').innerHTML = html;
    $('liveBody').dataset.html = html;
    const again = keep && $(keep.id);
    if (again) { again.value = keep.v; again.focus(); again.setSelectionRange(keep.at, keep.at); }
  }
}
// ---------- the helper's numbers: all from this PC ----------
// Riot's policies allow no data from sources outside Riot's services: the win rates come from the
// stored games (lanes.rs: every game with all ten players – yours and every player Live and the player
// pages read – who met whom on which position) and from your own games. counterstats.net is only a
// link you can open yourself.
// the lane: the one picked in the helper, else the main role of the own games (the last 180 days),
// else Top. ("adc" here = role "bot" in the match history)
const laneAuto = { games: null, lane: null };
function mainLane() {
  const games = typeof scv !== 'undefined' ? scv.own : null;
  if (!games) { if (typeof lmNeedOwn === 'function') lmNeedOwn(); return null; }
  if (laneAuto.games !== games) {
    const own = (S.accounts || []).map(a => a.puuid).filter(Boolean);
    const since = Date.now() - POOL_DAYS * 86400000;
    const r = Tags.mainRole(Stats.byParticipation(games.filter(g => g.t >= since), own)).most;
    laneAuto.games = games;
    laneAuto.lane = r === 'bot' ? 'adc' : r || null;
  }
  return laneAuto.lane;
}
// in champion select with an assigned position: that one (Riot says it)
const CS_LANE = { top: 'top', jungle: 'jungle', middle: 'mid', bottom: 'adc', utility: 'support' };
const CS_ROLE = { top: 'top', jungle: 'jungle', middle: 'mid', bottom: 'bot', utility: 'support' };
const csLane = () => { const cs = typeof liveData !== 'undefined' && liveData && liveData.champSelect; return (cs && CS_LANE[cs.myPosition]) || null; };
const lane = () => (csLane() && helper.lane) || csLane() || (S.settings && S.settings.laneChosen && S.settings.lane) || mainLane() || 'top';
// my pool against the chosen enemy, best first. mu: every stored game where the two met on this lane
// (any players), and the official counts of the matchup (riotMuOf); on: your own games with that champion on this lane (only for the order). The order: the matchup's win rate pulled towards 50 % while it has few
// games (5 games count like 5 more at 50 %), else your own win rate on that champion – unknown last.
const laneRole = () => (lane() === 'adc' ? 'bot' : lane());
const muOf = (role, a, b) => {
  const m = ((laneDb.mu || {})[role] || {})[a < b ? `${a}-${b}` : `${b}-${a}`];
  return m && m[0] ? { n: m[0], w: a < b ? m[1] : m[0] - m[1] } : null;
};
// the own games on a lane: [{ champ, win }], once per set of games
const ownLane = { games: null, role: '', rows: [] };
function ownLaneRows(role) {
  const games = typeof scv !== 'undefined' ? scv.own : null;
  if (!games) { if (typeof lmNeedOwn === 'function') lmNeedOwn(); return []; }
  if (ownLane.games !== games || ownLane.role !== role) {
    const own = (S.accounts || []).map(a => a.puuid).filter(Boolean);
    ownLane.rows = Stats.byParticipation(games, own).filter(x => Stats.role(x.g, x.p) === role)
      .map(x => ({ champ: x.p.champ, win: !!x.p.win }));
    ownLane.games = games; ownLane.role = role;
  }
  return ownLane.rows;
}
// the official counts of the pool against the enemy (the stats job, builds-mu): asked once per lane,
// enemy and pool – added to the stored games' (before, the helper had only those: 38 games where the
// Matchup tab showed 100, user 2026-12-16)
const riotMu = { key: '', data: {} };
function riotMuOf(role, champ, vs) {
  const key = `${role}|${vs}|${pool().join(',')}`;
  if (riotMu.key !== key) {
    riotMu.key = key; riotMu.data = {};
    Promise.resolve(api.buildsMu(role, vs, pool())).then(d => {
      if (riotMu.key !== key || !d) return;
      riotMu.data = d;
      if (view === 'live') renderLive();
    }).catch(() => {});
  }
  const m = riotMu.data[champ];
  return m && m[0] ? { n: m[0], w: m[1] } : null;
}
// both together: { n, w, riot, own } (null without a game)
function muBoth(role, a, b) {
  const own = muOf(role, a, b), riot = riotMuOf(role, a, b);
  if (!own && !riot) return null;
  return { n: (own ? own.n : 0) + (riot ? riot.n : 0), w: (own ? own.w : 0) + (riot ? riot.w : 0), riot: riot ? riot.n : 0, own: own ? own.n : 0 };
}
const helperRate = (r, prior = 5) => (r && r.n ? (r.w + prior * 0.5) / (r.n + prior) : null);
function bestPicks() {
  if (!helper.enemy) return null;
  const role = laneRole(), rows = ownLaneRows(role);
  const rec = list => (list.length ? { n: list.length, w: list.filter(x => x.win).length } : null);
  return pool().filter(id => id !== helper.enemy).map(id => {
    const mu = muBoth(role, id, helper.enemy);
    const on = rec(rows.filter(x => x.champ === id));
    return { id, mu, on, score: helperRate(mu), alt: helperRate(on, 10) };
  }).sort((x, y) => (y.score ?? -1) - (x.score ?? -1) || (y.alt ?? -1) - (x.alt ?? -1));
}
// counterstats.net's page of a champion ("Dr. Mundo" → dr-mundo) – a link
const csSlug = n => String(n || '').toLowerCase().replace(/[^a-z0-9 &-]/g, '').trim().replace(/[ &-]+/g, '-');
// Lolalytics' pages ("Dr. Mundo" → drmundo), the last 30 days (patch=30, the user's wish); German
// pages when the app speaks German – a link
const LOLA_SLUG = { nunuwillump: 'nunu', renataglasc: 'renata' };
const lolaSlug = id => { const s = String((champById(id) || {}).name || '').toLowerCase().replace(/[^a-z0-9]/g, ''); return LOLA_SLUG[s] || s; };
// a lane as both sites write it (the helper's lanes and the match history's roles)
const LINK_LANE = { top: 'top', jungle: 'jungle', mid: 'middle', adc: 'bottom', bot: 'bottom', support: 'support' };
// Lolalytics: the matchup (vslane: the enemy on the own lane – without it Lolalytics takes his most
// played lane), else the own champion's build or the enemy's counters on the lane
function lolaLink(me, vs, ln) {
  const base = `https://lolalytics.com/${lang() === 'de' ? 'de/' : ''}lol/`;
  const q = `?${ln ? `${me && vs ? 'vslane' : 'lane'}=${ln}&` : ''}patch=30`;
  return me && vs ? `${base}${lolaSlug(me)}/vs/${lolaSlug(vs)}/build/${q}` : me ? `${base}${lolaSlug(me)}/build/${q}` : `${base}${lolaSlug(vs)}/counters/${q}`;
}
const lolaUrl = (me, vs) => lolaLink(me, vs, LINK_LANE[lane()]);
// counterstats.net: the matchup on the lane, else the enemy's page (who counters him) or the own one
const csName = id => csSlug((champById(id) || {}).name);
const csLink = (me, vs, ln) => `https://www.counterstats.net/league-of-legends/${me && vs && ln ? `${csName(me)}/vs-${csName(vs)}/${ln}/all` : csName(vs || me)}`;
// both links, built anew with every live update: the own champion (locked, hovered or pre-picked)
// against the enemy on the own lane (Riot's, the guessed laner or the one chosen); guess: the enemy
// is the likely laner only
function matchupLinksHtml(me, vs, ln, guess) {
  if (me === vs) vs = 0;
  if (!me && !vs) return '';
  const nm = id => (champById(id) || {}).name || '';
  const label = me && vs ? `${nm(me)} vs ${nm(vs)}${guess ? '?' : ''}` : nm(me || vs);
  const lola = lolaLink(me, vs, ln), cs = csLink(me, vs, ln);
  const tip = (base, url) => esc(base + (guess && me && vs ? ' ' + t('live.linkGuess', { name: nm(vs) }) : '') + '\n' + url);
  const lolaT = me && vs ? t('live.lolaT') : me ? t('live.lolaMeT', { name: nm(me) }) : t('live.lolaVsT', { name: nm(vs) });
  const csT = me && vs && ln ? t('live.csVsT') : t('live.csLinkT');
  return `<button class="btn small ext-btn" data-url="${esc(lola)}" title="${tip(lolaT, lola)}">Lolalytics: ${esc(label)} ↗</button>`
    + `<button class="btn small ext-btn" data-url="${esc(cs)}" title="${tip(csT, cs)}">counterstats.net: ${esc(me && vs && ln ? label : nm(vs || me))} ↗</button>`;
}
// in a running game: the own champion against the card on the same lane of the board (scout-view.js);
// none in modes without lanes
function boardLinksHtml(d, laid, mine) {
  const me = (laid[mine] || []).find(x => x.c.p.puuid === d.me);
  if (!me || !me.slot) return '';
  const opp = (laid[1 - mine] || []).find(x => x.slot === me.slot);
  const html = matchupLinksHtml(me.c.p.championId || 0, (opp && opp.c.p.championId) || 0, LINK_LANE[me.slot], !!(opp && opp.guess));
  return html ? `<div class="h-pre sc-links">${html}</div>` : '';
}
// the own champion of the champ select (picked or hovered), 0 if none
const csMine = () => { const cs = (liveData || {}).champSelect; return (cs && cs.myChampion) || 0; };
// the champions played on this lane in the own match history (all accounts): at least POOL_MIN
// games in the last POOL_DAYS days, most played first, at most POOL_MAX
const POOL_MIN = 3, POOL_DAYS = 180, POOL_MAX = 10;
async function poolFromHistory() {
  const games = (await allGames()) || [];
  const role = lane() === 'adc' ? 'bot' : lane();
  const own = new Set((S.accounts || []).map(a => a.puuid).filter(Boolean));
  const since = Date.now() - POOL_DAYS * 86400000;
  const count = new Map();
  for (const g of games) {
    if (Stats.isRemake(g) || g.t < since) continue;
    for (const p of g.players || []) if (own.has(p.puuid) && p.champ && Stats.role(g, p) === role) count.set(p.champ, (count.get(p.champ) || 0) + 1);
  }
  return [...count].filter(([, n]) => n >= POOL_MIN).sort((a, b) => b[1] - a[1]).slice(0, POOL_MAX).map(([id]) => id);
}
// Riot doesn't show the enemies' positions in ranked: the likely laner comes from the lane table of
// every stored game (all five enemies placed together, laneGuess)
function guessLaner(picks) {
  if (picks.some(p => p.laner)) return picks;
  const g = picks.length ? laneGuess(picks.map(p => p.id)).find(x => x.role === laneRole() && x.share != null) : null;
  const best = g && picks.find(p => p.id === g.champ);
  if (best) { best.share = g.share * 100; best.laner = true; best.guess = !g.sure; }
  return picks;
}
// the lane table of every stored game (lanes.rs, built in the background): this and last month
// count fully, older months half (positions move with the patches)
const laneDb = { at: 0, counts: null, mu: null, asked: 0 };
function laneDbCounts(tbl) {
  const out = new Map();
  const now = new Date(), cur = now.getFullYear() * 12 + now.getMonth();
  for (const [m, list] of Object.entries((tbl && tbl.months) || {})) {
    const [y, mo] = m.split('-').map(Number);
    const w = cur - (y * 12 + mo - 1) <= 1 ? 1 : 0.5;
    for (const [c, arr] of Object.entries(list)) {
      const mm = out.get(+c) || new Map();
      Stats.POSITIONS.forEach((r, i) => { if (arr[i]) mm.set(r, (mm.get(r) || 0) + arr[i] * w); });
      out.set(+c, mm);
    }
  }
  return out;
}
// asked once a minute at most (the table changes after a Load or every few hours)
function laneDbLoad() {
  if (Date.now() - laneDb.asked < 60000) return;
  laneDb.asked = Date.now();
  Promise.resolve(api.laneStats()).then(tbl => {
    if (!tbl || !tbl.months || tbl.at === laneDb.at) return;
    laneDb.at = tbl.at || 0;
    laneDb.counts = laneDbCounts(tbl);
    laneDb.mu = tbl.mu || null;
    if (view === 'live') renderLive();
  }).catch(() => {});
}
// two count tables added up
function laneMerge(a, b) {
  const out = new Map([...a].map(([c, m]) => [c, new Map(m)]));
  for (const [c, m] of b) { const mm = out.get(c) || new Map(); for (const [r, n] of m) mm.set(r, (mm.get(r) || 0) + n); out.set(c, mm); }
  return out;
}
// the enemies on their likely lanes, from how often each champion is played where: the lane table
// of every stored game, plus the games in the window that are newer than it (own and Live's) – or
// those alone until the table is there; worked out once per set of games
const laneCounts = { games: null, other: null, db: null, counts: new Map() };
function laneGuess(champIds) {
  laneDbLoad();
  const own = typeof scv !== 'undefined' ? scv.own : null;
  if (!own) { if (typeof lmNeedOwn === 'function') lmNeedOwn(); }
  const other = typeof scv !== 'undefined' ? scv.games.size : 0;
  if (laneCounts.games !== own || laneCounts.other !== other || laneCounts.db !== laneDb.counts) {
    laneCounts.games = own; laneCounts.other = other; laneCounts.db = laneDb.counts;
    const mem = [...(own || []), ...(typeof scv !== 'undefined' ? scv.games.values() : [])];
    laneCounts.counts = laneDb.counts ? laneMerge(laneDb.counts, Insights.roleCounts(mem.filter(g => g.t > laneDb.at))) : Insights.roleCounts(mem);
  }
  return Insights.guessLanes(champIds, laneCounts.counts, lanePlaced(champIds));
}
// the placements by hand of these champions
function lanePlaced(champIds) {
  const out = {};
  for (const c of champIds) if (helper.place[c]) out[c] = helper.place[c];
  return out;
}
// an enemy dragged onto a lane: he is there; one put there by hand before takes his old lane (a
// swap), the others are guessed again around them. On the own lane he is the enemy of the helper.
function lanePlace(champ, role, from) {
  const place = { ...helper.place };
  for (const [c, r] of Object.entries(place)) if (r === role && +c !== champ) { if (from) place[c] = from; else delete place[c]; }
  place[champ] = role;
  helper.place = place;
  helper.autoEnemy = true;
}
// both teams lane by lane: the own team as Riot assigned it, the enemies guessed
function laneRows() {
  const cs = (liveData || {}).champSelect;
  if (!cs) return null;
  const mine = (cs.team || []).filter(c => CS_ROLE[c.position]);
  const enemies = cs.enemies.map(e => e.championId).filter(Boolean);
  if (!mine.length && !enemies.length) return null;
  const guess = laneGuess(enemies);
  return Stats.POSITIONS.map(r => ({ role: r, ally: mine.find(c => CS_ROLE[c.position] === r) || null, enemy: guess.find(x => x.role === r) || null }));
}
function laneRowsHtml(rows) {
  const icon = (id, cls = '') => (id ? `<img class="${cls}" src="${champIcon(id)}" alt="">` : '<span class="h-empty"></span>');
  const myRole = { top: 'top', jungle: 'jungle', mid: 'mid', adc: 'bot', support: 'support' }[lane()];
  return `<div class="h-sub">${t('live.lanes')}</div><div class="h-lanes">${rows.map(x => {
    const name = id => esc((champById(id) || {}).name || '');
    const e = x.enemy;
    const tip = e ? `${name(e.champ)} – ${e.sure ? t('live.lanePlaced') : e.share == null ? t('live.laneGuessNone') : t('live.laneGuess', { pct: Math.round(e.share * 100), n: Math.round(e.n) })} ${t('live.laneDrag')}` : '';
    return `<div class="h-lane${x.role === myRole ? ' mine' : ''}" data-hrole="${x.role}">
      <span class="h-ally">${x.ally && x.ally.championId ? `<b>${name(x.ally.championId)}</b>` : ''}${icon(x.ally && x.ally.championId)}</span>
      <img class="h-pos" src="${posIcon(x.role)}" alt="${esc(t('pos.' + x.role))}" title="${esc(t('pos.' + x.role))}">
      <span class="h-foe${e && e.sure ? ' placed' : ''}"${e ? ` draggable="true" data-hfoe="${e.champ}"` : ''}${tip ? ` title="${esc(tip)}"` : ''}>${e ? `${icon(e.champ)}<b>${name(e.champ)}</b>${e.sure ? `<button class="h-unplace" data-hunplace="${e.champ}" title="${esc(t('live.laneUnplace'))}">×</button>` : `<i class="h-pct">${e.share == null ? '?' : Math.round(e.share * 100) + ' %'}</i>`}` : ''}</span>
    </div>`;
  }).join('')}</div>`;
}
// enemy champions picked right now (champion select, or the game running)
function enemyPicks() {
  const d = liveData || {};
  if (d.champSelect) {
    const cs = d.champSelect;
    const picks = cs.enemies.filter(e => e.championId).map(e => ({ id: e.championId, laner: !!(cs.myPosition && e.position === cs.myPosition) }));
    return guessLaner(picks);
  }
  if (d.inGame) {
    const mine = d.inGame.teamTwo.some(p => p.puuid === d.me) ? 'teamTwo' : 'teamOne';
    return guessLaner(d.inGame[mine === 'teamOne' ? 'teamTwo' : 'teamOne'].filter(p => p.championId).map(p => ({ id: p.championId, laner: false })));
  }
  return [];
}

function helperHtml() {
  const p = pool();
  const opts = champs.map(c => `<option value="${esc(c.name)}">`).join('');
  laneDbLoad();
  const res = bestPicks();
  const picks = enemyPicks();
  const enemyName = esc((champById(helper.enemy) || {}).name || '');
  const rnd = liveData && liveData.champSelect ? `<button class="btn small rnd-skin" id="rndSkin" title="${esc(t('live.rndSkinT'))}">${t('live.rndSkin')}</button>` : '';
  return `<datalist id="champList">${opts}</datalist><div class="live-card helper"><div class="lc-head"><h3>${t('live.helper')} <button class="help-btn" data-help="helper" title="${esc(t('help.open'))}">?</button></h3>${rnd}
      <select id="hLane">${['top', 'jungle', 'mid', 'adc', 'support'].map(l => `<option value="${l}" ${lane() === l ? 'selected' : ''}>${t('lane.' + l)}</option>`).join('')}</select></div>
    <div class="h-sub">${t('live.poolTitle')}</div>
    ${p.length ? '' : `<p class="fine">${t('live.poolEmpty')}</p>`}<div class="h-pool">${p.map(id => `<span class="h-chip"><img src="${champIcon(id)}" alt="">${esc((champById(id) || {}).name || id)}<button data-hdel="${id}">×</button></span>`).join('')}
      <input id="hAdd" list="champList" placeholder="+ ${esc(t('live.addChamp'))}" spellcheck="false">
      <button class="btn small" id="hFromMh" title="${esc(t('live.poolFromMhT'))}">${t('live.poolFromMh')}</button></div>
    ${(() => { const rows = laneRows(); return rows ? laneRowsHtml(rows) : ''; })()}
    ${picks.length ? `<div class="h-sub">${t('live.vsWho')}</div><div class="h-picks">${picks.map(x => `<button class="h-pick${x.id === helper.enemy ? ' on' : ''}${x.laner ? ' laner' : ''}" data-hpick="${x.id}" title="${esc((champById(x.id) || {}).name || '') + (x.guess ? ' – ' + t('live.likelyLaner', { n: Math.round(x.share) }) : '')}"><img src="${champIcon(x.id)}" alt="">${x.guess ? '<i class="h-guess">?</i>' : ''}</button>`).join('')}</div>` : ''}
    <div class="h-sub">${t('live.enemy')}</div>
    <div class="h-enemy">${helper.enemy ? `<img class="h-en" src="${champIcon(helper.enemy)}" alt="">` : ''}<input id="hEnemy" list="champList" placeholder="${esc(t('live.typeChamp'))}" spellcheck="false" value="${enemyName}"></div>
    ${(() => { const html = matchupLinksHtml(csMine(), helper.enemy, LINK_LANE[lane()], !!(helper.autoEnemy && (picks.find(x => x.id === helper.enemy) || {}).guess)); return html ? `<div class="h-pre">${html}</div>` : ''; })()}
    ${res && res.length ? `<div class="h-sub">${t('live.bestVs', { name: enemyName })}</div><div class="h-results">${res.map((r, i) => {
      const pct = x => Math.round((100 * x.w) / x.n);
      const wr = r.mu ? pct(r.mu) : null;
      return `<div class="h-res mu ${i === 0 && r.score != null ? 'best' : ''}" title="${esc(r.mu ? t('live.muT', { pct: wr, n: r.mu.n, riot: r.mu.riot, own: r.mu.own }) : t('live.muNone'))}">
      <img src="${champIcon(r.id)}" alt=""><b>${esc((champById(r.id) || {}).name || '')}</b>
      <span class="wr ${r.mu && r.mu.n >= 5 ? (wr >= 52 ? 'good' : wr <= 48 ? 'bad' : 'even') : 'even'}">${wr == null ? '–' : wr + ' %'}<small>${r.mu ? esc(t('live.muN', { n: r.mu.n })) : ''}</small></span>
      <button class="h-lola" data-url="${esc(lolaUrl(r.id, helper.enemy))}" title="${esc(t('live.lolaT') + '\n' + lolaUrl(r.id, helper.enemy))}">↗</button></div>`;
    }).join('')}</div>` : ''}
  </div>`;
}
$('liveBody').addEventListener('click', async e => {
  const og = e.target.closest('[data-opgg]');
  if (og) { const [n, tag] = og.dataset.opgg.split('#'); return openSite({ gameName: n, tagLine: tag, region: (liveData && liveData.region) || selected()?.region }, 'opgg'); }
  const mb = e.target.closest('#clashAll, .multi-btn');
  if (mb) return api.openMulti((liveData && liveData.region) || (selected() && selected().region) || 'euw', mb.dataset.ids.split('|'));
  // the matchup links: the address is in the button, built with the last live update
  const ln = e.target.closest('[data-url]');
  if (ln) return api.openExternal(ln.dataset.url);
  if (e.target.closest('#hFromMh')) {
    const ids = await poolFromHistory();
    if (!ids.length) return toast(t('live.poolNone', { lane: t('lane.' + lane()) }), true);
    const add = ids.filter(id => !pool().includes(id));
    savePool([...pool(), ...add]);
    toast(t('live.poolAdded', { n: add.length }));
    return renderLive(true);
  }
  const del = e.target.closest('[data-hdel]');
  if (del) { savePool(pool().filter(id => id !== Number(del.dataset.hdel))); return renderLive(); }
  // "who are you playing against?" – a click on an enemy pick
  // the × on an enemy put on a lane by hand: guessed again like the others
  const up = e.target.closest('[data-hunplace]');
  if (up) { const place = { ...helper.place }; delete place[up.dataset.hunplace]; helper.place = place; helper.autoEnemy = true; return renderLive(true); }
  const pk = e.target.closest('[data-hpick]');
  if (pk) { helper.enemy = Number(pk.dataset.hpick); helper.autoEnemy = false; return renderLive(true); }

});
// the lane table: drag an enemy onto another lane (you saw him hover a support before, say)
$('liveBody').addEventListener('dragstart', e => {
  const f = e.target.closest && e.target.closest('[data-hfoe]');
  if (!f) return;
  helper.dragging = { champ: +f.dataset.hfoe, from: f.closest('[data-hrole]').dataset.hrole };
  e.dataTransfer.effectAllowed = 'move';
  try { e.dataTransfer.setData('text/plain', f.dataset.hfoe); } catch { /* the drag goes on without */ }
  f.classList.add('dragging');
});
const laneDropClear = () => document.querySelectorAll('.h-lane.drop').forEach(x => x.classList.remove('drop'));
$('liveBody').addEventListener('dragover', e => {
  const row = helper.dragging && e.target.closest('[data-hrole]');
  if (!row) return;
  e.preventDefault();
  if (!row.classList.contains('drop')) { laneDropClear(); row.classList.add('drop'); }
});
$('liveBody').addEventListener('drop', e => {
  const row = helper.dragging && e.target.closest('[data-hrole]');
  if (!row) return;
  e.preventDefault();
  const { champ, from } = helper.dragging;
  helper.dragging = null;
  if (row.dataset.hrole !== from) lanePlace(champ, row.dataset.hrole, from);
  renderLive(true);
});
$('liveBody').addEventListener('dragend', () => { if (!helper.dragging) return; helper.dragging = null; laneDropClear(); renderLive(true); });
$('liveBody').addEventListener('change', e => {
  if (e.target.id === 'hAdd' && e.target.value.trim()) {
    const c = champByName(e.target.value);
    if (!c) return toast(t('live.unknownChamp'), true);
    if (!pool().includes(c.id)) savePool([...pool(), c.id]);
    e.target.value = '';
    renderLive(true);
    $('hAdd') && $('hAdd').focus();
  }
  if (e.target.id === 'hEnemy') {
    helper.autoEnemy = false;
    const c = champByName(e.target.value);
    if (e.target.value.trim() && !c) return toast(t('live.unknownChamp'), true);
    helper.enemy = c ? c.id : 0;
    e.target.value = e.target.defaultValue;
    renderLive(true);
  }
  // in champ select with an assigned position: for this one only (a swap with a teammate)
  if (e.target.id === 'hLane' && csLane()) { helper.lane = e.target.value; renderLive(true); }
  else if (e.target.id === 'hLane') { S.settings = { ...S.settings, lane: e.target.value, laneChosen: true }; api.setSetting('lane', e.target.value); api.setSetting('laneChosen', true); renderLive(); }
});

$('mmFix').onclick = async () => {
  const r = await api.fixMismatch();
  if (r && r.ok) toast(t('mm.started'));
  else if (r && r.risky) toast(t('mm.later'), true);
};

// ---------- after every render ----------
window.afterRender = () => {
  applyTheme();
  $('aaToggle').checked = !!(S.settings && S.settings.autoAccept);
  if (view === 'accounts') renderDetail();
};
applyTheme();

// "What's new" once after an update (renderer.js has the state by then)
// the first state can arrive before this file is loaded: draw once more (detail panel)
stateReady.then(() => { render(); setTimeout(firstStart, 400); });

// first start: asked once whether Rift Switch should start with Windows (nothing is switched on
// without asking); then "What's new" as usual
function firstStart() {
  if (!S.settings || S.locked || S.settings.askedStart || !S.version) return notesOnce();
  $('startBox').hidden = false;
}
$('startBox').addEventListener('click', e => {
  const b = e.target.closest('[data-first]');
  if (!b) return;
  const how = b.dataset.first;
  $('startBox').hidden = true;
  S.settings = { ...S.settings, askedStart: true, autostart: how !== 'no', startMinimized: how === 'tray' };
  api.setSetting('autostart', how !== 'no');
  api.setSetting('startMinimized', how === 'tray');
  api.setSetting('askedStart', true);
  render();
  if (how !== 'no') toast(t(how === 'tray' ? 'first.doneTray' : 'first.doneWindow'));
});

// ---------- "Load": one action everywhere (collection, mastery, panel, overview) ----------
// Everything the client has for the signed-in account at once: collection, mastery, ranks and
// new games. All Load buttons show the same run (S.loading); a second press starts nothing new.
const LOAD_ICON = '<svg viewBox="0 0 24 24"><path d="M12 4v11M7 10l5 5 5-5M5 20h14"/></svg>';
let loadBarTimer = null;
function loadBtnState(forId) {
  const live = S.live || {}, L = S.loading;
  const me = S.accounts.find(a => a.puuid === live.puuid);
  if (L && typeof L === 'object') {
    // the bar only after a second: short runs just say what they do
    const long = Date.now() - (L.since || 0) > 1000;
    const part = L.total ? L.done / L.total : 0;
    const pct = Math.round(Math.min(1, ((L.n || 1) - 1 + part) / (L.of || 4)) * 100);
    return { off: true, label: t('load.progress', { step: t('load.step.' + L.step), n: L.n || 1, of: L.of || 4 }), pct: long ? pct : null,
      tip: L.step === 'games' && L.total ? t('load.games', { done: L.done, total: L.total }) : '' };
  }
  if (forId && forId !== live.puuid) return { off: true, label: t('load.next'), tip: t('load.nextTip') };
  if (!live.clientUp || !me) return { off: true, label: t('load.btn'), tip: t('load.closed') };
  return { off: false, label: t('load.btn'), tip: t('load.tip', { name: dispName(me) }) };
}
function refreshLoadBtns() {
  for (const b of document.querySelectorAll('[data-loadall]')) {
    const s = loadBtnState(b.dataset.loadall);
    b.disabled = s.off;
    b.title = s.tip;
    b.classList.toggle('loading', s.pct != null);
    b.innerHTML = `${LOAD_ICON}<span>${esc(s.label)}</span>${s.pct != null ? `<i class="lb-bar" style="width:${s.pct}%"></i>` : ''}`;
  }
  // a run under a second shows no bar: look again when the second is over
  clearTimeout(loadBarTimer);
  const L = S.loading;
  if (L && typeof L === 'object') loadBarTimer = setTimeout(refreshLoadBtns, Math.max(50, 1050 - (Date.now() - (L.since || 0))));
}
async function runLoadAll() {
  if (S.loading) return;
  const r = await api.loadAll();
  if (r && r.ok) return toast(t('load.done', { champs: r.champs, skins: r.skins, games: r.games }));
  const why = r && r.why;
  if (why === 'running') return;
  toast(t(why === 'inGame' ? 'load.inGame' : why === 'busy' ? 'load.busy' : 'load.closed'), true);
}
document.addEventListener('click', e => {
  const b = e.target.closest('[data-loadall]');
  if (b && !b.disabled) runLoadAll();
});
api.onState(() => refreshLoadBtns());
