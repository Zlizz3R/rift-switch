// Live, champ select: what the stored games say about the own champion on this lane (builds.rs:
// every stored game of the last 90 days – your own, and every player's Live and the player pages
// read). Champion values, not the matchup. Two rune pages with different keystones (the most played
// page of each) go into League with a click – never by themselves. Boots and items come from the
// inventory at the end of the game: League's client hands out no purchase order (its timelines hold
// kills, buildings and gold, no item events), so there is no starter or first item here.
const bld = { key: '', data: null, asked: 0, assets: null, busy: false };

// asked again after two minutes at most (the table is built in the background)
function bldLoad(champ, role) {
  const key = champ + '|' + role;
  if (bld.key === key && Date.now() - bld.asked < 120000) return;
  if (bld.key !== key) bld.data = null;
  bld.key = key; bld.asked = Date.now();
  const as = bld.assets || (typeof assets !== 'undefined' && assets && Object.keys(assets.perks || {}).length ? assets : null);
  Promise.all([api.builds(champ, role), as ? as : api.matchesAssets()]).then(([d, a]) => {
    if (a && Object.keys(a.perks || {}).length) bld.assets = a;
    if (bld.key !== key) return;
    bld.data = d || { n: 0 };
    if (view === 'live') renderLive();
  }).catch(() => {});
}

// "16.20–16.23": the patches the games come from
function bldPatches(p) {
  const list = Object.keys(p || {}).sort((a, b) => { const [x1, y1] = a.split('.').map(Number), [x2, y2] = b.split('.').map(Number); return x1 - x2 || y1 - y2; });
  if (!list.length) return '–';
  return list.length === 1 ? list[0] : `${list[0]}–${list[list.length - 1]}`;
}

// the two pages to offer: the most played one, and the most played one with another keystone
function bldTwo(list, ks) {
  const out = [];
  for (const x of list || []) if (!out.some(o => ks(o) === ks(x))) { out.push(x); if (out.length === 2) break; }
  return out;
}

const bldPct = (n, w) => Math.round((100 * w) / Math.max(1, n));
function bldIcon(map, id, cls) {
  const x = map && map[id];
  return x ? `<img class="${cls}" src="${esc(x[0])}" title="${esc(x[1] || '')}" alt="">` : '';
}

// Summoner's Rift by the lane, ARAM a column of its own; Arena and other modes: none (Riot's policy
// allows no win rates of Arena items). {role, label} or null
function bldWhere() {
  const mode = ((liveData || {}).champSelect || {}).mode;
  if (mode && mode !== 'CLASSIC' && mode !== 'ARAM') return null;
  return mode === 'ARAM' ? { role: 'aram', label: 'ARAM' } : { role: laneRole(), label: t('lane.' + lane()) };
}

function buildsHtml() {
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
  const min = d.min || 5;
  const small = n => (n < min ? ' small' : '');
  const stat = (n, w) => `<span class="bd-wr">${t('bd.pageN', { pct: bldPct(n, w), n })}</span>`;
  // the rune pages: full pages (new games), else the keystones alone
  const pages = bldTwo(d.pages, p => p[1][0]);
  let runes;
  if (pages.length) {
    runes = pages.map((p, i) => {
      const [ps, rp, sub, n, w] = p;
      return `<div class="bd-page${small(n)}">
        <span class="bd-ks">${bldIcon(as.perks, rp[0], 'bd-key')}${bldIcon(as.styles, sub, 'bd-sub')}</span>
        <span class="bd-perks">${rp.slice(1).map(id => bldIcon(as.perks, id, 'bd-p')).join('')}</span>
        ${stat(n, w)}
        <button class="btn small gold" data-bdimport="${i}" title="${esc(t('bd.importT'))}">${t('bd.import')}</button></div>`;
    }).join('');
  } else {
    const ks = bldTwo(d.ks, k => k[0]);
    runes = ks.length ? ks.map(([k, s, n, w]) => `<div class="bd-page${small(n)}"><span class="bd-ks">${bldIcon(as.perks, k, 'bd-key')}${bldIcon(as.styles, s, 'bd-sub')}</span><span class="bd-perks"><b>${esc((as.perks && as.perks[k] && as.perks[k][1]) || '')}</b></span>${stat(n, w)}</div>`).join('') + `<p class="fine">${t('bd.ksOnly')}</p>` : '';
  }
  // boots and items: best win rate first (pulled towards 50 % while there are few games)
  const rate = ([, n, w]) => (w + 2.5) / (n + 5);
  const row = list => [...(list || [])].sort((a, b) => rate(b) - rate(a)).slice(0, 8).map(([id, n, w]) =>
    `<span class="bd-item${small(n)}" title="${esc(((as.items && as.items[id] && as.items[id][1]) || id) + ' – ' + t('bd.pageN', { pct: bldPct(n, w), n }))}">${bldIcon(as.items, id, 'bd-ic') || `<i class="bd-ic"></i>`}<small>${bldPct(n, w)}%</small></span>`).join('');
  const items = d.items && ((d.boots || []).length || (d.items || []).length);
  return `<div class="live-card builds">${head}
    <p class="fine">${t('bd.sub', { n: d.n, lane: lanes, patches: bldPatches(d.patches), days: d.days || 90 })}</p>
    ${runes ? `<div class="h-sub" title="${esc(t('bd.runesT'))}">${t('bd.runes')}</div><div class="bd-pages">${runes}</div>` : ''}
    ${items ? `<div class="h-sub" title="${esc(t('bd.itemsNote', { min }))}">${t('bd.boots')}</div><div class="bd-items">${row(d.boots)}</div>
      <div class="h-sub" title="${esc(t('bd.itemsNote', { min }))}">${t('bd.items')}</div><div class="bd-items">${row(d.items)}</div>
      <p class="fine">${t('bd.itemsNote', { min })}</p>
      <div class="bd-set"><button class="btn small" data-bdset title="${esc(t('bd.makeSetT', { name }))}">${t('bd.makeSet')}</button>
        <label title="${esc(t('bd.autoT'))}"><input type="checkbox" data-bdauto ${d.statsAuto ? 'checked' : ''}> ${t('bd.auto')}</label></div>` : `<p class="fine">${t('bd.noItems')}</p>`}
  </div>`;
}

$('liveBody').addEventListener('click', async e => {
  const imp = e.target.closest('[data-bdimport]');
  if (imp && bld.data && !bld.busy) {
    const p = bldTwo(bld.data.pages, x => x[1][0])[+imp.dataset.bdimport];
    if (!p) return;
    const champ = csMine();
    const where = bldWhere() || { label: '' };
    const page = `RS: ${(champById(champ) || {}).name || champ} ${where.label}`.trim();
    bld.busy = true;
    try {
      const r = await api.runesImport(page, p[0], p[1], p[2]);
      if (r && r.ok) toast(r.replaced ? t('bd.replaced', { name: r.replaced }) : t('bd.imported'));
      else toast(t(r && r.why ? 'bd.why.' + r.why : 'bd.failed'), true);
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
