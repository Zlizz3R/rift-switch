// Live → the ten players of the game, in the style of Porofessor: two rows (blue side always on top, red
// below; the own team tinted blue, the enemies red – by team, not by side) with a band between them
// (average ranks, damage mix, the gold line), Top · Jungle · Mid · Bot · Support from left to right so lane
// opponents face each other; under them the own build (live-spells.js). Per card:
// icon, Riot ID, level; the champion with Ø K/D/A and mastery; Solo/Duo and Flex; a tint in the
// Solo/Duo rank's colour (the card's edge stays free for premades); win rate on this champion and
// the main role as two circles; the tags (live tags first). The games come from the backend's
// scouting (main.rs: matches-others) plus the own stored games; the tags from tags.js.
// Also: the storage of other players' games in Settings, and the one-time note at 5 GB.

// prog: Live's progress from the backend ("scout-changed" / "scout-games"), not part of the state
// games: every game the window holds (id → game; also across games, so premades' games aren't sent again)
const scv = { data: {}, games: new Map(), more: new Set(), own: null, key: '', loading: false, again: false, at: 0, timer: 0, prog: null };
const SC_POS = { TOP: 'top', JUNGLE: 'jungle', MIDDLE: 'mid', MID: 'mid', BOTTOM: 'bot', BOT: 'bot', UTILITY: 'support', SUPPORT: 'support' };
const SC_NO_LANES = [...Stats.ARAM_QUEUES, ...Stats.ARENA_QUEUES];
const scIds = () => { const g = liveData && liveData.inGame; return g ? [...g.teamOne, ...g.teamTwo].map(p => p.puuid).filter(Boolean) : []; };

async function loadScout(ids) {
  if (scv.loading) { scv.again = true; return; }
  scv.loading = true;
  try {
    // { players: { puuid: { ids, mastery } }, games (only those the window doesn't hold), progress }
    const have = [...scv.games.values()].map(g => g.k).filter(Boolean);
    const [d, own] = await Promise.all([api.scoutGames(ids, have), scv.own ? null : allGames()]);
    if (d && d.players && typeof d.players === 'object') {
      scv.data = d.players;
      for (const g of Array.isArray(d.games) ? d.games : []) if (g && g.id != null) scv.games.set(String(g.id), Stats.packGame(g));
      // keep only the games of these players (the next game's premades still find theirs)
      const used = new Set(Object.values(scv.data).flatMap(v => (v && v.ids) || []).map(String));
      for (const id of scv.games.keys()) if (!used.has(id)) scv.games.delete(id);
    }
    if (d && 'progress' in d) scv.prog = d.progress;
    if (own) scv.own = own;
  } catch (e) { console.warn('scout', e); }
  scv.loading = false;
  scv.memo = new Map();
  if (view === 'live') renderLive(true);
  if (scv.again) { scv.again = false; loadScout(scIds()); }
}
// the backend stored more (the event carries the progress): fetch again, at most every 2.5 s (and
// once more after the last change)
api.onScoutChanged(progress => {
  scv.prog = progress;
  if (view !== 'live' || !scIds().length) return;
  clearTimeout(scv.timer);
  const wait = Math.max(0, 2500 - (Date.now() - scv.at));
  scv.timer = setTimeout(() => { scv.at = Date.now(); loadScout(scIds()); }, wait);
});
api.onMatchesChanged(() => { scv.own = null; });

const scIdsOf = puuid => ((scv.data[puuid] || {}).ids || []).map(String);
// every known game of a player: from their match list (scouting) and the own stored games
function scGames(puuid) {
  const theirs = scIdsOf(puuid).map(id => scv.games.get(id)).filter(Boolean);
  const own = (scv.own || []).filter(g => g.players && g.players.some(p => p.puuid === puuid));
  const seen = new Set(), out = [];
  // a lite game only when there is nothing better (an own stored game has all ten players)
  for (const g of [...theirs.filter(g => !g.lite), ...own, ...theirs.filter(g => g.lite)]) {
    const id = String(g.id);
    if (seen.has(id)) continue;
    seen.add(id);
    out.push({ ...g, owners: [puuid] });
  }
  return out;
}

// what an enemy's card may show beyond what speaks for them: the smurf warning (the user's decision)
const SC_FOE_OK = new Set(['smurf']);
// everything a card shows about one player
// queue: the game's – an ARAM game shows the ARAM traits (this season's ARAM games); foe: a player
// of the enemy team
function scCard(p, enemyChamps, queue, foe = false) {
  // hidden by the game (streamer mode): champion and position only, never looked up
  if (p.hidden) return { p, hidden: true, n: 0, ag: null, pts: null, roles: { shares: new Map(), total: 0 }, pos: SC_POS[String(p.position || '').toUpperCase()] || '', live: [], tags: [] };
  const aram = [450, 2400].includes(queue);
  const key = `${p.puuid}|${p.championId}|${scIdsOf(p.puuid).length}|${aram ? 'a' : ''}${Stats.ARENA_QUEUES.includes(queue) ? 'r' : ''}${foe ? 'f' : ''}`;
  if (scv.memo && scv.memo.has(key)) return scv.memo.get(key);
  const games = scGames(p.puuid);
  const parts = Stats.byParticipation(games).filter(x => x.p.puuid === p.puuid);
  const champ = p.championId;
  const onChamp = parts.filter(x => x.p.champ === champ);
  const m = (scv.data[p.puuid] || {}).mastery || null;
  // the client lists only champions with points: a champion not in the list has 0
  const pts = m && champ ? Number(m[champ] || 0) : null;
  const topM = m ? Object.entries(m).sort((a, b) => b[1] - a[1])[0] : null;
  const mastRows = m ? [[champ, pts], topM].filter(x => x && x[0]).filter((x, i, a) => a.findIndex(y => +y[0] === +x[0]) === i)
    .map(([id, v]) => ({ id: +id, total: +v, n: 1 })).sort((a, b) => b.total - a.total) : null;
  const arena = Stats.ARENA_QUEUES.includes(queue);
  const res = arena ? Tags.evaluateArena({ games, own: [p.puuid], now: Date.now() }) : aram ? Tags.evaluateAram({ games, own: [p.puuid], now: Date.now() })
    : Tags.evaluate({ games, own: [p.puuid], level: p.level, mastery: mastRows, now: Date.now() });
  const roles = Tags.mainRole(parts);
  const pos = SC_POS[String(p.position || '').toUpperCase()] || '';
  const live = Tags.liveTags({ games, puuid: p.puuid, champ, mastery: pts, position: pos, main: res.main, enemyChamps, bans: [], results: res.results });
  // another player: only what speaks for them or is neutral (Riot's policies: no shaming) – an enemy
  // may be marked as a possible smurf (a warning about them, never help to smurf yourself)
  const mine = (S.accounts || []).some(a => a.puuid === p.puuid);
  const others = list => (foe ? Tags.forOthers(list).concat(list.filter(x => SC_FOE_OK.has(x.id) && x.state === 'met')) : Tags.forOthers(list));
  const out = { p, n: parts.length, ag: Stats.aggregate(onChamp), pts, roles, pos, live: mine ? live : Tags.forOthers(live),
    tags: Tags.pick(mine ? res.results : others(res.results)) };
  if (scv.memo) scv.memo.set(key, out);
  return out;
}

// the five of a team on their positions: from the client where it tells, else the main role
// (then marked as guessed); ARAM / Arena: the client's order
function scOrder(cards, queue) {
  if (SC_NO_LANES.includes(queue)) return cards.map(c => ({ c, slot: '', guess: false }));
  const slots = new Map();
  for (const c of cards) if (c.pos && !slots.has(c.pos)) slots.set(c.pos, { c, guess: false });
  // no position from the client: the lane you put him on in champ select's lane table
  const placed = (typeof helper !== 'undefined' && helper.place) || {};
  for (const c of cards) {
    const r = !c.pos && placed[c.p.championId];
    if (r && !slots.has(r)) slots.set(r, { c, guess: false });
  }
  for (const c of cards) {
    if ([...slots.values()].some(s => s.c === c)) continue;
    const want = c.roles.main || c.roles.most;
    if (want && !slots.has(want)) slots.set(want, { c, guess: true });
  }
  const free = Stats.POSITIONS.filter(r => !slots.has(r));
  for (const c of cards) if (![...slots.values()].some(s => s.c === c) && free.length) slots.set(free.shift(), { c, guess: true });
  return Stats.POSITIONS.filter(r => slots.has(r)).map(r => ({ ...slots.get(r), slot: r }));
}

// ---------- texts ----------
function scTagTexts(x) {
  const v = x.vars || {};
  const champ = x.champ ? tagChampName(x.champ) : '';
  if (x.id === 'newTo') return [t('tag.newTo', { champ }), t('tag.newTo.t', { n: v.n, pts: num(v.pts), champ })];
  if (x.id === 'mainTaken' || x.id === 'mainBanned') return [t('tag.' + x.id), t(`tag.${x.id}.t`, { champ, n: v.n })];
  if (x.id === 'autofill') return [t('tag.autofill'), t('tag.autofill.t', { role: t('pos.' + v.role), now: t('pos.' + v.now), pct: v.pct })];
  return [tagName(x), tagText(x)];
}
// up to which tier the traits show on the cards (1 key, 2 more, 3 all; setting "tagTier")
const scTier = () => Number((S.settings && S.settings.tagTier) || 2);
function scChip(x) {
  const [short, long] = scTagTexts(x);
  const exact = !!(S.settings && S.settings.tagsLong);
  return `<span class="tchip tc-${tagColor(x)}" title="${esc(exact ? short : long)}">${esc(exact ? long : short)}</span>`;
}
function scRank(label, r) {
  if (!r) return `<div class="sc-rk none"><span>${label}</span><b>${t('tile.unranked')}</b></div>`;
  const games = r.wins + r.losses;
  // wins and losses in the tooltip: the card stays narrow
  return `<div class="sc-rk" title="${esc(r.wl !== false && games ? t('tile.wlTitle', { w: r.wins, l: r.losses }) : t('tile.wlUnknown'))}"><span>${label}</span>
    <img src="${crestUrl(r.tier)}" alt=""><b>${tierName(r.tier)}${APEX.includes(r.tier) ? '' : ' ' + r.division} · ${r.lp} LP</b></div>`;
}
// n people (2–5) in a row, the middle ones in front and bigger – the premade badge
function scPeople(n) {
  n = Math.max(2, Math.min(5, n || 2));
  const c = (n - 1) / 2, step = 6.4;
  const ps = Array.from({ length: n }, (_, i) => {
    // two: the left one behind; else the middle one(s) in front
    const level = n === 2 ? 1 - i : Math.round(Math.abs(i - c) - (n % 2 ? 0 : 0.5));
    return { x: i * step, s: 1 - 0.16 * level, yb: 15 - 2.4 * level, level };
  });
  const f = v => +v.toFixed(2);
  const minX = Math.min(...ps.map(p => p.x - 5 * p.s)) - 1, maxX = Math.max(...ps.map(p => p.x + 5 * p.s)) + 1;
  const shapes = [...ps].sort((a, b) => b.level - a.level).map(({ x, s, yb }) =>
    `<path d="M${f(x - 5 * s)} ${f(yb)}V${f(yb - 2 * s)}A${f(5 * s)} ${f(4.6 * s)} 0 0 1 ${f(x + 5 * s)} ${f(yb - 2 * s)}V${f(yb)}Z"/><circle cx="${f(x)}" cy="${f(yb - 9 * s)}" r="${f(3.6 * s)}"/>`).join('');
  return `<svg class="sc-ppl" data-n="${n}" viewBox="${f(minX)} 0 ${f(maxX - minX)} 16">${shapes}</svg>`;
}
const scRing = (pct, inner, cls = '') => `<div class="sc-ring ${cls}" style="--p:${pct == null ? 0 : Math.round(pct)}">${inner}</div>`;

// a player the game hides: the champion, the position and why there is nothing more
function scHiddenHtml(c, side, slot, guess) {
  const p = c.p;
  const champName = (champById(p.championId) || {}).name || '';
  return `<div class="sc-card ${side} sc-hidden">
    <div class="sc-head"><span class="sc-ic sc-eye"><svg viewBox="0 0 24 24"><path d="M3 3l18 18M10.6 5.1A10 10 0 0 1 12 5c5 0 9 4.5 10 7a13 13 0 0 1-3.2 4.3M6.6 6.6C4.3 8 2.7 10.2 2 12c1 2.5 5 7 10 7a9.6 9.6 0 0 0 4.4-1.1M9.9 9.9a3 3 0 0 0 4.2 4.2"/></svg></span>
      <span class="sc-name"><b>${esc(t('scout.hidden'))}</b><small>${esc(t('scout.hiddenSub'))}</small></span>
      ${slot ? `<img class="sc-pos${guess ? ' guess' : ''}" src="${posIcon(slot)}" alt="" title="${esc(t('pos.' + slot) + (guess ? ' – ' + t('scout.guessed') : ''))}">` : ''}</div>
    <div class="sc-mid"><div class="sc-champ">${p.championId ? `<img src="${champIcon(p.championId)}" alt="">` : '<span></span>'}<span><b>${esc(champName)}</b></span></div></div>
    <p class="sc-hidnote">${esc(t('scout.hiddenT'))}</p>
  </div>`;
}

function scCardHtml(c, side, slot, guess, ex = {}) {
  if (c.hidden) return scHiddenHtml(c, side, slot, guess);
  const p = c.p;
  // live tags first, then the hints about this game (premades, met before, record), then the traits
  // by how much they matter (Tags.tierOf) – up to the chosen tier, the rest behind "+n"
  const upTo = scTier();
  const ranked = c.tags.map(x => ({ x, tier: Tags.tierOf(x, { champ: p.championId, position: c.pos, main: c.roles.main }) })).sort((a, b) => a.tier - b.tier);
  const shown = ranked.filter(y => y.tier <= upTo), rest = ranked.filter(y => y.tier > upTo);
  const more = scv.more.has(p.puuid);
  const chips = [...c.live.map(scChip), ...(ex.chips || []), ...shown.map(y => scChip(y.x)), ...(more ? rest.map(y => scChip(y.x)) : []),
    ...(rest.length ? [`<button class="tchip tc-more" data-scmore="${esc(p.puuid || '')}" title="${esc(t(more ? 'scout.less' : 'scout.moreT'))}">${more ? '−' : '+' + rest.length}</button>`] : [])];
  const party = ex.party ? ` data-party="${ex.party}"` : '';
  const pcls = ex.party ? ` pa${((ex.party - 1) % 4) + 1}` : '';
  const tier = p.solo && p.solo.tier;
  // the Solo/Duo rank: a frame and a band in its colour, the band on the edge facing the other team
  const rk = tier && TIER_COLORS[tier];
  const band = `<i class="sc-rkband" title="${esc(rk ? 'Solo/Duo: ' + tierName(tier) + (APEX.includes(tier) ? '' : ' ' + p.solo.division) : t('tile.unranked'))}"></i>`;
  const prog = ((scv.prog && scv.prog.players) || {})[p.puuid];
  const bar = prog && prog[1] && prog[0] < prog[1] ? `<i class="sc-bar" style="width:${Math.round((100 * prog[0]) / prog[1])}%"></i>` : '';
  const champName = (champById(p.championId) || {}).name || '';
  const ag = c.ag;
  const wr = ag ? `${scRing(ag.winrate * 100, `<b>${Math.round(ag.winrate * 100)}%</b>`)}<small>${esc(t('scout.wrGames', { n: ag.n }))}</small>`
    : `${scRing(null, '<b>–</b>', 'none')}<small>${esc(t('scout.noGamesOn'))}</small>`;
  const wrTip = ag ? t('scout.wrTip', { champ: champName, n: ag.n, w: ag.wins, all: c.n }) : t('scout.noGamesTip', { champ: champName, all: c.n });
  const main = c.roles.main || c.roles.most;
  const share = main && c.roles.total ? (100 * (c.roles.shares.get(main) || 0)) / c.roles.total : null;
  const role = main ? `${scRing(share, `<img src="${posIcon(main)}" alt="">`)}<small>${Math.round(share)} % · ${esc(t('scout.wrGames', { n: c.roles.total }))}</small>` : `${scRing(null, '<b>–</b>', 'none')}<small>${esc(t('scout.noRole'))}</small>`;
  const roleTip = main ? t(c.roles.main ? 'scout.roleTip' : 'scout.roleMostTip', { role: t('pos.' + main), pct: Math.round(share), n: c.roles.total }) : t('scout.noRole');
  return `<div class="sc-card ${side}${rk ? ' ranked' : ''}${p.puuid && liveData && p.puuid === liveData.me ? ' me' : ''}${pcls}" data-sc="${esc(p.puuid || '')}"${party}${rk ? ` style="--rk:${rk}"` : ''}>
    ${band}${bar}${side === 'bot' ? ex.spells || '' : ''}
    <div class="sc-head">${p.iconId != null ? `<img class="sc-ic" src="${iconUrl(p.iconId)}" alt="">` : '<span class="sc-ic"></span>'}
      <span class="sc-name"${p.puuid ? ` data-player="${esc(JSON.stringify({ puuid: p.puuid, gameName: p.gameName, tagLine: p.tagLine }))}" title="${esc(t('pl.open'))}"` : ''}><span class="nm-line"><b>${esc(shownPlayer(p.puuid, p.gameName, p.tagLine).name)}</b>${friendBtn(p)}</span><small>${shownPlayer(p.puuid, p.gameName, p.tagLine).tag ? '#' + esc(p.tagLine) : ''}${p.level ? ' · ' + esc(t('scout.level', { n: p.level })) : ''}</small></span>
      ${ex.party ? `<span class="sc-party" title="${esc(ex.partyTip || '')}">${scPeople(ex.size)}<b>${ex.num || ex.party}</b></span>` : ''}
      ${pnoteAddBtn(p)}
      ${slot ? `<img class="sc-pos${guess ? ' guess' : ''}" src="${posIcon(slot)}" alt="" title="${esc(t('pos.' + slot) + (guess ? ' – ' + t('scout.guessed') : ''))}">` : ''}</div>
    ${pnoteLine(p, 'sc-pn')}
    <div class="sc-mid">
      <div class="sc-champ" data-scflip="${esc(p.puuid || '')}" title="${esc(t('rad.flip'))}">${p.championId ? `<img src="${champIcon(p.championId)}" alt="">` : '<span></span>'}
        <span><b>${esc(champName)}</b><small>${ag ? `Ø ${perfAvg(ag)}` : '–'}</small><small>${c.pts != null ? esc(t('scout.mastery', { pts: num(c.pts) })) : '&nbsp;'}</small></span></div>
      <div class="sc-ranks">${scRank('Solo/Duo', p.solo)}${scRank('Flex', p.flex)}</div>
    </div>
    ${typeof rdv !== 'undefined' && rdv.flipped.has(p.puuid) ? scRadarHtml(c) : `<div class="sc-rings"><div title="${esc(wrTip)}">${wr}</div><div title="${esc(roleTip)}">${role}</div></div>
    <div class="sc-tags">${chips.length ? chips.join('') : `<span class="muted">${esc(c.n ? t('scout.noTags', { n: c.n }) : t('scout.noData'))}</span>`}</div>`}
    ${side === 'bot' ? '' : ex.spells || ''}
  </div>`;
}

// the whole board (called by renderLive while a game is on)
function scoutBoardHtml(d) {
  const g = d.inGame;
  const ids = scIds();
  const key = ids.join(',');
  if (key !== scv.key) { scv.key = key; scv.data = {}; scv.memo = new Map(); if (ids.length) loadScout(ids); }
  const mineKey = g.teamTwo.some(p => p.puuid === d.me) ? 'teamTwo' : 'teamOne';
  const theirsKey = mineKey === 'teamOne' ? 'teamTwo' : 'teamOne';
  const champsOf = team => g[team].map(p => p.championId).filter(Boolean);
  // blue side always on top, red side below
  const laid = [['teamOne', 'teamTwo'], ['teamTwo', 'teamOne']].map(([team, enemy]) => scOrder(g[team].map(p => scCard(p, champsOf(enemy), g.queueId, team === theirsKey)), g.queueId));
  const extras = typeof lmBoardExtras === 'function' ? lmBoardExtras(g, laid) : new Map();
  // the summoner spells of every card (live-spells.js): the row is always there, filled from the last answer
  const sp = typeof lpCardHtml === 'function';
  if (typeof lpStart === 'function') lpStart();
  const teamOf = i => (i === 0 ? 'teamOne' : 'teamTwo');
  const row = (i, side) => laid[i].map(({ c, slot, guess }) => scCardHtml(c, side, slot, guess,
    { ...extras.get(c.p.puuid), spells: sp && !c.hidden ? lpCardHtml(c.p, teamOf(i), g[teamOf(i)].indexOf(c.p)) : '' })).join('');
  // colours go by team, not by side: the own team is blue, the enemies red; blue side is always on top
  const tm = [mineKey === 'teamOne' ? 'own' : 'foe', mineKey === 'teamOne' ? 'foe' : 'own'];
  const team = k => g[k].map(p => ({ puuid: p.puuid, champ: p.championId }));
  // the band between the rows has the teams' average ranks and damage mix – only for two teams of five
  const full = g.teamOne.length === 5 && g.teamTwo.length === 5;
  const half = (i, right) => typeof lmBandHalf === 'function' ? lmBandHalf({ cards: laid[i].map(x => x.c), champs: team(teamOf(i)), own: tm[i] === 'own' }, right) : '';
  const sc = scv.prog;
  let prog = '';
  if (sc && sc.of) {
    // first everyone's match list, then their games; while the game runs it goes on, slower
    // then their timelines (the cards have every figure meanwhile; some traits come with them)
    const tl = sc.tl == null ? sc.total : sc.tl;
    const base = sc.listed < sc.of ? t('scout.lists', { n: sc.listed, of: sc.of })
      : sc.done < sc.total ? t('scout.games', { done: sc.done, total: sc.total })
        : tl < sc.total ? t('scout.timelines', { done: tl, total: sc.total }) : '';
    const pct = Math.round(sc.listed < sc.of ? (100 * sc.listed) / sc.of : !sc.total ? 100
      : sc.done < sc.total ? (100 * sc.done) / sc.total : (100 * tl) / sc.total);
    if (base) prog = `<div class="sc-prog${sc.running ? ' slow' : ''}"><span>${esc(sc.running ? `${t('scout.slow')} · ${base}` : base)}</span><b>${pct} %</b>
      <span class="bar"><i style="width:${pct}%"></i></span></div>`;
  }
  const exact = !!(S.settings && S.settings.tagsLong);
  const opgg = g[theirsKey].filter(o => o.gameName).map(o => o.gameName + '#' + o.tagLine);
  const builds = typeof lpBuildsHtml === 'function' ? lpBuildsHtml(d) : { items: '', skills: '' };
  // the gold line between the teams: along the band's bottom edge, up the diagonal – between the corners of
  // the middle cards –, along its top edge; above it the upper team's colour, below it the lower team's
  const line = `<i class="lv-run a"></i><svg class="lv-line" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path d="M0 100L100 0"/></svg><i class="lv-run b"></i>
    <i class="lv-dia d1"></i><i class="lv-dia d2"></i><i class="lv-dia d3"></i><i class="lv-dia d4"></i><i class="lv-dia d5"></i>`;
  return `<div class="sc-board lv-board">
    <div class="lv-top"><h3 class="lv-title">${t('scout.title')} <button class="help-btn" data-help="live" title="${esc(t('help.open'))}">?</button></h3>
      ${typeof boardLinksHtml === 'function' ? boardLinksHtml(d, laid, mineKey === 'teamOne' ? 0 : 1) : ''}
      <div class="lv-ctl"><div class="seg sc-mode"><span>${t('scout.tags')}</span>${[1, 2, 3].map(n => `<button data-sctier="${n}"${scTier() === n ? ' class="on"' : ''} title="${esc(t('scout.tierT' + n))}">${t('scout.tier' + n)}</button>`).join('')}</div>
        <div class="seg sc-mode"><button data-sctags="0"${exact ? '' : ' class="on"'}>${t('scout.short')}</button><button data-sctags="1"${exact ? ' class="on"' : ''}>${t('scout.exact')}</button></div></div>
      ${opgg.length ? `<button class="btn gold ext-btn multi-btn" data-ids="${esc(opgg.join('|'))}"><svg viewBox="0 0 24 24"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>${t('live.multiOpgg')}</button>` : ''}</div>
    ${prog}
    <div class="lv-stage">
      <div class="sc-row lv-row up tm-${tm[0]}">${row(0, 'top')}</div>
      <div class="lv-band${full ? '' : ' thin'}"><span class="lv-bg up tm-${tm[0]}"></span><span class="lv-bg low tm-${tm[1]}"></span>${line}
        ${full ? `<span class="lv-side b">${esc(t('lv.blue'))}</span><span class="lv-side r">${esc(t('lv.red'))}</span>
        <div class="lv-half up tm-${tm[0]}" title="${esc(t(tm[0] === 'own' ? 'live.allies' : 'lv.foeTeam'))}">${half(0, false)}</div><div class="lv-half low tm-${tm[1]}" title="${esc(t(tm[1] === 'own' ? 'live.allies' : 'lv.foeTeam'))}">${half(1, true)}</div>` : ''}</div>
      <div class="sc-row lv-row low tm-${tm[1]}">${row(1, 'bot')}</div>
    </div>
    ${builds.items || builds.skills ? `<div class="lv-foot"><div>${builds.items}</div><div>${builds.skills}</div></div>` : ''}
    <div class="lv-note">${typeof lpPingsHtml === 'function' ? lpPingsHtml() : ''}</div>
  </div>`;
}
document.addEventListener('click', e => {
  const tr = e.target.closest('[data-sctier]');
  if (tr) {
    S.settings = { ...S.settings, tagTier: tr.dataset.sctier };
    api.setSetting('tagTier', tr.dataset.sctier);
    scv.more.clear();
    return renderLive(true);
  }
  const mo = e.target.closest('[data-scmore]');
  if (mo) {
    const id = mo.dataset.scmore;
    if (scv.more.has(id)) scv.more.delete(id); else scv.more.add(id);
    return renderLive(true);
  }
  const b = e.target.closest('[data-sctags]');
  if (!b) return;
  const on = b.dataset.sctags === '1';
  S.settings = { ...S.settings, tagsLong: on };
  api.setSetting('tagsLong', on);
  scv.memo = new Map();
  renderLive(true);
});

// ---------- Settings: the stored games, own and other players' apart; the limit ----------
async function loadStoreBox() {
  const [own, oth] = await Promise.all([api.matchesStorage(), api.othersStorage()]);
  if (own) $('storeOwn').textContent = t('set.storeLine', { size: fmtBytes(own.bytes), n: num(own.games) });
  if (oth) $('storeOthers').textContent = t('set.storeLine', { size: fmtBytes(oth.bytes), n: num(oth.games) });
  $('othersClear').disabled = !(oth && (oth.games || oth.bytes));
  // 5 GB unless chosen (an old "unlimited" is 5 GB now too)
  const lim = S.settings && S.settings.othersLimit;
  $('othersLimit').value = ['500', '1000', '2000', '5000'].includes(lim) ? lim : '5000';
}
$('othersLimit').onchange = () => { const v = $('othersLimit').value; S.settings = { ...S.settings, othersLimit: v }; api.setSetting('othersLimit', v); };
$('othersClear').onclick = async () => {
  const oth = (await api.othersStorage()) || { bytes: 0, games: 0 };
  if (!(await confirmBox(t('set.othersClearTitle'), t('set.othersClearText', { n: num(oth.games), size: fmtBytes(oth.bytes) }), t('mh.clearYes')))) return;
  await api.othersClear();
  scv.data = {}; scv.games = new Map(); scv.memo = new Map();
  toast(t('mh.cleared'));
  loadStoreBox();
};
const scOpenSettings = openSettings;
// eslint-disable-next-line no-global-assign
openSettings = function (open) { scOpenSettings(open); if (open) loadStoreBox(); };
