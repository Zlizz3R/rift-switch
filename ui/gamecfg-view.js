// Tools → Game settings: mouse speed, minimap, interface, sound and hotkeys once – on every account.
// Profiles are saved from the account League is signed in with and put onto it (by a click, or by
// themselves at sign-in: one profile for all accounts – set there, it goes onto every account – and
// then per account "off" or another one).
// Before anything is written the account's settings are kept as a backup; its first one (the
// original) always stays – a shared account gets its own settings back with one click.
// The background part: src-tauri/src/gamecfg.rs (call 'gs').
const GS_PARTS = ['interface', 'gameplay', 'sound', 'hotkeys'];
let gs = { data: null, busy: false, live: null, ask: 0, held: false };

const gsAcc = id => S.accounts.find(a => a.puuid === id);
const gsAccName = id => { const a = gsAcc(id); return a ? fullName(a) : t('gs.unknownAcc'); };
// on a button: the name alone (the streamer alias while that is on)
const gsAccShort = id => { const a = gsAcc(id); return a ? dispName(a) : t('gs.unknownAcc'); };
const gsWhen = ts => new Date(ts).toLocaleString(locale(), { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' });

// only the newest answer is drawn: 'get' reads League's settings and can take a moment, an older
// one coming back late would show a choice that was changed since
async function loadGs() {
  const n = ++gs.ask;
  if (!gs.data) renderGs();
  const r = await api.gs('get');
  if (n !== gs.ask || !r || !Array.isArray(r.profiles)) return;
  gs.data = { ...r, auto: r.auto || {}, backups: r.backups || {} };
  gs.live = (S.live && S.live.puuid) + '|' + (S.live && S.live.phase);
  renderGs();
}

function gsStatus(d) {
  if (d.me) return `<div class="gs-status ok"><i></i>${esc(t('gs.on', { acc: gsAccName(d.me) }))}</div>`;
  return `<div class="gs-status"><i></i>${esc(t('gs.why.' + (d.why || 'noClient')))}</div>`;
}

function gsProfileHtml(p, me) {
  const diff = p.diff == null ? '' : p.diff === 0
    ? `<span class="gs-diff same">${esc(t('gs.same'))}</span>`
    : `<span class="gs-diff" title="${esc(t('gs.diffT'))}">${esc(t('gs.diff', { n: p.diff }))}</span>`;
  const parts = GS_PARTS.map(k => `<button class="chip${p.parts.includes(k) ? ' on' : ''}" data-gspart="${k}" title="${esc(t('gs.part.' + k + 'T'))}">${esc(t('gs.part.' + k))}</button>`).join('');
  const dis = me ? '' : ' disabled';
  return `<div class="gs-prof" data-gsid="${esc(p.id)}">
    <div class="gs-p-top"><b>${esc(p.name)}</b><button class="gs-ren" data-gs="rename" title="${esc(t('gs.rename'))}">✎</button>${diff}</div>
    <div class="fine">${esc(t('gs.from', { acc: gsAccName(p.from), date: gsWhen(p.at) }))}</div>
    <div class="gs-parts">${parts}</div>
    <div class="gs-acts">
      <button class="btn small gold" data-gs="apply"${dis} title="${esc(t('gs.applyT'))}">${esc(me ? t('gs.applyTo', { acc: gsAccShort(me) }) : t('gs.apply'))}</button>
      <button class="btn small" data-gs="update"${dis} title="${esc(t('gs.updateT'))}">${esc(me ? t('gs.updateFrom', { acc: gsAccShort(me) }) : t('gs.update'))}</button>
      <button class="btn small" data-gs="delete">${esc(t('common.delete'))}</button>
    </div></div>`;
}

function gsBackupLabel(b) {
  if (b.why === 'original') return t('gs.b.original');
  if (b.why === 'before') return t('gs.b.before', { name: b.name || '' });
  if (b.why === 'restore') return t('gs.b.restore');
  return t('gs.b.manual');
}

function renderGs() {
  const box = $('gsBox');
  if (!box) return;
  // a list open or in use is never swapped under the mouse (the pick would land on the old one);
  // drawn when it is left
  if (box.contains(document.activeElement) && document.activeElement.tagName === 'SELECT') { gs.held = true; return; }
  gs.held = false;
  const d = gs.data;
  // the first answer takes a moment (League's settings are read): the box is there at once, loading
  if (!d) {
    box.innerHTML = `<div class="gs-head"><h2>${esc(t('gs.title'))}</h2><p class="fine">${esc(t('gs.intro'))}</p></div>
      <div class="gs-status loading"><i></i>${esc(t('live.loading'))}</div>`;
    return;
  }
  const opts = (sel, first) => first + d.profiles.map(p => `<option value="${esc(p.id)}"${sel === p.id ? ' selected' : ''}>${esc(p.name)}</option>`).join('');
  const accs = S.accounts.filter(a => !a.placeholder && a.region !== 'PBE');
  // what each account gets: its own choice, else the one for every account
  const rows = accs.map(a => {
    const v = d.auto[a.puuid] || d.autoAll || 'none';
    const n = (d.backups[a.puuid] || []).length;
    const off = `<option value="none"${v === 'none' ? ' selected' : ''}>${esc(t('gs.off'))}</option>`;
    return `<div class="gs-acc${a.puuid === d.me ? ' me' : ''}"><span class="gs-an" title="${esc(fullName(a))}">${esc(dispName(a))}</span>
      <select data-gsauto="${esc(a.puuid)}">${opts(v, off)}</select>
      <span class="gs-bn" title="${esc(t('gs.backupsT'))}">${n ? esc(t('gs.nBackups', { n })) : ''}</span></div>`;
  }).join('');
  const mine = d.me ? (d.backups[d.me] || []) : [];
  const backups = !d.me ? `<p class="fine">${esc(t('gs.backupsSignIn'))}</p>`
    : (mine.length ? mine.map(b => `<div class="gs-bk${b.why === 'original' ? ' orig' : ''}" data-gsat="${b.at}">
        <span><b>${esc(gsBackupLabel(b))}</b><small>${esc(gsWhen(b.at))}</small></span>
        <button class="btn small" data-gs="restore">${esc(t('gs.restore'))}</button>
        ${b.why === 'original' ? '<i class="gs-x"></i>' : `<button class="gs-x" data-gs="drop" title="${esc(t('common.delete'))}">×</button>`}</div>`).join('')
      : `<p class="fine">${esc(t('gs.noBackups'))}</p>`);
  box.innerHTML = `<div class="gs-head"><h2>${esc(t('gs.title'))}</h2><p class="fine">${esc(t('gs.intro'))}</p></div>
    ${gsStatus(d)}
    <div class="gs-cols">
      <div class="gs-col">
        <div class="gs-h"><h3>${esc(t('gs.profiles'))}</h3><button class="btn small gold" data-gs="save"${d.me ? '' : ' disabled'}>${esc(d.me ? t('gs.saveFrom', { acc: gsAccShort(d.me) }) : t('gs.save'))}</button></div>
        ${d.profiles.length ? d.profiles.map(p => gsProfileHtml(p, d.me)).join('') : `<p class="fine">${esc(t('gs.noProfiles'))}</p>`}
      </div>
      <div class="gs-col">
        <div class="gs-h"><h3>${esc(t('gs.atLogin'))}</h3></div>
        <label class="gs-all"><span>${esc(t('gs.allGet'))}</span>
          <select data-gsauto="all">${opts(d.autoAll || '', `<option value="">${esc(t('gs.off'))}</option>`)}</select></label>
        <p class="fine">${esc(t('gs.atLoginT'))}</p>
        <div class="gs-accs">${rows}</div>
        <div class="gs-h"><h3>${esc(d.me ? t('gs.backupsOf', { acc: gsAccName(d.me) }) : t('gs.backups'))}</h3>
          ${d.me ? `<button class="btn small" data-gs="backup">${esc(t('gs.backupNow'))}</button>` : ''}</div>
        <div class="gs-bks">${backups}</div>
      </div>
    </div>`;
}

async function gsDo(fn) {
  if (gs.busy) return;
  gs.busy = true;
  $('gsBox').classList.add('busy');
  try { return await fn(); } finally { gs.busy = false; $('gsBox').classList.remove('busy'); await loadGs(); }
}
const gsFail = r => toast(t(r && r.why ? 'gs.why.' + r.why : 'gs.failed'), true);

document.addEventListener('click', async e => {
  const box = e.target.closest('#gsBox');
  if (!box || !gs.data) return;
  const part = e.target.closest('[data-gspart]');
  const card = e.target.closest('[data-gsid]');
  if (part && card) {
    const p = gs.data.profiles.find(x => x.id === card.dataset.gsid);
    const k = part.dataset.gspart;
    const parts = p.parts.includes(k) ? p.parts.filter(x => x !== k) : [...p.parts, k];
    if (!parts.length) return toast(t('gs.why.noParts'), true);
    return gsDo(() => api.gs('parts', p.id, parts));
  }
  const b = e.target.closest('[data-gs]');
  if (!b || b.disabled) return;
  const act = b.dataset.gs;
  const id = card && card.dataset.gsid;
  const prof = id && gs.data.profiles.find(x => x.id === id);
  if (act === 'save') {
    const name = await askText(t('gs.saveQ'), t('gs.namePh'), 40);
    if (name == null) return;
    return gsDo(async () => { const r = await api.gs('save', name, GS_PARTS); if (r && r.ok) toast(t('gs.saved')); else gsFail(r); });
  }
  if (act === 'rename') {
    const name = await askText(t('gs.rename'), prof.name, 40);
    if (!name) return;
    return gsDo(() => api.gs('rename', id, name));
  }
  if (act === 'apply') {
    return gsDo(async () => { const r = await api.gs('apply', id); if (r && r.ok) toast(t('gs.applied', { name: prof.name })); else gsFail(r); });
  }
  if (act === 'update') {
    if (!await confirmBox(t('gs.updateQ', { name: prof.name }), t('gs.updateText', { acc: gsAccName(gs.data.me) }), t('gs.update'))) return;
    return gsDo(async () => { const r = await api.gs('update', id); if (!(r && r.ok)) gsFail(r); });
  }
  if (act === 'delete') {
    if (!await confirmBox(t('gs.deleteQ', { name: prof.name }), t('gs.deleteText'), t('common.delete'))) return;
    return gsDo(() => api.gs('delete', id));
  }
  if (act === 'backup') {
    return gsDo(async () => { const r = await api.gs('backup'); if (r && r.ok) toast(t(r.same ? 'gs.backupSame' : 'gs.backedUp')); else gsFail(r); });
  }
  const at = Number((e.target.closest('[data-gsat]') || {}).dataset?.gsat);
  if (act === 'restore') {
    if (!await confirmBox(t('gs.restoreQ'), t('gs.restoreText'), t('gs.restore'))) return;
    return gsDo(async () => { const r = await api.gs('restore', at); if (r && r.ok) toast(t('gs.restored')); else gsFail(r); });
  }
  if (act === 'drop') return gsDo(() => api.gs('drop-backup', gs.data.me, at));
});
document.addEventListener('change', e => {
  const sel = e.target.closest('[data-gsauto]');
  if (!sel || !gs.data) return;
  // shown at once, whatever the background part takes
  const who = sel.dataset.gsauto, v = sel.value;
  // the choice for every account goes onto every account; one account keeps only what differs
  if (who === 'all') { gs.data.autoAll = v || null; gs.data.auto = {}; }
  else if (v === (gs.data.autoAll || 'none')) delete gs.data.auto[who];
  else gs.data.auto[who] = v;
  sel.blur();
  renderGs();
  // another action still running: this one waits its turn instead of being dropped
  (async () => {
    while (gs.busy) await new Promise(r => setTimeout(r, 50));
    gsDo(() => api.gs('auto', who, v));
  })();
});
document.addEventListener('focusout', e => {
  if (gs.held && e.target.tagName === 'SELECT' && e.target.closest('#gsBox')) setTimeout(renderGs, 0);
});
// a sign-in, a game starting or ending: what can be done changes
api.onState(s => {
  if (view !== 'tools' || gs.busy) return;
  const now = (s.live && s.live.puuid) + '|' + (s.live && s.live.phase);
  if (now !== gs.live) loadGs();
});
api.onGsChanged(() => { if (view === 'tools') loadGs(); });
