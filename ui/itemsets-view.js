// Tools → For every account → Item sets: League keeps item sets per account; a shared list is taken
// from the account League is open on and put onto every account when it signs in – and right away
// onto the open account ("every account gets them" on; by a click otherwise). One card: the shared
// sets, the box, "apply now"; single accounts and "own sets back" are folded under "More".
// The account's own sets stay; its original list is kept and comes back with one click.
// The background part: src-tauri/src/itemsets.rs (call 'is').
let iss = { data: null, busy: false, live: null, ask: 0, more: false };

// Tools shows both cards side by side (one under the other in a narrow window): game settings, item sets
function loadAcctCards() {
  if (typeof loadGs === 'function') loadGs();
  loadIs();
}

async function loadIs() {
  const n = ++iss.ask;
  if (!iss.data) renderIs();
  const r = await api.is('get');
  if (n !== iss.ask || !r || !Array.isArray(r.sets)) return;
  iss.data = { ...r, off: r.off || [], originals: r.originals || [] };
  iss.live = (S.live && S.live.puuid) + '|' + (S.live && S.live.phase);
  renderIs();
}

const isChamps = ids => {
  const l = Array.isArray(ids) ? ids.filter(Boolean) : [];
  if (!l.length) return `<span class="is-any">${esc(t('is.anyChamp'))}</span>`;
  return l.slice(0, 4).map(id => `<img src="${champIcon(id)}" alt="" title="${esc(((typeof champById === 'function' && champById(id)) || {}).name || '')}">`).join('')
    + (l.length > 4 ? `<span class="is-any">+${l.length - 4}</span>` : '');
};

function renderIs() {
  const box = $('isBox');
  if (!box) return;
  const head = `<div class="gs-head"><h2>${esc(t('is.title'))}</h2><p class="fine">${esc(t('is.intro'))}</p></div>`;
  const d = iss.data;
  if (!d) { box.innerHTML = head + `<div class="gs-status loading"><i></i>${esc(t('live.loading'))}</div>`; return; }
  const status = d.me ? `<div class="gs-status ok"><i></i>${esc(t('is.on', { acc: gsAccName(d.me) }))}</div>`
    : `<div class="gs-status"><i></i>${esc(t('is.why.' + (d.why || 'noClient')))}</div>`;
  const shared = d.sets.length ? d.sets.map(s => `<div class="is-set" data-isuid="${esc(s.uid)}">
      <span class="is-ch">${isChamps(s.champs)}</span>
      <span class="is-t"><b>${esc(s.title || '–')}</b><small>${esc(t('is.from', { acc: gsAccName(s.from), date: s.at ? gsWhen(s.at) : '–' }))}</small></span>
      ${d.me && s.here ? `<span class="gs-diff same" title="${esc(t('is.hereT', { acc: gsAccName(d.me) }))}">✓ ${esc(t('is.here'))}</span>` : ''}
      <button class="gs-x" data-is="drop" title="${esc(t('is.dropT'))}">×</button></div>`).join('')
    : `<p class="fine">${esc(t('is.none'))}</p>`;
  // the signed-in account's sets that aren't shared yet: one click each
  const own = d.me && d.own && d.own.length ? `<div class="gs-h"><h4>${esc(t('is.ownTitle', { acc: gsAccShort(d.me) }))}</h4></div>
    <div class="is-list">${d.own.map(s => `<div class="is-set own" data-isuid="${esc(s.uid)}">
      <span class="is-ch">${isChamps(s.champs)}</span><span class="is-t"><b>${esc(s.title || '–')}</b></span>
      <button class="btn small" data-is="take">＋ ${esc(t('is.take'))}</button></div>`).join('')}</div>` : '';
  const accs = S.accounts.filter(a => !a.placeholder && a.region !== 'PBE');
  const rows = accs.map(a => `<label class="is-acc${a.puuid === d.me ? ' me' : ''}">
      <input type="checkbox" data-isoff="${esc(a.puuid)}"${d.off.includes(a.puuid) ? '' : ' checked'}${d.all ? '' : ' disabled'}>
      <span class="gs-an" title="${esc(fullName(a))}">${esc(dispName(a))}</span>
      <span class="gs-bn">${d.originals.includes(a.puuid) ? esc(t('is.origKept')) : ''}</span></label>`).join('');
  const dis = d.me ? '' : ' disabled';
  const left = accs.filter(a => d.off.includes(a.puuid)).length;
  // one card: the shared sets (take more from the open account), every account gets them – the
  // single accounts and the own sets back under "More"
  box.innerHTML = head + status + `
    <div class="gs-main">
      <div class="gs-h"><h3>${esc(t('is.shared'))}${d.sets.length ? ` <small>${d.sets.length}</small>` : ''}</h3>
        <button class="btn small" data-is="takeAll"${dis} title="${esc(t('is.takeAllT'))}">＋ ${esc(d.me ? t('is.takeAllFrom', { acc: gsAccShort(d.me) }) : t('is.takeAll'))}</button></div>
      <div class="is-list">${shared}</div>
      ${own}
      <label class="gs-check"><input type="checkbox" id="isAll"${d.all ? ' checked' : ''}>
        <span><b>${esc(t('is.allGet'))}</b><small>${esc(t('is.allT'))}</small></span></label>
      ${d.me && !(d.all && !d.off.includes(d.me)) ? `<div class="gs-row"><button class="btn gold" data-is="apply"${d.sets.length ? '' : ' disabled'}>${esc(t('is.applyNow', { acc: gsAccShort(d.me) }))}</button></div>` : ''}
      <p class="gs-safe">${esc(t('is.safe'))}</p>
    </div>
    <details class="gs-more"${iss.more ? ' open' : ''} data-ismore><summary>${esc(t('is.more'))}${left ? ` <small>${esc(t('is.leftOut', { n: left }))}</small>` : ''}</summary>
      <div class="gs-sec"><h4>${esc(t('gs.perAcc'))}</h4><p class="fine">${esc(t('is.perAccT'))}</p><div class="gs-accs">${rows}</div></div>
      ${d.me && d.original ? `<div class="gs-sec"><h4>${esc(t('is.restore'))}</h4><p class="fine">${esc(t('is.restoreT'))}</p>
        <button class="btn small" data-is="restore">${esc(t('is.restore'))}</button></div>` : ''}
    </details>`;
}

async function isDo(fn) {
  if (iss.busy) return;
  iss.busy = true;
  $('isBox').classList.add('busy');
  try { return await fn(); } finally { iss.busy = false; $('isBox').classList.remove('busy'); await loadIs(); }
}
const isFail = r => toast(t(r && r.why ? 'is.why.' + r.why : 'is.failed'), true);

document.addEventListener('click', async e => {
  const b = e.target.closest('#isBox [data-is]');
  if (!b || b.disabled || !iss.data) return;
  const act = b.dataset.is;
  const row = b.closest('[data-isuid]');
  const uid = row ? row.dataset.isuid : '';
  if (act === 'takeAll' || act === 'take') {
    return isDo(async () => { const r = await api.is('take', act === 'take' ? uid : ''); if (r && r.ok) toast(t('is.taken', { n: r.n })); else isFail(r); });
  }
  if (act === 'drop') {
    const s = iss.data.sets.find(x => x.uid === uid);
    if (!await confirmBox(t('is.dropQ', { name: (s && s.title) || '–' }), t('is.dropText'), t('is.drop'))) return;
    return isDo(() => api.is('drop', uid));
  }
  if (act === 'apply') {
    const acc = gsAccName(iss.data.me);
    return isDo(async () => { const r = await api.is('apply'); if (r && r.ok) toast(t(r.same ? 'is.same' : 'is.applied', { acc })); else isFail(r); });
  }
  if (act === 'restore') {
    if (!await confirmBox(t('is.restoreQ'), t('is.restoreText', { acc: gsAccName(iss.data.me) }), t('is.restore'))) return;
    return isDo(async () => { const r = await api.is('restore'); if (r && r.ok) toast(t('is.restored')); else isFail(r); });
  }
});
document.addEventListener('change', e => {
  if (!iss.data) return;
  if (e.target.id === 'isAll') {
    const on = e.target.checked;
    iss.data.all = on;
    renderIs();
    return isDo(() => api.is('all', on));
  }
  const off = e.target.closest('[data-isoff]');
  if (off) {
    const id = off.dataset.isoff, out = !off.checked;
    iss.data.off = out ? [...iss.data.off, id] : iss.data.off.filter(x => x !== id);
    return isDo(() => api.is('off', id, out));
  }
});
// "More" stays open or shut across redraws
document.addEventListener('toggle', e => { if (e.target.matches && e.target.matches('#isBox [data-ismore]')) iss.more = e.target.open; }, true);
// a sign-in, a game starting or ending: what can be done changes
api.onState(s => {
  if (view !== 'tools' || iss.busy) return;
  const now = (s.live && s.live.puuid) + '|' + (s.live && s.live.phase);
  if (now !== iss.live) loadIs();
});
api.onIsChanged(() => { if (view === 'tools') loadIs(); });
