// Highlights: after a game of one of your accounts, the League client downloads its replay by itself
// when one of your rules matches – a Penta Kill, a score of 9 or more, or rules of your own (kills,
// deaths, KDA, damage, MVP, won, ranked only …; all conditions of a rule must hold, any rule is
// enough). Settings → Highlights. Rules and the last downloads are the setting "highlights"
// (settings.rs cleans it). Riot keeps a replay only for the current patch and only on the server
// League runs on, so it is fetched right after the game – once Riot has it ready, a few minutes later.
// Uses the globals of renderer.js (S, t, esc, $, toast, fmtDate) and matches-view.js (champName).

// the conditions: how they are set (a number, a multikill, or just there)
const HL_KEYS = {
  multi: { kind: 'multi', def: 5 },
  score: { min: 0, max: 10, step: 0.5, def: 9, op: '≥' },
  mvp: { kind: 'flag' },
  win: { kind: 'flag' },
  ranked: { kind: 'flag' },
  k: { min: 0, max: 99, step: 1, def: 15, op: '≥' },
  d: { min: 0, max: 99, step: 1, def: 2, op: '≤' },
  a: { min: 0, max: 99, step: 1, def: 20, op: '≥' },
  kda: { min: 0, max: 99, step: 0.5, def: 6, op: '≥' },
  dmg: { min: 0, max: 999999, step: 1000, def: 40000, op: '≥' },
};
const HL_MULTI = { 2: 'mh.double', 3: 'mh.triple', 4: 'mh.quadra', 5: 'mh.penta' };
// ready-made rules (their name follows the app's language until you rename them)
const HL_PRESETS = {
  penta: [{ k: 'multi', v: 5 }],
  quadra: [{ k: 'multi', v: 4 }],
  score9: [{ k: 'score', v: 9 }],
  mvp: [{ k: 'mvp', v: 1 }],
};
const hlDefault = () => ({ on: false, done: [], rules: [
  { id: 'penta', on: true, name: '', all: HL_PRESETS.penta },
  { id: 'score9', on: true, name: '', all: HL_PRESETS.score9 },
] });
function hlCfg() {
  const h = S.settings && S.settings.highlights;
  return h && Array.isArray(h.rules) ? h : hlDefault();
}
function hlSave(h) {
  S.settings = { ...S.settings, highlights: h };
  api.setSetting('highlights', h);
  hlSyncSettings(true);
}
const hlCopy = () => JSON.parse(JSON.stringify(hlCfg()));

// "Penta Kill", "Score ≥ 9", "Kills ≥ 15 · Deaths ≤ 2"
function hlCondText(c) {
  const d = HL_KEYS[c.k];
  if (!d) return '';
  if (d.kind === 'multi') return t(HL_MULTI[c.v] || 'mh.penta') + (c.v < 5 ? '+' : '');
  if (d.kind === 'flag') return t('hl.k.' + c.k);
  return `${t('hl.k.' + c.k)} ${d.op} ${c.k === 'dmg' ? Number(c.v).toLocaleString(locale()) : c.v}`;
}
const hlRuleName = r => r.name || (HL_PRESETS[r.id] && t('hl.p.' + r.id)) || r.all.map(hlCondText).join(' · ') || t('hl.ruleNew');

// does this rule hold for player i of game g? (pl: the placements, worked out once when needed)
function hlMatches(g, rule, i, pl) {
  const p = g.players[i];
  if (!rule.on || !rule.all.length || !p) return false;
  return rule.all.every(c => {
    switch (c.k) {
      case 'multi': return (p.multi || 0) >= c.v;
      case 'score': return pl().rating(i) >= c.v;
      case 'mvp': return pl().mvp === i;
      case 'win': return !!p.win;
      case 'ranked': return Stats.RANKED_QUEUES.includes(g.q);
      case 'k': return (p.k || 0) >= c.v;
      case 'd': return (p.d || 0) <= c.v;
      case 'a': return (p.a || 0) >= c.v;
      case 'kda': return Stats.kda(p.k || 0, p.d || 0, p.a || 0) >= c.v;
      case 'dmg': return (p.dmg || 0) >= c.v;
      default: return false;
    }
  });
}
// the first rule one of your accounts in this game meets: { rule, champ } or null
function hlFirstMatch(g, h, own) {
  if (!g || !Array.isArray(g.players) || (g.dur && g.dur < Stats.REMAKE_SEC)) return null;
  let placed = null;
  const pl = () => (placed = placed || Mvp.placements(g));
  for (let i = 0; i < g.players.length; i++) {
    if (!own.has(g.players[i].puuid)) continue;
    const rule = h.rules.find(r => hlMatches(g, r, i, pl));
    if (rule) return { rule, champ: g.players[i].champ || 0 };
  }
  return null;
}

// champion names (the list Live loads; fetched here if Live wasn't opened yet)
async function hlChamps() {
  if (typeof champs === 'undefined' || champs.length) return;
  const c = await api.champions();
  if (Array.isArray(c) && c.length) champs = c;
}
const hlChamp = id => (typeof champName === 'function' && champName(id)) || '?';

// ---------- after a game: look, wait for Riot, download ----------
const HL_RECENT = 6 * 3600 * 1000;   // games that ended up to 6 hours ago (after that the patch may change)
const HL_GIVE_UP = 40 * 60 * 1000;  // a replay that isn't ready after 40 minutes won't come
const hl = { looked: new Set(), queue: [], busy: false, warned: false };

async function hlLook() {
  const h = hlCfg();
  if (!h.on || hl.busy || !h.rules.some(r => r.on && r.all.length)) return;
  hl.busy = true;
  try {
    const d = await api.matches({ puuid: null, queue: null });
    const since = Date.now() - HL_RECENT;
    const done = new Set(h.done.map(x => x.id));
    const rows = ((d && d.index) || []).filter(r => r[1] >= since && !hl.looked.has(String(r[0])) && !done.has(String(r[0]))).slice(0, 10);
    if (rows.length) {
      const games = (await api.matchesGet(rows.map(r => r[0]))) || [];
      const own = new Set((S.accounts || []).map(a => a.puuid));
      for (const g of games) {
        hl.looked.add(String(g.id));
        const m = hlFirstMatch(g, h, own);
        if (m && !hl.queue.some(q => q.id === String(g.id))) hl.queue.push({ id: String(g.id), rule: hlRuleName(m.rule), champ: m.champ, since: Date.now(), asked: false });
      }
    }
    await hlWork();
  } catch (e) { console.warn('highlights', e); }
  hl.busy = false;
}
// each queued game: ready → download; downloading → wait; downloaded → remember it
async function hlWork() {
  for (const q of [...hl.queue]) {
    const r = (await api.replay(q.id, 'state')) || {};
    const st = r.state || '';
    if (st === 'inGame' || st === 'noClient') return; // later, all of them
    if (st === 'disabled') {
      if (!hl.warned) { hl.warned = true; toast(t('hl.disabled'), true); }
      return;
    }
    if (st === 'download') {
      if (q.asked) continue;
      q.asked = true;
      await api.replay(q.id, 'download');
      await hlChamps();
      toast(t('hl.started', { rule: q.rule, champ: hlChamp(q.champ) }));
      continue;
    }
    if (st === 'watch') {
      hl.queue = hl.queue.filter(x => x !== q);
      const h = hlCopy();
      if (!h.done.some(x => x.id === q.id)) {
        h.done = [{ id: q.id, at: Date.now(), rule: q.rule, champ: q.champ }, ...h.done].slice(0, 40);
        hlSave(h);
      }
      continue;
    }
    // checking, downloading, incompatible, missingOrExpired, error …: wait, up to a point
    if (Date.now() - q.since > HL_GIVE_UP) hl.queue = hl.queue.filter(x => x !== q);
  }
}
api.onMatchesChanged(() => hlLook());
setInterval(() => { if (hl.queue.length) hlLook(); }, 60000);
setTimeout(hlLook, 8000);

// ---------- a clip of a downloaded replay (clip.rs films it through League's Replay API) ----------
// The moment: the player's longest kill chain – each kill within 10 s of the one before (League's
// multikill timer; a Penta may come up to 30 s after the Quadra), from 8 s before the first kill to
// 4 s after the last. Kills: [second, killer, victim, …] from the stored timeline. null: no kill.
const HL_CLIP_BEFORE = 8, HL_CLIP_AFTER = 4;
function hlClipSpan(g, i) {
  const ks = ((g && g.kills) || []).filter(k => k[1] === i).map(k => k[0]).sort((a, b) => a - b);
  if (!ks.length) return null;
  let best = { a: ks[0], b: ks[0], n: 1 }, cur = best;
  for (const s of ks.slice(1)) {
    const gap = s - cur.b;
    cur = gap <= 10 || (cur.n === 4 && gap <= 30) ? { a: cur.a, b: s, n: cur.n + 1 } : { a: s, b: s, n: 1 };
    if (cur.n > best.n) best = cur;
  }
  return { start: Math.max(0, best.a - HL_CLIP_BEFORE), end: best.b + HL_CLIP_AFTER, kills: best.n };
}
const hlDay = ms => { const d = new Date(ms); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
// the clip being cut: { id, step: loading | recording | saving, pct } (one at a time)
let hlClipNow = null;
const HL_CLIP_WHY = { inGame: 'hl.watchInGame', replayOn: 'hl.clipReplayOn', noClient: 'hl.clipNoClient', noReplay: 'hl.clipNoReplay', cfg: 'hl.clipCfg', busy: 'hl.clipBusy', noKills: 'hl.clipNoKills' };
const hlClipWhy = why => (HL_CLIP_WHY[why] ? t(HL_CLIP_WHY[why]) : t('hl.clipFail', { why: why || '?' }));
function hlClipLabel(id) {
  const c = hlClipNow && hlClipNow.id === id ? hlClipNow : null;
  if (!c) return t('hl.clip');
  if (c.step === 'recording') return t('hl.clipRec', { pct: c.pct || 0 });
  return t(c.step === 'saving' ? 'hl.clipSaving' : 'hl.clipLoading');
}
// every clip button: the one in the Highlights list (its text) and the match history's (an icon: its tip)
function hlClipShow() {
  for (const b of document.querySelectorAll('[data-hlclip]')) {
    const id = b.dataset.hlclip;
    if (b.classList.contains('mh-rpb')) {
      b.title = hlClipLabel(id) + ' – ' + t('hl.clipT');
      b.classList.toggle('busy', !!hlClipNow && hlClipNow.id === id);
    } else b.textContent = hlClipLabel(id);
    b.disabled = !!hlClipNow;
  }
}
document.addEventListener('click', e => {
  const b = e.target.closest('.mh-rpb[data-hlclip]');
  if (b && !b.disabled) hlClip(b.dataset.hlclip);
});
async function hlClip(id) {
  if (hlClipNow) return toast(t('hl.clipBusy'), true);
  const x = hlCfg().done.find(d => d.id === id) || {};
  const g = ((await api.matchesGet([id])) || [])[0];
  const own = new Set((S.accounts || []).map(a => a.puuid));
  const ps = (g && Array.isArray(g.players)) ? g.players : [];
  let i = ps.findIndex(p => own.has(p.puuid) && (!x.champ || p.champ === x.champ));
  if (i < 0) i = ps.findIndex(p => own.has(p.puuid));
  const span = i >= 0 ? hlClipSpan(g, i) : null;
  if (!span) return toast(t('hl.clipNoKills'), true);
  await hlChamps();
  const p = ps[i], c = (typeof champById === 'function' && champById(p.champ)) || {};
  const follow = [...new Set([c.alias, c.name, p.name].filter(Boolean))];
  hlClipNow = { id, step: 'loading', pct: 0 };
  hlClipShow();
  // the name: the rule that downloaded it, else the multikill of the chain ("Triple Kill")
  const rule = x.rule || (span.kills >= 2 ? t(HL_MULTI[Math.min(5, span.kills)]) : '');
  const r = await api.clip(id, span.start, span.end, rule, hlChamp(p.champ), hlDay(g.t || x.at || Date.now()), follow);
  if (!r || !r.ok) {
    hlClipNow = null;
    hlClipShow();
    toast(hlClipWhy(r && r.why), true);
  }
}
api.onClip(e => {
  if (!e || !e.id) return;
  if (e.step === 'done' || e.step === 'failed') {
    hlClipNow = null;
    if (e.step === 'done') toast(t('hl.clipDone', { file: e.file || '' }));
    else toast(hlClipWhy(e.why), true);
  } else hlClipNow = { id: e.id, step: e.step, pct: e.pct || 0 };
  hlClipShow();
});

// ---------- Settings → Highlights: the switch and the rules, right on that page ----------
// The rules are drawn again after a change of their own and when the page is shown – not while a
// field of theirs is in use (a state push would throw away what is being typed); then when it's left.
let hlHeld = false;
function hlSyncSettings(render = false) {
  const box = $('hlOn');
  if (box) box.checked = !!hlCfg().on;
  if (render) hlRender();
}
if ($('hlOn')) $('hlOn').onchange = e => { const h = hlCopy(); h.on = e.target.checked; hlSave(h); if (h.on) hlLook(); };
api.onState(() => hlSyncSettings());
// the page comes into view (renderer.js showSetPage): champion names for the list, fresh rules
const hlPrevSetPage = window.onSetPage;
window.onSetPage = sec => {
  if (typeof hlPrevSetPage === 'function') hlPrevSetPage(sec);
  if (sec && sec.contains($('hlPanel'))) { hlRender(); hlChamps().then(hlRender); hlLoadFolders(); }
};

function hlCondHtml(c) {
  const d = HL_KEYS[c.k];
  const x = `<button type="button" class="hl-x" data-hlx="${c.k}" title="${esc(t('common.delete'))}">×</button>`;
  if (d.kind === 'flag') return `<span class="hl-cond flag">${esc(t('hl.k.' + c.k))}${x}</span>`;
  if (d.kind === 'multi') {
    return `<span class="hl-cond"><select data-hlv="multi">${[2, 3, 4, 5].map(n => `<option value="${n}"${c.v === n ? ' selected' : ''}>${esc(t(HL_MULTI[n]) + (n < 5 ? '+' : ''))}</option>`).join('')}</select>${x}</span>`;
  }
  return `<span class="hl-cond">${esc(t('hl.k.' + c.k))} ${d.op} <input type="number" data-hlv="${c.k}" value="${c.v}" min="${d.min}" max="${d.max}" step="${d.step}">${x}</span>`;
}
function hlRuleHtml(r) {
  const free = Object.keys(HL_KEYS).filter(k => !r.all.some(c => c.k === k));
  return `<div class="hl-rule${r.on ? '' : ' off'}" data-hlr="${esc(r.id)}">
    <div class="hl-head">
      <label class="toggle mini"><input type="checkbox" data-hlon${r.on ? ' checked' : ''}><span class="sw"></span></label>
      <input class="hl-name" data-hlname maxlength="40" value="${esc(r.name)}" placeholder="${esc(hlRuleName({ ...r, name: '' }))}">
      <button type="button" class="hl-del" data-hldel title="${esc(t('hl.delRule'))}">×</button>
    </div>
    <div class="hl-conds">${r.all.map(hlCondHtml).join('')}
      ${free.length ? `<select class="hl-add" data-hladd><option value="">${esc(t('hl.addCond'))}</option>${free.map(k => `<option value="${k}">${esc(t('hl.k.' + k))}</option>`).join('')}</select>` : ''}
      ${r.all.length ? '' : `<small class="hl-empty">${esc(t('hl.needCond'))}</small>`}
    </div>
  </div>`;
}
function hlRender() {
  const box = $('hlPanel');
  if (!box) return;
  if (box.contains(document.activeElement) && /^(INPUT|SELECT)$/.test(document.activeElement.tagName)) { hlHeld = true; return; }
  hlHeld = false;
  const h = hlCfg();
  const presets = Object.keys(HL_PRESETS).filter(id => !h.rules.some(r => r.id === id));
  const done = h.done.map(x => `<div class="hl-done"><span><b>${esc(hlChamp(x.champ))}</b> · ${esc(x.rule)}</span>
    <small>${esc(fmtDate(x.at))}</small><button type="button" class="btn small" data-hlclip="${esc(x.id)}" title="${esc(t('hl.clipT'))}"${hlClipNow ? ' disabled' : ''}>${esc(hlClipLabel(x.id))}</button>
    <button type="button" class="btn small" data-hlwatch="${esc(x.id)}">${esc(t('hl.watch'))}</button></div>`).join('');
  box.innerHTML = `<p class="fine">${esc(t('hl.intro'))}</p>
    <div class="hl-g">${esc(t('hl.rulesHead'))}</div>
    <div class="hl-rules">${h.rules.map(hlRuleHtml).join('') || `<p class="fine">${esc(t('hl.noRules'))}</p>`}</div>
    <div class="hl-presets">${presets.map(id => `<button type="button" class="chip" data-hlpreset="${id}">+ ${esc(t('hl.p.' + id))}</button>`).join('')}
      ${h.rules.length < 12 ? `<button type="button" class="chip gold" data-hlnew>+ ${esc(t('hl.ruleOwn'))}</button>` : ''}</div>
    <div class="hl-g">${esc(t('hl.doneHead'))}</div>
    <div class="hl-donelist">${done || `<p class="fine">${esc(t('hl.noneYet'))}</p>`}</div>
    <div class="hl-foot">${['replays', 'highlights'].map(k => `<div class="hl-fold"><button type="button" class="btn small" data-hlfolder="${k}">${esc(t(k === 'replays' ? 'hl.folder' : 'hl.folderHl'))}</button>
      <small title="${esc(t('hl.folderT'))}">${esc((hlFolders && hlFolders[k]) || '')}</small></div>`).join('')}</div>`;
}
// League's replay and highlights folders (its settings, In-Game → Replays), shown under the buttons;
// asked when the page is shown
let hlFolders = null;
async function hlLoadFolders() {
  const r = await api.leagueFolders();
  if (!r || (hlFolders && hlFolders.replays === r.replays && hlFolders.highlights === r.highlights)) return;
  hlFolders = r;
  hlRender();
}
if ($('hlPanel')) {
  $('hlPanel').addEventListener('click', e => hlClick(e));
  $('hlPanel').addEventListener('change', e => hlChange(e));
  $('hlPanel').addEventListener('focusout', () => setTimeout(() => { if (hlHeld && !$('hlPanel').contains(document.activeElement)) hlRender(); }, 0));
}
// one rule changed and saved
function hlEdit(id, fn) {
  const h = hlCopy();
  const r = h.rules.find(x => x.id === id);
  if (!r) return;
  fn(r, h);
  hlSave(h);
}
const hlRuleOf = el => { const r = el.closest('[data-hlr]'); return r && r.dataset.hlr; };
async function hlClick(e) {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.hlpreset) {
    const h = hlCopy();
    h.rules.push({ id: b.dataset.hlpreset, on: true, name: '', all: HL_PRESETS[b.dataset.hlpreset] });
    return hlSave(h);
  }
  if (b.hasAttribute('data-hlnew')) {
    const h = hlCopy();
    let n = 1;
    while (h.rules.some(r => r.id === 'own' + n)) n++;
    h.rules.push({ id: 'own' + n, on: true, name: '', all: [] });
    return hlSave(h);
  }
  if (b.hasAttribute('data-hldel')) {
    const id = hlRuleOf(b), h = hlCopy();
    h.rules = h.rules.filter(r => r.id !== id);
    return hlSave(h);
  }
  if (b.dataset.hlx) return hlEdit(hlRuleOf(b), r => { r.all = r.all.filter(c => c.k !== b.dataset.hlx); });
  if (b.dataset.hlclip) return hlClip(b.dataset.hlclip);
  if (b.dataset.hlwatch) {
    const r = (await api.replay(b.dataset.hlwatch, 'watch')) || {};
    if (!r.started) toast(t(r.state === 'inGame' ? 'hl.watchInGame' : 'hl.watchFailed'), true);
    return;
  }
  if (b.hasAttribute('data-hlfolder')) {
    const r = await api.replayFolder(b.dataset.hlfolder || 'replays');
    if (!r || !r.ok) toast(t('hl.noFolder'), true);
  }
}
function hlChange(e) {
  const el = e.target;
  const id = hlRuleOf(el);
  if (el.tagName === 'SELECT') el.blur();
  if (!id) return;
  if (el.hasAttribute('data-hlon')) return hlEdit(id, r => { r.on = el.checked; });
  if (el.hasAttribute('data-hlname')) return hlEdit(id, r => { r.name = el.value.trim().slice(0, 40); });
  if (el.hasAttribute('data-hladd') && el.value) {
    const k = el.value, d = HL_KEYS[k];
    return hlEdit(id, r => { r.all.push({ k, v: d.kind === 'flag' ? 1 : d.def }); });
  }
  if (el.dataset.hlv) {
    const k = el.dataset.hlv, d = HL_KEYS[k];
    let v = Number(el.value);
    if (!Number.isFinite(v)) return hlRender();
    if (d.kind !== 'multi') v = Math.min(d.max, Math.max(d.min, v));
    return hlEdit(id, r => { const c = r.all.find(x => x.k === k); if (c) c.v = v; });
  }
}
hlSyncSettings(true);
