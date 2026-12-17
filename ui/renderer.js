const $ = id => document.getElementById(id);
const CDRAGON = 'https://raw.communitydragon.org/latest/plugins';
const iconUrl = id => `${CDRAGON}/rcp-be-lol-game-data/global/default/v1/profile-icons/${id}.jpg`;
// emblem of a tier; tiers the app doesn't know get no picture (transparent pixel)
const crestUrl = tier => (RankMath.TIERS.includes(tier)
  ? `${CDRAGON}/rcp-fe-lol-static-assets/global/default/images/ranked-mini-crests/${tier.toLowerCase()}.svg`
  : 'data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==');

const { TIERS, DIVS, APEX, DAY, rankScore } = RankMath;   // rankmath.js
// the ranked queues shown on tiles / in the profile: [key, label]
const QUEUES = [['solo', 'Solo/Duo'], ['flex', 'Flex'], ['r5', 'Ranked 5v5'], ['classic', 'Classic 5v5']];
const RISKY = ['ChampSelect', 'InProgress', 'GameStart', 'Reconnect', 'ReadyCheck'];

let S = { accounts: [], active: null, live: {}, pendingAdd: false, busy: false, settings: {} };
let menuFor = null;
let shownSaveError = null;

// Without focus (the game in front, or another app) the looping CSS animations stand still: the window
// paints without a GPU, and a looping dot made it repaint every frame even behind the game
// (measured in a game: a whole core with the window open, 0.3 % in the tray).
addEventListener('blur', () => document.documentElement.classList.add('still'));
addEventListener('focus', () => document.documentElement.classList.remove('still'));

// ---------- language ----------
const lang = () => (S.settings && S.settings.lang) || 'en';
const t = (key, vars) => I18N.t(lang(), key, vars);
const locale = () => I18N.LOCALES[lang()] || 'en-GB';
// unknown tiers (new modes) are shown as their own name, e.g. SALT -> Salt
const tierName = tier => (I18N.STRINGS.en['tier.' + tier] ? t('tier.' + tier) : String(tier || '').charAt(0) + String(tier || '').slice(1).toLowerCase());
let appliedLang = null;
// a further language's texts arrived (loaded when chosen): draw the page and the open view again
document.addEventListener('rs-lang', e => {
  if (e.detail !== lang()) return;
  appliedLang = null;
  render();
  if (typeof showView === 'function') showView(view);
});
// fills every data-i18n / data-i18n-title / data-i18n-ph element of the static page
function applyStaticTexts() {
  if (appliedLang === lang()) return;
  appliedLang = lang();
  document.documentElement.lang = appliedLang;
  // Arabic and Urdu: text runs right to left (the layout itself stays as it is)
  document.body.classList.toggle('rtl', ['ar', 'ur'].includes(appliedLang));
  document.title = t('app.name');
  document.querySelectorAll('[data-i18n]').forEach(el => (el.textContent = t(el.dataset.i18n)));
  document.querySelectorAll('[data-i18n-title]').forEach(el => (el.title = t(el.dataset.i18nTitle)));
  document.querySelectorAll('[data-i18n-ph]').forEach(el => (el.placeholder = t(el.dataset.i18nPh)));
  $('langSelect').value = appliedLang;
}

// ---------- what a tile shows (Customise tiles) ----------
const TILE_DEFAULTS = { icon: true, level: true, tag: true, note: true, lock: true, quick: true, loot: true, server: true, solo: true, flex: true, r5: false, classic: false,
  winrate: true, ranked: true, inactive: true, lastPlayed: false, wallet: false };
const TILE_GROUPS = [
  ['te.g.head', ['icon', 'level', 'tag', 'note', 'lock', 'quick', 'loot', 'server']],
  ['te.g.ranks', ['solo', 'flex', 'r5', 'classic', 'winrate']],
  ['te.g.extra', ['ranked', 'inactive', 'lastPlayed', 'wallet']],
];
const tileOpt = () => ({ ...TILE_DEFAULTS, ...((S.settings && S.settings.tile) || {}) });

// ---------- streamer mode: what's on screen may be seen by viewers ----------
const STREAM_DEFAULTS = { name: true, tag: true, icon: false, level: false, note: false, ranks: false, wallet: true, login: true };
const STREAM_KEYS = ['name', 'tag', 'icon', 'level', 'note', 'ranks', 'wallet', 'login'];
const streaming = () => !!(S.settings && S.settings.streamer);
const hides = k => streaming() && !!({ ...STREAM_DEFAULTS, ...((S.settings && S.settings.streamerHide) || {}) })[k];
// shown instead of the Riot name: the note (if visible), else "Account 3"
// Settings › In-game import: every account takes its game settings from one main account (gamecfg.rs
// "autoAll" = "acc:<puuid>"); the switch and the account beside it
// render() runs often (every live update): the game settings are asked only while the switch is on
// screen and at most every 30 s (asking goes through League's client), the list rebuilt only when the
// accounts change
let gsMainBusy = false, gsMainAt = 0, gsMainList = '';
async function renderGsMain(force) {
  const on = $('gsMainOn'), sel = $('gsMainAcc');
  if (!on || !sel || gsMainBusy || !$('settingsDrawer').classList.contains('open')) return;
  const accs = (S.accounts || []).filter(a => a.puuid);
  const list = accs.map(a => `<option value="${esc(a.puuid)}">${esc(dispName(a))}</option>`).join('');
  const cur = sel.value;
  if (list !== gsMainList) { gsMainList = list; sel.innerHTML = list; sel.value = cur; }
  if (!force && Date.now() - gsMainAt < 30000) return;
  gsMainAt = Date.now();
  gsMainBusy = true;
  try {
    const r = await api.gs('get');
    const src = (r && r.autoAll) || '';
    on.checked = src.startsWith('acc:');
    sel.value = on.checked ? src.slice(4) : cur || (accs[0] || {}).puuid || '';
  } finally { gsMainBusy = false; }
}
function gsMainSave() {
  const on = $('gsMainOn'), sel = $('gsMainAcc');
  api.gs('auto', 'all', on.checked && sel.value ? 'acc:' + sel.value : '').then(() => renderGsMain(true));
}
document.addEventListener('change', e => { if (e.target.id === 'gsMainOn' || e.target.id === 'gsMainAcc') gsMainSave(); });

function dispName(a) {
  const real = a.gameName === 'Gespeicherter Login' ? t('tile.savedLogin') : a.gameName;
  if (!hides('name') && !(a.placeholder && !a.tagLine && hides('login'))) return real;
  if (a.note && !hides('note')) return a.note;
  return t('stream.alias', { n: S.accounts.findIndex(x => x.puuid === a.puuid) + 1 });
}
const dispTag = a => (hides('tag') || hides('name') ? '' : a.tagLine || '');
const fullName = a => dispName(a) + (dispTag(a) ? '#' + dispTag(a) : '');

// phase of the League client as text; phases without a translation are shown readable
function phaseName(p) {
  const key = 'phase.' + (p || 'None');
  return I18N.STRINGS.en[key] ? t(key) : String(p || '').replace(/([a-z])([A-Z])/g, '$1 $2');
}

const decayInfo = a => RankMath.decayInfo(a, S.active);
function scoreToLabel(v) {
  const r = RankMath.scoreToRank(v);
  return r.plus ? tierName('MASTER') + '+' : tierName(r.tier) + ' ' + r.division;
}

// ---------- rendering ----------
function esc(s) { return String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c])); }
const num = n => (n == null ? '–' : n.toLocaleString(locale()));

// the placement games of an account's queue, written out ("Placements 2/5"), or '' (riot.rs placing_of)
const placingText = (a, q) => { const x = a && a.placing && a.placing[q]; return x ? t('rank.placing', { n: x.of - x.left, of: x.of }) : ''; };
// place: placingText of this queue – shown instead of "Unranked" while the placements run
function rankRow(label, r, showWr = true, place = '') {
  if (r && !TIERS.includes(r.tier) && !(r.wins + r.losses)) r = null;   // placeholder tier before placements
  if (!r) return `<div class="rank"><span class="ph"></span><div><div class="q">${label}</div><div class="t"><i>${esc(place || t('tile.unranked'))}</i></div></div></div>`;
  const div = APEX.includes(r.tier) ? '' : ' ' + r.division;
  const head = `<img src="${crestUrl(r.tier)}" alt="">
    <div><div class="q">${label}</div><div class="t">${tierName(r.tier)}${div} <i>· ${r.lp} LP</i></div></div>`;
  if (!showWr) return `<div class="rank">${head}</div>`;
  if (r.wl === false) {
    return `<div class="rank" title="${esc(t('tile.wlUnknown'))}">${head}<div class="wr"><b>–</b>${t('tile.wins', { n: r.wins })}</div></div>`;
  }
  const games = r.wins + r.losses;
  if (!games) return `<div class="rank">${head}</div>`;
  const wr = Stats.winPct(r.wins, games);
  const cls = wr >= 53 ? 'good' : wr <= 47 ? 'bad' : '';
  return `<div class="rank" title="${esc(t('tile.wlTitle', { w: r.wins, l: r.losses }) + (r.wlStale ? t('tile.wlStale') : ''))}">${head}
    <div class="wr"><b class="${cls}">${wr}%</b>${t('tile.games', { n: games })}</div></div>`;
}

const LOCK = '<svg viewBox="0 0 24 24"><rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></svg>';
const DOTS = '<svg viewBox="0 0 24 24"><circle cx="5" cy="12" r="1.3"/><circle cx="12" cy="12" r="1.3"/><circle cx="19" cy="12" r="1.3"/></svg>';
const EYE = '<svg viewBox="0 0 24 24"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>';
const EYE_OFF = '<svg viewBox="0 0 24 24"><path d="M3 3l18 18M10.6 5.1A9.8 9.8 0 0 1 12 5c6.4 0 10 7 10 7a17 17 0 0 1-3.2 4M6.6 6.6C3.7 8.4 2 12 2 12s3.6 7 10 7a9.6 9.6 0 0 0 5.4-1.6M9.9 9.9a3 3 0 0 0 4.2 4.2"/></svg>';
const CHEV = '<svg viewBox="0 0 24 24"><path d="M9 6l6 6-6 6"/></svg>';
const CHECK = '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><path d="M7.5 12.5l3 3 6-6.5"/></svg>';

const BOLT = '<svg viewBox="0 0 24 24"><path d="M13 2L4.5 13.5H11L10 22l8.5-11.5H12z"/></svg>';
// a saved sign-in this many days old may not sign in by itself any more (Riot's choice, not ours)
const QUICK_OLD_DAYS = 30;
// Quick-Switch: the saved sign-in swaps in and signs in by itself (sessions.rs quick_state)
function quickHtml(a, o) {
  if (!o.quick) return '';
  const q = a.quick || 'none';
  const until = a.hasCred && !a.credBroken ? ' ' + t('tile.quickCred') : '';
  if (q === 'ready') {
    const days = a.quickAt ? Math.floor((Date.now() - a.quickAt) / 86400000) : 0;
    if (days >= QUICK_OLD_DAYS) return `<span class="quick old" title="${esc(t('tile.quickOld', { n: days }) + until)}">${BOLT}</span>`;
    return `<span class="quick ready" title="${esc(t('tile.quickReady', { date: a.quickAt ? fmtDate(a.quickAt) : '–' }))}">${BOLT}</span>`;
  }
  return `<span class="quick off" title="${esc(t(q === 'broken' ? 'tile.quickBroken' : 'tile.quickNone') + until)}">${BOLT}</span>`;
}
// something in the loot runs out within LOOT_WARN_DAYS: a red "!" (rare – mostly event tokens);
// its hover text lists it, and what else waits there (chests, keys, key fragments)
const LOOT_WARN_DAYS = 30;
function lootHtml(a, o, now = Date.now()) {
  const l = o.loot && a.profile && a.profile.loot;
  if (!l || !Array.isArray(l.exp)) return '';
  const soon = l.exp.filter(e => e[1] > now && e[1] - now < LOOT_WARN_DAYS * 86400000);
  if (!soon.length) return '';
  const left = until => { const d = Math.floor((until - now) / 86400000); return d < 1 ? t('tile.lootToday') : t('tile.lootDays', { n: d }); };
  const todo = [[l.chests, 'tile.lootChest'], [l.keys, 'tile.lootKey'], [l.frags, 'tile.lootFrag']].filter(([n]) => n > 0).map(([n, k]) => (n === 1 ? t(k) : t(k + 's', { n })));
  const tip = [t('tile.lootT'), ...soon.map(([name, until, n]) => '• ' + t('tile.lootRow', { name, n: num(n), left: left(until) })),
    ...(todo.length ? [t('tile.lootTodo', { what: todo.join(' · ') })] : [])].join('\n');
  return `<span class="loot-warn" title="${esc(tip)}">!</span>`;
}
// the marks top right: loot running out, Quick-Switch, then Auto-login (password saved)
function lockHtml(a, o) {
  let lock = '';
  if (o.lock && a.credBroken) lock = `<span class="lock broken" title="${esc(t('tile.lockBroken'))}">${LOCK}</span>`;
  else if (o.lock && (a.hasCred || a.placeholder)) lock = `<span class="lock ready" title="${esc(t('tile.lockTitle'))}">${CHECK}</span>`;
  const quick = quickHtml(a, o), loot = lootHtml(a, o);
  return loot || quick || lock ? `<span class="marks">${loot}${quick}${lock}</span>` : '';
}

// only real penalties (same rule as riot.rs is_penalty)
const isPenalty = code => /leaver|ban|suspension|lockout|dodge|penalty|timed|lowpriority|ranked_restricted/i.test(code || '');
// "4:32", "2 h 05 min", or a date for long ones
function leftText(until) {
  const s = Math.max(0, Math.round((until - Date.now()) / 1000));
  if (s < 3600) return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0');
  if (s < 86400) return Math.floor(s / 3600) + ' h ' + String(Math.floor(s % 3600 / 60)).padStart(2, '0') + ' min';
  return t('pen.until', { date: new Date(until).toLocaleString(locale(), { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' }) });
}
// the penalty or queue wait of an account that runs out last (low priority queue, leaver lock, …)
function tilePenalty(a) {
  const now = Date.now();
  // the low priority queue has its own line (games / minutes per game), not a countdown
  const lowP = c => /lowpriority/i.test(c || '');
  const list = ((a.penalties && a.penalties.list) || []).filter(p => isPenalty(p.code) && !lowP(p.code) && (!p.until || p.until > now));
  const live = S.live || {};
  if (live.clientUp && live.puuid === a.puuid) for (const w of live.waits || []) if (w.until > now && !lowP(w.code)) list.push({ code: w.code || 'LowPriorityQueue', until: w.until });
  return list.sort((x, y) => (y.until || Infinity) - (x.until || Infinity))[0] || null;
}
// "2 games · 1 min each" (whatever is known)
function lowPrioText(lp) {
  const parts = [];
  if (lp.games) parts.push(t('pen.games', { n: lp.games }));
  if (lp.perGame) parts.push(t('pen.perGame', { m: Math.max(1, Math.round(lp.perGame / 60)) }));
  return parts.join(' · ');
}
function tilePenHtml(a) {
  const CLOCK = '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>';
  if (a.lowPrio) return `<div class="tile-pen" title="${esc(t('restrict.LowPriorityQueue'))}">${CLOCK}<span>${esc(t('pen.lowPrio'))}</span>${lowPrioText(a.lowPrio) ? `<b>${esc(lowPrioText(a.lowPrio))}</b>` : ''}</div>`;
  const p = tilePenalty(a);
  if (!p) return '';
  const left = p.until ? `<b data-until="${p.until}">${esc(p.until - Date.now() < 86400000 ? t('pen.left', { t: leftText(p.until) }) : leftText(p.until))}</b>` : '';
  return `<div class="tile-pen" title="${esc(reasonText({ code: p.code, args: p.args }))}">
    <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg><span>${esc(t(/lowpriority/i.test(p.code) ? 'pen.lowPrio' : 'pen.short'))}</span>${left}</div>`;
}
// the PBE has no ranked queues: a test server box instead of two "Unranked"
function pbeHtml() {
  return `<div class="pbe-box"><svg viewBox="0 0 24 24"><path d="M9 3h6M10 3v6l-5 9a2 2 0 0 0 1.8 3h10.4a2 2 0 0 0 1.8-3l-5-9V3"/><path d="M7.5 15h9"/></svg>
    <div><b>${t('tile.pbeTitle')}</b><span>${t('tile.pbeText')}</span></div></div>`;
}

function tileHtml(a, o = tileOpt(), preview = false) {
  if (a.placeholder) return placeholderHtml(a, o);
  const pbe = a.region === 'PBE';
  const active = a.puuid === S.active;
  const p = a.profile || {};
  const extras = [];
  if (o.lastPlayed && a.lastPlayed) extras.push(`<span>${t('tile.lastPlayed', { ago: ago(a.lastPlayed) })}</span>`);
  const dc = o.inactive && !hides('ranks') ? decayInfo(a) : null;
  if (dc) extras.push(`<span class="decay${dc.days <= 3 ? ' bad' : dc.days <= 7 ? ' warn' : ''}" title="${esc(dc.est ? t('tile.decayEstT', { n: dc.bank }) : t('tile.decayT'))}">${
    (dc.days <= 0 ? t('tile.decayNow') : t(dc.est ? 'tile.decayEst' : 'tile.decayIn', { d: dc.days })) + (dc.q === 'Flex' ? ' (Flex)' : '')}</span>`);
  if (o.wallet && p.be != null && !hides('wallet')) extras.push(`<span><b class="be">${num(p.be)}</b> BE</span><span><b class="rp">${num(p.rp)}</b> RP</span>`);
  const draggable = !preview;
  const showLvl = o.level && !hides('level');
  const rk = o.ranked && !hides('ranks') ? rankedBlock(a) : '';
  return `<div class="tile ${active ? 'active' : ''}" data-id="${esc(a.puuid)}" draggable="${draggable}">
    ${active ? `<span class="badge">${t('tile.active')}</span>` : ''}
    ${o.server && a.region ? `<span class="srv${a.region === 'PBE' ? ' pbe' : ''}${active ? ' low' : ''}" title="${esc(t('tile.server'))}">${esc(regionLabel(a.region))}</span>` : ''}
    ${lockHtml(a, o)}
    <button class="more" data-more title="${esc(t('common.more'))}">${DOTS}</button>
    ${o.icon ? `<div class="avatar">
      ${a.iconId != null && !hides('icon') ? `<img src="${iconUrl(a.iconId)}" alt="">` : '<div class="ph"></div>'}
      ${showLvl && a.level ? `<span class="level">${a.level}</span>` : ''}
    </div>` : `<div class="no-avatar"></div>`}
    <div class="name" title="${esc(fullName(a))}">${esc(dispName(a))}${o.tag && dispTag(a) ? `<small>#${esc(dispTag(a))}</small>` : ''}</div>
    ${!o.icon && showLvl && a.level ? `<div class="lvl-line">Level ${a.level}</div>` : ''}
    ${o.note && !hides('note') ? `<div class="note" data-note>${esc(a.note || '')}</div>` : '<div data-note></div>'}
    ${preview ? '' : tilePenHtml(a)}
    ${rk}
    ${pbe ? (QUEUES.some(([k]) => o[k]) ? pbeHtml() : '') : hides('ranks') ? `<div class="stream-hidden">${t('stream.ranksHidden')}</div>` : rk && !QUEUES.some(([k]) => o[k] && a[k]) ? '' : QUEUES.some(([k]) => o[k]) ? `<div class="ranks">${QUEUES.filter(([k]) => o[k]).map(([k, n]) => rankRow(n, a[k], o.winrate, placingText(a, k))).join('')}</div>` : ''}
    ${extras.length ? `<div class="tile-extra">${extras.join('')}</div>` : ''}
  </div>`;
}

// masked login names (no Riot ID given): revealed on demand, never stored in plain text
const revealed = new Map();
function placeholderHtml(a, o = tileOpt()) {
  const masked = !a.tagLine && !a.credBroken && !hides('login') && !hides('name');
  const shown = masked && revealed.has(a.puuid);
  const label = dispName(a);
  const nameHtml = masked
    ? `<span class="masked">${esc(shown ? revealed.get(a.puuid) : label)}</span><button class="reveal" data-reveal title="${esc(shown ? t('tile.hideLogin') : t('tile.showLogin'))}">${shown ? EYE_OFF : EYE}</button>`
    : `${esc(label)}${dispTag(a) ? `<small>#${esc(dispTag(a))}</small>` : ''}`;
  return `<div class="tile pending" data-id="${esc(a.puuid)}" draggable="true">
    <span class="badge new">${t('tile.new')}</span>
    ${lockHtml(a, o)}
    <button class="more" data-more title="${esc(t('common.more'))}">${DOTS}</button>
    <div class="avatar"><div class="ph q">?</div></div>
    <div class="name${masked ? ' with-eye' : ''}">${nameHtml}</div>
    <div class="note" data-note>${hides('note') ? '' : esc(a.note || '')}</div>
    <div class="first-login">
      <svg viewBox="0 0 24 24"><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4M10 17l5-5-5-5M15 12H3"/></svg>
      <b>${t('tile.notLoggedIn')}</b>
      <span>${t('tile.firstLogin')}</span>
    </div>
  </div>`;
}

async function toggleReveal(id) {
  if (revealed.has(id)) revealed.delete(id);
  else { const u = await api.getCredUser(id); if (u) revealed.set(id, u); }
  render();
}

// ---------- categories ----------
let renameCat = null;      // category whose name is being edited
let dragging = false;
const cats = () => S.categories || [];
const catOf = a => (a.category && cats().some(c => c.id === a.category)) ? a.category : '';

// how the accounts are shown: big tiles, small tiles, or one row each
const layout = () => (S.settings && S.settings.layout) || 'tiles';
// one account as a row of the list view (the same .tile class: clicks, menus, dragging and picking work alike)
function rowRank(r, place = '') {
  if (r && !TIERS.includes(r.tier) && !(r.wins + r.losses)) r = null;
  if (!r) return `<span class="r-cell un">${esc(place || t('tile.unranked'))}</span>`;
  const games = r.wins + r.losses, wr = r.wl !== false ? Stats.winPct(r.wins, games) : null;
  return `<span class="r-cell"><img src="${crestUrl(r.tier)}" alt=""><b>${tierName(r.tier)}${APEX.includes(r.tier) ? '' : ' ' + r.division}</b> <i>${r.lp} LP</i>${wr != null ? ` <em class="${wr >= 53 ? 'good' : wr <= 47 ? 'bad' : ''}">${wr} %</em>` : ''}</span>`;
}
function rowHtml(a, o = tileOpt()) {
  const active = a.puuid === S.active;
  const p = a.profile || {};
  const pen = tilePenHtml(a);
  const cells = [];
  if (o.server) cells.push(`<span class="c-srv${a.region === 'PBE' ? ' pbe' : ''}">${esc(regionLabel(a.region))}</span>`);
  if (a.placeholder) cells.push(`<span class="c-first">${t('tile.notLoggedIn')}</span>`);
  else if (hides('ranks')) cells.push(`<span class="c-first">${t('stream.ranksHidden')}</span>`);
  else for (const [k] of QUEUES.filter(([k]) => o[k])) cells.push(`<span class="c-rank" title="${esc(QUEUES.find(q => q[0] === k)[1])}">${a.region === 'PBE' ? '' : rowRank(a[k], placingText(a, k))}</span>`);
  if (o.wallet && p.be != null && !hides('wallet')) cells.push(`<span class="c-wallet"><b class="be">${num(p.be)}</b> BE · <b class="rp">${num(p.rp)}</b> RP</span>`);
  if (o.lastPlayed) cells.push(`<span class="c-last">${a.lastPlayed ? esc(ago(a.lastPlayed)) : ''}</span>`);
  return `<div class="tile row ${active ? 'active' : ''}${a.placeholder ? ' pending' : ''}" data-id="${esc(a.puuid)}" draggable="true">
    ${o.icon ? `<span class="c-av">${a.iconId != null && !hides('icon') ? `<img src="${iconUrl(a.iconId)}" alt="">` : ''}${o.level && !hides('level') && a.level ? `<i>${a.level}</i>` : ''}</span>` : ''}
    <span class="c-name"><b title="${esc(fullName(a))}">${esc(dispName(a))}${o.tag && dispTag(a) ? `<small>#${esc(dispTag(a))}</small>` : ''}</b>${active ? `<span class="badge">${t('tile.active')}</span>` : ''}
      ${o.note && !hides('note') && a.note ? `<span class="note" data-note>${esc(a.note)}</span>` : '<span data-note></span>'}</span>
    ${pen ? `<span class="c-pen">${pen}</span>` : ''}
    ${cells.join('')}
    ${lockHtml(a, o)}
    <button class="more" data-more title="${esc(t('common.more'))}">${DOTS}</button>
  </div>`;
}
function gridHtml(cat, list) {
  const lay = layout();
  return `<div class="grid ${lay}" data-cat="${esc(cat)}">${list.length ? list.map(a => (lay === 'list' ? rowHtml(a) : tileHtml(a))).join('')
    : `<div class="cat-empty">${t('cat.dropHere')}</div>`}</div>`;
}
function sectionHtml(c, list) {
  const nameHtml = renameCat === c.id
    ? `<input class="cat-input" data-cat-input maxlength="32" value="${esc(c.name)}">`
    : `<span class="cat-name" data-cat-name title="${esc(t('cat.rename'))}">${esc(c.name)}</span>`;
  return `<section class="cat${c.collapsed ? ' collapsed' : ''}" data-cat="${esc(c.id)}">
    <div class="cat-head">
      <button class="chev" data-cat-toggle title="${esc(c.collapsed ? t('cat.expand') : t('cat.collapse'))}">${CHEV}</button>
      ${nameHtml}<span class="cat-count">${list.length}</span>
      <span class="cat-line"></span>
      <button class="cat-more" data-cat-more title="${esc(t('cat.menu'))}">${DOTS}</button>
    </div>
    ${c.collapsed ? '' : gridHtml(c.id, list)}
  </section>`;
}
function renderBoard() {
  const accs = sortList(filterList(S.accounts));
  const searching = !!$('search').value.trim();
  if (searching && !accs.length) { $('board').innerHTML = `<div class="no-hits">${t('noHits')}</div>`; return; }
  if (!cats().length) { $('board').innerHTML = accs.length ? gridHtml('', accs) : ''; return; }
  const loose = accs.filter(a => !catOf(a));
  // tiles without a category come first, above all categories
  $('board').innerHTML = ((loose.length || dragging) ? `<section class="cat loose" data-cat="">
        <div class="cat-head"><span class="cat-name plain">${t('cat.none')}</span><span class="cat-count">${loose.length}</span><span class="cat-line"></span></div>
        ${gridHtml('', loose)}</section>` : '')
    + cats().filter(c => !searching || accs.some(a => catOf(a) === c.id))
      .map(c => sectionHtml(c, accs.filter(a => catOf(a) === c.id))).join('');
  const inp = document.querySelector('[data-cat-input]');
  if (inp) { inp.focus(); inp.select(); }
}
function finishRename(save) {
  const inp = document.querySelector('[data-cat-input]');
  const id = renameCat;
  renameCat = null;
  if (save && inp && id) api.catRename(id, inp.value); else render();
}
// order + category of every tile -> main process
function arrange(list) {
  S.accounts = list.map(x => Object.assign(S.accounts.find(a => a.puuid === x.puuid), { category: x.category || undefined }));
  render();
  api.arrange(list);
}
function moveTo(id, cat, beforeId) {
  const list = S.accounts.filter(a => a.puuid !== id).map(a => ({ puuid: a.puuid, category: catOf(a) }));
  let at = beforeId ? list.findIndex(x => x.puuid === beforeId) : -1;
  if (at < 0) {   // end of that category (or end of the list)
    let last = -1;
    list.forEach((x, i) => { if (x.category === cat) last = i; });
    at = last >= 0 ? last + 1 : list.length;
  }
  list.splice(at, 0, { puuid: id, category: cat });
  arrange(list);
}

// ---------- search, sorting ----------
function filterList(list) {
  const q = $('search').value.trim().toLowerCase();
  if (!q) return list;
  // old Riot IDs too: an account renamed outside the app is still found by its old name
  return list.filter(a => [a.gameName, a.tagLine, a.note, ...(a.oldNames || []).map(o => o.n)].some(x => (x || '').toLowerCase().includes(q)));
}
function queueScore(q) { return q ? rankScore(q) : -1; }
const sortMode = () => (S.settings && S.settings.sort) || 'level';
function sortList(list) {
  const mode = sortMode();
  const by = {
    level: (x, y) => (y.level || 0) - (x.level || 0) || queueScore(y.solo) - queueScore(x.solo),
    rank: (x, y) => queueScore(y.solo) - queueScore(x.solo),
    flex: (x, y) => queueScore(y.flex) - queueScore(x.flex),
    played: (x, y) => (y.lastPlayed || 0) - (x.lastPlayed || 0),
    name: (x, y) => (x.gameName || '').localeCompare(y.gameName || '', locale()),
  }[mode];
  return by ? [...list].sort(by) : list;
}

// ---------- dates, decay ----------
function ago(ts) {
  if (!ts) return t('common.unknown');
  const d = Math.floor((Date.now() - ts) / DAY);
  if (d <= 0) { const h = Math.floor((Date.now() - ts) / 3600000); return h <= 0 ? t('ago.now') : t('ago.hours', { n: h }); }
  return d === 1 ? t('ago.yesterday') : t('ago.days', { n: d });
}
function fmtDate(ts) { return ts ? new Date(ts).toLocaleDateString(locale(), { day: '2-digit', month: '2-digit', year: 'numeric' }) : '–'; }
// Diamond+ loses LP when inactive; warn after two weeks without a game
function decayWarning(a) {
  if (!a.solo || TIERS.indexOf(a.solo.tier) < TIERS.indexOf('DIAMOND') || !a.lastPlayed) return 0;
  const d = Math.floor((Date.now() - a.lastPlayed) / DAY);
  return d >= 14 ? d : 0;
}

// ---------- ranked readiness ----------
// Ranked needs level 30 and 20 owned champions. When the account was logged in,
// Riot's own answer (incl. bans, leaver locks …) is used on top.
const OWN_REASONS = ['PlayerMinLevelRestriction', 'PlayerAvailableChampionRestriction'];
function reasonText(x) {
  // a LeaverBuster message about the low priority queue reads like the queue wait itself
  if (/^LeaverBuster.*low/i.test(x.code || '')) x = { ...x, code: 'LowPriorityQueue' };
  const args = x.args || {};
  const n = args.playerMinLevelRestriction || args.playerAvailableChampionRestriction;
  const key = 'restrict.' + x.code;
  const known = I18N.STRINGS.en[key];
  const txt = known ? t(key, { n: n || (x.code === 'PlayerMinLevelRestriction' ? 30 : 20) })
    : String(x.code || '').replace(/Restriction$/, '').replace(/([a-z])([A-Z])/g, '$1 $2')
      + (Object.values(args).filter(v => /^\d+$/.test(String(v))).length ? ' (' + Object.values(args).filter(v => /^\d+$/.test(String(v))).join('/') + ')' : '');
  return txt + (x.until > Date.now() ? t('rk.until', { date: new Date(x.until).toLocaleString(locale(), { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' }) }) : '');
}
function rankedStatus(a) {
  // the PBE has no ranked queues at all: nothing to be "ready" for
  if (a.placeholder || a.level == null || a.region === 'PBE') return null;
  const champs = a.profile && a.profile.champs;
  const lvlOk = a.level >= 30;
  const chOk = champs == null ? null : champs >= 20;
  // older saved checks may still hold lobby ("Team…") reasons: they don't concern the account
  const clean = x => {
    if (!x) return x;
    // ("Unknown", "GameVersion…", "in a game": the client couldn't check – says nothing about the account)
    const reasons = (x.reasons || []).filter(r => !/^Team|^Unknown$|^GameVersion|^PlayerInGameRestriction$/.test(r.code || ''));
    return { ...x, reasons, ok: x.ok || reasons.length === 0 };
  };
  const rc = a.rankedCheck && Object.fromEntries(Object.entries(a.rankedCheck).map(([k, v]) => [k, k === 'at' ? v : clean(v)]));
  const ranked = QUEUES.some(([k]) => a[k]);
  // 10 normal Summoner's Rift games (new accounts); counted from the match history
  const normals = a.normals ? a.normals.count : null;
  // a rank or any ranked game in the history = unlocked; otherwise count recent normals
  const nOk = ranked || (a.normals && a.normals.hasRanked) ? true : normals == null ? null : normals >= 10;
  // Riot's check counts, unless level/champions have changed since (then our numbers are newer)
  const riotOnlyOwn = rc && rc.solo && rc.solo.reasons.every(x => OWN_REASONS.includes(x.code));
  let ready;
  if (rc && rc.solo && !(riotOnlyOwn && lvlOk && chOk)) ready = rc.solo.ok;
  else if (ranked) ready = true;     // already has a rank
  else ready = lvlOk && chOk !== false ? (chOk ? true : null) : false;
  if (ready !== false && nOk === false) ready = false;
  return { ready, lvlOk, chOk, nOk, normals, ranked, level: a.level, champs, rc };
}
function rankedBlock(a) {
  const st = rankedStatus(a);
  if (!st || st.ready !== false) return '';
  const bar = (v, max) => `<span class="bar"><i style="width:${Math.min(100, Math.round(100 * v / max))}%"></i></span>`;
  const extra = st.rc && st.rc.solo ? st.rc.solo.reasons.filter(x => !OWN_REASONS.includes(x.code)).map(reasonText) : [];
  return `<div class="rk-block" title="${esc(t('rk.title'))}">
    <div class="rk-title">${t('rk.notReady')}</div>
    ${st.lvlOk ? '' : `<div class="rk-row"><span>${t('rk.level')}</span>${bar(st.level, 30)}<b>${st.level}/30</b></div>`}
    ${st.chOk === false ? `<div class="rk-row"><span>${t('rk.champs')}</span>${bar(st.champs, 20)}<b>${st.champs}/20</b></div>` : ''}
    ${st.nOk === false ? `<div class="rk-row" title="${esc(t('rk.normalsNote'))}"><span>${t('rk.normals')}</span>${bar(st.normals, 10)}<b>${st.normals}/10</b></div>` : ''}
    ${extra.map(x => `<div class="rk-row warn">${esc(x)}</div>`).join('')}
  </div>`;
}
// ---------- open with ----------
// a server under every name: the key the client uses (EUNE, LA1, OC1 – what accounts store), the
// stats sites' short name (eune, lan, oce) and the platform id (eun1, la1, oc1 – u.gg). The
// background part sends the table (regions.rs, it also reads League's system.yaml for servers that
// come later); this copy is only for a window without it.
const REGIONS_KNOWN = { BR: 'br/br1', EUNE: 'eune/eun1', EUW: 'euw/euw1', JP: 'jp/jp1', KR: 'kr/kr', LA1: 'lan/la1', LA2: 'las/la2',
  ME1: 'me/me1', NA: 'na/na1', OC1: 'oce/oc1', RU: 'ru/ru', TR: 'tr/tr1', SG2: 'sg/sg2', PH2: 'ph/ph2', TH2: 'th/th2', TW2: 'tw/tw2',
  VN2: 'vn/vn2', PBE: 'pbe/pbe1' };
function regionInfo(code) {
  const R = String(code || '').trim().toUpperCase();
  const table = S.regions && Object.keys(S.regions).length ? S.regions
    : Object.fromEntries(Object.entries(REGIONS_KNOWN).map(([k, v]) => { const [web, platform] = v.split('/'); return [k, { web, platform, label: web.toUpperCase() }]; }));
  const hit = table[R] || Object.values(table).find(x => x.web.toUpperCase() === R || x.platform.toUpperCase() === R);
  if (hit) return hit;
  const low = R.toLowerCase().replace(/[^a-z0-9]/g, '') || 'euw';
  return { web: low, platform: low, label: R || 'EUW' };
}
const regionLabel = code => (code ? regionInfo(code).label : '');
function siteUrl(a, site) {
  const reg = regionInfo(a.region || 'EUW');
  const r = reg.web;
  const id = encodeURIComponent(a.gameName + '-' + a.tagLine);
  const low = id.toLowerCase();
  return {
    opgg: `https://op.gg/lol/summoners/${r}/${id}`,
    poro: `https://porofessor.gg/live/${r}/${low}`,
    log: `https://www.leagueofgraphs.com/summoner/${r}/${id}`,
    moba: `https://mobalytics.gg/lol/profile/${r}/${low}/overview`,
    ugg: `https://u.gg/lol/profile/${reg.platform}/${low}/overview`,
  }[site];
}
function openSite(a, site) { const u = siteUrl(a, site); if (u) api.openExternal(u); }

// ---------- sites, the LP chart ----------
const CHAMP_ICON = id => `${CDRAGON}/rcp-be-lol-game-data/global/default/v1/champion-icons/${id}.png`;
const SITES = [['opgg', 'op.gg'], ['poro', 'Porofessor'], ['log', 'League of Graphs'], ['moba', 'Mobalytics'], ['ugg', 'u.gg']];

// LP estimate: from the oldest real data point (or the current rank) walk back through
// the ranked games we have seen: every win was about +20 LP, every loss about -20 LP.
function lpEstimate(a, games, history) {
  const est = {};
  for (const key of ['solo', 'flex']) {
    const first = (history || []).find(e => e[key]);
    const anchor = first ? { t: first.t, v: rankScore(first[key]) } : a[key] ? { t: Date.now(), v: rankScore(a[key]) } : null;
    if (!anchor) continue;
    const older = (games || []).filter(g => g.q === key && g.t < anchor.t).sort((x, y) => y.t - x.t);
    if (!older.length) continue;
    const pts = [anchor];
    let v = anchor.v;
    for (const g of older) { v -= g.win ? 20 : -20; pts.push({ t: g.t, v }); }
    est[key] = pts.reverse();
  }
  return est;
}

function historyChart(h, est = {}, small = false) {
  const pts = (h || []).filter(e => e.solo || e.flex);
  const series = {};
  for (const key of ['solo', 'flex']) {
    series[key] = { rec: pts.filter(e => e[key]).map(e => ({ t: e.t, v: rankScore(e[key]) })), est: est[key] || [] };
  }
  const all = [...series.solo.rec, ...series.solo.est, ...series.flex.rec, ...series.flex.est];
  if (all.length < 2) return `<div class="chart-empty">${t('p.historyEmpty')}</div>`;
  const W = small ? 300 : 520, H = small ? 110 : 150, P = 8;
  const t0 = Math.min(...all.map(p => p.t)), t1 = Math.max(Math.max(...all.map(p => p.t)), t0 + 1);
  let lo = Math.min(...all.map(p => p.v)), hi = Math.max(...all.map(p => p.v));
  lo = Math.floor((lo - 30) / 100) * 100; hi = Math.ceil((hi + 30) / 100) * 100;
  const x = ts => P + (W - 2 * P) * ((ts - t0) / Math.max(1, t1 - t0));
  const y = v => H - P - (H - 2 * P) * ((v - lo) / Math.max(1, hi - lo));
  const poly = (list, cls) => list.length > 1 ? `<polyline class="${cls}" points="${list.map(p => x(p.t).toFixed(1) + ',' + y(p.v).toFixed(1)).join(' ')}"/>` : '';
  let grid = '';
  const step = hi - lo > 1200 ? 400 : 100;
  for (let v = lo; v <= hi; v += step) {
    if (v < 0 || v >= 2800) continue;
    grid += `<line x1="${P}" x2="${W - P}" y1="${y(v)}" y2="${y(v)}"/><text x="${W - P}" y="${y(v) - 3}">${scoreToLabel(v)}</text>`;
  }
  const hasEst = series.solo.est.length || series.flex.est.length;
  return `<svg class="chart" viewBox="0 0 ${W} ${H}">${grid}${poly(series.flex.est, 'l-flex est')}${poly(series.solo.est, 'l-solo est')}${poly(series.flex.rec, 'l-flex')}${poly(series.solo.rec, 'l-solo')}</svg>
    <div class="chart-legend"><span class="k solo"></span>Solo/Duo <span class="k flex"></span>Flex${hasEst ? ` <span class="k est"></span>${t('p.estimated')}` : ''} <i>${fmtDate(t0)} – ${fmtDate(t1)}</i></div>`;
}

// one account's Overview: the panel's "Overview", the tile menu, P – the Overview shows only it
// (the profile window it replaces showed the same, and more, twice)
function openOverviewOf(id) {
  if (typeof ovOnly === 'function') ovOnly(id);
  showView('dash');
  if (typeof showDashTab === 'function') showDashTab('stats');
}

// ---------- tile editor ----------
let teOpen = false;
// sample for the preview: the active account, else the one with the most data
function previewAccount() {
  const real = S.accounts.filter(a => !a.placeholder);
  return real.find(a => a.puuid === S.active) || real.sort((x, y) => (!!y.solo - !!x.solo) || ((y.level || 0) - (x.level || 0)))[0]
    || { puuid: 'preview', gameName: 'Summoner', tagLine: 'EUW', level: 120, iconId: 29, note: 'Main',
      solo: { tier: 'GOLD', division: 'II', lp: 54, wins: 48, losses: 41 }, flex: null, lastPlayed: Date.now() - 2 * DAY };
}
function renderTileEditor() {
  if (!teOpen) return;
  const o = tileOpt();
  $('tePreview').innerHTML = tileHtml(previewAccount(), o, true);
  $('teOptions').innerHTML = TILE_GROUPS.map(([g, keys]) => `<div class="te-group"><div class="te-g">${t(g)}</div>
    ${keys.map(k => `<label class="te-opt"><input type="checkbox" data-tile="${k}" ${o[k] ? 'checked' : ''}><span class="cb"></span>${t('te.' + k)}</label>`).join('')}</div>`).join('');
}
function openTileEditor() { teOpen = true; $('tileEditor').hidden = false; renderTileEditor(); }
function closeTileEditor() { teOpen = false; $('tileEditor').hidden = true; }
$('teOptions').addEventListener('change', e => {
  const k = e.target.dataset.tile;
  if (!k) return;
  const o = { ...tileOpt(), [k]: e.target.checked };
  S.settings = { ...S.settings, tile: o };    // instant feedback, main confirms
  render();
  api.setSetting('tile', o);
});
$('teReset').onclick = () => { S.settings = { ...S.settings, tile: { ...TILE_DEFAULTS } }; render(); api.setSetting('tile', { ...TILE_DEFAULTS }); };
$('teDone').onclick = closeTileEditor;
$('tileEditor').addEventListener('click', e => { if (e.target === $('tileEditor')) closeTileEditor(); });
$('editTiles').onclick = openTileEditor;
const SUPPORT_URL = 'https://buymeacoffee.com/zlizz3r';
$('supportBtn').onclick = () => api.openExternal(SUPPORT_URL);
$('navCoffee').onclick = () => api.openExternal(SUPPORT_URL);
$('openTileEditor').onclick = () => { showView('accounts'); openTileEditor(); };

// ---------- streamer mode settings ----------
function renderStreamOptions() {
  const h = { ...STREAM_DEFAULTS, ...((S.settings && S.settings.streamerHide) || {}) };
  const box = $('streamOpts');
  box.hidden = !streamOpen;
  $('streamExpand').classList.toggle('open', streamOpen);
  $('streamExpand').title = streamOpen ? t('set.lessOpts') : t('set.moreOpts');
  box.classList.toggle('off', !streaming());
  box.innerHTML = `<div class="te-g">${t('stream.hides')}</div>` + STREAM_KEYS.map(k =>
    `<label class="te-opt"><input type="checkbox" data-stream="${k}" ${h[k] ? 'checked' : ''}><span class="cb"></span>${t('stream.' + k)}</label>`).join('');
}
$('streamOpts').addEventListener('change', e => {
  const k = e.target.dataset.stream;
  if (!k) return;
  const h = { ...STREAM_DEFAULTS, ...((S.settings && S.settings.streamerHide) || {}), [k]: e.target.checked };
  S.settings = { ...S.settings, streamerHide: h };
  render();
  api.setSetting('streamerHide', h);
});
let streamOpen = false;
$('streamExpand').onclick = () => { streamOpen = !streamOpen; renderStreamOptions(); };
$('streamPill').onclick = () => { S.settings = { ...S.settings, streamer: false }; render(); api.setSetting('streamer', false); };

// ---------- settings ----------
let ovShown = null; // the overlay whose looks are open (ovcards.js)
// (the first state can come before the scripts after this one)
const cards = () => { if (typeof drawCards === 'function') drawCards(); };
// a page like the others (views.js showView('settings') calls this; user 2026-12-14)
function openSettings(open) {
  $('settingsDrawer').classList.toggle('open', open);
  if (open) showOv(null);
  else { movingPreview(); cards(); }
  $('navSettings').classList.toggle('active', open);
  if (open) { checkToasts(); renderGsMain(true); }
}
// an open side panel pushes the overview to the right instead of covering it
function syncPush() {
  document.querySelector('.body').classList.toggle('pushed', $('drawer').classList.contains('open'));
}
// League's "Hide my name" / "Hide my everything": one of three, for every account at sign-in (backup.rs)
document.querySelectorAll('[data-streamme]').forEach(b => b.onclick = () => {
  document.querySelectorAll('[data-streamme]').forEach(x => x.classList.toggle('on', x === b));
  S.settings = { ...S.settings, streamerMe: b.dataset.streamme };
  api.setSetting('streamerMe', b.dataset.streamme);
});
document.querySelectorAll('[data-setting]').forEach(cb => cb.onchange = () => {
  api.setSetting(cb.dataset.setting, cb.checked);
  if (cb.dataset.setting === 'matchNotify') checkToasts();
  if (cb.dataset.setting === 'tabCoin') tabLookPreview();
  if (cb.dataset.setting === 'cannonIcons' || cb.dataset.setting === 'benchAlerts' || cb.dataset.setting === 'benchFancy') { S.settings = { ...S.settings, [cb.dataset.setting]: cb.checked }; movingPreview(); }
  if (cb.dataset.setting === 'buffGold' || cb.dataset.setting === 'buffFallen') { S.settings = { ...S.settings, [cb.dataset.setting]: cb.checked }; buffPreview(); }
  ovSwitched();
});
// the Baron and Elder banner's pictures (banner.html#preview), the big and the small one, with its real
// ones (banner.rs art) once they are loaded, and under each when it shows. `over`: looks tried out for a
// moment (the one under the mouse in a list)
const BUFF_PX = 1080; // the game's interface unit here: its size on a screen about that high
const buffPics = [...document.querySelectorAll('[data-buff]')];
// Each picture's place is as big as its biggest look (banner.js CELL, at 130 %): a size or shape under
// the mouse moved the page, and the open list went away under it (user, 2026-12-12)
const BUFF_BOX = { big: [0.33, 0.1063], small: [0.101, 0.07] };
buffPics.forEach(pic => {
  const [w, h] = BUFF_BOX[pic.dataset.buff].map(x => Math.ceil(x * BUFF_PX * 1.3) + 22 + 'px'); // (+ padding, border)
  pic.closest('.buff-card').style.width = w;
  pic.parentElement.style.minHeight = h;
});
let buffArt = null, buffDrawn = '';
// the banner's and the alerts' pictures, asked for once; then all that shows them is drawn again
function loadBuffArt() {
  if (buffArt) return;
  buffArt = {};
  Promise.resolve(api.bannerArt()).then(a => { if (a) { buffArt = a; buffDrawn = ''; buffPreview(); cards(); } }).catch(() => {});
}
function loadAlertArt() {
  if (alertArt) return;
  alertArt = {};
  Promise.resolve(api.alertArt()).then(a => { if (a) { alertArt = a; MOVING.forEach(m => { m.drawn = ''; }); movingPreview(); cards(); } }).catch(() => {});
}
// the looks picked, as the pages take them (also for the cards: ovcards.js)
const buffLookOf = st => ({ form: st.buffForm, big: st.buffBig, gold: !!st.buffGold, fallen: !!st.buffFallen, bg: st.buffBg, alpha: st.buffAlpha, colors: st.tabColors });
const ALERT_KINDS = ['infernal', 'mountain', 'cloud', 'ocean', 'hextech', 'chemtech', 'elder', 'grubs', 'herald', 'baron'];
const alertSays = () => Object.fromEntries(ALERT_KINDS.map(k => [k, t(k === 'grubs' ? 'alert.sayMany' : 'alert.say', { name: t('alert.' + k) })]));
const cannonLookOf = st => ({ icons: st.cannonIcons !== false, time: st.cannonTime || 'none' });
const benchLookOf = st => Object.fromEntries(['benchCs', 'benchGold', 'benchKda', 'benchKp', 'benchFancy', 'benchVs'].map(k => [k, st[k]]));
function buffPreview(over) {
  if (ovShown !== 'buff' || !$('settingsDrawer').classList.contains('open')) return;
  const st = { ...S.settings, ...over };
  buffPlace(over);
  loadBuffArt();
  const free = st.buffFree || 'small', tab = st.buffTab === 'same' ? free : st.buffTab || 'big';
  const look = buffLookOf(st);
  const size = (Number(st.buffSize) || 100) / 100;
  const key = JSON.stringify([free, tab, look, size, document.documentElement.lang]);
  if (key === buffDrawn) return;
  let all = true;
  for (const pic of buffPics) {
    const kind = pic.dataset.buff, card = pic.closest('.buff-card');
    card.querySelector('em').textContent = t(free === kind && tab === kind ? 'buff.always' : free === kind ? 'buff.noTab' : tab === kind ? 'buff.withTab' : 'buff.never');
    card.classList.toggle('off', free !== kind && tab !== kind);
    if (!pic.getAttribute('src')) { pic.src = pic.dataset.src; all = false; continue; }
    try {
      const [w, h] = pic.contentWindow.preview(buffArt, kind === 'small', look);
      pic.style.width = Math.round(w * BUFF_PX * size) + 'px';
      pic.style.aspectRatio = `${w} / ${h}`;
    } catch { all = false; /* not loaded yet */ }
  }
  buffDrawn = all ? key : '';
}
buffPics.forEach(p => p.addEventListener('load', () => { buffDrawn = ''; buffPreview(); }));
document.querySelectorAll('[data-buffshow]').forEach(b => b.onclick = () => {
  const sel = document.querySelector('[data-pick="buffFree"]');
  if (sel.value === b.dataset.buffshow) return;
  sel.value = b.dataset.buffshow;
  sel.dispatchEvent(new Event('change'));
});
// Where it stands, on a little screen. Dragged in the game (buffAt, the objective alert: alertAt) the pick
// says "own spot" until another place is picked (user, 2026-12-12).
const OWN_AT = { buffPos: 'buffAt', alertPos: 'alertAt' };
const ownPlaces = () => Object.entries(OWN_AT).forEach(([k, at]) => { document.querySelector(`[data-pick="${k}"] option[value="own"]`).hidden = !(S.settings || {})[at]; });
const pickValue = key => (OWN_AT[key] && S.settings[OWN_AT[key]] ? 'own' : S.settings[key]);
function buffPlace(over) {
  const at = S.settings.buffAt, pos = (over || {}).buffPos || pickValue('buffPos') || 'tl', el = $('buffScreen');
  const own = pos === 'own' && at, bar = el.querySelector('.at');
  el.dataset.pos = pos;
  bar.style.left = own ? Math.min(at.x * 100, 82) + '%' : '';
  bar.style.top = own ? Math.min(at.y * 100, 90) + '%' : '';
  el.parentElement.querySelector('em').textContent = t('pos.' + pos);
}
// The two pictures that move: the cannon waves on a small minimap (timers.html#preview) and the objective
// alerts, every monster's in turn (alert.html#preview, its pictures from art.rs); and the benchmarks'
// (bench.html#preview), which stands still. They run only while they can be seen. `over`: a choice tried
// out for a moment.
const MOVING = [['cannonPrev', 'cannons'], ['alertPrev', 'alerts'], ['benchPrev', 'bench']].map(([id, ov]) => ({ pic: $(id), ov, seen: !window.IntersectionObserver, drawn: '' }));
let alertArt = null;
function movingPreview(over) {
  const st = { ...S.settings, ...over };
  const open = $('settingsDrawer').classList.contains('open') && !document.hidden;
  $('alertPrev').parentElement.classList.toggle('off', !st.benchAlerts);
  for (const m of MOVING) {
    const on = open && m.seen && ovShown === m.ov;
    if (!m.pic.getAttribute('src')) { if (on) m.pic.src = m.pic.dataset.src; continue; }
    const alerts = m.pic.id === 'alertPrev';
    if (alerts && on) loadAlertArt();
    const says = alertSays();
    const form = st.alertLook || 'compact';
    const look = cannonLookOf(st);
    const bench = m.pic.id === 'benchPrev' ? benchLookOf(st) : null;
    const key = JSON.stringify(bench || alerts ? [on, says.baron, form, bench] : [on, look]);
    if (key === m.drawn) continue;
    try {
      const w = m.pic.contentWindow;
      if (bench) w.preview(bench);
      else if (alerts) w.preview((alertArt || {}).art, says, { form }, on);
      else w.preview(look, on);
      m.drawn = key;
    } catch { /* not loaded yet */ }
  }
}
for (const m of MOVING) m.pic.addEventListener('load', () => { m.drawn = ''; movingPreview(); });
if (window.IntersectionObserver) {
  const eye = new IntersectionObserver(list => {
    for (const e of list) MOVING.find(m => m.pic === e.target).seen = e.isIntersecting;
    movingPreview();
  });
  MOVING.forEach(m => eye.observe(m.pic));
}
document.addEventListener('visibilitychange', () => movingPreview());
// the Tab overlay's looks (overlay.rs LOOKS): picks, colour and metal swatches, the coin; the picture
// above them is overlay.html#preview, drawn again with each pick (the open overlay too, by the background)
const lookName = key => key.replace('tab', '').toLowerCase();
// (`over`: a look tried out for a moment – the one under the mouse in a list; nothing saved)
function tabLookOf() {
  const look = { coin: document.querySelector('[data-setting="tabCoin"]').checked };
  document.querySelectorAll('#tabLook [data-pick]').forEach(s => (look[lookName(s.dataset.pick)] = s.value));
  document.querySelectorAll('[data-swatch]').forEach(g => { const on = g.querySelector('.swatch.on'); if (on) look[lookName(g.dataset.swatch)] = on.dataset.v; });
  return look;
}
function tabLookPreview(over) {
  const prev = $('tabLookPrev');
  // the picture (some hundred little ones from CommunityDragon) comes when its looks are first open
  if (ovShown !== 'tab' || !$('settingsDrawer').classList.contains('open')) return;
  if (!prev.getAttribute('src')) { prev.src = prev.dataset.src; return; }
  try { const w = prev.contentWindow; if (w && w.preview) w.preview({ ...tabLookOf(), ...over }); } catch { /* not loaded yet */ }
}
// a look's preview: the Tab overlay's, the Baron banner's or the cannon waves'; `v`: a choice tried out
const lookPreview = (key, v) => (key.startsWith('cannon') || key.startsWith('alert') || key.startsWith('bench') ? movingPreview(v === undefined ? null : { [key]: v }) : key.startsWith('buff') ? buffPreview(v === undefined ? null : { [key]: v })
  : tabLookPreview(v === undefined ? null : { [lookName(key)]: v }));
document.querySelectorAll('[data-pick]').forEach(sel => sel.onchange = () => {
  const key = sel.dataset.pick;
  const at = OWN_AT[key];
  if (at && sel.value === 'own') return; // (there already)
  S.settings = { ...S.settings, [key]: sel.value };
  api.setSetting(key, sel.value);
  // another place picked: the one it was dragged to in the game is over
  if (at && S.settings[at]) { S.settings = { ...S.settings, [at]: null }; api.setSetting(at, null); ownPlaces(); }
  if (key === 'cannonUntil') cannonOwn();
  syncPick(sel);
  lookPreview(key);
});
// how long the cannon waves show: the minutes typed in ("Custom"; waves.rs MINUTES)
function cannonOwn() {
  $('cannonOwn').hidden = S.settings.cannonUntil !== 'own';
  if (document.activeElement !== $('cannonMin')) $('cannonMin').value = S.settings.cannonMin || 25;
}
$('cannonMin').onchange = e => {
  const n = Math.round(Number(e.target.value));
  const min = n > 0 ? Math.min(90, Math.max(2, n)) : S.settings.cannonMin || 25;
  e.target.value = min;
  S.settings = { ...S.settings, cannonMin: min };
  api.setSetting('cannonMin', min);
};
// The picks as lists of their own: a select's own list says nothing while the mouse is over it, so
// the user had to pick each look to see it (user 2026-12-11: "hover and it updates at once"). The
// preview shows the look under the mouse (or the arrow keys), a click picks it, leaving the list goes
// back to the one picked. The select stays, hidden: it holds the value as before.
let pickOpen = null;
function syncPick(sel) {
  const span = sel.previousElementSibling?.querySelector('span');
  const o = sel.selectedOptions[0];
  if (!span || !o) return;
  if (o.dataset.i18n) { span.dataset.i18n = o.dataset.i18n; span.textContent = t(o.dataset.i18n); }
  else { delete span.dataset.i18n; span.textContent = o.textContent; }
}
function closePick(restore = true) {
  if (!pickOpen) return;
  const { list, btn, sel } = pickOpen;
  pickOpen = null;
  list.remove();
  btn.classList.remove('open');
  if (restore) lookPreview(sel.dataset.pick);
}
function openPick(sel, btn) {
  closePick(false);
  const list = document.createElement('div');
  list.className = 'pick-list';
  const items = [...sel.options].filter(o => !o.hidden).map(o => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = o.textContent;
    b.dataset.v = o.value;
    b.classList.toggle('on', o.value === sel.value);
    return b;
  });
  list.append(...items);
  document.body.append(list);
  const r = btn.getBoundingClientRect();
  list.style.minWidth = r.width + 'px';
  const below = innerHeight - r.bottom - 8, h = list.offsetHeight;
  list.style.left = Math.min(r.left, innerWidth - list.offsetWidth - 8) + 'px';
  list.style.top = (h <= below || r.top < h ? r.bottom + 4 : r.top - h - 4) + 'px';
  btn.classList.add('open');
  const key = sel.dataset.pick;
  const hover = b => {
    items.forEach(x => x.classList.toggle('hot', x === b));
    lookPreview(key, b.dataset.v);
  };
  const pick = b => {
    closePick(false);
    if (sel.value !== b.dataset.v) { sel.value = b.dataset.v; sel.dispatchEvent(new Event('change')); }
    else lookPreview(key);
    btn.focus();
  };
  list.addEventListener('mouseover', e => { const b = e.target.closest('button'); if (b) hover(b); });
  list.addEventListener('mouseleave', () => { items.forEach(x => x.classList.remove('hot')); lookPreview(key); });
  list.addEventListener('click', e => { const b = e.target.closest('button'); if (b) pick(b); });
  // has the button gone from where the list opened?
  const moved = () => { const n = btn.getBoundingClientRect(); return Math.abs(n.top - r.top) > 2 || Math.abs(n.left - r.left) > 2; };
  pickOpen = { sel, btn, list, items, hover, pick, moved };
}
document.querySelectorAll('[data-pick]').forEach(sel => {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'pick-btn';
  btn.append(document.createElement('span'));
  // before the select: the label's text opens the list too
  sel.before(btn);
  sel.hidden = true;
  syncPick(sel);
  btn.addEventListener('click', () => (pickOpen?.btn === btn ? closePick() : openPick(sel, btn)));
  btn.addEventListener('keydown', e => {
    if (!pickOpen && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); openPick(sel, btn); }
  });
});
// an open list takes the keys before anything else (Escape closed all of Settings)
addEventListener('keydown', e => {
  const p = pickOpen;
  if (!p || !['ArrowDown', 'ArrowUp', 'Enter', 'Escape', 'Tab'].includes(e.key)) return;
  if (e.key === 'Tab') { closePick(); return; }
  e.preventDefault();
  e.stopPropagation();
  if (e.key === 'Escape') { closePick(); return; }
  const hot = p.items.find(x => x.classList.contains('hot'));
  if (e.key === 'Enter') { hot ? p.pick(hot) : closePick(); return; }
  const n = p.items.length;
  const at = hot ? p.items.indexOf(hot) : p.items.findIndex(x => x.classList.contains('on'));
  const next = p.items[(at + (e.key === 'ArrowDown' ? 1 : n - 1)) % n];
  p.hover(next);
  next.scrollIntoView({ block: 'nearest' });
}, true);
document.addEventListener('mousedown', e => { if (pickOpen && !pickOpen.list.contains(e.target) && !pickOpen.btn.contains(e.target)) closePick(); });
// (a scroll the browser makes up for a preview changing its size leaves the button where it is)
document.addEventListener('scroll', e => { if (pickOpen && !pickOpen.list.contains(e.target) && pickOpen.moved()) closePick(); }, true);
addEventListener('blur', () => closePick());
addEventListener('resize', () => closePick());
const showSwatch = (g, v) => g.querySelectorAll('.swatch').forEach((b, i) => b.classList.toggle('on', v ? b.dataset.v === v : i === 0));
document.querySelectorAll('[data-swatch]').forEach(g => g.addEventListener('click', e => {
  const b = e.target.closest('.swatch');
  if (!b) return;
  showSwatch(g, b.dataset.v);
  S.settings = { ...S.settings, [g.dataset.swatch]: b.dataset.v };
  api.setSetting(g.dataset.swatch, b.dataset.v);
  tabLookPreview();
  buffPreview(); // (the banner has the same team colours)
}));
$('tabMoreBtn').onclick = () => { $('tabMore').hidden = !$('tabMore').hidden; $('tabMoreBtn').classList.toggle('open', !$('tabMore').hidden); };
$('tabLookPrev').addEventListener('load', () => tabLookPreview());
// the match notification is on but Windows shows no notifications at all: say so under it
async function checkToasts() {
  const on = $('notifyBox').checked;
  const ok = on ? await api.toastsEnabled() : true;
  $('notifyOff').hidden = !on || ok !== false;
}
$('langSelect').innerHTML = I18N.LANGS.map(([code, name]) => `<option value="${code}">${name}</option>`).join('');
$('langSelect').onchange = () => {
  const l = $('langSelect').value;
  S.settings = { ...S.settings, lang: l };
  render();
  api.setSetting('lang', l);
};

$('scaleSelect').onchange = () => {
  const v = $('scaleSelect').value;
  S.settings = { ...S.settings, uiScale: v };
  api.setSetting('uiScale', v);
};
// export / import of accounts, categories and settings (logins and sessions stay on this PC)
// first the choice: without logins, or with logins under a password of their own
function exportChoice() {
  return new Promise(res => {
    $('expBox').hidden = false;
    $('expBox').onclick = e => {
      const b = e.target.closest('[data-exp]');
      if (!b && e.target !== $('expBox')) return;
      $('expBox').hidden = true;
      $('expBox').onclick = null;
      res(b && b.dataset.exp !== 'cancel' ? b.dataset.exp : null);
    };
  });
}
$('exportBtn').onclick = async () => {
  const how = await exportChoice();
  if (!how) return;
  let pass = null;
  if (how === 'logins') {
    pass = await passBox({ title: t('exp.logins'), text: t('pw.exportText'), ok: t('pw.withLogins'), confirm: true, min: 8 });
    if (pass === null) return;
  }
  // with logins: Windows Hello first (or, without it, the app password) – like showing a password
  let r = await api.dataExport(pass);
  if (r && r.noHello) {
    if (!S.hasLock) return toast(t('reveal.noHello'), true);
    const app = await passBox({ title: t('exp.logins'), text: t('reveal.askExport'), ok: t('pw.withLogins') });
    if (app === null) return;
    r = await api.dataExport(pass, app);
    if (r && r.denied) return toast(t('pw.wrong'), true);
  }
  if (r && r.ok) toast(t('set.exported', { n: r.n }));
  else if (r && r.error) toast(t('set.ioFailed', { e: r.error }), true);
};
$('importBtn').onclick = async () => {
  let r = await api.dataImport();
  if (r && r.needPass) {
    const pass = await passBox({ title: t('set.import'), text: t('pw.importText'), ok: t('set.import'),
      skip: t('pw.withoutLogins'), check: async v => ((await api.checkImportPass(v)) ? null : t('pw.wrong')) });
    if (pass === null) return;
    r = await api.dataImport(pass === 'skip' ? 'skip' : pass);
  }
  if (r && r.ok && r.logins) toast(t('pw.loginsImported', { n: r.logins }));
  if (r && r.ok) toast(t('set.imported', { n: r.added, m: r.updated }));
  else if (r && r.error) toast(t(r.error === 'format' ? 'set.badFile' : r.error === 'pass' ? 'pw.wrong' : 'set.ioFailed', { e: r.error }), true);
};

// version + update state (Settings > About)
function renderUpdate() {
  const u = S.update || {};
  $('updVer').textContent = t('upd.version', { v: S.version || '' });
  $('updText').textContent = u.status === 'error' ? t('upd.error') : u.status === 'off' || !u.status ? t('upd.off')
    : t('upd.' + u.status, { v: u.version || '' });
  $('updBtn').hidden = !['ready', 'current', 'error', 'idle'].includes(u.status);
  $('updBtn').textContent = u.status === 'ready' ? t('upd.install') : t('upd.check');
  $('updBtn').classList.toggle('gold', u.status === 'ready');
  updPopup(u);
}
// a new version downloaded: a popup asks once per version and start – never in champ select or a
// game (it would restart the app), then at the next render after it
let updAsked = '';
function updPopup(u) {
  if (u.status !== 'ready' || !u.version || updAsked === u.version) return;
  if (LIVE_GAME_PHASES.includes((S.live || {}).phase) || !$('confirm').hidden) return;
  updAsked = u.version;
  confirmBox(t('upd.popTitle', { v: u.version }), t('upd.popText'), t('upd.install'))
    .then(yes => { if (yes) api.update('install'); });
}
$('updBtn').onclick = () => api.update(S.update && S.update.status === 'ready' ? 'install' : 'check');

// ---------- what's new: the changelog of this version (shown once after an update) ----------
function openNotes() {
  const list = Changelog.CHANGELOG;
  $('notesBody').innerHTML = list.map(e => `<h3>${esc(t('upd.version', { v: e.v }))}${e.v === S.version ? ' · ' + esc(t('notes.this')) : ''}</h3>
    <ul>${(e[lang()] || e.en).map(x => `<li>${esc(x)}</li>`).join('')}</ul>`).join('');
  $('notesBox').hidden = false;
  if (S.version && S.settings && S.settings.seenVersion !== S.version) {
    S.settings = { ...S.settings, seenVersion: S.version };
    api.setSetting('seenVersion', S.version);
  }
}
$('notesClose').onclick = () => ($('notesBox').hidden = true);
$('notesBox').addEventListener('click', e => { if (e.target === $('notesBox')) $('notesBox').hidden = true; });
$('updVer').onclick = openNotes;
$('notesBtn').onclick = openNotes;
$('sourcesBtn').onclick = () => openHelp('sources');
// after an update: once; a fresh install (no accounts yet) just notes the version
function notesOnce() {
  if (!S.version || !S.settings || S.locked || S.settings.seenVersion === S.version) return;
  if (!S.accounts.length) { S.settings.seenVersion = S.version; return api.setSetting('seenVersion', S.version); }
  if (Changelog.CHANGELOG.some(e => e.v === S.version)) openNotes();
}

// a text file for a bug report (names, ids and the user folder taken out)
$('toolDiag').onclick = async () => {
  const r = await api.diagnostics();
  if (r && r.ok) toast(t('tools.diagSaved'));
  else if (r && r.error) toast(t('set.ioFailed', { e: r.error }), true);
};

// League's patch notes on Riot's site, in the app's language where Riot has it: their list, the newest
// patch first – right on the day of a patch too, before any game of it is stored (user 2026-12-15)
const PATCH_LOCALES = { de: 'de-de', es: 'es-es', fr: 'fr-fr', pt: 'pt-br', ru: 'ru-ru', ar: 'ar-ae', zh: 'zh-tw' };
const patchNotesUrl = l => `https://www.leagueoflegends.com/${PATCH_LOCALES[l] || 'en-us'}/news/tags/patch-notes/`;
$('toolPatch').onclick = () => api.openExternal(patchNotesUrl(lang()));

// ---------- app lock ----------
function renderLock() {
  $('lockSub').textContent = S.hasLock ? t('lock.onSub') : t('lock.offSub');
  $('lockRow').hidden = !S.hasLock;
  $('sealBtn').hidden = !S.hasLock;
  $('sealSub').textContent = t(S.sealLogins ? 'seal.onSub' : 'seal.offSub');
  $('lockBtn').querySelector('.opt-title').textContent = S.hasLock ? t('lock.change') : t('lock.title');
  document.body.classList.toggle('locked', !!S.locked);
  if (S.locked && !unlocking) askUnlock();
}
let unlocking = false;
async function askUnlock() {
  unlocking = true;
  if (typeof view !== 'undefined' && view === 'settings') showView('accounts');
  $('drawer').classList.remove('open');
  await passBox({ title: t('lock.locked'), text: t('lock.enter'), ok: t('lock.unlock'), noCancel: true,
    check: async v => ((await api.unlock(v)) ? null : t('pw.wrong')) });
  unlocking = false;
}
$('lockBtn').onclick = async () => {
  let old = null;
  if (S.hasLock) { old = await passBox({ title: t('lock.change'), text: t('lock.current'), ok: t('common.next') }); if (old === null) return; }
  const p = await passBox({ title: t('lock.title'), text: t('lock.setText'), ok: t('common.save'), confirm: true, min: 4 });
  if (p === null) return;
  toast((await api.lock('set', p, old)) ? t('lock.saved') : t('pw.wrong'), false);
};
$('lockNow').onclick = () => api.lock('now');
$('sealBtn').onclick = async () => {
  const on = !S.sealLogins;
  const p = await passBox({ title: t('seal.title'), text: t(on ? 'seal.askOn' : 'seal.askOff'), ok: t('common.ok') });
  if (p === null) return;
  toast((await api.lock(on ? 'seal' : 'unseal', p)) ? t(on ? 'seal.done' : 'seal.undone') : t('pw.wrong'), false);
};
$('lockOff').onclick = async () => {
  const p = await passBox({ title: t('lock.off'), text: t('lock.current'), ok: t('lock.off') });
  if (p !== null) toast((await api.lock('off', p)) ? t('lock.removed') : t('pw.wrong'));
};

// the Riot Client and League signed in to different accounts: say so, offer to restart League
function renderMismatch() {
  const l = S.live || {};
  const off = !(l.clientUp && l.rc && l.puuid && l.rc !== l.puuid);
  $('mismatch').hidden = off;
  if (off) return;
  const nm = id => { const a = S.accounts.find(x => x.puuid === id); return a ? fullName(a) : t('mm.other'); };
  const risky = RISKY.includes(l.phase);
  $('mmText').textContent = t('mm.text', { rc: nm(l.rc), lol: nm(l.puuid) }) + (risky ? ' ' + t('mm.later') : '');
  $('mmFix').textContent = t('mm.fix', { name: nm(l.rc) });
  $('mmFix').disabled = risky;
}
const LIVE_GAME_PHASES = ['ChampSelect', 'GameStart', 'InProgress', 'Reconnect'];
// the ranked split: days left until it ends (League's client says when; kept for when it's closed)
function splitLeft(sp, now = Date.now()) {
  if (!sp || !(sp.end > now)) return null;
  return { days: Math.ceil((sp.end - now) / 86400000), n: sp.n, of: sp.of, end: sp.end };
}
// every split the client ever told is kept (rs.splits) – the time filters offer them later on too
function splitsLearn() {
  if (typeof MatchFilter === 'undefined' || !MatchFilter.splitsAdd) return;
  let seen = [];
  try { seen = JSON.parse(localStorage.getItem('rs.splits') || '[]'); } catch { seen = []; }
  const cur = S.settings && S.settings.split;
  if (cur && cur.start > 0 && cur.n > 0) {
    const i = seen.findIndex(x => x.start === cur.start && x.n === cur.n);
    if (i < 0 || seen[i].end !== cur.end) {
      seen = [...seen.filter((x, j) => j !== i), { start: cur.start, end: cur.end, n: cur.n }];
      try { localStorage.setItem('rs.splits', JSON.stringify(seen)); } catch { /* full */ }
    }
  }
  seen.forEach(MatchFilter.splitsAdd);
}
function renderSplit() {
  splitsLearn();
  const el = $('splitChip');
  const s = splitLeft(S.settings && S.settings.split);
  el.hidden = !s;
  if (!s) return;
  const which = s.n && s.of ? t('split.nOf', { n: s.n, of: s.of }) : t('split.split');
  el.className = 'split-chip' + (s.days <= 7 ? ' soon' : '');
  el.textContent = `${which} · ${s.days <= 1 ? t('split.lastDay') : t('split.days', { n: s.days })}`;
  el.title = t('split.title', { date: new Date(s.end).toLocaleDateString(locale(), { day: 'numeric', month: 'long', year: 'numeric' }) });
}
function render() {
  try { renderMain(); } finally { if (window.afterRender) window.afterRender(); }
}
function renderMain() {
  applyStaticTexts();
  document.querySelectorAll('[data-layout]').forEach(b => b.classList.toggle('on', b.dataset.layout === layout()));
  $('cryptoWarn').hidden = !S.cryptoBroken;
  renderMismatch();
  renderSplit();
  const accs = S.accounts;
  $('empty').hidden = accs.length > 0;
  renderBoard();

  const live = S.live || {};
  const cur = accs.find(a => a.puuid === live.puuid);
  const el = $('live');
  el.className = 'live' + (live.clientUp ? ' on' : '');
  const wait = (live.waits || []).filter(w => w.until > Date.now()).sort((a, b) => b.until - a.until)[0];
  el.innerHTML = live.clientUp
    ? `<span><span class="dot"></span>${esc(cur ? dispName(cur) : t('app.unknownAccount'))} · ${esc(phaseName(live.phase))}`
      + (wait ? ` · <b class="wait" data-until="${wait.until}" data-fmt="wait" title="${esc(reasonText({ code: wait.code }))}">${esc(t('pen.wait', { t: leftText(wait.until) }))}</b>` : '') + '</span>'
    : `<span><span class="dot"></span>${S.busy ? t('app.switching') : t('app.closed')}</span>`;

  // the blue dot on "Live": a game is on (champion select or the game itself) – look here
  const dot = $('liveDot');
  dot.hidden = !(live.clientUp && LIVE_GAME_PHASES.includes(live.phase));
  dot.title = t('live.dotT');

  const unknownLive = live.clientUp && !cur;
  $('optCurrent').disabled = !unknownLive;
  $('optCurrentSub').textContent = !live.clientUp ? t('add.notOpen')
    : cur ? t('add.already', { name: dispName(cur) }) : t('add.takeOver');

  $('pending').hidden = !S.pendingAdd || !!S.login;
  renderSwitching(S.switching);
  renderLogin(S.login);
  const st = S.settings || {};
  document.querySelectorAll('[data-setting]').forEach(cb => (cb.checked = !!st[cb.dataset.setting]));
  ownPlaces();
  document.querySelectorAll('[data-min]').forEach(o => (o.textContent = t('ov.min', { m: o.dataset.min })));
  cannonOwn();
  document.querySelectorAll('[data-pick]').forEach(s => { s.value = pickValue(s.dataset.pick) || s.dataset.def || s.options[0].value; syncPick(s); });
  document.querySelectorAll('[data-swatch]').forEach(g => showSwatch(g, st[g.dataset.swatch]));
  if (typeof ovSwitched === 'function') ovSwitched();
  // (an open list keeps the look under the mouse)
  if (!pickOpen) { tabLookPreview(); buffPreview(); movingPreview(); cards(); }
  // recording the minimap and chat is for teaching the detection on the developer's PC: the switch
  // shows only in a build run from the project (main.rs dev_build) – an installed copy has none
  // (user, 2026-12-11: "only for me")
  document.querySelector('[data-setting="relicRec"]').closest('label').style.display = S.devBuild ? '' : 'none';
  document.querySelectorAll('[data-streamme]').forEach(b => b.classList.toggle('on', b.dataset.streamme === (st.streamerMe || 'off')));
  // "stay in the tray" belongs to starting with Windows
  document.querySelector('[data-setting="startMinimized"]').disabled = !st.autostart;
  renderStreamOptions();
  renderGsMain();
  renderUpdate();
  renderLock();
  $('streamPill').hidden = !streaming();
  document.body.classList.toggle('streaming', streaming());
  $('sort').value = sortMode();
  $('scaleSelect').value = String(st.uiScale || '100');
  renderTileEditor();
  if (S.saveError && S.saveError !== shownSaveError) toast(t('saveFailed', { e: S.saveError }), true);
  shownSaveError = S.saveError;
}

// the steps of a login in progress (hidden by the user: until the next one)
let swHidden = 0;
const SW_KEYS = { close: 'sw.close', client: 'sw.client', signin: 'sw.signin', play: 'sw.play', launch: 'sw.launch' };
function renderSwitching(sw) {
  const show = !!sw && sw.n !== swHidden;
  $('swBox').hidden = !show;
  if (!show) return;
  const a = S.accounts.find(x => x.puuid === sw.id);
  $('swName').textContent = a ? fullName(a) : '';
  $('swAv').innerHTML = a && a.iconId != null && !hides('icon') ? `<img src="${iconUrl(a.iconId)}" alt="">` : '';
  const cur = sw.step === 'done' ? sw.steps.length : sw.steps.indexOf(sw.step);
  $('swBar').style.width = Math.round(100 * (cur + (sw.step === 'done' ? 0 : 0.5)) / sw.steps.length) + '%';
  // while the login is typed: hands off – a click elsewhere stops the typing
  $('swHint').hidden = !(sw.step === 'signin' && sw.detail === 'typing');
  $('swSteps').innerHTML = sw.steps.map((k, i) => {
    const st = i < cur ? 'done' : i === cur ? 'now' : '';
    const label = sw.detail === 'update' && i === cur && sw.pct != null ? t('sw.play_updatePct', { pct: sw.pct })
      : sw.detail && i === cur && I18N.STRINGS.en['sw.' + k + '_' + sw.detail] ? t('sw.' + k + '_' + sw.detail) : t(SW_KEYS[k] || k);
    return `<li class="${st}"><span class="sw-dot">${st === 'done' ? '<svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>' : ''}</span>${esc(label)}</li>`;
  }).join('');
}
$('swHide').onclick = () => { swHidden = S.switching ? S.switching.n : 0; renderSwitching(S.switching); };
$('swCancel').onclick = () => api.cancelSwitch();

function renderLogin(l) {
  // while the steps screen runs, only a failure or a question of the Riot Client (code, captcha) needs its own box
  if (l && l.stage !== 'failed' && l.stage !== 'check' && S.switching && S.switching.n !== swHidden) l = null;
  $('loginBox').hidden = !l;
  if (!l) return;
  const failed = l.stage === 'failed';
  const stage = ['wait', 'typing', 'verify', 'check'].includes(l.stage) ? l.stage : 'wait';
  // another window came to the front while typing: its own title, and a way to try again at once
  const interrupted = failed && l.msgKey === 'af.lostfocus';
  $('loginTitle').textContent = interrupted ? t('login.interrupted') : failed ? t('login.failed') : t('login.' + stage, { name: l.name || '' });
  $('loginRetry').hidden = !(interrupted && lastLoginId && S.accounts.some(a => a.puuid === lastLoginId));
  $('loginText').textContent = failed ? (l.msgKey ? t(l.msgKey) : (l.msg || '')) + t('login.manual') : t('login.' + stage + 'T', { name: l.name || '' });
  $('loginSpin').hidden = failed || l.stage === 'check';
  $('loginFail').hidden = !failed;
  $('loginDismiss').textContent = failed ? t('common.close') : t('common.hide');
  // a code, a captcha or a wrong password: what to do by hand – the app keeps waiting and goes on by itself
  const manual = l.stage === 'check' || (failed && l.msgKey !== 'm.timeout');
  $('loginManual').hidden = !manual;
  if (manual) $('loginSteps').innerHTML = ['login.step1', 'login.step2', failed ? 'login.step3f' : 'login.step3'].map(k => `<li>${esc(t(k))}</li>`).join('');
}
$('loginRc').onclick = () => api.showRiotClient();
$('loginRetry').onclick = async () => { await api.dismissLogin(); switchTo(lastLoginId); };

// ---------- actions ----------
let toastTimer;
function toast(msg, err) {
  const el = $('toast');
  el.textContent = msg;
  el.className = 'toast show' + (err ? ' err' : '');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.className = 'toast' + (err ? ' err' : '')), 3200);
}
// errors from the main process come as keys (m.*), older ones as plain text
const errText = r => (r.errorKey ? t(r.errorKey) : r.error);

// danger: text of a big red warning above the question; the safe button gets the focus then
function confirmBox(title, text, yes = t('common.anyway'), danger = '') {
  return new Promise(res => {
    $('confirmTitle').textContent = title;
    $('confirmText').textContent = text;
    $('confirmYes').textContent = yes;
    $('confirmDanger').hidden = !danger;
    $('confirmDangerText').textContent = danger;
    $('confirm').classList.toggle('danger', !!danger);
    $('confirm').hidden = false;
    (danger ? $('confirmNo') : $('confirmYes')).focus();
    const done = v => { $('confirm').hidden = true; $('confirmYes').onclick = $('confirmNo').onclick = null; document.removeEventListener('keydown', key, true); res(v); };
    const key = e => { if (e.key === 'Escape') { e.stopPropagation(); done(false); } };
    document.addEventListener('keydown', key, true);
    $('confirmYes').onclick = () => done(true);
    $('confirmNo').onclick = () => done(false);
  });
}

// asks for a password. o: { title, text, ok, confirm (type twice), skip (label of a 3rd button),
// min (minimum length), check (async v => error text or null) }. Resolves the password, 'skip' or null.
function passBox(o) {
  return new Promise(res => {
    $('passTitle').textContent = o.title;
    $('passText').textContent = o.text || '';
    $('passOk').textContent = o.ok || t('common.ok');
    $('passAgainRow').hidden = !o.confirm;
    $('passSkip').hidden = !o.skip;
    $('passSkip').textContent = o.skip || '';
    $('passCancel').hidden = !!o.noCancel;
    $('passIn').value = $('passAgain').value = '';
    $('passErr').hidden = true;
    $('passBox').hidden = false;
    $('passIn').focus();
    const err = m => { $('passErr').textContent = m; $('passErr').hidden = false; };
    const done = v => { $('passBox').hidden = true; $('passForm').onsubmit = $('passSkip').onclick = $('passCancel').onclick = null; res(v); };
    $('passForm').onsubmit = async e => {
      e.preventDefault();
      const v = $('passIn').value;
      if (v.length < (o.min || 1)) return err(t('pw.short', { n: o.min || 1 }));
      if (o.confirm && v !== $('passAgain').value) return err(t('pw.mismatch'));
      if (o.check) { const m = await o.check(v); if (m) { $('passIn').select(); return err(m); } }
      done(v);
    };
    $('passSkip').onclick = () => done('skip');
    $('passCancel').onclick = () => done(null);
  });
}

async function guardRunningGame() {
  const p = S.live && S.live.phase;
  if (!RISKY.includes(p)) return true;
  return confirmBox(t('sw.risky', { phase: t('phase.' + p) }), p === 'ChampSelect' ? t('sw.dodge') : t('sw.abort'));
}

let lastLoginId = null;   // for "Log in again" after an interrupted login
async function switchTo(id) {
  if (S.busy) return;
  lastLoginId = id;
  if (id === S.active && S.live && S.live.puuid === id) return toast(t('sw.already'));
  const a = S.accounts.find(x => x.puuid === id);
  const p = S.live && S.live.phase;
  const pen = a && !a.placeholder && (a.lowPrio ? { low: a.lowPrio } : tilePenalty(a));
  if (RISKY.includes(p)) {
    // in champ select / in game: always ask, with the warning
    if (!(await guardRunningGame())) return;
  } else if (pen) {
    // a locked account: always asked, whatever the setting – games only start after the penalty
    const what = pen.low ? t('sw.penLowPrio', { what: lowPrioText(pen.low) || t('pen.lowPrio') })
      : t('sw.penLock', { reason: reasonText({ code: pen.code, args: pen.args }), left: pen.until ? leftText(pen.until) : '–' });
    if (!(await confirmBox(t('sw.penTitle', { name: fullName(a) }), what, t('sw.penBtn')))) return;
  } else if (!S.settings || S.settings.confirmSwitch !== false) {
    const name = a ? fullName(a) : t('sw.this');
    const ok = await confirmBox(t('sw.confirm', { name }), S.live && S.live.clientUp ? t('sw.restart') : t('sw.start'), t('sw.btn'));
    if (!ok) return;
  }
  toast(t('sw.to', { name: a ? dispName(a) : '…' }));
  const r = await api.switchTo(id);
  // open: Riot and League run as this account already; kept: its sign-in was still there, only League starts
  if (!r.ok) toast(errText(r), true); else toast(t(r.fast === 'open' ? 'sw.already' : r.fast === 'kept' ? 'sw.kept' : 'sw.starting'));
}

function openDrawer(open) {
  if (open && view === 'settings') showView('accounts');
  $('drawer').classList.toggle('open', open);
  $('navAdd').classList.toggle('active', open);
  $('navAccounts').classList.toggle('active', !open && (typeof view === 'undefined' || view === 'accounts'));
  syncPush();
}

function showMenu(id, x, y) {
  menuFor = id;
  const a = S.accounts.find(acc => acc.puuid === id);
  const here = a ? catOf(a) : '';
  const targets = cats().filter(c => c.id !== here).map(c => [c.id, c.name]);
  if (here) targets.unshift(['', t('cat.none')]);
  $('menuCats').innerHTML = targets.length
    ? `<hr><div class="menu-label">${t('menu.moveTo')}</div>` + targets.map(([cid, n]) => `<button data-act="move" data-cat="${esc(cid)}">${esc(n)}</button>`).join('')
    : '';
  $('menu').querySelectorAll('[data-real]').forEach(el => (el.hidden = !a || !!a.placeholder));
  const m = $('menu');
  m.hidden = false;
  const w = m.offsetWidth, h = m.offsetHeight;
  m.style.left = Math.min(x, innerWidth - w - 8) + 'px';
  m.style.top = Math.min(y, innerHeight - h - 8) + 'px';
}

function editNote(id) {
  const tile = document.querySelector(`.tile[data-id="${CSS.escape(id)}"]`);
  const a = S.accounts.find(x => x.puuid === id);
  if (!tile || !a) return;
  const slot = tile.querySelector('[data-note]');
  slot.className = 'note';
  slot.innerHTML = `<input class="note-edit" maxlength="24" placeholder="${esc(t('menu.notePh'))}">`;
  const inp = slot.querySelector('input');
  inp.value = a.note || '';
  inp.focus(); inp.select();
  let done = false;
  const finish = ok => {
    if (done) return; done = true;
    const v = inp.value.trim();
    if (ok && v !== (a.note || '')) { a.note = v; api.setNote(id, v); }
    inp.blur();
    render();
  };
  inp.addEventListener('click', e => e.stopPropagation());
  inp.addEventListener('keydown', e => { if (e.key === 'Enter') finish(true); if (e.key === 'Escape') finish(false); });
  inp.addEventListener('blur', () => finish(true));
}

// ---------- events ----------
$('board').addEventListener('click', e => {
  const sec = e.target.closest('section.cat');
  if (sec && e.target.closest('[data-cat-toggle]')) return api.catToggle(sec.dataset.cat);
  if (sec && e.target.closest('[data-cat-more]')) {
    const b = e.target.closest('[data-cat-more]').getBoundingClientRect();
    return showCatMenu(sec.dataset.cat, b.left, b.bottom + 4);
  }
  const tile = e.target.closest('.tile');
  if (!tile) return;
  if (e.target.closest('[data-more]')) {
    const r = e.target.closest('[data-more]').getBoundingClientRect();
    return showMenu(tile.dataset.id, r.left, r.bottom + 4);
  }
  if (e.target.closest('input')) return;
  if (e.target.closest('[data-reveal]')) return toggleReveal(tile.dataset.id);
  const id = tile.dataset.id, now = Date.now();
  if (e.ctrlKey || e.metaKey || e.shiftKey) { lastTileClick = { id: null, t: 0 }; return pickTile(id, e.shiftKey); }
  if (picked.size) { picked.clear(); lastPick = null; }
  if (lastTileClick.id === id && now - lastTileClick.t < 450) { lastTileClick = { id: null, t: 0 }; return switchTo(id); }
  lastTileClick = { id, t: now };
  selectAccount(id);
});
let lastTileClick = { id: null, t: 0 };
$('board').addEventListener('dblclick', e => {
  const tile = e.target.closest('.tile');
  if (tile) return;   // handled in the click handler above
  const sec = e.target.closest('section.cat');
  if (sec && sec.dataset.cat && e.target.closest('[data-cat-name]')) { renameCat = sec.dataset.cat; render(); }
});
$('board').addEventListener('keydown', e => {
  if (!e.target.matches('[data-cat-input]')) return;
  if (e.key === 'Enter') finishRename(true);
  if (e.key === 'Escape') { e.stopPropagation(); finishRename(false); }
});
$('board').addEventListener('focusout', e => { if (e.target.matches('[data-cat-input]')) finishRename(true); });
$('board').addEventListener('contextmenu', e => {
  const head = e.target.closest('.cat-head');
  const hsec = head && head.closest('section.cat');
  if (hsec && hsec.dataset.cat) { e.preventDefault(); return showCatMenu(hsec.dataset.cat, e.clientX, e.clientY); }
  const tile = e.target.closest('.tile');
  if (!tile) return;
  e.preventDefault();
  showMenu(tile.dataset.id, e.clientX, e.clientY);
});

$('menu').addEventListener('click', async e => {
  if (e.target.closest('.sub-btn')) return;   // just opens the submenu
  const btn = e.target.closest('[data-act]');
  const act = btn && btn.dataset.act;
  const id = menuFor;
  $('menu').hidden = true;
  if (!act || !id) return;
  const a = S.accounts.find(x => x.puuid === id);
  if (act === 'switch') switchTo(id);
  if (act === 'note') editNote(id);
  if (act === 'move') moveTo(id, btn.dataset.cat || '');
  if (act === 'cred') openCred(id);
  if (act === 'open' && a) openSite(a, btn.dataset.site);
  if (act === 'profile') openOverviewOf(id);
  if (act === 'remove' && a && await confirmBox(t('menu.removeTitle', { name: dispName(a) }), t('menu.removeText'), t('menu.remove'))) {
    api.remove(id);
  }
});
let catMenuFor = null;
function showCatMenu(id, x, y) {
  catMenuFor = id;
  const i = cats().findIndex(c => c.id === id);
  $('catMenu').querySelector('[data-cact=up]').hidden = i <= 0;
  $('catMenu').querySelector('[data-cact=down]').hidden = i >= cats().length - 1;
  const m = $('catMenu');
  m.hidden = false;
  m.style.left = Math.min(x, innerWidth - m.offsetWidth - 8) + 'px';
  m.style.top = Math.min(y, innerHeight - m.offsetHeight - 8) + 'px';
}
$('catMenu').addEventListener('click', async e => {
  const act = e.target.dataset.cact, id = catMenuFor;
  $('catMenu').hidden = true;
  const c = cats().find(x => x.id === id);
  if (!act || !c) return;
  if (act === 'rename') { renameCat = id; render(); }
  if (act === 'up') api.catMove(id, -1);
  if (act === 'down') api.catMove(id, 1);
  if (act === 'del') {
    const n = S.accounts.filter(a => catOf(a) === id).length;
    if (!n || await confirmBox(t('cat.delTitle', { name: c.name }), n === 1 ? t('cat.delOne') : t('cat.delMany', { n }), t('common.delete'))) api.catDel(id);
  }
});
$('addCat').onclick = async () => {
  const id = await api.catAdd(t('cat.new'));
  renameCat = id;
  // the state push from main renders the new section with its name field open
};
document.addEventListener('click', e => {
  if (!e.target.closest('.menu') && !e.target.closest('[data-more]')) $('menu').hidden = true;
  if (!e.target.closest('#catMenu') && !e.target.closest('[data-cat-more]')) $('catMenu').hidden = true;
});
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape') return;
  $('menu').hidden = true; openDrawer(false); closeTileEditor();
  if (!$('credBox').hidden) closeCred();
});

// drag tiles: a gold line shows where the tile will slide in (before or after the tile under the
// mouse); dropping on an empty part of a category puts it at the end of that category
let dragId = null;
function clearDrop() { document.querySelectorAll('.drop, .ins-before, .ins-after').forEach(x => x.classList.remove('drop', 'ins-before', 'ins-after')); }
// the tile under the mouse and which side of it the mouse is on
function dropSpot(e) {
  const tile = e.target.closest('.tile');
  if (!tile || tile.dataset.id === dragId) return { tile: null };
  const r = tile.getBoundingClientRect();
  if (tile.classList.contains('row')) return { tile, after: e.clientY > r.top + r.height / 2 };
  return { tile, after: e.clientX > r.left + r.width / 2 };
}
// the account the dragged tile goes in front of (null = end of the category)
function beforeIdOf(spot) {
  if (!spot.tile) return null;
  if (!spot.after) return spot.tile.dataset.id;
  let n = spot.tile.nextElementSibling;
  while (n && (!n.classList.contains('tile') || n.dataset.id === dragId)) n = n.nextElementSibling;
  return n ? n.dataset.id : null;
}
$('board').addEventListener('dragstart', e => {
  const tile = e.target.closest('.tile');
  if (!tile) return;
  dragId = tile.dataset.id;
  e.dataTransfer.effectAllowed = 'move';
  // show the "No category" drop zone while dragging
  setTimeout(() => { dragging = true; render(); document.querySelector(`.tile[data-id="${CSS.escape(dragId)}"]`)?.classList.add('dragging'); }, 0);
});
$('board').addEventListener('dragend', () => { dragId = null; dragging = false; render(); });
$('board').addEventListener('dragover', e => {
  if (!dragId) return;
  const sec = e.target.closest('[data-cat]');
  if (!sec) return;
  e.preventDefault();
  clearDrop();
  const spot = dropSpot(e);
  if (spot.tile) spot.tile.classList.add(spot.after ? 'ins-after' : 'ins-before');
  else if (!e.target.closest('.tile')) (sec.closest('section.cat') || sec).classList.add('drop');
});
$('board').addEventListener('drop', e => {
  if (!dragId) return;
  const sec = e.target.closest('[data-cat]');
  if (!sec) return;
  e.preventDefault();
  const spot = dropSpot(e);
  const onSelf = !spot.tile && e.target.closest('.tile');
  const before = beforeIdOf(spot);
  const id = dragId;
  dragId = null; dragging = false;
  clearDrop();
  if (onSelf) return render();
  // moving a tile by hand = your own order from now on, starting from what you see
  if (sortMode() !== 'custom') {
    S.accounts = sortList(S.accounts);
    S.settings = { ...S.settings, sort: 'custom' };
    api.setSetting('sort', 'custom');
    toast(t('drag.toCustom'));
  }
  moveTo(id, sec.dataset.cat || '', before);
});

$('min').onclick = () => api.win('min');
// the whole screen and back, like a browser's button; its icon follows the window (also a double-click
// on the title bar or Windows + arrow keys – every resize asks again)
function winMaxShow(r) {
  if (!r || typeof r.max !== 'boolean') return;
  $('max').classList.toggle('on', r.max);
  $('max').title = t(r.max ? 'win.restore' : 'win.max');
}
$('max').onclick = async () => winMaxShow(await api.win('max'));
let winMaxT = 0;
window.addEventListener('resize', () => { clearTimeout(winMaxT); winMaxT = setTimeout(async () => winMaxShow(await api.win('is-max')), 200); });
$('toTray').onclick = async () => {
  const r = await api.win('tray');
  if (r && r.hint) { toast(t('tray.balloon')); setTimeout(() => api.win('tray'), 2600); }
};
// quitting: a short notice that closes the app by itself (nothing to click away)
let quitting = false;
$('close').onclick = () => {
  if (quitting) return;
  quitting = true;
  $('quitBox').hidden = false;
  void $('quitBox').offsetWidth;                       // let it lay out first, so the bar can animate
  setTimeout(() => $('quitBox').classList.add('run'), 30);
  setTimeout(() => api.win('quit'), 2600);
};
$('search').addEventListener('input', render);
$('sort').onchange = () => api.setSetting('sort', $('sort').value);
api.onTraySwitch(id => stateReady.then(() => switchTo(id)));   // a freshly opened window loads its state first
api.onToast(k => {
  if (typeof k === 'string') return toast(t(k));
  // a renamed account names both Riot IDs: not in streamer mode
  if (k.key === 'acc.renamed' && hides('name')) return;
  toast(t(k.key, k.vars), !!k.err);
});
$('addAcc').onclick = () => openDrawer(!$('drawer').classList.contains('open'));
$('navAdd').onclick = () => openDrawer(!$('drawer').classList.contains('open'));
$('emptyAdd').onclick = () => openDrawer(true);
$('drawerClose').onclick = () => openDrawer(false);
$('toolRefresh').onclick = async () => {
  if (!S.live || !S.live.clientUp) return toast(t('refresh.later'));
  const r = await api.refresh();
  toast(r && r.busy ? t('refresh.busy') : t('refresh.done'));
};
$('optCurrent').onclick = async () => {
  const r = await api.addCurrent();
  if (r.ok) { openDrawer(false); toast(t('add.currentSaved')); } else toast(errText(r), true);
};
$('addForm').onsubmit = async e => {
  e.preventDefault();
  const riotId = $('addRiotId').value.trim(), u = $('addUser').value.trim(), p = $('addPass').value;
  // a Riot ID (or profile link) alone is enough; a login needs both fields
  if ((!u || !p) && (u || p || !riotId)) return toast(t('add.fill'), true);
  const r = await api.addSaved({ riotId, u, p });
  if (!r.ok) return toast(errText(r), true);
  $('addRiotId').value = $('addUser').value = $('addPass').value = '';
  openDrawer(false);
  if (r.puuid) selectAccount(r.puuid);
  toast(r.existed ? t('add.existed') : r.noLogin ? t(r.found ? 'add.idFound' : 'add.idLater')
    : r.found ? t('add.savedFound') : r.riotId ? t('add.savedLater') : t('add.saved'));
};
$('optManual').onclick = async () => {
  if (!(await guardRunningGame())) return;
  openDrawer(false);
  const r = await api.addNew(null);
  if (!r.ok) toast(errText(r), true);
};

// a saved login on the clipboard: the name at once, the password after Windows Hello (or the app
// password where Hello isn't set up); kept out of the clipboard history, cleared after 30 s
async function copyLogin(id, what) {
  let r = await api.copyLogin(id, what);
  if (r && r.noHello) {
    if (!S.hasLock) return toast(t('reveal.noHello'), true);
    const p = await passBox({ title: t('p.copyPass'), text: t('reveal.askCopy'), ok: t('p.copyPass') });
    if (p === null) return;
    r = await api.copyLogin(id, what, p);
    if (r && r.denied) return toast(t('pw.wrong'), true);
  }
  if (r && r.ok) toast(t(what === 'pass' ? 'copy.pass' : 'copy.user'));
  else if (!(r && r.denied)) toast(t('copy.failed'), true);
}
// the saved password of the login details: shown after Windows Hello (PIN, fingerprint …)
// confirms it's you – or the app password where Windows Hello isn't set up
async function revealSaved() {
  const a = S.accounts.find(x => x.puuid === credFor);
  if (!a || !a.hasCred) return false;
  let r = await api.revealPass(credFor);
  if (r && r.noHello) {
    if (!S.hasLock) { toast(t('reveal.noHello'), true); return true; }
    const p = await passBox({ title: t('cred.title'), text: t('reveal.askApp'), ok: t('reveal.show') });
    if (p === null) return true;
    r = await api.revealPass(credFor, p);
    if (!(r && r.ok)) { toast(t('pw.wrong'), true); return true; }
  }
  if (r && r.ok) { $('credPass').value = r.p; $('credPass').type = 'text'; }
  return true;
}
// show / hide password
document.querySelectorAll('[data-eye]').forEach(b => b.onclick = async () => {
  if (b.dataset.eye === 'credPass' && !$('credPass').value && $('credPass').type === 'password' && await revealSaved()) return;
  const inp = $(b.dataset.eye);
  inp.type = inp.type === 'password' ? 'text' : 'password';
  b.classList.toggle('on', inp.type === 'text');
});

// login details for an existing account
let credFor = null;
async function openCred(id) {
  const a = S.accounts.find(x => x.puuid === id);
  if (!a) return;
  credFor = id;
  $('credFor').textContent = fullName(a);
  $('credUser').value = a.hasCred ? await api.getCredUser(id) : '';
  $('credUser').type = hides('login') ? 'password' : 'text';   // login name not readable on stream
  $('credPass').value = '';
  $('credPass').type = 'password';
  $('credPass').placeholder = a.hasCred ? t('cred.keep') : '';
  $('credDelete').hidden = !a.hasCred;
  // the Riot ID: shown when known (Riot's, can't be changed); a saved account without one can get it here
  const known = !!(a.gameName && a.tagLine);
  $('credRiotId').value = known ? (hides('name') ? '••••••' : a.gameName + (hides('tag') ? '' : '#' + a.tagLine)) : '';
  $('credRiotId').readOnly = known;
  $('credRiotRow').classList.toggle('ro', known);
  $('credBox').hidden = false;
  ($('credUser').value ? $('credPass') : $('credUser')).focus();
}
function closeCred() { $('credBox').hidden = true; $('credPass').value = ''; credFor = null; }
$('credCancel').onclick = closeCred;
$('credForm').onsubmit = async e => {
  e.preventDefault();
  const riotId = $('credRiotId').readOnly ? '' : $('credRiotId').value.trim();
  const r = await api.setCred(credFor, { u: $('credUser').value, p: $('credPass').value, riotId });
  if (!r.ok) return toast(errText(r), true);
  closeCred(); toast(riotId ? t(r.found ? 'add.savedFound' : 'add.savedLater') : t('cred.saved'));
};
$('credDelete').onclick = async () => {
  const id = credFor;
  closeCred();
  await api.delCred(id); toast(t('cred.deleted'));
};
$('loginDismiss').onclick = () => api.dismissLogin();
$('cancelAdd').onclick = () => api.cancelAdd();

// Don't rebuild the board while the user types a note / category name or drags a tile:
// that would wipe the input. Catch up as soon as they're done.
let renderLater = false;
const editing = () => dragId || (document.activeElement && document.activeElement.closest && document.activeElement.closest('#board input'));
api.onState(s => {
  S = s;
  vanguardBox();
  if (editing()) { renderLater = true; return; }
  render();
});
// League shows a Vanguard error (VAN 193 …): fixed without restarting the PC (login.rs "fixVanguard");
// "Ignore" holds until the error has gone once
const vg = { ignored: false, fixing: false };
function vanguardBox() {
  const bad = !!(S.live && S.live.vanguard);
  if (!bad) vg.ignored = false;
  $('vgBox').hidden = !bad || vg.ignored || vg.fixing;
}
$('vgIgnore').onclick = () => { vg.ignored = true; vanguardBox(); };
// the box's button, and the card in Tools (`card`; user 2026-12-12: "a button of its own")
async function fixVanguard(card) {
  // champion select: League closing is a dodge – asked first
  if (vg.fixing || !(await guardRunningGame())) return;
  if (card) card.classList.add('busy');
  vg.fixing = true;
  vanguardBox();
  const r = await api.tool('fixVanguard');
  vg.fixing = false;
  if (card) card.classList.remove('busy');
  vanguardBox();
  toast(t(r && r.ok ? 'vg.done' : 'tools.failed'), !(r && r.ok));
}
$('vgFix').onclick = () => fixVanguard();
document.addEventListener('focusout', () => setTimeout(() => { if (renderLater && !editing()) { renderLater = false; render(); } }, 0));
$('board').addEventListener('dragend', () => { if (renderLater) { renderLater = false; render(); } });
const stateReady = api.getState().then(s => { S = s; render(); });

// ---------- settings: a page of its own, one category at a time ----------
// Every group is a page: the categories on the left, a click shows that one alone on the right
// (the last one shown comes back when the settings open again). The legal note sits on "About".
let setPageShown = 0;
function showSetPage(i) {
  const secs = document.querySelectorAll('#setBook .set-sec');
  if (!secs.length) return;
  setPageShown = Math.max(0, Math.min(secs.length - 1, i));
  secs.forEach((s, n) => { s.hidden = n !== setPageShown; });
  document.querySelectorAll('.set-nav [data-setjump]').forEach(b => b.classList.toggle('on', +b.dataset.setjump === setPageShown));
  if (typeof showOv === 'function') showOv(null);
  $('setBook').scrollTop = 0;
  if (typeof window.onSetPage === 'function') window.onSetPage(secs[setPageShown]);
}
(function pageSettings() {
  const drawer = $('settingsDrawer');
  const top = drawer.querySelector('.drawer-head');
  const nav = document.createElement('nav');
  nav.className = 'set-nav';
  const book = document.createElement('div');
  book.className = 'set-book';
  book.id = 'setBook';
  for (let n = top.nextElementSibling; n;) { const next = n.nextElementSibling; book.appendChild(n); n = next; }
  const secs = [...book.querySelectorAll('.set-g')].map((head, i) => {
    const sec = document.createElement('section');
    sec.className = 'set-sec';
    sec.id = 'setSec' + i;
    const body = document.createElement('div');
    body.className = 'set-body';
    let n = head.nextElementSibling;
    while (n && !n.classList.contains('set-g') && !n.classList.contains('legal')) { const next = n.nextElementSibling; body.appendChild(n); n = next; }
    head.before(sec);
    sec.append(head, body);
    const b = document.createElement('button');
    b.dataset.setjump = String(i);
    b.dataset.i18n = head.dataset.i18n;
    b.textContent = t(head.dataset.i18n);
    nav.appendChild(b);
    return sec;
  });
  const legal = book.querySelector(':scope > .legal');
  if (legal && secs.length) secs[secs.length - 1].querySelector('.set-body').appendChild(legal);
  const page = document.createElement('div');
  page.className = 'set-page';
  page.append(nav, book);
  drawer.appendChild(page);
  // every setting back to its default (settings.rs to_reset says what stays), asked first
  const reset = document.createElement('button');
  reset.className = 'set-reset';
  reset.id = 'setReset';
  reset.dataset.i18n = 'set.reset';
  reset.textContent = t('set.reset');
  reset.onclick = async () => {
    if (!(await confirmBox(t('set.resetQ'), t('set.resetText'), t('set.resetYes')))) return;
    await api.resetSettings();
    toast(t('set.resetDone'));
  };
  nav.appendChild(reset);
  nav.addEventListener('click', e => {
    const b = e.target.closest('[data-setjump]');
    if (b) showSetPage(+b.dataset.setjump);
  });
  showSetPage(0);
})();

// ---------- help pages ("?"): "## " heading, "- " list item, other lines paragraphs ----------
const HELP_TITLES = { sources: 'src.title', keys: 'keys.title', helper: 'live.helper', tools: 'tools.title', stream: 'nav.stream', live: 'live.title', mh: 'mh.title' };
function openHelp(topic) {
  const lines = t('help.' + topic).split('\n');
  let html = '', list = false;
  for (const l of lines) {
    const li = l.startsWith('- ');
    if (list && !li) { html += '</ul>'; list = false; }
    if (l.startsWith('## ')) html += `<h3>${esc(l.slice(3))}</h3>`;
    else if (li) { if (!list) { html += '<ul>'; list = true; } html += `<li>${esc(l.slice(2))}</li>`; }
    else if (l.trim()) html += `<p>${esc(l)}</p>`;
  }
  if (list) html += '</ul>';
  $('helpTitle').textContent = t(HELP_TITLES[topic] || 'help.open');
  $('helpBody').innerHTML = html;
  $('helpBox').hidden = false;
  $('helpClose').focus();
}
document.addEventListener('click', e => {
  const b = e.target.closest('[data-help]');
  if (b) { e.preventDefault(); e.stopPropagation(); openHelp(b.dataset.help); }
}, true);
$('helpClose').onclick = () => ($('helpBox').hidden = true);
$('helpBox').addEventListener('click', e => { if (e.target === $('helpBox')) $('helpBox').hidden = true; });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !$('helpBox').hidden) { e.stopPropagation(); $('helpBox').hidden = true; } }, true);
