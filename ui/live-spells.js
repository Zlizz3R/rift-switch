// Live, in a running game: the summoner spells on the players' cards – a click starts a cooldown (the
// first ping in the team chat too, spells.rs) – and the own build below the board: the item build on
// the left, the skill order on the right (no runes: they can't change in the game).
// Both teams have spells: `foes` are the enemies, `mates` the own team including the player. The board
// (scout-view.js) puts an empty `.sc-sp` on every card; lpPaint fills it from the last answer.
const lp = { data: null, timer: null, assets: null };
const lpTime = s => `${Math.floor(s / 60)}:${String(Math.round(s % 60)).padStart(2, '0')}`;
// the own card of the running game, its lane ("top" … "support", the helper's names) and the enemy
// on that lane (Riot's positions; none in blind modes)
function lpMine(d) {
  const g = d.inGame;
  if (!g) return null;
  const mineKey = g.teamTwo.some(p => p.puuid === d.me) ? 'teamTwo' : 'teamOne';
  const me = g[mineKey].find(p => p.puuid === d.me);
  if (!me) return null;
  const pos = String(me.position || '').toLowerCase();
  // no position (the Practice Tool): '' – the builds take the champion's most played one
  const ln = CS_LANE[pos] || '';
  const opp = pos ? g[mineKey === 'teamOne' ? 'teamTwo' : 'teamOne'].find(p => String(p.position || '').toLowerCase() === pos) : null;
  return { champ: me.championId || 0, ln, vs: (opp && opp.championId) || 0 };
}
// The enemies' champions: each one's own name; one listed as somebody who isn't in their team (or is
// there already) is the one left over – Neeko in another's shape, when the app saw her only so.
function lpChamps(foes) {
  const g = (liveData || {}).inGame;
  const ids = foes.map(f => (champByName(f.alias) || champByName(f.champ) || {}).id || 0);
  const mine = g && (g.teamTwo.some(p => p.puuid === liveData.me) ? 'teamOne' : 'teamTwo');
  const left = g ? g[mine].map(p => p.championId).filter(Boolean) : [];
  if (left.length !== foes.length) return ids;
  const odd = [];
  ids.forEach((id, i) => {
    const at = left.indexOf(id);
    if (at < 0) odd.push(i); else left.splice(at, 1);
  });
  if (odd.length === 1) ids[odd[0]] = left[0];
  return ids;
}
// what a card is called here: its player, or (no id) its team and place
const lpKey = (p, team, k) => p.puuid || `${team}:${k}`;
// Which entry of the answer belongs to which card: by the Riot ID, else by the champion.
// → Map(card key → { i: the index for foeSpell (foes 0…, mates 100…), e: the entry })
function lpAssign() {
  const out = new Map(), g = (liveData || {}).inGame, d = lp.data;
  if (!g || !d) return out;
  const mineKey = g.teamTwo.some(p => p.puuid === liveData.me) ? 'teamTwo' : 'teamOne';
  const pair = (team, list, off, ids) => {
    if (!Array.isArray(list) || !list.length) return;
    const used = new Set();
    const take = (p, k, n) => { used.add(n); out.set(lpKey(p, team, k), { i: off + n, e: list[n] }); };
    g[team].forEach((p, k) => {
      const who = p.gameName ? `${p.gameName}#${p.tagLine}`.toLowerCase() : '';
      const n = who ? list.findIndex((e, m) => !used.has(m) && String(e.who || '').toLowerCase() === who) : -1;
      if (n >= 0) take(p, k, n);
    });
    g[team].forEach((p, k) => {
      if (out.has(lpKey(p, team, k)) || !p.championId) return;
      const n = list.findIndex((e, m) => !used.has(m) && ids[m] === p.championId);
      if (n >= 0) take(p, k, n);
    });
  };
  pair(mineKey === 'teamOne' ? 'teamTwo' : 'teamOne', d.foes, 0, lpChamps(d.foes || []));
  pair(mineKey, d.mates, 100, (d.mates || []).map(e => (champByName(e.alias) || champByName(e.champ) || {}).id || 0));
  return out;
}
// the two spells of a card (and the Ionian Boots' haste)
function lpSpellsHtml(a) {
  if (!a) return '';
  const as = lp.assets || (typeof bld !== 'undefined' && bld.assets) || {};
  const f = a.e;
  const boots = f.haste ? `<small class="lp-boots" title="${esc(t('lp.boots'))}">+${f.haste}</small>` : '';
  return (f.spells || []).map((s, j) => {
    const sp = (as.spells || {})[s.id];
    // an enemy's: a click copies the line for the team chat (user 2026-12-15)
    const foe = a.i < 100 ? 'Foe' : '';
    const tip = s.left ? t('lp.down' + foe, { left: lpTime(s.left) }) : t('lp.up' + foe, { cd: lpTime(s.cd || 0) });
    return `<button type="button" class="lp-sp${s.left ? ' down' : ''}" data-lpsp="${a.i},${j},${s.left ? 0 : 1}" title="${esc((sp ? sp[1] + ' – ' : '') + tip)}">${sp ? `<img src="${esc(sp[0])}" alt="">` : `<i>${esc(s.name)}</i>`}${s.left ? `<b>${lpTime(s.left)}</b>` : ''}</button>`;
  }).join('') + boots;
}
// the card's spell row (scout-view.js): its place is always there (no jump when the answer comes), with
// the last answer in it
const lpCardHtml = (p, team, k) => `<div class="sc-sp" data-lpw="${esc(lpKey(p, team, k))}">${lpSpellsHtml(lpAssign().get(lpKey(p, team, k)))}</div>`;
// once a second while a game is on the page: the cooldowns
function lpTick() {
  if (view !== 'live' || !(liveData && liveData.inGame)) { clearInterval(lp.timer); lp.timer = null; return; }
  api.foeSpells().then(d => {
    if (!d) return;
    const full = (lp.data || {}).maxed || '';
    // (no answer this time: as it was)
    lp.data = { ...d, maxed: d.maxed == null ? full : d.maxed };
    if (lp.data.maxed !== full) renderLive(true);
    lpPaint();
  });
}
// started by the board, ends itself when the game or the page is gone
function lpStart() {
  if (!lp.timer) { lp.timer = setInterval(lpTick, 1000); lpTick(); }
  if (!lp.assets) { lp.assets = {}; api.matchesAssets().then(a => { if (a) { lp.assets = a; if (view === 'live') renderLive(true); } }); }
}
// The spells as they are now. The same players: only the times and shades change, the buttons stay –
// made anew every second, a click that began on the old one was lost (review 2026-12-12).
function lpPaint() {
  const m = lpAssign();
  document.querySelectorAll('#liveBody .sc-sp').forEach(el => {
    const h = lpSpellsHtml(m.get(el.dataset.lpw));
    if (el.dataset.h === h) return;
    const next = document.createElement('div');
    next.innerHTML = h;
    // the same spells in the same places?
    const parts = d => [...d.children].map(b => b.dataset.lpsp ? b.dataset.lpsp.split(',').slice(0, 2).join(':') + (b.firstElementChild ? b.firstElementChild.outerHTML : '') : b.outerHTML).join('|');
    if (el.querySelector('.lp-sp') && parts(el) === parts(next)) {
      const now = [...next.querySelectorAll('.lp-sp')];
      el.querySelectorAll('.lp-sp').forEach((b, i) => {
        const n = now[i], time = n.querySelector('b'), old = b.querySelector('b');
        b.className = n.className; b.title = n.title; b.dataset.lpsp = n.dataset.lpsp;
        if (!time) { if (old) old.remove(); } else if (old) old.textContent = time.textContent; else b.append(time);
      });
    } else el.replaceChildren(...next.childNodes);
    el.dataset.h = h;
  });
}
// the build under the board: the items (left) and the skill order (right) of the own champion on
// the lane – none in modes the builds don't cover
function lpBuildsHtml(d) {
  const m = lpMine(d);
  const mode = d.inGame.mode;
  const where = mode === 'other' ? null : mode === 'aram' ? { role: 'aram', label: 'ARAM' } : m ? (m.ln ? { role: m.ln === 'adc' ? 'bot' : m.ln, label: t('lane.' + m.ln) } : bldMainWhere(m.champ)) : null;
  if (!m || !m.champ || !where || typeof buildsHtml !== 'function') return { items: '', skills: '' };
  const o = { inGame: true, champ: m.champ, where, maxed: (lp.data || {}).maxed };
  return { items: buildsHtml({ ...o, part: 'items' }), skills: buildsHtml({ ...o, part: 'skills' }) };
}
// the small line under the board: the chat pings, and the enemies' cooldowns copied for the team chat
// ("Nami Flash 14:32, …" – the game time each is back; spells.rs reads such a line back, from any player
// of the team). The app never types into the game: the player pastes it (user 2026-12-15). A click on an
// enemy spell copies the same line, every enemy timer in it (two Flashes of one fight go into one paste);
// a ready one starts first. A click never takes a running cooldown away – the right click does that, and
// starts a ready one without copying (user 2026-12-15: the left click had reset a Flash instead of copying).
function lpPingsHtml() {
  const pings = (S.settings || {}).spellPings !== false;
  return `<button type="button" class="btn small" data-lpshare title="${esc(t('lp.shareT'))}">${t('lp.share')}</button>
    <label class="lp-pings" title="${esc(t('lp.pingsT'))}"><input type="checkbox" data-lppings ${pings ? 'checked' : ''}> ${t('lp.pings')}</label>`;
}
async function lpShare(quiet) {
  const d = await api.spellsShare();
  const text = (d && d.text) || '';
  if (!text) return quiet || toast(t('lp.shareNone'));
  const ok = await copyText(text);
  toast(ok ? t('lp.shared') : t('copy.failed'), !ok);
}
$('liveBody').addEventListener('click', e => {
  if (e.target.closest('[data-lpshare]')) lpShare(false);
});
// a spell's cooldown started (on) or taken away; then, for a left click on an enemy's, the chat line
function lpSpell(b, copy) {
  const [i, j, on] = b.dataset.lpsp.split(',').map(Number);
  const share = copy && i < 100;
  // a left click on a running one only copies – and always says what it did (user 2026-12-16: "nothing
  // is copied" without a word)
  if (copy && !on) { if (share) lpShare(false); return; }
  api.foeSpell(i, j, !!on).then(d => {
    if (!d) return;
    lp.data = { ...d, maxed: (lp.data || {}).maxed };
    lpPaint();
    if (share) lpShare(true);
  });
}
$('liveBody').addEventListener('click', e => {
  const b = e.target.closest('[data-lpsp]');
  if (b) lpSpell(b, true);
});
$('liveBody').addEventListener('contextmenu', e => {
  const b = e.target.closest('[data-lpsp]');
  if (!b) return;
  e.preventDefault();
  lpSpell(b, false);
});
$('liveBody').addEventListener('change', e => {
  const c = e.target.closest('[data-lppings]');
  if (!c) return;
  S.settings = { ...S.settings, spellPings: c.checked };
  if (lp.data) lp.data.pings = c.checked;
  api.setSetting('spellPings', c.checked);
});
