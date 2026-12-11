// Live+ (Live's second tab): in a game the enemies' summoner spells – a click starts a cooldown, the
// first ping in the team chat too (spells.rs) – and the own build, skill order and the matchup's links
// (no runes: they can't change in the game).
const lp = { tab: null, data: null, timer: null, assets: null };
// the tab picked last (kept in the settings); Live+ only while a game is on – without one the tabs
// are gone and Live shows, the next game opens Live+ again if it was on last
const lpSaved = () => lp.tab || ((S.settings && S.settings.uiTabs) || {}).live || 'main';
const lpTab = () => (liveData && liveData.inGame ? lpSaved() : 'main');
function lpSetTab(tab) {
  lp.tab = tab;
  const tabs = { ...((S.settings && S.settings.uiTabs) || {}), live: tab };
  S.settings = { ...S.settings, uiTabs: tabs };
  api.setSetting('uiTabs', tabs);
  renderLive(true);
}
$('liveTabs').addEventListener('click', e => {
  const b = e.target.closest('[data-lt]');
  if (b && b.dataset.lt !== lpSaved()) lpSetTab(b.dataset.lt);
});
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
  const ln = CS_LANE[pos] || lane();
  const opp = pos ? g[mineKey === 'teamOne' ? 'teamTwo' : 'teamOne'].find(p => String(p.position || '').toLowerCase() === pos) : null;
  return { champ: me.championId || 0, ln, vs: (opp && opp.championId) || 0 };
}
function lpFoesHtml() {
  const d = lp.data;
  if (!d || !d.foes || !d.foes.length) return `<p class="fine">${t('lp.noGame')}</p>`;
  const as = lp.assets || (typeof bld !== 'undefined' && bld.assets) || {};
  return d.foes.map((f, i) => {
    const c = champByName(f.alias) || champByName(f.champ);
    const face = c ? `<img class="ch" src="${champIcon(c.id)}" alt="">` : '<i class="ch"></i>';
    const boots = f.haste ? `<small class="lp-boots" title="${esc(t('lp.boots'))}">+${f.haste}</small>` : '';
    const spells = (f.spells || []).map((s, j) => {
      const sp = (as.spells || {})[s.id];
      const tip = s.left ? t('lp.down', { left: lpTime(s.left) }) : t('lp.up', { cd: lpTime(s.cd || 0) });
      return `<button type="button" class="lp-sp${s.left ? ' down' : ''}" data-lpsp="${i},${j},${s.left ? 0 : 1}" title="${esc((sp ? sp[1] + ' – ' : '') + tip)}">${sp ? `<img src="${esc(sp[0])}" alt="">` : `<i>${esc(s.name)}</i>`}${s.left ? `<b>${lpTime(s.left)}</b>` : ''}</button>`;
    }).join('');
    return `<div class="lp-foe">${face}<span class="lp-name">${esc(c ? c.name : f.champ)}${boots}</span>${spells}</div>`;
  }).join('');
}
// once a second while Live+ is on screen: the cooldowns
function lpTick() {
  if (view !== 'live' || lpTab() !== 'plus') { clearInterval(lp.timer); lp.timer = null; return; }
  api.foeSpells().then(d => {
    if (!d) return;
    lp.data = d;
    const el = $('lpFoes');
    if (!el) return;
    const h = lpFoesHtml();
    if (el.dataset.h !== h) { el.innerHTML = h; el.dataset.h = h; }
  });
}
function livePlusHtml(d) {
  if (!lp.timer) { lp.timer = setInterval(lpTick, 1000); lpTick(); }
  if (!lp.assets) { lp.assets = {}; api.matchesAssets().then(a => { if (a) { lp.assets = a; if (view === 'live') renderLive(true); } }); }
  if (!d.inGame) return `<div class="live-card"><p class="fine">${t('lp.noGame')}</p></div>`;
  const pings = !lp.data || lp.data.pings !== false;
  const foes = `<div class="live-card lp-card"><div class="lc-head"><h3 title="${esc(t('lp.foesT'))}">${t('lp.foes')}</h3>
    <label class="lp-pings" title="${esc(t('lp.pingsT'))}"><input type="checkbox" data-lppings ${pings ? 'checked' : ''}> ${t('lp.pings')}</label></div>
    <div id="lpFoes">${lpFoesHtml()}</div></div>`;
  const m = lpMine(d);
  const links = m && m.champ ? matchupLinksHtml(m.champ, m.vs, LINK_LANE[m.ln], false) : '';
  const mu = links ? `<div class="live-card"><div class="lc-head"><h3>${t('lp.matchup')}</h3></div><div class="h-pre sc-links">${links}</div></div>` : '';
  const mode = d.inGame.mode;
  const where = mode === 'other' ? null : mode === 'aram' ? { role: 'aram', label: 'ARAM' } : m ? { role: m.ln === 'adc' ? 'bot' : m.ln, label: t('lane.' + m.ln) } : null;
  const build = m && m.champ && where && typeof buildsHtml === 'function' ? buildsHtml({ inGame: true, champ: m.champ, where }) : '';
  return `<div class="cs-split"><div class="cs-left">${foes}${mu}</div><div class="cs-right">${build}</div></div>`;
}
$('liveBody').addEventListener('click', e => {
  const b = e.target.closest('[data-lpsp]');
  if (!b) return;
  const [i, j, on] = b.dataset.lpsp.split(',').map(Number);
  api.foeSpell(i, j, !!on).then(d => { if (d) { lp.data = d; const el = $('lpFoes'); if (el) { el.innerHTML = lpFoesHtml(); el.dataset.h = el.innerHTML; } } });
});
$('liveBody').addEventListener('change', e => {
  const c = e.target.closest('[data-lppings]');
  if (!c) return;
  S.settings = { ...S.settings, spellPings: c.checked };
  if (lp.data) lp.data.pings = c.checked;
  api.setSetting('spellPings', c.checked);
});
