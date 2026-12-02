// Overview → Mastery: every champion's mastery points over all accounts together, the split per
// account, milestones and an estimate of the play time behind them (always a range). The sums and
// the estimate live in mastmath.js, the numbers behind the estimate in playtime-rules.js.
// Also the Overview's sub-tabs. Uses the globals of renderer.js / views.js / dashboard.js.

const mast = { data: null, games: null, q: '', sort: 'total', dir: -1, all: false, stamp: '' };

// ---------- Overview sub-tabs ----------
// The app starts on Performance (the Overview's start page); the tab chosen then stays while the app
// runs. The same tabs, in the same order, on the player page (player-view.js PL_TABS).
// Performance ("stats") holds the champions, the roles, the play style and the map as its sections:
// a way into one of them ("champs" / "style" / "map") opens Performance there.
const DASH_TABS = ['stats', 'tags', 'mast', 'matches', 'lp', 'seasons'];
const PERF_SECS = ['champs', 'style', 'map'];
let dashTabNow = 'stats';
const dashTab = () => dashTabNow;
function showDashTab(tab) {
  const sec = PERF_SECS.includes(tab) ? tab : '';
  if (sec) tab = 'stats';
  tab = DASH_TABS.includes(tab) ? tab : 'stats';
  dashTabNow = tab;
  // the head counts the games and shows the champion played most, whatever tab is open
  if (!perf.games && tab !== 'stats') loadPerf();
  document.querySelectorAll('#dashTabs [data-dt]').forEach(b => b.classList.toggle('on', b.dataset.dt === tab));
  $('dashLp').hidden = tab !== 'lp';
  $('viewMatches').hidden = tab !== 'matches';
  if (tab === 'lp') { renderDash(); }
  if (tab === 'matches') { renderMatches(); loadMatches(); }
  $('dashPerf').hidden = tab !== 'stats';
  $('dashMast').hidden = tab !== 'mast';
  $('dashTags').hidden = tab !== 'tags';
  if (typeof renderOvAccs === 'function') renderOvAccs();
  $('dashSeasons').hidden = tab !== 'seasons';
  if (tab === 'mast') { renderMast(); loadMast(); }
  if (tab === 'stats') { renderPerf(); loadPerf(); perfScrollTo(sec); }
  if (tab === 'tags') { renderTagsView(); loadTagsView(); }
  if (tab === 'seasons') { renderSeasonsView(); loadSeasonsView(); }
  refreshLoadBtns();
}
$('dashTabs').addEventListener('click', e => {
  const b = e.target.closest('[data-dt]');
  if (!b) return;
  showDashTab(b.dataset.dt);
});

// ---------- data ----------
// a new reading of any account (the state carries only its time): fetch again while the tab is open
const mastStamp = () => S.accounts.map(a => a.mastAt || 0).join(',');
async function loadMast() {
  mast.stamp = mastStamp();
  const [d, g, ch] = await Promise.all([api.masteries(), api.ownGames(), champs.length ? null : api.champions()]);
  mast.data = Array.isArray(d) ? d : [];
  mast.games = g && typeof g === 'object' ? g : {};
  if (Array.isArray(ch) && ch.length) champs = ch;
  if (view === 'dash' && dashTab() === 'mast') renderMast();
}
api.onState(() => {
  if (view !== 'dash' || dashTab() !== 'mast') return;
  if (mastStamp() !== mast.stamp) loadMast(); else renderMast();
});
api.onMatchesChanged(() => { if (view === 'dash' && dashTab() === 'mast') loadMast(); });

// ---------- formatting ----------
const mastName = id => (champById(id) || {}).name || '#' + id;
const mastCompact = n => new Intl.NumberFormat(locale(), { notation: 'compact', maximumFractionDigits: 1 }).format(n);
const MS_LABEL = { 100000: '100k', 500000: '500k', 1000000: '1M', 2000000: '2M', 5000000: '5M', 10000000: '10M' };
const mastHours = e => t('mast.hours', { h: num(MastMath.roundNice(e.hours)) });

// The share of the games played before Riot's mastery rework (May 2024): each account's own, from its
// age – or the slider's for all of them once it was moved (kept in this window; Auto goes back).
function mastSet() {
  try { const v = localStorage.getItem('rs.mastShare'); if (v != null && v !== '') return Math.max(0, Math.min(100, Number(v))) / 100; } catch { /* auto */ }
  return null;
}
function mastAuto(puuid) {
  const m = (mast.data || []).find(x => x.puuid === puuid);
  return m ? MastMath.shareBefore(m.since, m.at) : null;
}
const mastBefore = puuid => mastSet() ?? mastAuto(puuid) ?? 0.5;
// the estimate of one account on one champion: its own game length and ARAM share where known
const mastLen = puuid => MastMath.avgMinutes((mast.games || {})[puuid] || []);
function mastEstimate(puuid, id, pts) {
  const before = mastBefore(puuid);
  const e = MastMath.estimate(pts, { min: MastMath.gameMinutes(mastLen(puuid)), aram: MastMath.aramShare((mast.games || {})[puuid], id), before });
  return { ...e, pts, old: e.games * before };
}
// a sum of estimates (accounts or champions)
function mastSum(list) {
  const s = { games: 0, hours: 0, aram: 0, pts: 0, old: 0 };
  for (const e of list) { s.games += e.games; s.hours += e.hours; s.pts += e.pts || 0; s.old += e.old || 0; if (e.aram) s.aram++; }
  return s;
}
// how the number comes about – the tooltip of every play time
function mastTimeTip(e, puuids) {
  const R = PLAYTIME_RULES;
  const lines = [t('mast.tipGames', { n: num(MastMath.roundNice(e.games)), ppg: num(Math.round(e.games ? e.pts / e.games : MastMath.pointsPerGame())) }),
    t('mast.tipRate2', { pct: Math.round(100 * (e.games ? e.old / e.games : 0.5)) })];
  const len = MastMath.avgMinutes([].concat(...(puuids || []).map(p => (mast.games || {})[p] || [])));
  const m = MastMath.gameMinutes(len);
  lines.push(m.sr !== R.minutes.sr ? t('mast.tipOwnLen', { min: Math.round(m.sr), n: len.srN }) : t('mast.tipMin', { min: R.minutes.sr, aram: R.minutes.aram }));
  lines.push(t('mast.tipExtra', { min: R.extraMinutes }));
  if (e.aram) lines.push(t('mast.tipAram'));
  lines.push(t('mast.tipSrc', { src: 'Jack J Gaming (2023), bo3.gg, gameriv.com' }));
  return lines.join('\n');
}

// ---------- rendering ----------
function renderMast() {
  const el = $('mastBody');
  if (!el || $('dashMast').hidden) return;
  const accs = ovChosen();
  if (!mast.data) { el.innerHTML = `<div class="chart-empty">${t('mh.loading')}</div>`; return; }
  const by = new Map(mast.data.map(m => [m.puuid, m]));
  const read = accs.filter(a => by.has(a.puuid));
  const rows = MastMath.masteryTable(read.map(a => by.get(a.puuid)));
  $('mastSub').textContent = rows.length ? t('mast.sub', { champs: rows.length, read: read.length, all: accs.length }) : '';
  mastBeforeBox(null, []);
  if (!rows.length) { el.innerHTML = `<div class="chart-empty">${t('mast.none')}</div>`; return; }
  // play time per row: the sum of each account's estimate
  const accSum = {};
  for (const r of rows) {
    r.est = mastSum(Object.entries(r.accs).map(([p, v]) => {
      const e = mastEstimate(p, r.id, v.pts);
      accSum[p] = mastSum([accSum[p] || mastSum([]), e]);
      return e;
    }));
    r.name = mastName(r.id);
  }
  const total = mastSum(rows.map(r => r.est));
  mastBeforeBox(total, read);
  const about = n => num(MastMath.roundNice(n));
  // the points of the years before mastery existed, in the total only: nobody knows which champions they went to
  const early = read.map(a => {
    const m = by.get(a.puuid), y = MastMath.earlyYears((accSum[a.puuid] || {}).pts, m.since, m.at);
    return y && { a, ...y };
  }).filter(Boolean);
  const earlyP = early.reduce((s, x) => s + x.pts, 0);
  // the whole play time: mastery and level of every account checked against each other
  const life = read.filter(a => (accSum[a.puuid] || {}).games > 0).map(a => {
    const m = by.get(a.puuid), s = accSum[a.puuid], perGame = s.hours / s.games;
    const l = MastMath.lifetime({ games: s.games, level: a.level, since: m.since, at: m.at,
      mins: perGame * 60 - PLAYTIME_RULES.extraMinutes, perDay: MastMath.gamesPerDay((mast.games || {})[a.puuid]) });
    return { a, ...l, hours: l.games * perGame };
  });
  const lifeH = life.reduce((s, x) => s + x.hours, 0), lifeG = life.reduce((s, x) => s + x.games, 0);
  const lifeM = Math.max(0, ...life.map(x => x.months || 0)); // since the oldest account
  const nameOf = p => dispName(accs.find(a => a.puuid === p) || {});
  const split = r => Object.entries(r.accs).sort((x, y) => y[1].pts - x[1].pts)
    .map(([p, v]) => `${nameOf(p)}: ${num(v.pts)}`).join('\n');

  // the biggest ones up top, with the split per account in the tooltip
  const top = rows.slice(0, 5).map(r => {
    const ms = MastMath.milestone(r.total);
    return `<div class="mast-card" title="${esc(split(r))}">
      <img src="${CHAMP_ICON(r.id)}" alt="" loading="lazy">
      <div><b>${esc(r.name)}</b>
        <div class="mc-pts">${num(r.total)}${ms ? ` <i class="ms" title="${esc(t('mast.msTip', { m: MS_LABEL[ms], list: split(r) }))}">${MS_LABEL[ms]}</i>` : ''}</div>
        <small>${r.n === 1 ? t('mast.account1') : t('mast.accounts', { n: r.n })}</small>
        <small title="${esc(mastTimeTip(r.est, Object.keys(r.accs)))}">${esc(mastHours(r.est))}</small></div></div>`;
  }).join('');

  // the table: champion × account, sortable, searchable
  const q = collNorm(mast.q);
  let list = q ? rows.filter(r => collNorm(r.name).includes(q)) : rows;
  const val = r => (mast.sort === 'name' ? r.name : mast.sort === 'total' ? r.total : (r.accs[mast.sort] || {}).pts || 0);
  list = [...list].sort((x, y) => {
    const a = val(x), b = val(y);
    return (typeof a === 'string' ? a.localeCompare(b) : a - b) * mast.dir;
  });
  const more = !mast.all && list.length > 50 ? list.length : 0;
  if (more) list = list.slice(0, 50);
  const arrow = k => (mast.sort === k ? (mast.dir < 0 ? ' ↓' : ' ↑') : '');
  const head = `<tr><th data-ms="name">${t('mast.champ')}${arrow('name')}</th><th data-ms="total" class="num">${t('mast.total')}${arrow('total')}</th>
    <th class="num" title="${esc(mastTimeTip(total, read.map(a => a.puuid)))}">${t('mast.time')}</th>
    ${accs.map(a => {
      const m = by.get(a.puuid);
      return m ? `<th data-ms="${esc(a.puuid)}" class="num">${esc(dispName(a))}${arrow(a.puuid)}<small>${t('mast.asOf', { date: fmtDate(m.at) })}</small></th>`
        : `<th class="num unread" title="${esc(t('mast.notReadTip'))}">${esc(dispName(a))}<small>${t('mast.notRead')}</small></th>`;
    }).join('')}</tr>`;
  const body = list.map(r => {
    const ms = MastMath.milestone(r.total);
    return `<tr><td><span class="mast-ch"><img src="${CHAMP_ICON(r.id)}" alt="" loading="lazy">${esc(r.name)}</span></td>
      <td class="num"><b>${num(r.total)}</b>${ms ? ` <i class="ms" title="${esc(t('mast.msTip', { m: MS_LABEL[ms], list: split(r) }))}">${MS_LABEL[ms]}</i>` : ''}</td>
      <td class="num muted" title="${esc(mastTimeTip(r.est, Object.keys(r.accs)))}">${esc(mastHours(r.est))}</td>
      ${accs.map(a => {
        const v = r.accs[a.puuid];
        if (!by.has(a.puuid)) return '<td class="num unread">–</td>';
        if (!v) return '<td class="num muted">–</td>';
        const ms1 = MastMath.milestone(v.pts);
        const e = mastEstimate(a.puuid, r.id, v.pts);
        return `<td class="num${r.n > 1 && r.best === a.puuid ? ' best' : ''}" title="${esc((r.n > 1 && r.best === a.puuid ? t('mast.best') + '\n' : '') + mastHours(e) + '\n' + mastTimeTip(e, [a.puuid]))}">${num(v.pts)}${ms1 ? ` <i class="ms sm">${MS_LABEL[ms1]}</i>` : ''}<small>${t('mast.lvl', { n: v.lvl })}</small></td>`;
      }).join('')}</tr>`;
  }).join('');
  const pts = rows.reduce((x, r) => x + r.total, 0);
  const earlyTip = [t('mast.earlyT'), ...early.map(x => t('mast.earlyAcc', { name: dispName(x.a), n: about(x.perYear), y: num(Math.round(x.years * 10) / 10), pts: about(x.pts) }))].join('\n');
  // per account: what its mastery points say, what its level says, and the sum
  const lifeTip = [t('mast.lifeT'), ...life.map(x => {
    const dated = x.months != null, games = n => t(dated ? 'mast.lifePerMonth' : 'mast.lifeGames', { n: about(n) });
    return ['', dated ? t('mast.lifeSince', { name: dispName(x.a), year: by.get(x.a.puuid).since.slice(0, 4) }) : dispName(x.a),
      '• ' + t('mast.lifeMast', { pts: mastCompact(accSum[x.a.puuid].pts), v: games(x.mast) }),
      ...(x.lvl == null ? [] : ['• ' + t('mast.lifeLvl', { lvl: x.a.level, v: games(x.lvl) }) + (x.used ? '' : ' ' + t('mast.lifeOff'))]),
      '→ ' + (dated ? t('mast.lifeSum', { v: games(x.perMonth), m: num(Math.round(x.months)), g: about(x.games), h: mastHours(x) })
        : `${games(x.games)} (${mastHours(x)})`)].join('\n');
  })].join('\n');
  // the points that are there, then the estimates of the whole: with the years before 2015 and with the level
  const est = (label, value, small, tp) => `<div class="est" title="${esc(tp)}"><span>${t(label)}</span><b>${esc(value)}</b>${small ? `<small>${esc(small)}</small>` : ''}</div>`;
  el.innerHTML = `<div class="mast-totals">
      <div><span>${t('mast.totalPts')}</span><b>${num(pts)}</b></div>
      ${earlyP ? est('mast.estPts', '≈ ' + about(pts + earlyP), t('mast.earlyPts', { n: about(earlyP) }), earlyTip) : ''}
      ${life.length ? est('mast.estTime', mastHours({ hours: lifeH }), lifeM >= 1 ? t('mast.perMonth', { n: about(lifeG / lifeM), h: about(lifeH / lifeM) }) : '', lifeTip) : ''}
    </div>
    <div class="mast-top">${top}</div>
    <div class="mast-wrap"><table class="dash-table mast-table"><thead>${head}</thead><tbody>${body || `<tr><td colspan="${3 + accs.length}" class="muted">${t('mast.noHits')}</td></tr>`}</tbody></table></div>
    ${more ? `<button class="btn mast-more" data-mast-all>${t('mast.showAll', { n: more })}</button>` : ''}`;
}

// another player's mastery (the player page): their points per champion and the play time behind
// them, estimated from their own games' length and ARAM share. list: [{ id, total }], games: theirs
function mastPlayerHtml(list, puuid, games) {
  if (!list || !list.length) return `<div class="chart-empty">${t('ov.noMastery')}</div>`;
  const short = games.map(g => { const p = g.players.find(x => x.puuid === puuid) || {}; return [g.t, g.dur, g.q, p.champ, p.win, g.remake]; });
  const min = MastMath.gameMinutes(MastMath.avgMinutes(short));
  const rows = list.map(r => ({ ...r, name: mastName(r.id), est: MastMath.estimate(r.total, { min, aram: MastMath.aramShare(short, r.id) }) }));
  const total = mastSum(rows.map(r => r.est)), pts = rows.reduce((x, r) => x + r.total, 0);
  const ms = n => { const m = MastMath.milestone(n); return m ? ` <i class="ms">${MS_LABEL[m]}</i>` : ''; };
  const top = rows.slice(0, 5).map(r => `<div class="mast-card"><img src="${CHAMP_ICON(r.id)}" alt="" loading="lazy">
      <div><b>${esc(r.name)}</b><div class="mc-pts">${num(r.total)}${ms(r.total)}</div><small>${esc(mastHours(r.est))}</small></div></div>`).join('');
  const shown = mast.all ? rows : rows.slice(0, 50);
  const body = shown.map(r => `<tr><td><span class="mast-ch"><img src="${CHAMP_ICON(r.id)}" alt="" loading="lazy">${esc(r.name)}</span></td>
      <td class="num"><b>${num(r.total)}</b>${ms(r.total)}</td><td class="num muted">${esc(mastHours(r.est))}</td></tr>`).join('');
  return `<div class="mast-totals"><div><span>${t('pl.mastPts')}</span><b>${num(pts)}</b></div><div><span>${t('mast.time')}</span><b>${esc(mastHours(total))}</b></div></div>
    <div class="mast-top">${top}</div>
    <div class="mast-wrap"><table class="dash-table mast-table"><thead><tr><th>${t('mast.champ')}</th><th class="num">${t('mast.total')}</th><th class="num">${t('mast.time')}</th></tr></thead><tbody>${body}</tbody></table></div>
    ${rows.length > shown.length ? `<button class="btn mast-more" data-mast-all>${t('mast.showAll', { n: rows.length - shown.length })}</button>` : ''}`;
}

// the slider: how many of the games were played before the rework – the play time follows at once.
// On Auto it shows the share of the accounts together; Auto's tooltip names each one's age and share.
function mastBeforeBox(total, accs) {
  const set = mastSet();
  const pct = Math.round(100 * (set ?? (total && total.games ? total.old / total.games : 0.5)));
  if (set == null || document.activeElement !== $('mastBefore')) $('mastBefore').value = String(pct);
  $('mastBeforeV').textContent = `${pct} %`;
  $('mastAuto').classList.toggle('on', set == null);
  $('mastAuto').title = [t('mast.autoT'), ...accs.map(a => {
    const m = mast.data.find(x => x.puuid === a.puuid) || {}, s = mastAuto(a.puuid);
    return s == null ? t('mast.autoNone', { name: dispName(a) })
      : t('mast.autoAcc', { name: dispName(a), year: m.since.slice(0, 4), pct: Math.round(s * 100) });
  })].join('\n');
}
$('mastBefore').addEventListener('input', () => {
  try { localStorage.setItem('rs.mastShare', $('mastBefore').value); } catch { /* only for now */ }
  renderMast();
});
$('mastAuto').addEventListener('click', () => {
  try { localStorage.removeItem('rs.mastShare'); } catch { /* nothing kept */ }
  renderMast();
});
$('mastSearch').addEventListener('input', () => { mast.q = $('mastSearch').value; renderMast(); });
$('dashMast').addEventListener('click', e => {
  const s = e.target.closest('[data-ms]');
  if (s) {
    const k = s.dataset.ms;
    mast.dir = mast.sort === k ? -mast.dir : k === 'name' ? 1 : -1;
    mast.sort = k;
    return renderMast();
  }
  if (e.target.closest('[data-mast-all]')) { mast.all = true; renderMast(); }
});
