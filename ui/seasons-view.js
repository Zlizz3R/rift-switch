// Overview → Seasons: every account's seasons from three sources, never added up – what the client
// tells (last season's end and peak, this season's peak), what the stored ranked games say per
// calendar year, and what the user entered by hand (pasted text, with a preview).

const ssv = { games: null, edit: '', text: '' };

async function loadSeasonsView() {
  ssv.games = (await allGames()) || [];
  renderSeasonsView();
}
const ssRank = r => (r && r.tier ? tierName(r.tier) + (APEX.includes(r.tier) || !r.division || r.division === 'NA' ? '' : ' ' + r.division) : '');
// one rank as a number to compare (old seasons had a fifth division; apex tiers by LP)
const SS_DIV = { V: 0, IV: 1, III: 2, II: 3, I: 4 };
const ssScore = e => (e && e.tier ? RankMath.TIERS.indexOf(e.tier) * 10 + (APEX.includes(e.tier) ? Math.min(9, (e.lp || 0) / 200) : SS_DIV[e.division] ?? 0) : -1);
const ssTier = e => (e && e.tier ? e.tier.toLowerCase() : 'none');
const ssCrest = (e, cls = 'ss-crest') => (e && e.tier ? `<img class="${cls}" src="${crestUrl(e.tier)}" alt="">` : `<span class="${cls} none"></span>`);
const ssWl = e => (e.wins != null || e.losses != null
  ? `${e.wins ?? '–'}W ${e.losses ?? '–'}L${e.wins != null && e.losses != null && e.wins + e.losses ? ` <em>${Math.round((100 * e.wins) / (e.wins + e.losses))} %</em>` : ''}` : '');

function renderSeasonsView() {
  const el = $('seasonsBody');
  if (!el || $('dashSeasons').hidden) return;
  if (!ssv.games) { el.innerHTML = `<div class="chart-empty">${t('mh.loading')}</div>`; return; }
  const accs = ovChosen();
  if (!accs.length) { el.innerHTML = `<div class="chart-empty">${t('ov.none')}</div>`; return; }
  const parts = Stats.byParticipation(ssv.games).filter(x => Stats.RANKED_QUEUES.includes(x.g.q));
  el.innerHTML = accs.map(a => ssAccHtml(a, parts.filter(x => x.p.puuid === a.puuid), true)).join('') + `<p class="coll-foot">${t('ss.note')}</p>`;
}
// the client's word on a queue: this season now and its peak, last season's end and peak – as tiles
function ssClientTiles(a) {
  const y = new Date().getFullYear();
  return [['solo', 'Solo/Duo'], ['flex', 'Flex']].flatMap(([k, label]) => {
    const q = a[k] || {};
    const tile = (r, head, sub) => `<div class="ss-tile t-${ssTier(r)}">${ssCrest(r)}<div><small>${esc(head)}</small><b>${esc(ssRank(r))}${r.lp != null && r === q ? ` <i>${r.lp} LP</i>` : ''}</b>${sub ? `<small>${esc(sub)}</small>` : ''}</div></div>`;
    const out = [];
    if (q.tier || q.peak) out.push(tile(q.tier ? q : q.peak, `S${y} · ${label} · ${t(q.tier ? 'ss.nowT' : 'ss.peakT')}`, q.tier && q.peak ? t('ss.peak', { r: ssRank(q.peak) }) : ''));
    if (q.lastSeason || q.lastSeasonPeak) out.push(tile(q.lastSeason || q.lastSeasonPeak, `S${y - 1} · ${label} · ${t(q.lastSeason ? 'ss.endT' : 'ss.peakT')}`, q.lastSeason && q.lastSeasonPeak ? t('ss.peak', { r: ssRank(q.lastSeasonPeak) }) : ''));
    return out;
  });
}
// the seasons entered by hand: a ladder (Solo/Duo, oldest left, now from the client at the end) and a table
function ssLadder(list, now) {
  const pts = list.filter(e => e.queue !== 'flex' && e.tier).sort((p, q) => SeasonParse.order(p.season) - SeasonParse.order(q.season))
    .map(e => ({ e, label: SeasonParse.label(e.season) }));
  if (now && now.tier) pts.push({ e: now, label: t('ss.nowT'), now: true });
  if (pts.length < 2) return '';
  const sc = pts.map(x => ssScore(x.e));
  const lo = Math.max(0, Math.min(...sc) - 6), hi = Math.max(...sc) + 4;
  const y = v => 100 - ((v - lo) / (hi - lo || 1)) * 100;
  const x = i => ((i + 0.5) / pts.length) * 100;
  const line = pts.map((_, i) => `${x(i).toFixed(2)},${y(sc[i]).toFixed(2)}`).join(' ');
  return `<div class="ss-ladder" style="--n:${pts.length}">
    <div class="ss-lad-in"><svg viewBox="0 0 100 100" preserveAspectRatio="none"><polyline points="${line}"/></svg>
    ${pts.map((p, i) => `<div class="ss-step t-${ssTier(p.e)}${p.now ? ' now' : ''}" style="left:${x(i).toFixed(2)}%;top:${y(sc[i]).toFixed(2)}%" title="${esc(p.label + ' · ' + ssRank(p.e))}">${ssCrest(p.e, 'ss-dot')}</div>`).join('')}</div>
    <div class="ss-axis">${pts.map(p => `<span class="${p.now ? 'now' : ''}">${esc(p.label)}</span>`).join('')}</div>
  </div>`;
}
function ssTable(list, best) {
  const rows = [...list].sort((p, q) => SeasonParse.order(q.season) - SeasonParse.order(p.season) || (p.queue === 'flex') - (q.queue === 'flex'));
  return `<div class="ss-table">
    <div class="ss-tr ss-th"><span>${t('ss.colSeason')}</span><span>${t('ss.colTier')}</span><span>LP</span><span>${t('ss.colWl')}</span></div>
    ${rows.map(e => `<div class="ss-tr t-${ssTier(e)}${e === best ? ' best' : ''}">
      <span class="ss-se"><b>${esc(SeasonParse.label(e.season))}</b>${e.queue === 'flex' ? '<i>Flex</i>' : ''}</span>
      <span class="ss-ti">${ssCrest(e)}<b>${esc(ssRank(e) || '–')}</b>${e === best ? `<i class="ss-star" title="${esc(t('ss.bestT'))}">★</i>` : ''}</span>
      <span class="ss-lp">${e.lp != null ? e.lp : ''}</span>
      <span class="ss-wl">${ssWl(e)}</span></div>`).join('')}
  </div>`;
}
// one account's (or player's) seasons: a = { puuid, solo, flex, seasonsManual }, mine = their ranked
// participations; own: the own entries and the editor (another player has only the first two sources)
function ssAccHtml(a, mine, own) {
  const manual = a.seasonsManual || [];
  const best = manual.reduce((b, e) => (ssScore(e) > ssScore(b) ? e : b), null);
  // the stored ranked games, per calendar year
  const years = [...new Set(mine.map(x => new Date(x.g.t).getFullYear()))].sort((p, q) => q - p);
  const stored = years.map(yr => {
    const ag = Stats.aggregate(mine.filter(x => new Date(x.g.t).getFullYear() === yr));
    return `<span class="ss-chip"><b>${yr}</b> ${esc(t('ss.games', { n: ag.n, wr: Math.round(ag.winrate * 100) }))}</span>`;
  });
  const tiles = ssClientTiles(a);
  const editing = own && ssv.edit === a.puuid;
  return `<div class="ss-acc">
    ${own ? `<div class="ss-head"><b>${esc(dispName(a))}</b>${best ? `<span class="ss-best t-${ssTier(best)}">${ssCrest(best)}${esc(t('ss.best', { r: ssRank(best), s: SeasonParse.label(best.season) }))}</span>` : ''}
      <button class="btn small" data-ssedit="${esc(a.puuid)}">${t(editing ? 'ss.close' : manual.length ? 'ss.editAll' : 'ss.edit')}</button></div>` : ''}
    <div class="ss-cl"><span class="ss-l">${t('ss.fromClient')}</span><div class="ss-tiles">${tiles.length ? tiles.join('') : `<span class="muted">${t('ss.noClient')}</span>`}</div></div>
    ${editing ? ssEditorHtml() : own ? (manual.length ? `<div class="ss-hand"><span class="ss-l">${t('ss.byHand')}</span>${ssLadder(manual, a.solo)}${ssTable(manual, best)}</div>`
      : `<p class="ss-empty muted">${t('ss.noManual')}</p>`) : ''}
    <div class="ss-row"><span class="ss-l">${t('ss.fromGames')}</span><div class="ss-chips">${stored.length ? stored.join('') : `<span class="muted">${t('ss.noGames')}</span>`}</div></div>
  </div>`;
}
function ssEditorHtml() {
  const r = SeasonParse.parseSeasons(ssv.text);
  return `<div class="ss-edit"><div class="ss-edit-in"><textarea id="ssText" spellcheck="false" placeholder="${esc(t('ss.ph'))}">${esc(ssv.text)}</textarea>
      <small class="muted">${t('ss.hint')}</small></div>
    <div class="ss-edit-out"><div class="ss-prev">${r.entries.length ? ssTable(r.entries, null) : `<span class="muted">${t('ss.prevEmpty')}</span>`}
      ${r.bad.length ? `<span class="ss-bad">${esc(t('ss.bad', { lines: r.bad.join(', ') }))}</span>` : ''}</div>
    <div class="ss-btns"><button class="btn gold small" id="ssSave">${t('ss.save', { n: r.entries.length })}</button></div></div></div>`;
}
$('dashSeasons').addEventListener('click', async e => {
  const b = e.target.closest('[data-ssedit]');
  if (b) {
    const id = b.dataset.ssedit;
    if (ssv.edit === id) ssv.edit = '';
    else { ssv.edit = id; const a = S.accounts.find(x => x.puuid === id); ssv.text = ((a && a.seasonsManual) || []).map(SeasonParse.lineOf).join('\n'); }
    return renderSeasonsView();
  }
  if (e.target.closest('#ssSave')) {
    const { entries } = SeasonParse.parseSeasons(ssv.text);
    await api.seasonsSet(ssv.edit, entries);
    const a = S.accounts.find(x => x.puuid === ssv.edit);
    if (a) a.seasonsManual = entries;
    ssv.edit = '';
    toast(t('ss.saved'));
    renderSeasonsView();
  }
});
$('dashSeasons').addEventListener('input', e => {
  if (e.target.id !== 'ssText') return;
  ssv.text = e.target.value;
  const prev = document.querySelector('.ss-edit');
  if (prev) { const pos = e.target.selectionStart; const html = ssEditorHtml(); const tmp = document.createElement('div'); tmp.innerHTML = html;
    prev.querySelector('.ss-prev').innerHTML = tmp.querySelector('.ss-prev').innerHTML; prev.querySelector('#ssSave').textContent = tmp.querySelector('#ssSave').textContent; e.target.selectionStart = e.target.selectionEnd = pos; }
});
api.onState(() => { if (view === 'dash' && dashTab() === 'seasons' && !ssv.edit) renderSeasonsView(); });
