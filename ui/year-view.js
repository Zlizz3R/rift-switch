// Overview → Year: one calendar year of the chosen own accounts as a card to look at (user
// 2026-12-18, after "Year in LoL") – the games, the win rate and the play time over the splash art of
// the champion played most; the champions played most, the roles and the totals – and next to it
// every mode side by side by games, hours, kills or damage. The maths is in yearmath.js; the games
// are Performance's (perf.games), so only the stored ones count – the card says how many. Only on the
// own Overview: another player's stored games are far too few for a year.
// Uses the globals of renderer.js / views.js / matches-view.js / summary.js / perf.js / ovfilter.js.

const yrv = { year: new Date().getFullYear(), metric: 'n' };
const yearOn = () => view === 'dash' && typeof dashTab === 'function' && dashTab() === 'year';

// big totals short, in the window's language ("39.3M", "39,3 Mio.")
const yrBig = n => {
  try { return new Intl.NumberFormat(locale(), { notation: 'compact', maximumFractionDigits: 1 }).format(n); } catch { return num(Math.round(n)); }
};
const yrHours = secs => t('yr.hoursN', { n: num(Math.round(secs / 3600)) });
const yrWr = w => (w == null ? '–' : t('ov.wrShort', { wr: Math.round(w * 100) }));
const yrWrCls = (w, n) => (n >= 5 && w != null ? (w >= 0.55 ? 'good' : w <= 0.45 ? 'bad' : '') : '');

function renderYearView() {
  const el = $('yearBody');
  if (!el) return;
  if (!perf.games) { el.innerHTML = ''; return; }
  const years = [...new Set([new Date().getFullYear(), ...PerfMath.years(perf.games)])].sort((a, b) => b - a);
  if (!years.includes(yrv.year)) yrv.year = years[0];
  const rows = YearMath.parts(perf.games, ovChosen().map(a => a.puuid), yrv.year);
  const head = `<div class="yr-head"><div class="seg" id="yrYears">${years.map(y => `<button data-yr="${y}"${y === yrv.year ? ' class="on"' : ''}>${y}</button>`).join('')}</div>
    ${rows.length ? `<small class="muted" title="${esc(t('yr.basisT'))}">${esc(t('yr.basis', { n: num(new Set(rows.map(x => String(x.g.id))).size) }))} ⓘ</small>` : ''}</div>`;
  if (!rows.length) { el.innerHTML = `${head}<div class="chart-empty">${esc(t('yr.none', { year: yrv.year }))}</div>`; return; }
  const y = YearMath.year(rows, x => queueLabel(x.g));
  el.innerHTML = `${head}<div class="yr-grid">${yrCardHtml(y)}${yrModesHtml(y.modes)}</div>`;
  // the bars' lengths (a style written into the HTML is dropped by the content security policy)
  el.querySelectorAll('[data-w]').forEach(b => (b.style.width = b.dataset.w + '%'));
  sumArt(el.querySelector('.yr-art'), y.champs[0] && y.champs[0].key);
}

// the card: who and which year, three big figures, the champions, the roles, the totals
function yrCardHtml(y) {
  const a = y.all;
  const chosen = ovChosen(), all = chosen.length === ovAccs().length && chosen.length > 1;
  const who = all ? t('mh.allAccounts') : chosen.map(x => dispName(x)).join(' · ');
  const big = (label, value, sub = '', cls = '') => `<div class="yr-big"><span>${esc(label)}</span><b class="${cls}">${value}</b><small>${sub}</small></div>`;
  const champ = c => `<div class="yr-champ"><img src="${CHAMP_ICON(c.key)}" alt=""><div>
      <b>${esc(perfChamp(c.key))}</b>
      <span>${esc(perfGames(c.n))} · <i class="${yrWrCls(c.winrate, c.n)}">${esc(yrWr(c.winrate))}</i></span>
      <small>${esc(t('yr.killsN', { n: num(c.k) }))} · ${perfDec(c.kda, 2)} KDA · ${esc(yrHours(c.secs))}</small></div></div>`;
  const role = r => `<div class="yr-role${r.n ? '' : ' none'}"><img src="${posIcon(r.key)}" alt="" title="${esc(t('pos.' + r.key))}"><div>
      <b>${esc(perfGames(r.n))}</b><small class="${yrWrCls(r.winrate, r.n)}">${r.n ? esc(yrWr(r.winrate)) : ''}</small></div></div>`;
  const tot = (k, v) => `<div class="yr-tot"><b>${v}</b><small>${esc(t('yr.' + k))}</small></div>`;
  return `<section class="yr-card"><div class="yr-art"></div><div class="yr-in">
    <header><small>${esc(t('yr.title', { year: yrv.year }))}</small><h2>${esc(who)}</h2></header>
    <div class="yr-bigs">
      ${big(t('perf.games'), num(y.games), `<i class="w">${esc(t('perf.wins', { n: num(a.wins) }))}</i> · <i class="l">${esc(t('perf.losses', { n: num(a.n - a.wins) }))}</i>`)}
      ${big(t('dash.wr'), perfPct(a.winrate), '', a.winrate >= 0.53 ? 'good' : a.winrate <= 0.47 ? 'bad' : '')}
      ${big(t('yr.time'), esc(yrHours(a.secs)), esc(t('yr.days', { n: perfDec(a.secs / 86400) })))}
    </div>
    <h3 class="yr-h">${esc(t('dash.tabChamps'))}<small>${esc(t('yr.champsN', { n: num(y.champN) }))}</small></h3>
    <div class="yr-champs">${y.champs.map(champ).join('')}</div>
    ${y.roles.some(r => r.n) ? `<h3 class="yr-h">${esc(t('ov.roles'))}</h3><div class="yr-roles">${y.roles.map(role).join('')}</div>` : ''}
    <h3 class="yr-h">${esc(t('yr.totals'))}</h3>
    <div class="yr-tots">${tot('kills', yrBig(a.k))}${tot('assists', yrBig(a.a))}${tot('dmg', yrBig(a.dmg))}${tot('gold', yrBig(a.gold))}${tot('cs', yrBig(a.cs))}${tot('pentas', num(a.pentas))}</div>
  </div></section>`;
}

// every mode as a bar, by the chosen figure, largest first
function yrModesHtml(modes) {
  const m = YearMath.METRICS.includes(yrv.metric) ? yrv.metric : 'n';
  const list = YearMath.byMetric(modes, m);
  const top = list.length ? list[0].v : 1;
  const fmt = v => (m === 'hours' ? t('yr.hoursN', { n: num(Math.round(v)) }) : m === 'dmg' ? yrBig(v) : num(Math.round(v)));
  const bar = x => `<div class="yr-mode" title="${esc(`${x.key} · ${perfGames(x.n)} · ${yrWr(x.winrate)}`)}"><span>${esc(x.key)}</span>
    <i class="yr-bar"><i data-w="${Math.max(0.5, (100 * x.v) / top).toFixed(1)}"></i></i><b>${esc(fmt(x.v))}</b></div>`;
  return `<section class="perf-card yr-modes"><h3 class="perf-card-h">${esc(t('yr.modes'))}</h3>
    <div class="seg" id="yrMetric">${YearMath.METRICS.map(k => `<button data-yrm="${k}"${k === m ? ' class="on"' : ''}>${esc(t('yr.m.' + k))}</button>`).join('')}</div>
    <div class="yr-list">${list.map(bar).join('') || `<p class="muted">${esc(t('mh.noMatch'))}</p>`}</div></section>`;
}

$('yearBody').addEventListener('click', e => {
  const y = e.target.closest('[data-yr]');
  if (y) { yrv.year = Number(y.dataset.yr); return renderYearView(); }
  const m = e.target.closest('[data-yrm]');
  if (m) { yrv.metric = m.dataset.yrm; renderYearView(); }
});
api.onMatchesChanged(() => { if (yearOn()) loadPerf(); });
