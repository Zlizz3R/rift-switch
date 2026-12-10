// Live, champ select: what the stored games say about the own champion on this lane (builds.rs:
// every stored game of the last 90 days – your own, and every player's Live and the player pages
// read). On top "Overall | Matchup": all games, or only those against the enemy on the own lane (the
// helper's pick, changeable there) – runes, spells and items switch together; the number of games is
// always on the tab, red below 100. Rune pages are grouped by keystone: every slot counts on its own,
// its most played rune is the default, the others played in 15 % of the keystone's games (and 2) are
// shown beside it ("or"), rarer ones behind a button. The page offered is put together slot by slot
// ("composed"), opens in an editor like League's own (click a rune to change it) and goes into League
// with a click – never by itself. With Riot's official counts (the stats job) the items follow
// the buying order: starts, item 1, boots, item 2 … item 5 (6 for marksmen), up to 8 choices each.
// The own games only know the inventory at the end of the game: League's client hands out no
// purchase order (its timelines hold kills, buildings and gold, no item events).
const bld = { key: '', data: null, asked: 0, assets: null, busy: false, opt: 0, ed: null, edKey: '', more: false };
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
  return [...by.values()].sort((a, b) => b.n - a.n || b.w - a.w).slice(0, 3)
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
// the editor: the tree on the left, the second tree and the shards on the right; a rune not picked is grey
function bldRunesHtml(opts, small, stat) {
  const as = bld.assets || {};
  const st = as.styles || {};
  const e = bld.ed;
  const trees = BLD_TREES.filter(id => st[id] && Array.isArray(st[id][2]));
  const rune = (id, on, act, cls) => `<button class="bd-r ${cls}${on ? ' on' : ''}" data-bdr="${act}" title="${esc(((as.perks || {})[id] || [])[1] || '')}">${bldIcon(as.perks, id, '') || '<i></i>'}</button>`;
  const treeRow = (pick, act, skip) => `<div class="bd-trees">${trees.filter(id => id !== skip).map(id => `<button class="bd-tree${id === pick ? ' on' : ''}" data-bdr="${act}|${id}" title="${esc(st[id][1] || '')}">${bldIcon(st, id, '')}</button>`).join('')}</div>`;
  const prows = (st[e.ps] || [])[2] || [];
  const srows = ((st[e.sub] || [])[2] || []).slice(1);
  const shardRows = ((st[e.ps] || [])[3] || []);
  const tabs = opts.map((o, i) => `<button class="bd-opt${i === bld.opt ? ' on' : ''}${small(o.n)}" data-bdr="opt|${i}">${bldIcon(as.perks, o.k, 'bd-key')}${stat(o.n, o.w)}</button>`).join('');
  // the page is put together slot by slot: marked unless it is a page played as a whole
  const sec = [...e.sec].sort((x, y) => x.row - y.row).map(x => x.id);
  const whole = (bld.view.pages || []).some(([ps, rp, sub]) => ps === e.ps && sub === e.sub && rp.slice(0, 4).join() === e.prim.join() && rp.slice(4, 6).join() === sec.join()
    && (rp.length < 9 || rp.slice(6, 9).join() === e.shards.join()));
  return `<div class="bd-rhead"><b>${t('bd.runes')}${whole ? '' : ` <i class="bd-composed" title="${esc(t('bd.composedT'))}">${t('bd.composed')}</i>`}</b><button class="btn small gold" data-bdimport ${bldDone(e) ? '' : 'disabled'} title="${esc(t(bldDone(e) ? 'bd.importT' : 'bd.incompleteT'))}">⤓ ${t('bd.import')}</button></div>
    <div class="bd-opts" title="${esc(t('bd.runesT'))}">${tabs}</div>
    <div class="bd-ed">
      <div class="bd-col">${treeRow(e.ps, 'ps')}
        ${prows.map((row, r) => `<div class="bd-row${r === 0 ? ' ks' : ''}">${row.map(id => rune(id, e.prim[r] === id, `p|${r}|${id}`, r === 0 ? 'big' : '')).join('')}</div>`).join('')}</div>
      <div class="bd-col">${treeRow(e.sub, 'sub', e.ps)}
        ${srows.map((row, i) => `<div class="bd-row">${row.map(id => rune(id, e.sec.some(s => s.id === id), `s|${i + 1}|${id}`, '')).join('')}</div>`).join('')}
        ${shardRows.map((row, r) => `<div class="bd-row shards">${row.map(id => rune(id, e.shards[r] === id, `h|${r}|${id}`, 'shard')).join('')}</div>`).join('')}</div>
    </div>
    ${bldAltsHtml(opts[bld.opt], stat)}
    ${opts.some(o => !o.p.some(l => l.length)) ? `<p class="fine">${t('bd.ksOnly')}</p>` : ''}`;
}

// the choices of every slot of the keystone: the default (picked: gold) and the other real choices
// beside it with "or"; slots with one real choice and the rare runes behind "Rarer ones"
function bldAltsHtml(g, stat) {
  if (!g) return '';
  const as = bld.assets || {};
  const e = bld.ed;
  const srows = (((as.styles || {})[e.sub] || [])[2]) || [];
  const slots = [];
  g.p.forEach((l, r) => slots.push({ label: t('bd.slotRow', { n: r + 2 }), list: l, on: id => e.prim[r + 1] === id, act: id => `p|${r + 1}|${id}`, map: as.perks }));
  slots.push({ label: t('bd.slotSub'), list: g.sub.filter(([id]) => id !== e.ps), on: id => e.sub === id, act: id => `sub|${id}`, map: as.styles });
  slots.push({ label: t('bd.slotSec'), list: (g.sec || {})[e.sub] || [], on: id => e.sec.some(x => x.id === id), act: id => `s|${srows.findIndex(x => x.includes(id))}|${id}`, map: as.perks, two: true });
  g.sh.forEach((l, r) => slots.push({ label: t('bd.slotShard', { n: r + 1 }), list: l, on: id => e.shards[r] === id, act: id => `h|${r}|${id}`, map: as.perks }));
  const rows = slots.map(sl => {
    const real = sl.list.filter(([, n]) => bldLegit(n, g.n));
    const shown = bld.more ? sl.list : real;
    // one real choice (two in the second tree): nothing to choose – only with the rarer ones
    if (!shown.length || (!bld.more && real.length <= (sl.two ? 2 : 1))) return '';
    const btns = shown.map(([id, n, w]) => `<button class="bd-alt${sl.on(id) ? ' on' : ''}${bldLegit(n, g.n) ? '' : ' rare'}" data-bdr="${sl.act(id)}">${bldIcon(sl.map, id, '') || '<i></i>'}${stat(n, w)}</button>`);
    return `<div class="bd-alt-row"><b>${esc(sl.label)}</b><div class="bd-alt-opts">${btns.join(`<i class="bd-or">${t('bd.or')}</i>`)}</div></div>`;
  }).join('');
  const rare = slots.some(sl => sl.list.some(([, n]) => !bldLegit(n, g.n)) || sl.list.filter(([, n]) => bldLegit(n, g.n)).length <= (sl.two ? 2 : 1));
  return `<div class="bd-alts" title="${esc(t('bd.altsT'))}">${rows}${rare ? `<button class="btn small bd-alt-more" data-bdmore>${t(bld.more ? 'bd.altsLess' : 'bd.altsMore')}</button>` : ''}</div>`;
}

// "Overall · 900 Games | Matchup vs. Darius · 64 Games", red below 100 games
function bldModeHtml(d) {
  const [allN] = Array.isArray(d.overall) ? d.overall : [d.n];
  const vs = d.vs || 0;
  const name = esc((champById(vs) || {}).name || '');
  const few = n => (n < BLD_FEW ? `<i class="bd-few" title="${esc(t('bd.fewT'))}">!</i>` : '');
  const tab = (mode, label, n, off) => `<button class="bd-mode-t${bldMode === mode ? ' on' : ''}" data-bdmode="${mode}"${off ? ` disabled title="${esc(t('bd.matchupNoneT'))}"` : ''}>${label}${n == null ? '' : `<small>${t('bd.games', { n })}</small>${few(n)}`}</button>`;
  return `<div class="bd-mode">${tab('overall', t('bd.overall'), allN)}${vs ? tab('matchup', t('bd.matchup', { name }), d.muN || 0) : tab('matchup', t('bd.matchupNo'), null, true)}</div>`;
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
function bldIcon(map, id, cls) {
  const x = map && map[id];
  return x ? `<img class="${cls}" src="${esc(x[0])}" title="${esc(x[1] || '')}" alt="">` : '';
}

// Summoner's Rift by the lane, ARAM a column of its own; Arena and other modes: none (Riot's policy
// allows no win rates of Arena items). {role, label} or null
function bldWhere() {
  // "sr", "aram", "other" by the map (live.rs map_kind): the Practice Tool and customs on Summoner's
  // Rift count as Summoner's Rift
  const mode = ((liveData || {}).champSelect || {}).mode;
  if (mode === 'other') return null;
  return mode === 'aram' ? { role: 'aram', label: 'ARAM' } : { role: laneRole(), label: t('lane.' + lane()) };
}

// a mistake in here never stops the rest of Live from showing
function buildsHtml() {
  try { return bldCardHtml(); } catch (e) { console.warn('builds', e); return ''; }
}
function bldCardHtml() {
  const champ = csMine();
  const where = bldWhere();
  if (!champ || !where) return '';
  const role = where.role;
  bldLoad(champ, role);
  const name = esc((champById(champ) || {}).name || '');
  const head = `<div class="lc-head"><h3>${t('bd.title', { name })} <button class="help-btn" data-help="builds" title="${esc(t('help.open'))}">?</button></h3></div>`;
  const d = bld.data;
  if (!d) return `<div class="live-card builds">${head}<p class="fine">${t('bd.loading')}</p></div>`;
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
  if (opts.length && bld.edKey !== edKey) { bld.edKey = edKey; bld.opt = 0; bld.ed = bldEdit(opts[0]); }
  // ARAM: Mayhem has no rune pages (augments instead): none offered there
  const noRunes = !!((liveData || {}).champSelect || {}).noRunes;
  const runes = !noRunes && opts.length && bld.ed && bldHasTrees(as) ? bldRunesHtml(opts, small, stat) : '';
  // ...the augment tiers in their place
  if (noRunes) bldAugLoad(champ);
  const augs = noRunes ? bldAugHtml(name) : '';
  // boots and items: best win rate first (pulled towards 50 % while there are few games)
  const rate = ([, n, w]) => (w + 2.5) / (n + 5);
  const row = list => [...(list || [])].sort((a, b) => rate(b) - rate(a)).slice(0, 8).map(([id, n, w]) =>
    `<span class="bd-item${small(n)}" title="${esc(((as.items && as.items[id] && as.items[id][1]) || id) + ' – ' + t('bd.pageN', { pct: bldPct(n, w), n }))}">${bldIcon(as.items, id, 'bd-ic') || `<i class="bd-ic"></i>`}<small>${bldPct(n, w)}%</small></span>`).join('');
  const items = d.hasItems && ((view.boots || []).length || (view.items || []).length);
  const riot = d.source === 'riot';
  // with the official counts: the starts, every item step in buying order (boots after the first
  // item), the skill order – most played first, each with its win rate
  const pic = (id, n, w) => `<span class="bd-item${small(n)}" title="${esc(((as.items && as.items[id] && as.items[id][1]) || id) + ' – ' + t('bd.pageN', { pct: bldPct(n, w), n }))}">${bldIcon(as.items, id, 'bd-ic') || `<i class="bd-ic"></i>`}<small>${bldPct(n, w)}%</small></span>`;
  const starts = riot ? (view.start || []).slice(0, 3) : [];
  const steps = [];
  if (riot) (view.order || []).forEach((l, i) => {
    if (l.length) steps.push([`${i + 1}.`, l]);
    if (i === 0 && (view.boots || []).length) steps.push([t('bd.boots'), view.boots]);
  });
  const ordered = steps.length > 0;
  // the skill order: always (from the official games, also next to the own ones – builds.rs `of`)
  const skills = (d.skills || [])[0];
  // summoner spells: the four best win rates among the pairs played in at least 5 % of the games
  const spells = bldSpells(view);
  const purchase = riot ? `
    ${starts.length ? `<div class="h-sub">${t('bd.start')}</div><div class="bd-starts">${starts.map(([ids, n, w]) => `<span class="bd-start">${ids.map(id => pic(id, n, w)).join('')}<span class="bd-wr">${t('bd.pageN', { pct: bldPct(n, w), n })}</span></span>`).join('')}</div>` : ''}
    ${ordered ? `<div class="h-sub" title="${esc(t('bd.itemsNoteRiot', { min }))}">${t('bd.order')}</div><div class="bd-order">${steps.map(([label, l]) => `<div class="bd-step"><b>${esc(label)}</b><div class="bd-items">${l.slice(0, 8).map(([id, n, w]) => pic(id, n, w)).join('')}</div></div>`).join('')}</div>` : ''}` : '';
  // the first point (level 1): many start with another skill than they max (Illaoi: W or Q, then E)
  const first = typeof d.seq === 'string' ? d.seq.replace(/[^QWE]/g, '')[0] : '';
  const skillHtml = skills ? `<div class="h-sub">${t('bd.skills')}</div><div class="bd-skills">${first ? `<span class="bd-lv1">Lv 1</span><kbd>${esc(first)}</kbd><i>·</i>` : ''}${String(skills[0]).split('').map(k => `<kbd>${esc(k)}</kbd>`).join('<i>›</i>')}<span class="bd-wr">${t('bd.pageN', { pct: bldPct(skills[1], skills[2]), n: skills[1] })}</span></div>` : '';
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
  return `<div class="live-card builds">${head}
    ${bldModeHtml(d)}
    ${styleTabs}
    <p class="fine">${mu ? t('bd.subMu', { n: view.n, name: vsName, lane: lanes, patches: bldPatches(d.patches) }) : riot ? t('bd.subRiot', { n: d.n, lane: lanes, patches: bldPatches(d.patches) }) : t('bd.sub', { n: d.n, lane: lanes, patches: bldPatches(d.patches), days: d.days || 90 })}</p>
    ${muNote}
    ${runes ? `<div class="bd-runes">${runes}</div>` : ''}
    ${augs}
    ${spells.length ? `<div class="h-sub" title="${esc(t('bd.spellsT'))}">${t('bd.spells')}<button class="btn small bd-swap" data-bdswap title="${esc(t('bd.swapT'))}">⇄</button></div><div class="bd-starts bd-spells">${spells.map(([ids, n, w]) => `<button type="button" class="bd-start" data-bdspells="${ids.join(',')}" title="${esc(t('bd.spellsPutT'))}">${ids.map(id => bldIcon(as.spells, id, 'bd-ic') || '<i class="bd-ic"></i>').join('')}<span class="bd-wr">${t('bd.pageN', { pct: bldPct(n, w), n })}</span></button>`).join('')}</div>` : ''}
    ${purchase}
    ${skillHtml}
    ${bldSeqHtml(d.seq)}
    ${items ? `${ordered ? '' : `<div class="h-sub" title="${esc(t('bd.itemsNote', { min }))}">${t('bd.boots')}</div><div class="bd-items">${row(view.boots)}</div>
      <div class="h-sub" title="${esc(t('bd.itemsNote', { min }))}">${t('bd.items')}</div><div class="bd-items">${row(view.items)}</div>`}

      <div class="bd-set"><button class="btn small" data-bdset title="${esc(t('bd.makeSetT', { name }))}">${t('bd.makeSet')}</button>
        <label title="${esc(t('bd.autoT'))}"><input type="checkbox" data-bdauto ${d.statsAuto ? 'checked' : ''}> ${t('bd.auto')}</label></div>` : `<p class="fine">${t('bd.noItems')}</p>`}
  </div>`;
}

$('liveBody').addEventListener('click', async e => {
  if (e.target.closest('[data-bdaugall]')) { bldAug.all = !bldAug.all; return renderLive(true); }
  // Overall | Matchup: the whole card switches (the matchup came with the overall values)
  const mb = e.target.closest('[data-bdmode]');
  if (mb && !mb.disabled) { bldMode = mb.dataset.bdmode; return renderLive(true); }
  if (e.target.closest('[data-bdmore]')) { bld.more = !bld.more; return renderLive(true); }
  // another build style: kept per champion, the builds asked again (runes and items follow it)
  const sb = e.target.closest('[data-bdstyle]');
  if (sb) {
    const champ = String((bld.key || '').split('|')[0]);
    const m = { ...((S.settings && S.settings.buildStyle) || {}) };
    if (sb.dataset.bdstyle) m[champ] = sb.dataset.bdstyle; else delete m[champ];
    S.settings = { ...S.settings, buildStyle: m };
    await api.setSetting('buildStyle', m);
    bld.asked = 0; bld.edKey = '';
    const [c, role] = bld.key.split('|');
    bld.key = ''; bld.data = null; bldLoad(+c, role);
    // the automatic item set: put on again with the new style
    if (bld.data && bld.data.statsAuto) api.is('statsSet', csMine(), role).catch(() => {});
    return;
  }
  // the editor: another offered page, another tree, another rune
  const rb = e.target.closest('[data-bdr]');
  if (rb && bld.ed && bld.data) {
    const [kind, a, b] = rb.dataset.bdr.split('|');
    const ed = bld.ed, st = (bld.assets || {}).styles || {};
    const groups = bldGroups(bld.view || bld.data, bld.assets);
    if (kind === 'opt') { bld.opt = +a; bld.ed = bldEdit(groups[+a]); }
    if (kind === 'ps' && +a !== ed.ps) {
      ed.ps = +a; ed.prim = [0, 0, 0, 0];
      if (ed.sub === ed.ps) { ed.sub = BLD_TREES.find(x => x !== ed.ps && st[x]) || 0; ed.sec = []; }
    }
    // another second tree: its two most played runes, when the keystone has games with it
    if (kind === 'sub' && +a !== ed.sub) { ed.sub = +a; ed.sec = groups[bld.opt] ? bldSecPick(groups[bld.opt], ed.sub) : []; }
    if (kind === 'p') ed.prim[+a] = +b;
    // the second tree: two runes from two different rows, the older one goes
    if (kind === 's') { ed.sec = ed.sec.filter(s => s.row !== +a); ed.sec.push({ row: +a, id: +b }); if (ed.sec.length > 2) ed.sec.shift(); }
    if (kind === 'h') ed.shards[+a] = +b;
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
  // summoner spells: a pair onto the keys (Flash keeps its key), or the two keys swapped
  const sp = e.target.closest('[data-bdspells], [data-bdswap]');
  if (sp && !bld.busy) {
    bld.busy = true;
    try {
      const ids = sp.dataset.bdspells ? sp.dataset.bdspells.split(',').map(Number) : [];
      const r = await api.is('spells', ...ids);
      if (r && r.ok) toast(t(ids.length ? 'bd.autoSpells' : 'bd.swapped'));
      else toast(t(r && r.why === 'noChampSelect' ? 'bd.noCs' : 'bd.failed'), true);
    } finally { bld.busy = false; }
    return;
  }
  if (e.target.closest('[data-bdset]') && !bld.busy) {
    bld.busy = true;
    try {
      const r = await api.is('statsSet', csMine(), (bldWhere() || { role: laneRole() }).role);
      if (r && r.ok) toast(t('is.statsPut'));
      else toast(t(r && r.why ? 'is.why.' + r.why : 'is.failed'), true);
    } finally { bld.busy = false; }
  }
});
$('liveBody').addEventListener('change', async e => {
  const a = e.target.closest('[data-bdauto]');
  if (!a) return;
  await api.is('statsAuto', a.checked);
  if (bld.data) bld.data.statsAuto = a.checked;
  toast(t(a.checked ? 'bd.autoOn' : 'bd.autoOff'));
  renderLive(true);
});
