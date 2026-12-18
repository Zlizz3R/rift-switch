// The counting of the stats job (collect.js), without any network: one ranked or ARAM game (match-v5
// match and timeline) goes into per-patch tallies, the tallies become the file the app reads
// (builds.json.gz, see builds.rs `of`). No names and no PUUIDs end up in either.
'use strict';

const POS = { TOP: 'top', JUNGLE: 'jungle', MIDDLE: 'mid', BOTTOM: 'bot', UTILITY: 'support' };
// ARAM games count as the position "aram" (no lanes there – the app's own ARAM column)
const ARAM_QUEUE = 450;
// ARAM: Mayhem: the position "mayhem" (only the champions' games and wins are used – Live's win rates)
const MAYHEM_QUEUE = 2400;
// a purchase in the first 90 s counts as the start (but a trinket: Stealth Ward, Farsight, Oracle)
const TRINKETS = [3340, 3363, 3364];
const START_MS = 90000;
// up to 8 choices for every step of the build (start, each item, boots)
const TOP = { pages: 12, ks: 12, boots: 8, items: 24, start: 8, skills: 4, spells: 8 };
// the keystones offered for a position
const TOP_RK = 6;
const CHOICES = 8;
// finished items counted in buying order: six (a marksman sells the boots for a sixth item)
const SLOTS = 6;

// Data Dragon's item.json -> id -> 'b' boots (from tier 2 on), 'l' finished item, '' anything else
function itemKinds(itemJson) {
  const out = {};
  for (const [id, x] of Object.entries((itemJson && itemJson.data) || {})) {
    const g = x.gold || {};
    const onRift = !x.maps || x.maps['11'] !== false;
    const special = !!x.requiredChampion || g.purchasable === false || (x.tags || []).includes('Consumable');
    if ((x.tags || []).includes('Boots') && (g.total || 0) >= 600) out[id] = 'b';
    else if (onRift && !special && !(x.into && x.into.length) && (g.total || 0) >= 2000) out[id] = 'l';
    else out[id] = '';
  }
  return out;
}

// Data Dragon's item.json -> id -> the build style a finished item stands for, from its tags:
// 'ap' ability power · 'tank' health or resistances without damage · 'bruiser' damage with health ·
// 'leth' damage with armour penetration (lethality) · 'ad' other damage (crit, attack speed, on-hit)
function itemStyles(itemJson) {
  const out = {};
  for (const [id, x] of Object.entries((itemJson && itemJson.data) || {})) {
    const t = new Set(x.tags || []);
    const tough = t.has('Health') || t.has('Armor') || t.has('SpellBlock');
    if (t.has('SpellDamage')) out[id] = 'ap';
    else if (t.has('Damage') || t.has('CriticalStrike') || t.has('AttackSpeed')) {
      out[id] = tough ? 'bruiser' : t.has('ArmorPenetration') ? 'leth' : 'ad';
    } else if (tough) out[id] = 'tank';
  }
  return out;
}

// the style of one build: two or more AP items next to two or more attack damage ones – 'hybrid';
// else the one most of its finished items stand for, at least two of them and more than any other –
// else '' (too few items, or mixed)
function styleOf(ids, styles) {
  const votes = {};
  for (const id of ids) { const st = styles[id]; if (st) votes[st] = (votes[st] || 0) + 1; }
  const physical = (votes.ad || 0) + (votes.leth || 0) + (votes.bruiser || 0);
  if ((votes.ap || 0) >= 2 && physical >= 2) return 'hybrid';
  const [a, b] = Object.entries(votes).sort((x, y) => y[1] - x[1]);
  return a && a[1] >= 2 && (!b || a[1] > b[1]) ? a[0] : '';
}

const patchOf = v => String(v || '').split('.').slice(0, 2).join('.');
const bump = (m, k, win) => { const e = m[k] || (m[k] = [0, 0]); e[0]++; if (win) e[1]++; };

// one participant's purchases in order, undone ones taken out: [{id, t}]
function purchases(timeline, pid) {
  const out = [];
  for (const f of (timeline.info && timeline.info.frames) || []) {
    for (const e of f.events || []) {
      if (e.participantId !== pid) continue;
      if (e.type === 'ITEM_PURCHASED') out.push({ id: e.itemId, t: e.timestamp });
      if (e.type === 'ITEM_UNDO' && e.beforeId) {
        for (let i = out.length - 1; i >= 0; i--) if (out[i].id === e.beforeId) { out.splice(i, 1); break; }
      }
    }
  }
  return out;
}

// every skill point in order: slots 1-4 (Q W E R), at most 18 (evolutions left out)
function levelUps(timeline, pid) {
  const out = [];
  for (const f of (timeline.info && timeline.info.frames) || []) {
    for (const e of f.events || []) {
      if (e.participantId !== pid || e.type !== 'SKILL_LEVEL_UP' || e.levelUpType === 'EVOLVE') continue;
      if (e.skillSlot >= 1 && e.skillSlot <= 4 && out.length < 18) out.push(e.skillSlot);
    }
  }
  return out;
}

// the order the abilities are maxed: "QEW" (R left out)
function skillOrder(timeline, pid, ups = levelUps(timeline, pid)) {
  const lv = { 1: 0, 2: 0, 3: 0 };
  const done = [];
  for (const s of ups) {
    if (s > 3) continue;
    lv[s]++;
    if (lv[s] === 5) done.push(s);
  }
  for (const s of [1, 2, 3]) if (!done.includes(s)) done.push(s);
  return done.map(s => 'QWE'[s - 1]).join('');
}

// the skill points 1-18 from the counts per level ([Q, W, E, R] each): the most taken skill of each
// level that still has a rank free (Q W E 5, R 3); levels few games reach are left out.
// "QWEQQRQEQ…" or ''
function skillSeq(lv, n) {
  const rank = [0, 0, 0, 0], cap = [5, 5, 5, 3];
  let out = '';
  for (let i = 0; i < 18; i++) {
    const row = (lv || [])[i];
    const games = row ? row.reduce((a, v) => a + v, 0) : 0;
    if (games < Math.max(2, n * 0.05)) break;
    const pick = [0, 1, 2, 3].filter(s => row[s] > 0 && rank[s] < cap[s]).sort((a, b) => row[b] - row[a] || a - b)[0];
    if (pick === undefined) break;
    rank[pick]++;
    out += 'QWER'[pick];
  }
  return out;
}

// a fresh cell's fields
const EMPTY = { n: 0, w: 0, pages: {}, ks: {}, boots: {}, items: {}, start: {}, order: [], skills: {}, spells: {}, rk: {} };
const SLIM = { n: 0, w: 0, boots: {}, items: {}, start: {}, order: [], spells: {}, rk: {} };
// one game into the tallies: tallies[patch]["champ|pos"] = cell – and, with the items' styles, once
// more in the cell of its build style: "champ|pos|style". On Summoner's Rift also against the enemy on
// the same position, slimmer (runes, spells, items): "champ|pos|@enemy" and "champ|pos|style|@enemy"
function addGame(tallies, match, timeline, kinds, styles = {}) {
  const info = match.info || {};
  if ((info.gameDuration || 0) < 300) return false; // a remake
  const mayhem = info.queueId === MAYHEM_QUEUE;
  const aram = info.queueId === ARAM_QUEUE || mayhem;
  const patch = patchOf(info.gameVersion);
  const byPatch = tallies[patch] || (tallies[patch] = {});
  for (const p of info.participants || []) {
    const pos = mayhem ? 'mayhem' : aram ? 'aram' : POS[p.teamPosition];
    if (!pos || !p.championId) continue;
    const end = new Set([p.item0, p.item1, p.item2, p.item3, p.item4, p.item5].filter(Boolean));
    const style = styleOf([...end].filter(id => kinds[id] === 'l'), styles);
    const keys = [`${p.championId}|${pos}`];
    if (style) keys.push(`${p.championId}|${pos}|${style}`);
    for (const key of keys) addPlayer(byPatch[key] || (byPatch[key] = {}), p, end, timeline, kinds);
    const foe = !aram && (info.participants || []).find(o => o.teamId !== p.teamId && o.teamPosition === p.teamPosition && o.championId);
    if (foe) {
      for (const key of keys) addPlayer(byPatch[`${key}|@${foe.championId}`] || (byPatch[`${key}|@${foe.championId}`] = {}), p, end, timeline, kinds, true);
    }
  }
  return true;
}

// the rune page slot by slot under its keystone: rk[keystone] = { ps (its tree), n, w, p (primary rows
// 1-3), sub (second tree), sec[tree] (the second tree's runes, two a game), sh (shard rows) } – the
// app offers per slot what is played often enough, so one entry covers every page with that keystone
function addRunes(c, prim, sub, sp, win) {
  const ks = prim.selections[0] && prim.selections[0].perk;
  if (!(ks > 0)) return;
  const rk = c.rk || (c.rk = {});
  const g = rk[ks] || (rk[ks] = { ps: prim.style, n: 0, w: 0, p: [{}, {}, {}], sub: {}, sec: {}, sh: [{}, {}, {}] });
  g.n++; if (win) g.w++;
  prim.selections.slice(1, 4).forEach((x, i) => { if (x.perk > 0) bump(g.p[i], x.perk, win); });
  bump(g.sub, sub.style, win);
  const sm = g.sec[sub.style] || (g.sec[sub.style] = {});
  for (const x of sub.selections) if (x.perk > 0) bump(sm, x.perk, win);
  [sp.offense, sp.flex, sp.defense].forEach((id, i) => { if (id > 0) bump(g.sh[i], id, win); });
}

// one player's game into one cell; `slim` (a matchup): runes, spells and items only
function addPlayer(c, p, end, timeline, kinds, slim = false) {
  {
    // a cell from an older state lacks the newer fields (spells came later): fill them in
    for (const [k, v] of Object.entries(slim ? SLIM : EMPTY)) if (c[k] == null) c[k] = Array.isArray(v) ? [] : typeof v === 'object' ? {} : v;
    const win = !!p.win;
    c.n++; if (win) c.w++;
    const [prim, sub] = (p.perks && p.perks.styles) || [];
    const sp = (p.perks && p.perks.statPerks) || {};
    if (prim && sub) {
      addRunes(c, prim, sub, sp, win);
      const rp = [...prim.selections.map(s => s.perk), ...sub.selections.map(s => s.perk), sp.offense, sp.flex, sp.defense];
      if (!slim) bump(c.ks, `${rp[0]}|${sub.style}`, win);
      if (!slim && rp.length === 9 && rp.every(x => x > 0)) bump(c.pages, `${prim.style}|${sub.style}|${rp.join(',')}`, win);
    }
    // the inventory at the end: finished items, each once
    for (const id of end) if (kinds[id] === 'l') bump(c.items, id, win);
    // the purchase order: the start, the first boots (also when sold later), the finished items
    const buys = purchases(timeline, p.participantId);
    // the trinket left out: everyone gets one on leaving the base
    const start = buys.filter(b => b.t <= START_MS && !TRINKETS.includes(b.id)).map(b => b.id).sort((a, b) => a - b);
    if (start.length) bump(c.start, start.join(','), win);
    const boots = buys.find(b => kinds[b.id] === 'b');
    if (boots) bump(c.boots, boots.id, win);
    const core = [];
    for (const b of buys) if (kinds[b.id] === 'l' && !core.includes(b.id)) core.push(b.id);
    core.slice(0, SLOTS).forEach((id, i) => bump(c.order[i] || (c.order[i] = {}), id, win));
    if (!slim) {
    const ups = levelUps(timeline, p.participantId);
    bump(c.skills, skillOrder(timeline, p.participantId, ups), win);
    // which skill each level took, for the order 1-18
    c.lv = c.lv || [];
    ups.forEach((s, i) => { (c.lv[i] || (c.lv[i] = [0, 0, 0, 0]))[s - 1]++; });
    }
    // the two summoner spells, the smaller id first (Flash on D or F is the same pair)
    if (p.summoner1Id > 0 && p.summoner2Id > 0) bump(c.spells, [p.summoner1Id, p.summoner2Id].sort((a, b) => a - b).join(','), win);
  }
}

const cmpPatch = (a, b) => { const [x1, y1] = a.split('.').map(Number), [x2, y2] = b.split('.').map(Number); return x1 - x2 || y1 - y2; };

// the newest patches (at most `keep`) into the app's file: champs[id][pos] = cell with lists
// [key…, n, w], most played first; entries seen once are left out
function finish(tallies, opts = {}) {
  return finishPatches(Object.keys(tallies), p => tallies[p], opts);
}

// the same over patches that are read one at a time: `load(patch)` gives a patch's cells (the stats
// job reads them from its files, agg-level memory is then one patch plus the merged sums, not every
// patch at once). Its merged sums are the same as finish's, so the app's file is the same.
function finishPatches(names, load, { keep = 2, at = Date.now() } = {}) {
  const patches = names.slice().sort(cmpPatch).slice(-keep);
  const sum = {};
  const pat = {};
  for (const patch of patches) {
    for (const [key, c] of Object.entries(load(patch))) {
      const s = sum[key] || (sum[key] = { n: 0, w: 0 });
      s.n += c.n; s.w += c.w;
      (pat[key] || (pat[key] = {}))[patch] = c.n;
      const into = (m, from) => { for (const [k, v] of Object.entries(from || {})) { const e = m[k] || (m[k] = [0, 0]); e[0] += v[0]; e[1] += v[1]; } };
      for (const f of Object.keys(TOP)) into(s[f] || (s[f] = {}), c[f]);
      s.order = s.order || [];
      (c.order || []).forEach((m, i) => into(s.order[i] || (s.order[i] = {}), m));
      s.lv = s.lv || [];
      (c.lv || []).forEach((row, i) => { const r = s.lv[i] || (s.lv[i] = [0, 0, 0, 0]); row.forEach((v, k) => { r[k] += v; }); });
      s.rk = s.rk || {};
      for (const [ks, g] of Object.entries(c.rk || {})) {
        const t = s.rk[ks] || (s.rk[ks] = { ps: g.ps, n: 0, w: 0, p: [{}, {}, {}], sub: {}, sec: {}, sh: [{}, {}, {}] });
        t.n += g.n; t.w += g.w;
        g.p.forEach((m, i) => into(t.p[i], m));
        into(t.sub, g.sub);
        for (const [st, m] of Object.entries(g.sec)) into(t.sec[st] || (t.sec[st] = {}), m);
        g.sh.forEach((m, i) => into(t.sh[i], m));
      }
    }
  }
  const list = (m, n, mk) => Object.entries(m || {}).filter(([, v]) => v[0] >= 2)
    .sort((a, b) => b[1][0] - a[1][0] || b[1][1] - a[1][1]).slice(0, n).map(([k, v]) => [...mk(k), v[0], v[1]]);
  const ids = k => k.split(',').map(Number);
  // every option of a slot ([id, n, w], most played first, also those of one game: the app hides the rare ones)
  const opts = (m, top = 8) => Object.entries(m || {}).sort((a, b) => b[1][0] - a[1][0] || b[1][1] - a[1][1]).slice(0, top).map(([k, v]) => [+k, v[0], v[1]]);
  // the keystones (2 games and more, most played first): [keystone, tree, n, w, { p, sub, sec, sh }]
  const runes = (rk, top) => Object.entries(rk || {}).filter(([, g]) => g.n >= 2).sort((a, b) => b[1].n - a[1].n || b[1].w - a[1].w).slice(0, top)
    .map(([ks, g]) => [+ks, g.ps, g.n, g.w, { p: g.p.map(m => opts(m)), sub: opts(g.sub), sec: Object.fromEntries(Object.entries(g.sec).map(([st, m]) => [st, opts(m)])), sh: g.sh.map(m => opts(m)) }]);
  const champs = {};
  let n = 0;
  // a matchup: runes, spells and items only, shorter lists
  const slimOf = (s, pos) => {
    const c = cellOf(s, pos, MU_CHOICES);
    return { n: c.n, w: c.w, rk: runes(s.rk, MU_TOP.rk), spells: c.spells.slice(0, MU_TOP.spells), items: c.items.slice(0, MU_TOP.items),
      boots: c.boots.slice(0, MU_TOP.boots), start: c.start.slice(0, MU_TOP.start), order: c.order };
  };
  const cellOf = (s, pos, choices = CHOICES) => {
    // five items after the boots; six where the boots usually go (marksmen, champions without boots)
    const withBoots = Object.values(s.boots).reduce((a, v) => a + v[0], 0);
    const slots = pos === 'bot' || withBoots < s.n / 2 ? SLOTS : SLOTS - 1;
    const order = [];
    for (let i = 0; i < slots; i++) {
      const m = s.order[i] || {};
      const games = Object.values(m).reduce((a, v) => a + v[0], 0);
      // a step few games reach (short games) is left out, and every step after it
      if (games < Math.max(2, s.n * 0.05)) break;
      order.push(list(m, choices, k => [+k]));
    }
    return {
      n: s.n, w: s.w,
      ks: list(s.ks, TOP.ks, k => k.split('|').map(Number)),
      pages: list(s.pages, TOP.pages, k => { const [ps, sub, rp] = k.split('|'); return [+ps, ids(rp), +sub]; }),
      boots: list(s.boots, TOP.boots, k => [+k]),
      items: list(s.items, TOP.items, k => [+k]),
      start: list(s.start, TOP.start, k => [ids(k)]),
      order,
      skills: list(s.skills, TOP.skills, k => [k]),
      seq: skillSeq(s.lv, s.n),
      spells: list(s.spells, TOP.spells, k => [ids(k)]),
      rk: runes(s.rk, TOP_RK),
    };
  };
  for (const [key, s] of Object.entries(sum)) {
    const [champ, pos, style] = key.split('|');
    if (style) continue;
    // n: ranked games (ARAM and Mayhem ones are counted in their cells only)
    if (pos !== 'aram' && pos !== 'mayhem') n += s.n;
    (champs[champ] || (champs[champ] = {}))[pos] = { ...cellOf(s, pos), patches: pat[key] };
  }
  // the build styles a champion is played with on a position (AP, tank …): each its own cell, when
  // enough games and a fair share of them – most played first; none when only one style is
  for (const [key, s] of Object.entries(sum)) {
    const [champ, pos, style, vs] = key.split('|');
    if (vs || (style && style[0] === '@')) continue;
    const base = style && champs[champ] && champs[champ][pos];
    if (!base || s.n < STYLE_MIN || s.n < base.n * STYLE_SHARE) continue;
    (base.styles || (base.styles = {}))[style] = cellOf(s, pos);
  }
  for (const pos of Object.values(champs).flatMap(Object.values)) {
    if (pos.styles && Object.keys(pos.styles).length < 2) delete pos.styles;
  }
  // the matchups: mu[enemy] = a slim cell from MU_MIN games on, with "st" = its build styles' games
  // ([n, w] – the app greys out the styles with none) and their slim cells from MU_MIN games on
  for (const [key, s] of Object.entries(sum)) {
    const parts = key.split('|');
    const vs = parts[parts.length - 1];
    if (vs[0] !== '@' || s.n < MU_MIN) continue;
    const [champ, pos] = parts;
    const base = champs[champ] && champs[champ][pos];
    if (!base) continue;
    const mu = (base.mu || (base.mu = {}));
    const foe = vs.slice(1);
    if (parts.length === 3) mu[foe] = Object.assign(slimOf(s, pos), mu[foe] && mu[foe].st ? { st: mu[foe].st } : {});
    else {
      const m = mu[foe] || (mu[foe] = {});
      (m.st || (m.st = {}))[parts[2]] = slimOf(s, pos);
    }
  }
  // a style's matchup without the matchup's own cell (it can't be: each game counts in both) is dropped
  for (const pos of Object.values(champs).flatMap(Object.values)) {
    for (const [foe, m] of Object.entries(pos.mu || {})) if (m.n == null) delete pos.mu[foe];
  }
  return { v: 1, source: 'riot-api', at, patches, n: n / 10, champs };
}

// a matchup is in the file from this many games on; its lists are shorter than the position's
const MU_MIN = 2;
const MU_CHOICES = 4;
const MU_TOP = { rk: 3, spells: 4, items: 10, boots: 3, start: 3 };

// a build style shows with at least this many games and this share of the position's games
const STYLE_MIN = 20;
const STYLE_SHARE = 0.15;

// the patches whose newest game is older than `days` are dropped from the state (`times`: patch ->
// its newest game's start, ms; a patch without one counts as new). A number instead of the options:
// the newest that many patches stay.
const DAY_MS = 86400000;
function prune(tallies, opts = 3) {
  const patches = Object.keys(tallies).sort(cmpPatch);
  if (typeof opts === 'number') {
    for (const p of patches.slice(0, Math.max(0, patches.length - opts))) delete tallies[p];
    return tallies;
  }
  const { times = {}, days = 90, at = Date.now() } = opts;
  for (const p of patches) if (times[p] != null && times[p] < at - days * DAY_MS) delete tallies[p];
  for (const p of Object.keys(times)) if (!tallies[p]) delete times[p];
  return tallies;
}

// The app's files for the spans it lets the user pick (Live › Builds, user 2026-12-11): every patch
// kept (90 days, builds.json.gz), the patches whose newest game is at most 30 days old
// (builds-30d.json.gz) and the newest patch alone (builds-patch.json.gz). Whole patches, like the 90
// days: a patch counts while its newest game is within the span.
function spans(tallies, times = {}, at = Date.now()) {
  return spansOf(Object.keys(tallies), p => tallies[p], times, at);
}
// the same over the patch names and a loader (see finishPatches)
function spansOf(names, load, times = {}, at = Date.now()) {
  const recent = names.filter(p => times[p] == null || times[p] >= at - 30 * DAY_MS);
  return {
    'builds.json.gz': finishPatches(names, load, { keep: Infinity, at }),
    'builds-30d.json.gz': finishPatches(recent, load, { keep: Infinity, at }),
    'builds-patch.json.gz': finishPatches(names, load, { keep: 1, at }),
  };
}

// the patches whose newest game is older than `days` (the ones the state drops)
function expiredPatches(times = {}, days = 90, at = Date.now()) {
  return Object.keys(times).filter(p => times[p] != null && times[p] < at - days * DAY_MS);
}

// a counted game's patch and start into `times` (prune's measure)
function stamp(times, match) {
  const info = (match && match.info) || {};
  const p = patchOf(info.gameVersion);
  const at = info.gameCreation || info.gameStartTimestamp || 0;
  if (p && at) times[p] = Math.max(times[p] || 0, at);
  return times;
}

module.exports = { itemKinds, itemStyles, styleOf, patchOf, purchases, levelUps, skillOrder, skillSeq, addGame, finish, finishPatches, prune, stamp, spans, spansOf, expiredPatches, POS, ARAM_QUEUE, MAYHEM_QUEUE };
