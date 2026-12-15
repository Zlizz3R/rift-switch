// Tools → Game settings: mouse speed, minimap, interface, sound and hotkeys once – on every account.
// One card: which settings (a profile or an account's latest; "＋ Save current" makes a profile),
// "Apply to <account>" now, and a box "apply at every sign-in". Everything else is folded under
// "More": single accounts (another source or "off" – shared accounts), the profiles, the backups.
// After every game Rift Switch keeps the account's settings by itself: they are its latest, and the
// profile it gets at sign-in takes what was changed in the game.
// Before anything is written the account's settings are kept as a backup; its first one (the
// original) always stays – a shared account gets its own settings back with one click.
// The background part: src-tauri/src/gamecfg.rs (call 'gs').
const GS_PARTS = ['interface', 'gameplay', 'sound', 'hotkeys'];
let gs = { data: null, busy: false, live: null, ask: 0, held: false, open: null, manual: '', more: false };

const gsAcc = id => S.accounts.find(a => a.puuid === id);
const gsAccName = id => { const a = gsAcc(id); return a ? fullName(a) : t('gs.unknownAcc'); };
// on a button: the name alone (the streamer alias while that is on)
const gsAccShort = id => { const a = gsAcc(id); return a ? dispName(a) : t('gs.unknownAcc'); };
const gsWhen = ts => new Date(ts).toLocaleString(locale(), { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' });
const GS_BIN = '<svg viewBox="0 0 24 24"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3"/></svg>';

// only the newest answer is drawn: 'get' reads League's settings and can take a moment, an older
// one coming back late would show a choice that was changed since
async function loadGs() {
  const n = ++gs.ask;
  if (!gs.data) renderGs();
  const r = await api.gs('get');
  if (n !== gs.ask || !r || !Array.isArray(r.profiles)) return;
  gs.data = { ...r, auto: r.auto || {}, backups: r.backups || {}, latest: r.latest || {} };
  gs.live = (S.live && S.live.puuid) + '|' + (S.live && S.live.phase);
  renderGs();
}

function gsStatus(d) {
  if (d.me) return `<div class="gs-status ok"><i></i>${esc(t('gs.on', { acc: gsAccName(d.me) }))}</div>`;
  return `<div class="gs-status"><i></i>${esc(t('gs.why.' + (d.why || 'noClient')))}</div>`;
}

// ---------- the sources: profiles and accounts ----------
const gsAccs = () => S.accounts.filter(a => !a.placeholder && a.region !== 'PBE');
// a source the background part knows: a profile, or an account whose settings were seen
function gsKnown(d, id) {
  if (!id) return false;
  if (id.startsWith('acc:')) return !!d.latest[id.slice(4)];
  return d.profiles.some(p => p.id === id);
}
function gsSrcName(d, id) {
  if (!id || id === 'none') return t('gs.off');
  const p = d.profiles.find(x => x.id === id);
  if (p) return p.name;
  if (id.startsWith('acc:')) return t('gs.srcAcc', { acc: gsAccShort(id.slice(4)) });
  return t('gs.off');
}
// the list itself: "off" (when it has one), the profiles with a bin, the accounts (one whose
// settings weren't seen yet can't be picked)
function gsDd(kind, d, sel, withOff) {
  const open = gs.open === kind;
  const item = (id, label, extra, dis, title) => `<div class="gs-dd-it${id === sel ? ' on' : ''}${dis ? ' dis' : ''}" data-gspick="${esc(id)}"${title ? ` title="${esc(title)}"` : ''}>
      <span class="gs-dd-n">${label}</span>${extra || ''}</div>`;
  const menu = !open ? '' : `<div class="gs-dd-menu" role="listbox">
      ${withOff ? item('', esc(t('gs.off'))) : ''}
      <div class="menu-label">${esc(t('gs.profiles'))}</div>
      ${d.profiles.length ? d.profiles.map(p => item(p.id, esc(p.name),
        `<button class="gs-dd-bin" data-gsbin="${esc(p.id)}" title="${esc(t('gs.binT'))}">${GS_BIN}</button>`)).join('')
        : `<div class="gs-dd-none">${esc(t('gs.noProfilesShort'))}</div>`}
      <div class="menu-label">${esc(t('gs.accounts'))}</div>
      ${gsAccs().map(a => {
        const at = d.latest[a.puuid];
        return item('acc:' + a.puuid, esc(dispName(a)) + `<small>${esc(at ? t('gs.seen', { date: gsWhen(at) }) : t('gs.notSeen'))}</small>`,
          '', !at, at ? fullName(a) : t('gs.notSeenT'));
      }).join('')}
    </div>`;
  return `<div class="gs-dd${open ? ' open' : ''}" data-gsdd="${kind}">
    <button class="gs-dd-btn" data-gsddbtn="${kind}" aria-haspopup="listbox" aria-expanded="${open}"><span>${esc(gsSrcName(d, sel))}</span><i>▾</i></button>${menu}</div>`;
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
  const head = `<div class="gs-head"><h2>${esc(t('gs.title'))}</h2><p class="fine">${esc(t('gs.intro'))}</p></div>`;
  // the first answer takes a moment (League's settings are read): the box is there at once, loading
  if (!d) { box.innerHTML = head + `<div class="gs-status loading"><i></i>${esc(t('live.loading'))}</div>`; return; }
  const pick = gsPick(d);
  const always = !!d.autoAll;
  // what each account gets at sign-in: like all, or its own choice
  const opts = (sel, first) => first + d.profiles.map(p => `<option value="${esc(p.id)}"${sel === p.id ? ' selected' : ''}>${esc(p.name)}</option>`).join('')
    + gsAccs().filter(a => d.latest[a.puuid]).map(a => `<option value="acc:${esc(a.puuid)}"${sel === 'acc:' + a.puuid ? ' selected' : ''}>${esc(t('gs.srcAcc', { acc: dispName(a) }))}</option>`).join('');
  const rows = gsAccs().map(a => {
    const v = d.auto[a.puuid] || d.autoAll || 'none';
    const n = (d.backups[a.puuid] || []).length;
    const off = `<option value="none"${v === 'none' ? ' selected' : ''}>${esc(t('gs.off'))}</option>`;
    return `<div class="gs-acc${a.puuid === d.me ? ' me' : ''}"><span class="gs-an" title="${esc(fullName(a))}">${esc(dispName(a))}</span>
      <select data-gsauto="${esc(a.puuid)}"${always ? '' : ' disabled'}>${opts(v, off)}</select>
      <span class="gs-bn" title="${esc(t('gs.backupsT'))}">${n ? esc(t('gs.nBackups', { n })) : ''}</span></div>`;
  }).join('');
  const own = Object.keys(d.auto).length;
  const mine = d.me ? (d.backups[d.me] || []) : [];
  const backups = !d.me ? `<p class="fine">${esc(t('gs.backupsSignIn'))}</p>`
    : (mine.length ? mine.map(b => `<div class="gs-bk${b.why === 'original' ? ' orig' : ''}" data-gsat="${b.at}">
        <span><b>${esc(gsBackupLabel(b))}</b><small>${esc(gsWhen(b.at))}</small></span>
        <button class="btn small" data-gs="restore">${esc(t('gs.restore'))}</button>
        ${b.why === 'original' ? '<i class="gs-x"></i>' : `<button class="gs-x" data-gs="drop" title="${esc(t('common.delete'))}">×</button>`}</div>`).join('')
      : `<p class="fine">${esc(t('gs.noBackups'))}</p>`);
  const applyOk = d.me && gsKnown(d, pick) && pick !== 'acc:' + d.me;
  // one card: which settings, apply them now, apply them at every sign-in – the rest under "More"
  box.innerHTML = head + gsStatus(d) + `
    <div class="gs-main">
      <div class="gs-row"><span class="gs-lab">${esc(t('gs.m.use'))}</span>${gsDd('pick', d, pick, false)}
        <button class="btn small" data-gs="save"${d.me ? '' : ' disabled'} title="${esc(d.me ? t('gs.saveFrom', { acc: gsAccShort(d.me) }) : t('gs.backupsSignIn'))}">＋ ${esc(t('gs.m.save'))}</button></div>
      <div class="gs-row"><button class="btn gold" data-gs="apply"${applyOk ? '' : ' disabled'} title="${esc(t('gs.applyT'))}">${esc(d.me ? t('gs.applyTo', { acc: gsAccShort(d.me) }) : t('gs.apply'))}</button></div>
      <label class="gs-check"><input type="checkbox" data-gsalways${always ? ' checked' : ''}${gsKnown(d, pick) || always ? '' : ' disabled'}>
        <span><b>${esc(t('gs.m.always'))}</b><small>${esc(t('gs.m.alwaysT'))}</small></span></label>
      <p class="gs-safe">${esc(t('gs.m.safe'))}</p>
    </div>
    <details class="gs-more"${gs.more ? ' open' : ''} data-gsmore><summary>${esc(t('gs.m.more'))}</summary>
      <div class="gs-sec"><h4>${esc(t('gs.perAcc'))}${own ? ` <small>${esc(t('gs.perAccN', { n: own }))}</small>` : ''}</h4>
        <p class="fine">${esc(t('gs.perAccT'))}</p><div class="gs-accs">${rows}</div></div>
      <div class="gs-sec"><h4>${esc(t('gs.editProfiles'))}${d.profiles.length ? ` <small>${d.profiles.length}</small>` : ''}</h4>
        ${d.profiles.length ? d.profiles.map(p => gsProfileHtml(p, d.me)).join('') : `<p class="fine">${esc(t('gs.noProfiles'))}</p>`}</div>
      <div class="gs-sec"><div class="gs-h"><h4>${esc(d.me ? t('gs.backupsOf', { acc: gsAccName(d.me) }) : t('gs.backups'))}</h4>
          ${d.me ? `<button class="btn small" data-gs="backup">${esc(t('gs.backupNow'))}</button>` : ''}</div>
        <div class="gs-bks">${backups}</div></div>
    </details>`;
}

// the settings picked in the card: the ones every account gets at sign-in while that is on, else
// the last pick (kept in this window), else the first profile
function gsPick(d) {
  if (d.autoAll && gsKnown(d, d.autoAll)) return d.autoAll;
  if (!gsKnown(d, gs.manual)) {
    let kept = '';
    try { kept = localStorage.getItem('rs.gsPick') || ''; } catch { /* no storage */ }
    gs.manual = gsKnown(d, kept) ? kept : ((d.profiles[0] && d.profiles[0].id) || '');
  }
  return gs.manual;
}

async function gsDo(fn) {
  if (gs.busy) return;
  gs.busy = true;
  $('gsBox').classList.add('busy');
  try { return await fn(); } finally { gs.busy = false; $('gsBox').classList.remove('busy'); await loadGs(); }
}
const gsFail = r => toast(t(r && r.why ? 'gs.why.' + r.why : 'gs.failed'), true);

// the choice for every account (or one account): shown at once, whatever the background part takes
function gsSetAuto(who, v) {
  const d = gs.data;
  // the choice for every account; single accounts keep their own (one equal to it goes)
  if (who === 'all') { d.autoAll = v || null; for (const k of Object.keys(d.auto)) if (d.auto[k] === v) delete d.auto[k]; }
  else if (v === (d.autoAll || 'none')) delete d.auto[who];
  else d.auto[who] = v;
  renderGs();
  // another action still running: this one waits its turn instead of being dropped
  (async () => {
    while (gs.busy) await new Promise(r => setTimeout(r, 50));
    gsDo(() => api.gs('auto', who, v));
  })();
}

async function gsDeleteProfile(id) {
  const prof = gs.data.profiles.find(x => x.id === id);
  if (!prof) return;
  if (!await confirmBox(t('gs.deleteQ', { name: prof.name }), t('gs.deleteText'), t('common.delete'))) return;
  return gsDo(() => api.gs('delete', id));
}

document.addEventListener('click', async e => {
  // a list open and the click outside it: it closes
  if (gs.open && !e.target.closest('.gs-dd')) { gs.open = null; if (gs.data) renderGs(); }
  const box = e.target.closest('#gsBox');
  if (!box || !gs.data) return;
  const ddBtn = e.target.closest('[data-gsddbtn]');
  if (ddBtn) { gs.open = gs.open === ddBtn.dataset.gsddbtn ? null : ddBtn.dataset.gsddbtn; return renderGs(); }
  const bin = e.target.closest('[data-gsbin]');
  if (bin) { e.stopPropagation(); gs.open = null; renderGs(); return gsDeleteProfile(bin.dataset.gsbin); }
  const pick = e.target.closest('[data-gspick]');
  if (pick) {
    if (pick.classList.contains('dis')) return;
    const kind = pick.closest('[data-gsdd]').dataset.gsdd, v = pick.dataset.gspick;
    gs.open = null;
    gs.manual = v;
    try { localStorage.setItem('rs.gsPick', v); } catch { /* no storage */ }
    // while every account gets the settings at sign-in, the new pick is what they get
    if (gs.data.autoAll) return gsSetAuto('all', v);
    return renderGs();
  }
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
    return gsDo(async () => { const r = await api.gs('save', name, GS_PARTS); if (r && r.ok) { toast(t('gs.saved')); gs.manual = r.id; } else gsFail(r); });
  }
  if (act === 'rename') {
    const name = await askText(t('gs.rename'), prof.name, 40);
    if (!name) return;
    return gsDo(() => api.gs('rename', id, name));
  }
  if (act === 'apply') {
    // the settings picked in the card
    const src = gsPick(gs.data);
    return gsDo(async () => { const r = await api.gs('apply', src); if (r && r.ok) toast(t('gs.applied', { name: gsSrcName(gs.data, src) })); else gsFail(r); });
  }
  if (act === 'update') {
    if (!await confirmBox(t('gs.updateQ', { name: prof.name }), t('gs.updateText', { acc: gsAccName(gs.data.me) }), t('gs.update'))) return;
    return gsDo(async () => { const r = await api.gs('update', id); if (!(r && r.ok)) gsFail(r); });
  }
  if (act === 'delete') return gsDeleteProfile(id);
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
// "More" stays open or shut across redraws
document.addEventListener('toggle', e => { if (e.target.matches && e.target.matches('#gsBox [data-gsmore]')) gs.more = e.target.open; }, true);
document.addEventListener('keydown', e => {
  if (e.key === 'Escape' && gs.open) { gs.open = null; renderGs(); }
});
document.addEventListener('change', e => {
  const al = e.target.closest('#gsBox [data-gsalways]');
  if (al && gs.data) return gsSetAuto('all', al.checked ? gsPick(gs.data) : '');
  const sel = e.target.closest('[data-gsauto]');
  if (!sel || !gs.data) return;
  sel.blur();
  gsSetAuto(sel.dataset.gsauto, sel.value);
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
