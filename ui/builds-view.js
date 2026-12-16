// Live, champ select: what the stored games say about the own champion on this lane (builds.rs:
// every stored game of the last 90 days – your own, and every player's Live and the player pages
// read). On top "Overall | Matchup": all games, or only those against the enemy on the own lane (the
// helper's pick, changeable there) – runes, spells and items switch together; the number of games is
// always on the tab, red below 100. Rune pages are grouped by keystone: every slot counts on its own,
// its most played rune is the default, the others played in 15 % of the keystone's games (and 2) are
// shown beside it ("or"), rarer ones behind a button. The page offered is put together slot by slot,
// opens in an editor like League's own (click a rune to change it) and goes into League with a click –
// never by itself. "+" keeps the page in the editor as an own page of the champion (on this PC): its
// own tab, changes kept, × deletes it. With Riot's official counts (the stats job) the items follow
// the buying order: starts, item 1, boots, item 2 … item 5 (6 for marksmen), up to 8 choices each.
// The own games only know the inventory at the end of the game: League's client hands out no
// purchase order (its timelines hold kills, buildings and gold, no item events).
const bld = { key: '', data: null, asked: 0, assets: null, busy: false, opt: 0, ed: null, edKey: '', mine: -1 };
// the own rune pages: { champion id: [{ps, sub, prim[4], sec[{row, id}], shards[3]}] }, at most 4 each
const BLD_MINE_MAX = 4;
function bldMineAll() {
  try { return JSON.parse(localStorage.getItem('rs.myPages') || '{}') || {}; } catch { return {}; }
}
const bldMine = champ => bldMineAll()[champ] || [];
function bldMineSave(champ, list) {
  const all = bldMineAll();
  if (list.length) all[champ] = list; else delete all[champ];
  try { localStorage.setItem('rs.myPages', JSON.stringify(all)); } catch { /* private mode */ }
}
const bldCopy = e => JSON.parse(JSON.stringify(e));
// "overall" or "matchup": kept while the app runs (Overall at the start)
let bldMode = 'overall';
// a rune counts as a real choice from this share of its keystone's games on, and 2 games
const BLD_LEGIT = 0.15;
// fewer games than this: a red mark beside the number
const BLD_FEW = 100;
// ARAM: Mayhem: the champion's augment tiers (augtiers.rs – how often taken, never win rates)
const bldAug = { champ: 0, data: null, asked: 0, all: false };
const AUG_RARITIES = ['prismatic', 'gold', 'silver'];
// the trees in League's order, the stat shards of a new page (adaptive, adaptive, health)
const BLD_TREES = [8000, 8100, 8200, 8400, 8300];
const BLD_SHARDS = [5008, 5008, 5011];
const bldHasTrees = a => !!(a && a.styles && Object.values(a.styles).some(s => Array.isArray(s[2])));

// asked again after two minutes at most (the table is built in the background)
function bldLoad(champ, role) {
  // the enemy on the own lane (the helper's): the matchup comes with the overall values
  const vs = (typeof helper !== 'undefined' && helper.enemy) || 0;
  const key = champ + '|' + role + '|' + vs;
  // the own games' table: asked again after 20 s (the official counts may have arrived by then)
  const age = bld.data && bld.data.source === 'riot' ? 120000 : 20000;
  if (bld.key === key && Date.now() - bld.asked < age) return;
  if (bld.key !== key) bld.data = null;
  bld.key = key; bld.asked = Date.now();
  const as = bld.assets || (typeof assets !== 'undefined' && bldHasTrees(assets) ? assets : null);
  Promise.all([vs ? api.builds(champ, role, vs) : api.builds(champ, role), as ? as : api.matchesAssets()]).then(([d, a]) => {
    if (bldHasTrees(a)) bld.assets = a;
    if (bld.key !== key) return;
    bld.data = d || { n: 0 };
    if (view === 'live') renderLive();
  }).catch(() => {});
}

// asked again after ten minutes at most (the tally is kept for half an hour)
function bldAugLoad(champ) {
  if (bldAug.champ === champ && Date.now() - bldAug.asked < 600000) return;
  if (bldAug.champ !== champ) { bldAug.data = null; bldAug.all = false; }
  bldAug.champ = champ; bldAug.asked = Date.now();
  api.augTiers(champ).then(d => {
    if (bldAug.champ !== champ) return;
    bldAug.data = d || null;
    if (view === 'live') renderLive();
  }).catch(() => {});
}

// the augment tiers, best first in each rarity: S and A, the rest behind "All tiers"
function bldAugHtml(name) {
  const d = bldAug.data;
  const as = bld.assets || (typeof assets !== 'undefined' ? assets : null) || {};
  if (!d || !d.games || !d.tiers) return '';
  const shown = bldAug.all ? ['S', 'A', 'B', 'C', 'D'] : ['S', 'A'];
  const rows = AUG_RARITIES.filter(r => (d.tiers[r] || []).length).map(r => {
    const groups = shown.map(tier => {
      const ids = d.tiers[r].filter(x => x[1] === tier).map(x => x[0]);
      if (!ids.length) return '';
      const icons = ids.map(id => {
        const a = (as.augments || {})[id];
        const tip = `${(a && a[1]) || '#' + id} – ${tier}`;
        return a && a[0] ? `<img class="aug r-${esc(r)}" src="${esc(a[0])}" title="${esc(tip)}" alt="">` : '';
      }).join('');
      return `<span class="bd-tier"><i class="tier t-${tier}">${tier}</i>${icons}</span>`;
    }).join('');
    return `<div class="bd-aug-r"><b class="aug-r r-${esc(r)}">${esc(t('bd.aug.' + r))}</b><div class="bd-tiers">${groups}</div></div>`;
  }).join('');
  if (!rows) return '';
  const tip = t('bd.augsT', { name, n: d.champGames || 0, games: d.games, days: d.days || 30 });
  return `<div class="h-sub" title="${esc(tip)}">${t('bd.augs')}</div><div class="bd-augs">${rows}</div>
    <button class="btn small bd-aug-more" data-bdaugall>${t(bldAug.all ? 'bd.augsLess' : 'bd.augsMore')}</button>`;
}

// "16.20–16.23": the patches the games come from
function bldPatches(p) {
  const list = Object.keys(p || {}).sort((a, b) => { const [x1, y1] = a.split('.').map(Number), [x2, y2] = b.split('.').map(Number); return x1 - x2 || y1 - y2; });
  if (!list.length) return '–';
  return list.length === 1 ? list[0] : `${list[0]}–${list[list.length - 1]}`;
}

// the tree a keystone belongs to (the game's assets)
const bldTreeOf = (as, k) => +Object.keys((as && as.styles) || {}).find(id => ((as.styles[id][2] || [])[0] || []).includes(k)) || 0;
// a slot's choices from counts { id: [n, w] }: [[id, n, w]], most played first
const bldSorted = m => Object.entries(m).map(([id, v]) => [+id, v[0], v[1]]).sort((a, b) => b[1] - a[1] || b[2] - a[2]);
// the keystones to offer, most played first: {k, ps, n, w, p[3], sub, sec{tree}, sh[3]}, each slot a
// list of [id, n, w]. The official counts bring them ("rk"); the stored games (and an older file) only
// whole pages and keystones: summed up slot by slot here.
function bldGroups(d, as) {
  if (Array.isArray(d.rk) && d.rk.length) {
    return d.rk.slice(0, 4).map(([k, ps, n, w, x]) => ({ k, ps: ps || bldTreeOf(as, k), n, w, p: (x && x.p) || [[], [], []], sub: (x && x.sub) || [],
      sec: (x && x.sec) || {}, sh: (x && x.sh) || [[], [], []] }));
  }
  const by = new Map();
  const group = (k, ps) => {
    if (!by.has(k)) by.set(k, { k, ps: ps || bldTreeOf(as, k), n: 0, w: 0, p: [{}, {}, {}], sub: {}, sec: {}, sh: [{}, {}, {}], pages: 0 });
    return by.get(k);
  };
  const add = (m, id, n, w) => { if (!(id > 0)) return; const e = m[id] || (m[id] = [0, 0]); e[0] += n; e[1] += w; };
  for (const [ps, rp, sub, n, w] of d.pages || []) {
    const g = group(rp[0], ps);
    g.pages += n;
    rp.slice(1, 4).forEach((id, i) => add(g.p[i], id, n, w));
    add(g.sub, sub, n, w);
    const sm = g.sec[sub] || (g.sec[sub] = {});
    rp.slice(4, 6).forEach(id => add(sm, id, n, w));
    if (rp.length === 9) rp.slice(6, 9).forEach((id, i) => add(g.sh[i], id, n, w));
  }
  // the keystones' games (also those without a whole page)
  for (const [k, sub, n, w] of d.ks || []) {
    const g = group(k, 0);
    g.n += n; g.w += w;
    if (!g.pages) add(g.sub, sub, n, w);
  }
  for (const g of by.values()) if (!g.n) { g.n = g.pages; g.w = Object.values(g.sub).reduce((a, v) => a + v[1], 0); }
  const all = [...by.values()].sort((a, b) => b.n - a.n || b.w - a.w);
  const paged = all.filter(g => g.pages > 0);
  return (paged.length ? paged : all).slice(0, 3)
    .map(g => ({ ...g, p: g.p.map(bldSorted), sub: bldSorted(g.sub), sec: Object.fromEntries(Object.entries(g.sec).map(([t, m]) => [t, bldSorted(m)])), sh: g.sh.map(bldSorted) }));
}
const bldLegit = (n, total) => n >= 2 && n >= BLD_LEGIT * total;
// the two runes of the second tree: the most played two from different rows ({row, id})
function bldSecPick(g, sub) {
  const rows = (((bld.assets || {}).styles || {})[sub] || [])[2] || [];
  const out = [];
  for (const [id] of (g.sec || {})[sub] || []) {
    const row = rows.findIndex(x => x.includes(id));
    if (row > 0 && !out.some(x => x.row === row)) out.push({ row, id });
    if (out.length === 2) break;
  }
  // in the order of the rows (the upper one counts as the older one when a third is clicked)
  return out.sort((x, y) => x.row - y.row);
}
// the editor's page from a keystone group: the most played rune of every slot – {ps, sub, prim[4], sec[{row, id}], shards[3]}
function bldEdit(g) {
  const top = l => (l && l[0] ? l[0][0] : 0);
  const sub = ((g.sub || []).find(([id]) => id !== g.ps) || [0])[0];
  // the official counts carry the shards, the client's games don't
  const shards = g.sh.every(l => l.length) ? g.sh.map(top) : BLD_SHARDS.slice();
  return { ps: g.ps, sub, prim: [g.k, ...g.p.map(top)], sec: bldSecPick(g, sub), shards };
}
const bldDone = e => e && e.ps && e.sub && e.prim.every(x => x > 0) && e.sec.length === 2 && e.shards.every(x => x > 0);
// the editor: the tree on the left, the second tree and the shards on the right; a rune not picked is
// grey, the keystone's other real choices (from 15 % of its games) have a thin ring. Win rate and games
// only in the tooltip.
function bldRunesHtml(opts, small, stat) {
  const as = bld.assets || {};
  const st = as.styles || {};
  const e = bld.ed;
  // an own page: the keystone's counts (if it has any) for the rings and win rates
  const g = bld.mine >= 0 ? opts.find(o => o.k === e.prim[0]) || null : opts[bld.opt] || null;
  const trees = BLD_TREES.filter(id => st[id] && Array.isArray(st[id][2]));
  // a rune's entry in a slot's list: its tooltip line, and whether it is a real choice
  const of = (list, id) => (list || []).find(x => x[0] === id);
  const tip = (name, x) => esc(name + (x ? ` – ${t('bd.pageN', { pct: bldPct(x[1], x[2]), n: x[1] })}` : ''));
  const real = x => !!(x && g && bldLegit(x[1], g.n));
  const rune = (id, on, act, cls, list) => {
    const x = of(list, id);
    return `<button class="bd-r ${cls}${on ? ' on' : real(x) ? ' alt' : ''}" data-bdr="${act}" title="${tip(((as.perks || {})[id] || [])[1] || '', x)}">${bldIcon(as.perks, id, '', false) || '<i></i>'}</button>`;
  };
  const treeRow = (pick, act, skip, list) => `<div class="bd-trees">${trees.filter(id => id !== skip).map(id => {
    const x = of(list, id);
    return `<button class="bd-tree${id === pick ? ' on' : real(x) ? ' alt' : ''}" data-bdr="${act}|${id}" title="${tip(st[id][1] || '', x)}">${bldIcon(st, id, '', false)}</button>`;
  }).join('')}</div>`;
  // the keystones offered above: one click on another one takes its entry
  const ksList = opts.map(o => [o.k, o.n, o.w]);
  const prows = (st[e.ps] || [])[2] || [];
  const srows = ((st[e.sub] || [])[2] || []).slice(1);
  const shardRows = ((st[e.ps] || [])[3] || []);
  const tabs = opts.map((o, i) => `<button class="bd-opt${bld.mine < 0 && i === bld.opt ? ' on' : ''}${small(o.n)}" data-bdr="opt|${i}">${bldIcon(as.perks, o.k, 'bd-key')}${stat(o.n, o.w)}</button>`).join('');
  // the own pages, then "+" (keeps the page in the editor)
  const mine = bldMine(csMine());
  const own = mine.map((p, i) => `<button class="bd-opt mine${i === bld.mine ? ' on' : ''}" data-bdr="mine|${i}" title="${esc(t('bd.mineT'))}">${bldIcon(as.perks, p.prim[0], 'bd-key')}<span>${esc(t('bd.mine', { n: i + 1 }))}</span><i class="bd-del" data-bdr="mdel|${i}" title="${esc(t('bd.delT'))}">×</i></button>`).join('');
  const add = mine.length < BLD_MINE_MAX && bldDone(e) ? `<button class="bd-opt add" data-bdr="madd" title="${esc(t('bd.addT'))}">+</button>` : '';
  return `<div class="bd-rhead"><b>${t('bd.runes')}</b><button class="btn small gold" data-bdimport ${bldDone(e) ? '' : 'disabled'} title="${esc(t(bldDone(e) ? 'bd.importT' : 'bd.incompleteT'))}">⤓ ${t('bd.import')}</button></div>
    <div class="bd-opts" title="${esc(t('bd.runesT'))}">${tabs}${own}${add}</div>
    ${g && !g.p.some(l => l.length) ? '' : `<div class="bd-ed">
      <i class="bd-legend" title="${esc(t('bd.altsT'))}"><b></b>${t('bd.legend')}</i>
      <div class="bd-col">${treeRow(e.ps, 'ps')}
        ${prows.map((row, r) => `<div class="bd-row${r === 0 ? ' ks' : ''}">${row.map(id => rune(id, e.prim[r] === id, `p|${r}|${id}`, r === 0 ? 'big' : '', r === 0 ? ksList : g && g.p[r - 1])).join('')}</div>`).join('')}</div>
      <div class="bd-col">${treeRow(e.sub, 'sub', e.ps, g && g.sub)}
        ${srows.map((row, i) => `<div class="bd-row">${row.map(id => rune(id, e.sec.some(s => s.id === id), `s|${i + 1}|${id}`, '', g && (g.sec || {})[e.sub])).join('')}</div>`).join('')}
        ${shardRows.map((row, r) => `<div class="bd-row shards">${row.map(id => rune(id, e.shards[r] === id, `h|${r}|${id}`, 'shard', g && g.sh[r])).join('')}</div>`).join('')}</div>
    </div>`}
    ${opts.some(o => !o.p.some(l => l.length)) ? `<p class="fine">${t('bd.ksOnly')}</p>` : ''}`;
}

// the span of the official counts (setting "buildsSpan"): the newest patch by its number, 30 or 90
// days – right of the tabs; the stored games have their own days
function bldSpanHtml(d) {
  if (d.source !== 'riot') return '';
  const span = (S.settings && S.settings.buildsSpan) || '90';
  // "16.23–16.24" → "16.24" ("–" without patches → "")
  const newest = bldPatches(d.patches).split('–').pop();
  const opt = (v, label) => `<option value="${v}"${span === v ? ' selected' : ''}>${esc(label)}</option>`;
  return `<select class="bd-span" data-bdspan title="${esc(t('bd.spanT'))}">${opt('patch', t('bd.spanPatch', { p: newest }).trim())}${opt('30', t('bd.spanDays', { n: 30 }))}${opt('90', t('bd.spanDays', { n: 90 }))}</select>`;
}

// "Overall · 900 Games | Matchup vs. Darius · 64 Games", red below 100 games

function bldModeHtml(d) {
  const [allN] = Array.isArray(d.overall) ? d.overall : [d.n];
  const vs = d.vs || 0;
  const name = esc((champById(vs) || {}).name || '');
  const few = n => (n < BLD_FEW ? `<i class="bd-few" title="${esc(t('bd.fewT'))}">!</i>` : '');
  const tab = (mode, label, n, off) => `<button class="bd-mode-t${bldMode === mode ? ' on' : ''}" data-bdmode="${mode}"${off ? ` disabled title="${esc(t('bd.matchupNoneT'))}"` : ''}>${label}${n == null ? '' : `<small>${t('bd.games', { n })}</small>${few(n)}`}</button>`;
  return `<div class="bd-mode">${tab('overall', t('bd.overall'), allN)}${vs ? tab('matchup', t('bd.matchup', { name }), d.muN || 0) : tab('matchup', t('bd.matchupNo'), null, true)}${bldSpanHtml(d)}</div>`;
}

const bldPct = (n, w) => Math.round((100 * w) / Math.max(1, n));
// the skill order 1-18 ("QWEQQR…") as a grid: a row per skill, the level number where it is taken
function bldSeqHtml(seq) {
  const s = typeof seq === 'string' ? seq.replace(/[^QWER]/g, '').slice(0, 18) : '';
  if (!s) return '';
  const rows = ['Q', 'W', 'E', 'R'].map(k => `<div class="bd-seq-row"><b>${k}</b>${[...s].map((c, i) => `<i${c === k ? ' class="on"' : ''}>${c === k ? i + 1 : ''}</i>`).join('')}</div>`).join('');
  return `<div class="h-sub">${t('bd.seq')}</div><div class="bd-seq">${rows}</div>`;
}

// the summoner spell pairs to show: played in at least 5 % of the games, the four best win rates at
// most (pulled towards 50 % while there are few games), best first. [[ids], n, w]
function bldSpells(d) {
  const floor = Math.max(1, (d.n || 0) * 0.05);
  const rate = ([, n, w]) => (w + 2.5) / (n + 5);
  return (d.spells || []).filter(s => s[1] >= floor).sort((a, b) => rate(b) - rate(a) || b[1] - a[1]).slice(0, 4);
}
// `named` false: no tooltip of its own (inside a button or box with one – it would hide that one's)
function bldIcon(map, id, cls, named = true) {
  const x = map && map[id];
  return x ? `<img class="${cls}" src="${esc(x[0])}"${named ? ` title="${esc(x[1] || '')}"` : ''} alt="">` : '';
}
// summoner spells: shown as they go onto the keys, left D, right F – Flash on F unless swapped
// (the ⇄ button, kept in localStorage)
let bldSpellFlip = (() => { try { return localStorage.getItem('rs.spellFlip') === '1'; } catch { return false; } })();
// the own two spells in the client (champ select): where Flash is there is where it goes – learned
// whenever they change (so ⇄ holds until the player moves Flash in League)
let bldSpellSeen = '';
function bldSpellLearn(cs) {
  const s = (cs && cs.spells) || [];
  if (!s.includes(4) || s.join() === bldSpellSeen) return;
  bldSpellSeen = s.join();
  bldSpellFlip = s[0] === 4;
  try { localStorage.setItem('rs.spellFlip', bldSpellFlip ? '1' : '0'); } catch { /* private mode */ }
}
function bldSpellOrder(ids) {
  const [a, b] = ids;
  const base = a === 4 ? [b, a] : b === 4 ? [a, b] : [Math.min(a, b), Math.max(a, b)];
  return bldSpellFlip ? [base[1], base[0]] : base;
}

// Summoner's Rift by the lane, ARAM a column of its own; Arena and other modes: none (Riot's policy
// allows no win rates of Arena items). {role, label} or null
function bldWhere() {
  // "sr", "aram", "other" by the map (live.rs map_kind): the Practice Tool and customs on Summoner's
  // Rift count as Summoner's Rift
  const mode = ((liveData || {}).champSelect || {}).mode;
  if (mode === 'other') return null;
  if (mode === 'aram') return { role: 'aram', label: 'ARAM' };
  if (csLane()) return { role: laneRole(), label: t('lane.' + lane()) };
  return bldMainWhere(csMine());
}
// nobody is given a position (the Practice Tool, blind pick): the champion's most played one, which
// the answer names – not the player's own lane (Jinx showed Top there, user 2026-12-16)
function bldMainWhere(champ) {
  const got = bld.data && bld.key.startsWith(champ + '||') && bld.data.role;
  return { role: '', label: got ? t('lane.' + (got === 'bot' ? 'adc' : got)) : '' };
}

// a mistake in here never stops the rest of Live from showing
// o (in a game, live-spells.js): { inGame, champ, where, maxed, part } – no runes, spells or item set there;
// part: 'items' (start items, order, boots, items) or 'skills' (the skill order) – the card's two halves
function buildsHtml(o = {}) {
  try { return bldCardHtml(o); } catch (e) { console.warn('builds', e); return ''; }
}
function bldCardHtml(o = {}) {
  const champ = o.champ || csMine();
  const where = o.where || bldWhere();
  if (!champ || !where) return '';
  const role = where.role;
  bldLoad(champ, role);
  // (`plain`: for a text escaped as a whole – "Kai&#39;Sa" showed in two tooltips)
  const plain = (champById(champ) || {}).name || '';
  const name = esc(plain);
  const skillsOnly = o.part === 'skills';
  const head = skillsOnly ? '' : `<div class="lc-head"><h3>${t('bd.title', { name })} <button class="help-btn" data-help="builds" title="${esc(t('help.open'))}">?</button></h3></div>`;
  const d = bld.data;
  // loading (2–3 s): the champion is known – its face and a spinner, so the wait is plain
  if (skillsOnly && (!d || !d.n)) return '';
  if (!d) return `<div class="live-card builds">${head}<div class="bd-wait"><img class="ch" src="${champIcon(champ)}" alt=""><span class="spinner"></span><span>${t('bd.loadingName', { name })}</span></div></div>`;
  const lanes = esc(where.label);
  if (!d.n) return `<div class="live-card builds">${head}<p class="fine">${t('bd.none', { name, lane: lanes })}</p></div>`;
  const as = bld.assets || {};
  // the Matchup tab: the matchup's runes, spells and items (none of it: the overall ones, with a note)
  const mu = bldMode === 'matchup' && d.vs && d.matchup && (d.muN || 0) > 0;
  const view = mu ? { ...d, ...d.matchup, n: d.muN, w: d.muW, pages: [], ks: [] } : d;
  bld.view = view;
  const vsName = esc((champById(d.vs) || {}).name || '');
  const muNote = bldMode === 'matchup' && d.vs && !mu ? `<p class="bd-mu-none">${t('bd.muNone', { name: vsName })}</p>` : '';
  const min = d.min || 5;
  const small = n => (n < min ? ' small' : '');
  const stat = (n, w) => `<span class="bd-wr">${t('bd.pageN', { pct: bldPct(n, w), n })}</span>`;
  // the rune pages: the editor opens with the first offered page (again when the champion or lane changes)
  const opts = bldGroups(view, as);
  if (bld.opt >= opts.length) bld.opt = 0;
  const edKey = bld.key + '|' + (mu ? 'mu' : 'all');
  if (opts.length && bld.edKey !== edKey) { bld.edKey = edKey; bld.opt = 0; bld.mine = -1; bld.ed = bldEdit(opts[0]); }
  // ARAM: Mayhem has no rune pages (augments instead): none offered there
  const noRunes = !!((liveData || {}).champSelect || {}).noRunes;
  const runes = !o.inGame && !noRunes && opts.length && bld.ed && bldHasTrees(as) ? bldRunesHtml(opts, small, stat) : '';
  // ...the augment tiers in their place
  if (noRunes) bldAugLoad(champ);
  const augs = noRunes && !o.inGame ? bldAugHtml(plain) : '';
  // boots and items: best win rate first (pulled towards 50 % while there are few games)
  const rate = ([, n, w]) => (w + 2.5) / (n + 5);
  const row = list => [...(list || [])].sort((a, b) => rate(b) - rate(a)).slice(0, 8).map(([id, n, w]) =>
    `<span class="bd-item${small(n)}" title="${esc(((as.items && as.items[id] && as.items[id][1]) || id) + ' – ' + t('bd.pageN', { pct: bldPct(n, w), n }))}">${bldIcon(as.items, id, 'bd-ic', false) || `<i class="bd-ic"></i>`}<small>${bldPct(n, w)}%</small></span>`).join('');
  const items = d.hasItems && ((view.boots || []).length || (view.items || []).length);
  const riot = d.source === 'riot';
  // with the official counts: the starts, every item step in buying order (boots after the first
  // item), the skill order – most played first, each with its win rate
  const pic = (id, n, w) => `<span class="bd-item${small(n)}" title="${esc(((as.items && as.items[id] && as.items[id][1]) || id) + ' – ' + t('bd.pageN', { pct: bldPct(n, w), n }))}">${bldIcon(as.items, id, 'bd-ic', false) || `<i class="bd-ic"></i>`}<small>${bldPct(n, w)}%</small></span>`;
  const starts = riot ? (view.start || []).slice(0, 3) : [];
  const steps = [];
  if (riot) (view.order || []).forEach((l, i) => {
    if (l.length) steps.push([`${i + 1}.`, l]);
    if (i === 0 && (view.boots || []).length) steps.push([t('bd.boots'), view.boots]);
  });
  const ordered = steps.length > 0;
  // the skill order: always (from the official games, also next to the own ones – builds.rs `of`)
  const skills = (d.skills || [])[0];
  // a skill at its last rank is gone from the order (the game's data gives them: o.maxed)
  const toMax = skills ? String(skills[0]).split('').filter(k => !(o.maxed || '').includes(k)) : [];
  // summoner spells: the four best win rates among the pairs played in at least 5 % of the games
  bldSpellLearn((liveData || {}).champSelect);
  const spells = bldSpells(view);
  const purchase = riot ? `
    ${starts.length ? `<div class="h-sub">${t('bd.start')}</div><div class="bd-starts">${starts.map(([ids, n, w]) => `<span class="bd-start">${ids.map(id => pic(id, n, w)).join('')}<span class="bd-wr">${t('bd.pageN', { pct: bldPct(n, w), n })}</span></span>`).join('')}</div>` : ''}
    ${ordered ? `<div class="h-sub" title="${esc(t('bd.itemsNoteRiot', { min }))}">${t('bd.order')}</div><div class="bd-order">${steps.map(([label, l]) => `<div class="bd-step"><b>${esc(label)}</b><div class="bd-items">${l.slice(0, 8).map(([id, n, w]) => pic(id, n, w)).join('')}</div></div>`).join('')}</div>` : ''}` : '';
  // the first point (level 1): many start with another skill than they max (Illaoi: W or Q, then E)
  const first = typeof d.seq === 'string' ? d.seq.replace(/[^QWE]/g, '')[0] : '';
  const skillHtml = toMax.length ? `<div class="h-sub">${t('bd.skills')}</div><div class="bd-skills">${toMax.map(k => `<kbd>${esc(k)}</kbd>`).join('<i>›</i>')}<span class="bd-wr">${t('bd.pageN', { pct: bldPct(skills[1], skills[2]), n: skills[1] })}</span>${first ? `<span class="bd-first" title="${esc(t('bd.firstT'))}"><span class="bd-lv1">Lv 1</span><kbd>${esc(first)}</kbd></span>` : ''}</div>` : '';
  // the build styles this champion is played with here (AP, tank …, from the official counts): tabs
  // above the runes – the picked one is kept per champion (setting "buildStyle") and runes, items,
  // skills and the automatic item set follow it (builds.rs `with_style`)
  // most played first (builds.rs sends them so), each with its win rate; "All" the whole position's
  const styleList = Array.isArray(d.styles) ? d.styles : [];
  const [allN, allW] = Array.isArray(d.all) ? d.all : [d.n, d.w];
  // in the Matchup tab a style without a game against this enemy is greyed out
  const none = k => bldMode === 'matchup' && d.vs && d.muStyles && !d.muStyles[k];
  const styleTabs = styleList.length > 1 ? `<div class="bd-styles" title="${esc(t('bd.styleT'))}">${[['', allN, allW], ...styleList].map(([k, n, w]) =>
    `<button class="bd-style${(d.style || '') === k ? ' on' : ''}${none(k) ? ' none' : ''}" data-bdstyle="${esc(k)}"${none(k) ? ` title="${esc(t('bd.styleNoneT'))}"` : ''}>${esc(t('bd.style.' + (k || 'all')))}<small>${bldPct(n, w)}% WR</small></button>`).join('')}</div>` : '';
  // the skill order alone (the right half under the board in a game)
  if (skillsOnly) return skillHtml || bldSeqHtml(d.seq) ? `<div class="live-card builds in-game">${skillHtml}${bldSeqHtml(d.seq)}</div>` : '';
  const itemsOnly = o.part === 'items';
  return `<div class="live-card builds${o.inGame ? ' in-game' : ''}">${head}
    ${bldModeHtml(d)}
    ${styleTabs}
    <p class="fine">${mu ? t('bd.subMu', { n: view.n, name: vsName, lane: lanes, patches: bldPatches(d.patches) }) : riot ? t('bd.subRiot', { n: d.n, lane: lanes, patches: bldPatches(d.patches) }) : t('bd.sub', { n: d.n, lane: lanes, patches: bldPatches(d.patches), days: d.days || 90 })}</p>
    ${muNote}
    ${runes ? `<div class="bd-runes">${runes}</div>` : ''}
    ${augs}
    ${spells.length && !o.inGame ? `<div class="h-sub" title="${esc(t('bd.spellsT'))}">${t('bd.spells')}<button class="btn small bd-swap" data-bdswap title="${esc(t('bd.swapT'))}">⇄</button></div><div class="bd-starts bd-spells">${spells.map(([raw, n, w]) => bldSpellOrder(raw)).map((ids, i) => [ids, spells[i][1], spells[i][2]]).map(([ids, n, w]) => `<button type="button" class="bd-start" data-bdspells="${ids.join(',')}" title="${esc(t('bd.spellsPutT'))}">${ids.map(id => bldIcon(as.spells, id, 'bd-ic') || '<i class="bd-ic"></i>').join('')}<span class="bd-wr">${t('bd.pageN', { pct: bldPct(n, w), n })}</span></button>`).join('')}</div>` : ''}
    ${purchase}
    ${itemsOnly ? '' : skillHtml}
    ${itemsOnly ? '' : bldSeqHtml(d.seq)}
    ${items ? `${ordered ? '' : `<div class="h-sub" title="${esc(t('bd.itemsNote', { min }))}">${t('bd.boots')}</div><div class="bd-items">${row(view.boots)}</div>
      <div class="h-sub" title="${esc(t('bd.itemsNote', { min }))}">${t('bd.items')}</div><div class="bd-items">${row(view.items)}</div>`}

      <div class="bd-set"><button class="btn small" data-bdset title="${esc(t('bd.makeSetT', { name: plain }))}">${t('bd.makeSet')}</button>
        <label title="${esc(t('bd.autoT'))}"><input type="checkbox" data-bdauto ${d.statsAuto ? 'checked' : ''}> ${t('bd.auto')}</label></div>` : `<p class="fine">${t('bd.noItems')}</p>`}
  </div>`;
}

$('liveBody').addEventListener('click', async e => {
  if (e.target.closest('[data-bdaugall]')) { bldAug.all = !bldAug.all; return renderLive(true); }
  // Overall | Matchup: the whole card switches (the matchup came with the overall values)
  const mb = e.target.closest('[data-bdmode]');
  if (mb && !mb.disabled) { bldMode = mb.dataset.bdmode; return renderLive(true); }
  // another build style: kept per champion, the builds asked again (runes and items follow it)
  const sb = e.target.closest('[data-bdstyle]');
  if (sb) {
    const champ = String((bld.key || '').split('|')[0]);
    const m = { ...((S.settings && S.settings.buildStyle) || {}) };
    if (sb.dataset.bdstyle) m[champ] = sb.dataset.bdstyle; else delete m[champ];
    S.settings = { ...S.settings, buildStyle: m };
    await api.setSetting('buildStyle', m);
    const auto = !!(bld.data && bld.data.statsAuto);
    bld.asked = 0; bld.edKey = '';
    const [c, role] = bld.key.split('|');
    bld.key = ''; bld.data = null; bldLoad(+c, role);
    // the automatic item set: put on again with the new style
    if (auto) api.is('statsSet', csMine(), role, (typeof helper !== 'undefined' && helper.enemy) || 0).catch(() => {});
    return;
  }
  // the editor: another offered page, another tree, another rune
  const rb = e.target.closest('[data-bdr]');
  if (rb && bld.ed && bld.data) {
    const [kind, a, b] = rb.dataset.bdr.split('|');
    const ed = bld.ed, st = (bld.assets || {}).styles || {};
    const groups = bldGroups(bld.view || bld.data, bld.assets);
    const champ = csMine();
    const mine = bldMine(champ);
    // the own pages: open one, keep the editor's page as a new one, delete one
    if (kind === 'mdel') {
      e.stopPropagation();
      mine.splice(+a, 1);
      bldMineSave(champ, mine);
      if (bld.mine === +a) { bld.mine = -1; bld.ed = groups[bld.opt] ? bldEdit(groups[bld.opt]) : bld.ed; } else if (bld.mine > +a) bld.mine--;
      return renderLive(true);
    }
    if (kind === 'mine' && mine[+a]) { bld.mine = +a; bld.ed = bldCopy(mine[+a]); return renderLive(true); }
    if (kind === 'madd' && bldDone(ed) && mine.length < BLD_MINE_MAX) {
      mine.push(bldCopy(ed));
      bldMineSave(champ, mine);
      bld.mine = mine.length - 1;
      return renderLive(true);
    }
    // a keystone clicked: the offered page of that keystone – on an own page only the rune changes
    const ks = bld.mine < 0 && kind === 'p' && a === '0' ? groups.findIndex(x => x.k === +b) : -1;
    if (kind === 'opt' || ks >= 0) { bld.mine = -1; bld.opt = ks >= 0 ? ks : +a; bld.ed = bldEdit(groups[bld.opt]); return renderLive(true); }
    if (kind === 'ps' && +a !== ed.ps) {
      ed.ps = +a; ed.prim = [0, 0, 0, 0];
      if (ed.sub === ed.ps) { ed.sub = BLD_TREES.find(x => x !== ed.ps && st[x]) || 0; ed.sec = []; }
    }
    // another second tree: its two most played runes, when the keystone has games with it
    const g0 = bld.mine >= 0 ? groups.find(x => x.k === ed.prim[0]) : groups[bld.opt];
    if (kind === 'sub' && +a !== ed.sub) { ed.sub = +a; ed.sec = g0 ? bldSecPick(g0, ed.sub) : []; }
    if (kind === 'p') ed.prim[+a] = +b;
    // the second tree: two runes from two different rows, the older one goes
    if (kind === 's') { ed.sec = ed.sec.filter(s => s.row !== +a); ed.sec.push({ row: +a, id: +b }); if (ed.sec.length > 2) ed.sec.shift(); }
    if (kind === 'h') ed.shards[+a] = +b;
    // an own page keeps its changes
    if (bld.mine >= 0 && mine[bld.mine]) { mine[bld.mine] = bldCopy(ed); bldMineSave(champ, mine); }
    return renderLive(true);
  }
  const imp = e.target.closest('[data-bdimport]');
  if (imp && bld.ed && bldDone(bld.ed) && !bld.busy) {
    const ed = bld.ed;
    const champ = csMine();
    const where = bldWhere() || { label: '' };
    // League gets it as "RS: …" (builds.rs adds the prefix)
    const page = `${(champById(champ) || {}).name || champ} ${where.label}`.trim();
    const sec = [...ed.sec].sort((x, y) => x.row - y.row).map(s => s.id);
    bld.busy = true;
    try {
      const r = await api.runesImport(page, ed.ps, [...ed.prim, ...sec, ...ed.shards], ed.sub);
      if (r && r.ok) toast(r.replaced ? t('bd.replaced', { name: r.replaced }) : t('bd.imported'));
      else toast(t(r && r.why ? 'bd.why.' + r.why : 'bd.failed'), true);
    } finally { bld.busy = false; }
    return;
  }
  // ⇄: the pairs shown the other way round (left D, right F) – nothing changes in League
  if (e.target.closest('[data-bdswap]')) {
    bldSpellFlip = !bldSpellFlip;
    try { localStorage.setItem('rs.spellFlip', bldSpellFlip ? '1' : '0'); } catch { /* private mode */ }
    return renderLive(true);
  }
  // summoner spells: a pair onto the keys as shown (left D, right F)
  const sp = e.target.closest('[data-bdspells]');
  if (sp && !bld.busy) {
    bld.busy = true;
    try {
      const ids = sp.dataset.bdspells.split(',').map(Number);
      const r = await api.is('spells', ...ids, true);
      if (r && r.ok) toast(t('bd.autoSpells'));
      else toast(t(r && r.why === 'noChampSelect' ? 'bd.noCs' : 'bd.failed'), true);
    } finally { bld.busy = false; }
    return;
  }
  if (e.target.closest('[data-bdset]') && !bld.busy) {
    bld.busy = true;
    try {
      const r = await api.is('statsSet', csMine(), (bldWhere() || { role: laneRole() }).role, (typeof helper !== 'undefined' && helper.enemy) || 0);
      if (r && r.ok) toast(t('is.statsPut'));
      else toast(t(r && r.why ? 'is.why.' + r.why : 'is.failed'), true);
    } finally { bld.busy = false; }
  }
});
// a new file of the official counts came (builds.rs refresh_remote): the builds asked again
const bldAgain = () => {
  if (!bld.key) return;
  const [c, role] = bld.key.split('|');
  bld.asked = 0; bld.key = ''; bldLoad(+c, role);
  aramR.asked = 0; aramR.may = null;
};
if (api.onBuildsFresh) api.onBuildsFresh(() => { if (view === 'live') bldAgain(); });
$('liveBody').addEventListener('change', async e => {
  // another span: kept, the builds asked again (its file is fetched if it isn't here yet)
  const sp = e.target.closest('[data-bdspan]');
  if (sp) {
    S.settings = { ...S.settings, buildsSpan: sp.value };
    await api.setSetting('buildsSpan', sp.value);
    bld.edKey = ''; // the rune editor too: it kept the page of the span before
    return bldAgain();
  }
  const a = e.target.closest('[data-bdauto]');
  if (!a) return;
  await api.is('statsAuto', a.checked);
  if (bld.data) bld.data.statsAuto = a.checked;
  toast(t(a.checked ? 'bd.autoOn' : 'bd.autoOff'));
  renderLive(true);
});
// ---------- ARAM and ARAM: Mayhem: every champion's win rate (the official counts) ----------
// Left of the builds in champ select: the champions offered to pick from as big cards, then the team
// (a click asks a teammate to trade) and the bench (a click swaps, at once or not at all: nothing is
// done later by itself, user 2026-12-14). Mayhem's own counts when the job has them, else ARAM's.
const aramR = { role: '', data: null, asked: 0 };
const ARAM_MIN = 20;
// the tiles show the win rate (first) or a tier (S-D, by the win rate against the mode's average) – the
// switch is kept in localStorage
let aramTier = (() => { try { return localStorage.getItem('rs.aramTier') === '1'; } catch { return false; } })();
// S from 3 points above the average, A from 1, B down to 1 below, C down to 3 below, D under that
function aramTierOf(p, avg) {
  const d = p - avg;
  return d >= 3 ? 'S' : d >= 1 ? 'A' : d >= -1 ? 'B' : d >= -3 ? 'C' : 'D';
}
function aramRatesLoad(role) {
  if (aramR.role === role && Date.now() - aramR.asked < 120000) return;
  aramR.role = role; aramR.asked = Date.now();
  api.champRates(role).then(d => {
    if (aramR.role !== role) return;
    aramR.data = (d && d.rates) || {};
    if (view === 'live') renderLive(true);
  }).catch(() => {});
}
// The strip holds still (user 2026-12-13): a bench champion keeps its place until it is gone, a new one
// takes the first free place – League moves the others up instead; and once the own champion is there
// the cards stay away for the rest of this champ select.
const ARAM_BENCH = 10;
const aramP = { game: null, bench: [], had: false };
function aramPlaces(cs) {
  if (aramP.game !== (cs.game || 0)) Object.assign(aramP, { game: cs.game || 0, bench: [], had: false });
  const now = (cs.bench || []).filter(id => id > 0);
  aramP.bench = aramP.bench.map(id => (now.includes(id) ? id : 0));
  for (const id of now) {
    if (aramP.bench.includes(id)) continue;
    const free = aramP.bench.indexOf(0);
    if (free < 0) aramP.bench.push(id); else aramP.bench[free] = id;
  }
  const offer = aramP.had ? [] : (cs.offer || []).filter(id => id > 0);
  if (cs.myChampion && !offer.length) aramP.had = true;
  return { bench: Array.from({ length: Math.max(ARAM_BENCH, aramP.bench.length) }, (_, i) => aramP.bench[i] || 0), offer };
}
function aramRatesHtml(cs) {
  if (!cs || cs.mode !== 'aram') return '';
  const place = aramPlaces(cs);
  const mayhem = !!cs.noRunes;
  aramRatesLoad('aram');
  const all = aramR.data || {};
  // Mayhem's counts are asked once beside ARAM's: { aram, mayhem }
  if (mayhem && !aramR.may) { aramR.may = {}; api.champRates('mayhem').then(d => { aramR.may = (d && d.rates) || {}; if (view === 'live') renderLive(true); }).catch(() => {}); }
  const useMay = mayhem && aramR.may && Object.keys(aramR.may).length > 0;
  const rates = useMay ? aramR.may : all;
  const mode = useMay ? t('aw.mayhem') : 'ARAM';
  const of = id => rates[id] || null;
  const pct = x => Math.round((100 * x[1]) / Math.max(1, x[0]));
  const tone = x => (!x || x[0] < ARAM_MIN ? ' few' : pct(x) >= 52 ? ' hi' : pct(x) <= 48 ? ' lo' : '');
  const name = id => (champById(id) || {}).name || '';
  const tip = (id, x) => esc(name(id) + (x ? ' – ' + t('bd.pageN', { pct: pct(x), n: x[0] }) : ''));
  const wr = x => (x ? pct(x) + '%' : '–');
  // the mode's average win rate (champions with enough games)
  const real = Object.values(rates).filter(x => x[0] >= ARAM_MIN);
  const avg = real.length ? (100 * real.reduce((a, x) => a + x[1], 0)) / Math.max(1, real.reduce((a, x) => a + x[0], 0)) : 50;
  const tier = x => (x && x[0] >= ARAM_MIN ? aramTierOf((100 * x[1]) / x[0], avg) : '');
  const mine = cs.myChampion || 0;
  const best = mine && of(mine) ? pct(of(mine)) : 0;
  const empty = '<i class="aw-ch empty"></i>';
  // act: what a click does (a data attribute), '' for none
  const tile = (id, act, cls) => {
    if (!id) return empty;
    const x = of(id);
    const better = x && best && id !== mine && x[0] >= ARAM_MIN && pct(x) >= best + 2 ? ' better' : '';
    const tag = act ? 'button' : 'span';
    return `<${tag} class="aw-ch${cls}${better}"${act ? ` type="button" ${act}` : ''} title="${tip(id, x)}"><img src="${champIcon(id)}" alt="">${aramTier && tier(x) ? `<b class="aw-tier t-${tier(x)}">${tier(x)}</b>` : `<b class="aw-wr${tone(x)}">${wr(x)}</b>`}</${tag}>`;
  };
  // the champions offered to pick from (before the own one is there): big cards
  const offer = place.offer;
  // the best of them (enough games, clearly ahead): framed
  const ranked = offer.map(id => of(id)).filter(x => x && x[0] >= ARAM_MIN).map(pct).sort((a, b) => b - a);
  const top = ranked.length && (ranked.length === 1 || ranked[0] >= ranked[1] + 1) ? ranked[0] : null;
  const cards = offer.length ? `<div class="aw-offer">${offer.map(id => {
    const x = of(id);
    const c = champById(id) || {};
    const isTop = top != null && x && x[0] >= ARAM_MIN && pct(x) === top && offer.length > 1;
    const alias = c.alias ? String(c.alias).toLowerCase().replace(/[^a-z0-9]/g, '') : '';
    const art = alias && typeof sumArtUrl === 'function' ? `<img class="aw-art" src="${esc(sumArtUrl(alias, 'uncentered'))}" alt="">` : `<img class="aw-art icon" src="${champIcon(id)}" alt="">`;
    // a click picks it (and locks it in), like its card in League
    return `<button type="button" class="aw-card${tone(x)}${isTop ? ' top' : ''}" data-awpick="${id}" title="${tip(id, x)}">${art}<span><b>${esc(c.name || '')}</b><i class="aw-wr${tone(x)}">${x ? pct(x) + '% WR' : '–'}</i>${tier(x) ? `<em class="aw-tier t-${tier(x)}">${tier(x)}</em>` : ''}<small>${x ? t('bd.games', { n: x[0] }) : ''}</small></span></button>`;
  }).join('')}</div>` : '';
  // every place of the team and the bench from the start, also the empty ones
  const team = cs.team || [];
  const teamRow = team.length ? `<div class="aw-sec"><div class="h-sub" title="${esc(t('aw.teamT'))}">${t('aw.team')}</div><div class="aw-row">${team.map(p =>
    tile(p.championId, !p.me && p.trade ? `data-awtrade="${p.trade}"` : '', p.me ? ' me' : '')).join('')}</div></div>` : '';
  // League keeps a champion new on the bench (and the whole bench after the own swap) for 3 s: shaded
  // as there, the shade running out (aramWaits)
  const waitOf = id => {
    const i = (cs.bench || []).indexOf(id);
    const ms = i < 0 ? 0 : ((cs.benchWait || [])[i] || 0) - (Date.now() - (cs.benchAt || Date.now()));
    return ms > 50 ? Math.round(ms) : 0;
  };
  const benchRow = cs.benchOn || (cs.bench || []).length ? `<div class="aw-sec"><div class="h-sub" title="${esc(t('aw.benchT'))}">${t('aw.bench')}</div><div class="aw-row">${place.bench.map(id => {
    const w = id ? waitOf(id) : 0;
    return tile(id, `data-awswap="${id}"${w ? ` data-awwait="${w}"` : ''}`, w ? ' wait' : '');
  }).join('')}</div></div>` : '';
  aramWaits();
  const none = aramR.data && !Object.keys(rates).length ? `<p class="fine">${t('aw.none')}</p>` : '';
  if (!cards && !teamRow && !benchRow) return '';
  const sw = `<div class="aw-mode" title="${esc(t('aw.tierT'))}"><button type="button" data-awtier="0" class="${aramTier ? '' : 'on'}">%</button><button type="button" data-awtier="1" class="${aramTier ? 'on' : ''}">${t('aw.tier')}</button></div>`;
  // ARAM has no champ select helper: its random skin sits here
  const rnd = `<button class="btn small rnd-skin" id="rndSkin" title="${esc(t('live.rndSkinT'))}">${t('live.rndSkin')}</button>`;
  return `<div class="live-card aram-wr"><div class="lc-head"><h3>${t('aw.title', { mode })}</h3><span class="aw-tools">${rnd}${sw}</span></div>
    ${cards ? `<div class="h-sub">${t('aw.pick')}</div>${cards}` : ''}${none}<div class="aw-cols">${teamRow}${benchRow}</div></div>`;
}
// the shades of the waiting bench champions run from where they are (a delay into the 3 s animation),
// and the strip is drawn again once the last one is over
const aramW = { timer: 0 };
function aramWaits() {
  setTimeout(() => {
    let last = 0;
    document.querySelectorAll('#liveBody .aw-ch[data-awwait]').forEach(el => {
      const ms = +el.dataset.awwait;
      el.style.animationDelay = `-${Math.max(0, 3000 - ms)}ms`;
      last = Math.max(last, ms);
    });
    clearTimeout(aramW.timer);
    if (last) aramW.timer = setTimeout(() => { if (view === 'live') renderLive(true); }, last + 30);
  }, 0);
}
// League's champ select event, before the full read: the strip's team, bench and waits at once
function aramQuick(q) {
  const cs = liveData && liveData.champSelect;
  if (!q || !cs || cs.mode !== 'aram' || String(cs.game) !== String(q.game) || view !== 'live') return;
  cs.bench = q.bench || [];
  cs.benchWait = q.wait || [];
  cs.benchAt = Date.now();
  (q.team || []).forEach((id, i) => { if (cs.team && cs.team[i]) cs.team[i].championId = id; });
  if (q.champ) cs.myChampion = q.champ;
  renderLive(true);
}
$('liveBody').addEventListener('click', async e => {
  const tb = e.target.closest('[data-awtier]');
  if (tb) {
    aramTier = tb.dataset.awtier === '1';
    try { localStorage.setItem('rs.aramTier', aramTier ? '1' : '0'); } catch { /* private mode */ }
    return renderLive(true);
  }
  const b = e.target.closest('[data-awpick], [data-awswap], [data-awtrade]');
  if (!b || aramR.busy) return;
  const { awpick, awswap, awtrade } = b.dataset;
  aramR.busy = true;
  try {
    const r = await (awpick ? api.csPick(+awpick) : awswap ? api.benchSwap(+awswap) : api.trade(+awtrade));
    if (r && r.ok) { if (!awpick) toast(t(awswap ? 'aw.swapped' : 'aw.asked')); }
    // League keeps a bench champion for 3 s: said, not waited for
    else if (r && r.wait) toast(t('aw.wait', { n: Math.ceil(r.wait / 1000) }), true);
    else toast(t('aw.failed'), true);
  } finally { aramR.busy = false; }
});
