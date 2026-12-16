// Match history page: recent games of all saved accounts in one list (op.gg style, kept short).
// Uses the globals of renderer.js / views.js (S, t, $, esc, api, CHAMP_ICON, SITES, openSite …).

const QUEUE_NAMES = { 480: 'Swiftplay', 420: 'Solo/Duo', 440: 'Flex', 710: 'Ranked 5v5', 4310: 'Classic 5v5', 700: 'Clash', 720: 'ARAM Clash', 450: 'ARAM', 2400: 'ARAM', 1700: 'Arena', 1710: 'Arena', 1740: 'Arena', 1750: 'Arena', 900: 'URF', 1900: 'URF' };
// a queue the list doesn't know: the game mode's name as players know it (Riot's own names are code
// words – CHERRY is Arena, KIWI ARAM: Mayhem, STRAWBERRY Swarm)
const MODE_NAMES = { CHERRY: 'Arena', KIWI: 'ARAM: Mayhem', KIWI_JADE: 'ARAM: Mayhem', SWIFTPLAY: 'Swiftplay', JADE: 'Classic 5v5', STRAWBERRY: 'Swarm', ARAM: 'ARAM', CLASSIC: "Summoner's Rift", URF: 'URF', ARURF: 'ARURF',
  ONEFORALL: 'One for All', NEXUSBLITZ: 'Nexus Blitz', ULTBOOK: 'Ultimate Spellbook', TUTORIAL: 'Tutorial', PRACTICETOOL: 'Practice Tool' };
const NORMAL_QUEUES = [400, 430, 490];
const MULTI = { 2: 'mh.double', 3: 'mh.triple', 4: 'mh.quadra', 5: 'mh.penta' };
const MH_DEFAULT = { from: '', to: '', range: 'all', result: '', champ: 0, sort: 'new', minKills: '', maxDeaths: '', minKda: '', minMulti: '', with: '' };
// tier -> short chip text and colour
const TIER_SHORT = { IRON: 'I', BRONZE: 'B', SILVER: 'S', GOLD: 'G', PLATINUM: 'P', EMERALD: 'E', DIAMOND: 'D', MASTER: 'M', GRANDMASTER: 'GM', CHALLENGER: 'C' };
const ROMAN = { I: 1, II: 2, III: 3, IV: 4 };
function rankChip(r, kind) {
  if (!r) return `<i class="rk-c ${kind} none">–</i>`;
  const [tier, div] = r;
  const short = TIER_SHORT[tier] ? TIER_SHORT[tier] + (['MASTER', 'GRANDMASTER', 'CHALLENGER'].includes(tier) ? '' : ROMAN[div] || '') : '?';
  return `<i class="rk-c ${kind} t-${String(tier).toLowerCase()}">${short}</i>`;
}
// wide windows: "[crest] Emerald I  33 LP" (the column header says Solo/Duo or Flex)
function rankCell(r) {
  if (!r) return '<i class="rk-cell none">–</i>';
  const [tier, div, lp] = r;
  const apex = ['MASTER', 'GRANDMASTER', 'CHALLENGER'].includes(tier);
  return `<i class="rk-cell t-${String(tier).toLowerCase()}"><img src="${crestUrl(tier)}" alt=""><b>${esc(tierName(tier) + (apex ? '' : ' ' + div))}</b><small>${lp} LP</small></i>`;
}

// ---------- details of one game (click a game) ----------
const k1 = n => (Math.abs(n) >= 1000 ? (n / 1000).toFixed(1).replace(/\.0$/, '') + 'k' : String(n));
const sign = n => (n > 0 ? '+' : n < 0 ? '−' : '±') + k1(Math.abs(n));
// a lead over the game: above the middle line the left side is ahead, below the right side
// (teams: blue / red; two players: gold / light blue). Hovering shows the lead at that minute.
// marks: { top, bottom } – rows of kills and deaths (killMarks) above and below the plot
function diffChart(diff, id, cls, marks = {}) {
  const max = Math.max(1000, ...diff.map(Math.abs));
  const W = 600, H = 120, x = i => (i / Math.max(1, diff.length - 1)) * W, y = v => H / 2 - (v / max) * (H / 2 - 6);
  const pts = diff.map((v, i) => `${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(' ');
  const ms = [10, 15, 20, 25, 30, 35, 40].filter(m => m < diff.length);
  // minute labels as text under the chart (inside the stretched SVG they would be distorted)
  const labels = ms.map(m => `<span style="left:${(100 * m / Math.max(1, diff.length - 1)).toFixed(2)}%">${m}′</span>`).join('');
  return `<div class="det-chart ${cls}">${marks.top || ''}
    <div class="dc-plot" data-diff="${diff.join(',')}"><svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">${ms.map(m => `<line x1="${x(m)}" x2="${x(m)}" y1="0" y2="${H}" class="gl"/>`).join('')}
      <line x1="0" x2="${W}" y1="${H / 2}" y2="${H / 2}" class="zero"/>
      <clipPath id="up${id}"><rect x="0" y="0" width="${W}" height="${H / 2}"/></clipPath>
      <clipPath id="dn${id}"><rect x="0" y="${H / 2}" width="${W}" height="${H / 2}"/></clipPath>
      <polygon points="0,${H / 2} ${pts} ${W},${H / 2}" class="a-up" clip-path="url(#up${id})"/>
      <polygon points="0,${H / 2} ${pts} ${W},${H / 2}" class="a-dn" clip-path="url(#dn${id})"/>
      <polyline points="${pts}" class="ln"/></svg><i class="dc-cur" hidden></i><span class="dc-tip" hidden></span></div>${marks.bottom || ''}
    <div class="det-mins">${labels}</div>
    <div class="det-scale"><span>±${k1(max)}</span><span>${t('det.goldEnd')}: ${sign(diff[diff.length - 1])}</span></div></div>`;
}
// What happened along a chart: kills (crossed swords), deaths (a skull) and the objectives – towers,
// inhibitors, dragons, the Elder, voidgrubs, the Herald, Baron, Atakhan – each at its second, in a
// row above or below the plot. Hovering one says when, who (by champion) and the assists. Marks that
// would lie on each other become one with a number; its hover lists them all. Not in the score's
// small window (too much there).
const KM_ICON = {
  k: '<path class="st" d="M2.5 2.5l8 8M13.5 2.5l-8 8M9 12.5l3.5-3.5M7 12.5L3.5 9M11.5 11.5l2 2M4.5 11.5l-2 2"/>',
  d: '<path d="M8 1.2C4.5 1.2 2 3.7 2 7c0 2 1 3.6 2.4 4.5v1.7c0 .7.5 1.2 1.2 1.2h4.8c.7 0 1.2-.5 1.2-1.2v-1.7C13 10.6 14 9 14 7c0-3.3-2.5-5.8-6-5.8z"/>'
    + '<ellipse class="hole" cx="5.6" cy="7.2" rx="1.7" ry="1.9"/><ellipse class="hole" cx="10.4" cy="7.2" rx="1.7" ry="1.9"/>'
    + '<path class="hole" d="M8 9.2l-1 1.8h2z"/><path class="gap" d="M6.6 12.4v2M8 12.4v2M9.4 12.4v2"/>',
  T: '<path d="M4.2 2.2h1.6v1.4h1.4V2.2h1.6v1.4h1.4V2.2h1.6v3.6l-1 1v6.8H5.2V6.8l-1-1z"/>',
  I: '<path d="M8 1.2l4.6 6.8L8 14.8 3.4 8z"/><path class="hole" d="M8 4.2l2.4 3.8L8 11.8 5.6 8z"/>',
  D: '<path d="M8.4 1.2c.6 2.7 4.1 4.3 4.1 8.1a4.5 4.5 0 0 1-9 0c0-2 1-3.3 2-4.3.1 1.5.8 2.5 1.7 2.9-.3-2.4-.1-4.6 1.2-6.7z"/>',
  E: '<path d="M8.4 1.2c.6 2.7 4.1 4.3 4.1 8.1a4.5 4.5 0 0 1-9 0c0-2 1-3.3 2-4.3.1 1.5.8 2.5 1.7 2.9-.3-2.4-.1-4.6 1.2-6.7z"/><circle class="hole" cx="8" cy="10.2" r="1.6"/>',
  B: '<path d="M1.8 12.8h12.4l-1-8-3.2 3.3L8 2.6 6 8.1 2.8 4.8z"/>',
  H: '<path d="M1.2 8S4 3.4 8 3.4 14.8 8 14.8 8 12 12.6 8 12.6 1.2 8 1.2 8z"/><circle class="hole" cx="8" cy="8" r="2.3"/>',
  G: '<ellipse cx="8" cy="8.6" rx="3.3" ry="4"/><path class="st" d="M4.8 6.6L2 5M4.6 9.2H1.6M5 11.4l-2.6 2M11.2 6.6L14 5M11.4 9.2h3M11 11.4l2.6 2M6.6 4.8L5.6 2.2M9.4 4.8l1-2.6"/>',
  A: '<path d="M2 1.8c.2 3.6 2 6 6 6s5.8-2.4 6-6c-1.2 2-3 3.2-6 3.2S3.2 3.8 2 1.8z"/><path d="M5.2 8.8h5.6l-1.1 5.4H6.3z"/>',
};
const kmSvg = k => `<svg viewBox="0 0 16 16">${KM_ICON[k] || ''}</svg>`;
// a game's events: { s, k (icon), team (who did it), who: [player indexes in on it], killer, victim, help }
function kmEvents(g) {
  const out = [];
  Stats.eachKill(g, (s, by, v, help) => {
    if (v < 0) return false;
    const victim = g.players[v];
    const help2 = g.players.map((_, j) => j).filter(j => Stats.helped(help, j));
    out.push({ s, k: 'kill', team: by >= 0 ? g.players[by].team : victim ? 300 - victim.team : 0, who: by >= 0 ? [by, ...help2] : help2, killer: by, victim: v, help: help2 });
    return false;
  });
  for (const o of g.obj || []) out.push({ s: o[0], k: o[1], team: o[2], who: o[3] || [], killer: o[4] });
  for (const b of g.bld || []) out.push({ s: b[0], k: b[1], team: b[2], who: b[3] || [], killer: b[4] });
  return out.sort((a, b) => a.s - b.s);
}
const kmName = (g, j) => (g.players[j] ? champName(g.players[j].champ) || g.players[j].name || '?' : '?');
// the hover line of one event
function kmTip(g, e) {
  const tm = knTime(e.s);
  if (e.k === 'kill') {
    const line = e.killer >= 0 ? t('km.kill', { t: tm, a: kmName(g, e.killer), b: kmName(g, e.victim) }) : t('km.deathX', { t: tm, a: kmName(g, e.victim) });
    return line + (e.help.length ? '\n   ' + t('km.assists', { names: e.help.map(j => kmName(g, j)).join(', ') }) : '');
  }
  const names = [e.killer, ...e.who.filter(j => j !== e.killer)].filter(j => j >= 0).map(j => kmName(g, j));
  return t('km.obj', { t: tm, obj: t('km.o.' + e.k) }) + (names.length ? ` (${names.join(', ')})` : '');
}
// the same in the small window that opens on a mark: champions with their pictures –
// "[Yorick] Yorick ⚔ Cho'Gath [Cho'Gath]", the assists under it, an objective with everyone in on it
function kmPop(g, e) {
  const pic = j => (g.players[j] ? `<img src="${CHAMP_ICON(g.players[j].champ)}" alt="">` : '');
  const who = j => `${pic(j)}<b>${esc(kmName(g, j))}</b>`;
  const tm = `<span class="kp-t">${knTime(e.s)}</span>`;
  if (e.k === 'kill') {
    const line = e.killer >= 0
      ? `${tm}${who(e.killer)}<i class="kp-ic k">${kmSvg('k')}</i><b>${esc(kmName(g, e.victim))}</b>${pic(e.victim)}`
      : `${tm}${who(e.victim)}<i class="kp-ic d">${kmSvg('d')}</i><span class="kp-n">${esc(t('km.deathX0'))}</span>`;
    return `<div class="kp-l">${line}</div>${e.help.length ? `<div class="kp-a"><span>${esc(t('km.assists0'))}</span>${e.help.map(j => `${pic(j)}<span>${esc(kmName(g, j))}</span>`).join('')}</div>` : ''}`;
  }
  const ins = [e.killer, ...e.who.filter(j => j !== e.killer)].filter(j => j >= 0);
  return `<div class="kp-l">${tm}<i class="kp-ic o ${e.k}">${kmSvg(e.k)}</i><b>${esc(t('km.o.' + e.k))}</b>${ins.map(pic).join('')}</div>`;
}
// one row: events → marks at pos(s) (0–100 %); icon(e): 'k' | 'd' | an objective; cls(e): extra class
function kmRow(g, evs, pos, side, icon, cls = () => '') {
  if (!evs.length) return '';
  const at = evs.map(e => ({ e, x: Math.max(0, Math.min(100, pos(e.s))) })).sort((a, b) => a.x - b.x);
  // marks closer than ~2.6 % (one icon) are one: the most telling icon (a death, a kill, an
  // objective), a number, and every event in its hover
  const groups = [];
  for (const m of at) { const last = groups[groups.length - 1]; if (last && m.x - last[0].x < 2.6) last.push(m); else groups.push([m]); }
  const rank = e => (icon(e) === 'd' ? 0 : icon(e) === 'k' ? 1 : 2);
  return `<div class="km-row ${side}">${groups.map(gr => {
    const top = gr.slice().sort((a, b) => rank(a.e) - rank(b.e))[0].e;
    const tip = gr.map(m => kmTip(g, m.e)).join('\n');
    // near an edge the window opens inwards
    const edge = gr[0].x < 18 ? ' edge-l' : gr[0].x > 82 ? ' edge-r' : '';
    return `<i class="km ${icon(top)} ${cls(top)}${edge}" style="left:${gr[0].x.toFixed(2)}%" aria-label="${esc(tip)}">${kmSvg(icon(top))}${gr.length > 1 ? `<b>${gr.length}</b>` : ''}`
      + `<span class="km-pop">${gr.map(m => kmPop(g, m.e)).join('')}</span></i>`;
  }).join('')}</div>`;
}
// one player's row: kills, deaths and the objectives they were in on
function killMarks(g, p, pos, side) {
  const i = p ? g.players.indexOf(p) : -1;
  if (i < 0 || !Stats.hasKills(g)) return '';
  const evs = kmEvents(g).filter(e => (e.k === 'kill' ? e.killer === i || e.victim === i : e.who.includes(i)));
  return kmRow(g, evs, pos, side, e => (e.k !== 'kill' ? e.k : e.victim === i ? 'd' : 'k'), e => (e.k === 'kill' ? '' : 'obj'));
}
// a team's row (the team's gold lead): its kills and objectives; your own kills in gold, your deaths
// as a skull
function teamMarks(g, team, pos, side, me) {
  if (!Stats.hasKills(g)) return '';
  const i = me ? g.players.indexOf(me) : -1;
  const evs = kmEvents(g).filter(e => e.team === team);
  return kmRow(g, evs, pos, side, e => (e.k !== 'kill' ? e.k : i >= 0 && e.victim === i ? 'd' : 'k'), e => (e.k !== 'kill' ? 'obj' : i >= 0 && e.killer === i ? 'mine' : ''));
}
// blue minus red (left minus right) team gold per minute
function goldLead(g, left) {
  const L = g.players.map((p, i) => (p.team === left ? i : -1)).filter(i => i >= 0);
  const R = g.players.map((_, i) => i).filter(i => !L.includes(i));
  const sumAt = (m, ids) => ids.reduce((s, i) => s + (Stats.val(g.gold, m, i) || 0), 0);
  return Array.from({ length: Stats.mins(g.gold) }, (_, m) => sumAt(m, L) - sumAt(m, R));
}
function goldChart(g, left) {
  const diff = goldLead(g, left);
  // everything each team did: the left team above, the right one below (your own kills in gold)
  const me = MatchFilter.me(g);
  const right = g.players.find(p => p.team !== left);
  const pos = s => (100 * s) / 60 / Math.max(1, diff.length - 1);
  return diffChart(diff, 't' + g.id, 'team', { top: teamMarks(g, left, pos, 'tb', me), bottom: right ? teamMarks(g, right.team, pos, 'tr', me) : '' });
}
// hover: a line and the lead at that minute
document.addEventListener('mousemove', e => {
  const plot = e.target.closest && e.target.closest('.dc-plot');
  document.querySelectorAll('.dc-plot.hov').forEach(p => { if (p !== plot) { p.classList.remove('hov'); p.querySelector('.dc-cur').hidden = p.querySelector('.dc-tip').hidden = true; } });
  if (!plot) return;
  const d = plot.dataset.diff.split(',').map(Number);
  const r = plot.getBoundingClientRect();
  const i = Math.max(0, Math.min(d.length - 1, Math.round(((e.clientX - r.left) / Math.max(1, r.width)) * (d.length - 1))));
  const left = (100 * i) / Math.max(1, d.length - 1);
  const cur = plot.querySelector('.dc-cur'), tip = plot.querySelector('.dc-tip');
  plot.classList.add('hov');
  cur.hidden = tip.hidden = false;
  cur.style.left = left + '%';
  tip.innerHTML = `${i}′ <b class="${d[i] > 0 ? 'up' : d[i] < 0 ? 'down' : ''}">${sign(d[i])}</b>`;
  tip.style.left = Math.min(92, Math.max(8, left)) + '%';
});
// over: the Overview tab's content instead of the usual (the Live page's last game: its placements table)
function detailsHtml(g, as, mine, over) {
  const { a, b, roles } = lineUp(g, mine);
  const id = String(g.id);
  const old = !g.v || g.v < 3;
  // tabs, like the client's own match page: only those this game has the data for
  const tabs = [
    ['over', t('det.tOver'), over || (() => overviewHtml(g, as, mine, a, b, roles))],
    ['stats', t('det.tStats'), () => statsTableHtml(g, mine, a, b) + `<div class="det-h">${t('det.compare')}</div>` + compareHtml(g, a, b, roles, mine)],
    ['tl', t('det.tTl'), Stats.hasKills(g) ? () => timelineHtml(g, mine) : null],
    ['graphs', t('det.tGraphs'), Stats.mins(g.gold) > 2 ? () => graphsHtml(g, mine) : null],
    ['win', t('det.tWin'), winChance(g) ? () => winHtml(g) : null],
  ].filter(x => x[2]);
  const on = tabs.find(x => x[0] === mh.tabs.get(id)) || tabs[0];
  return `<div class="mh-det" data-det="${esc(id)}">
    ${old ? `<p class="fine">${t('det.upgrading')}</p>` : ''}
    <div class="det-tabs" role="tablist">${tabs.map(([k, label]) => `<button type="button" role="tab" data-dtab="${k}" class="${k === on[0] ? 'on' : ''}" aria-selected="${k === on[0]}">${esc(label)}</button>`).join('')}</div>
    <div class="det-pane">${on[2]()}</div>
    ${rpHtml(id)}
  </div>`;
}

// Overview: the ten players, lane against lane, the score over the game
function overviewHtml(g, as, mine, a, b, roles) {
  let h2h = '';
  if (roles) {
    const at = (p, m) => Stats.val(g.gold, m, g.players.indexOf(p));
    const cell = (v, fmt = sign) => `<span class="${v > 0 ? 'up' : v < 0 ? 'down' : ''}">${v == null ? '–' : fmt(v)}</span>`;
    const goldMins = Stats.mins(g.gold);
    h2h = `<div class="det-h">${t('det.h2h')}</div><table class="det-h2h"><thead><tr><th></th>
        ${goldMins > 10 ? `<th>${t('det.goldAt', { m: 10 })}</th>` : ''}${goldMins > 15 ? `<th>${t('det.goldAt', { m: 15 })}</th>` : ''}
        <th>${t('det.goldEnd')}</th><th>CS</th><th>${t('det.dmg')}</th><th>Level</th><th></th></tr></thead><tbody>${roles.map((r, i) => {
      const L = a[i], R = b[i];
      const d = (f) => f(L) - f(R);
      return `<tr><td class="dc"><img src="${CHAMP_ICON(L.champ)}" alt=""><span>${esc(L.name || '?')}</span></td>
        ${goldMins > 10 ? `<td>${cell(at(L, 10) - at(R, 10))}</td>` : ''}${goldMins > 15 ? `<td>${cell(at(L, 15) - at(R, 15))}</td>` : ''}
        <td>${cell(d(p => p.gold))}</td><td>${cell(d(p => p.cs), v => (v > 0 ? '+' : v < 0 ? '−' : '±') + Math.abs(v))}</td>
        <td>${cell(d(p => p.dmg))}</td><td>${cell(d(p => p.lvl), v => (v > 0 ? '+' : v < 0 ? '−' : '±') + Math.abs(v))}</td>
        <td class="dc r"><span>${esc(R.name || '?')}</span><img src="${CHAMP_ICON(R.champ)}" alt=""><img class="role" src="${posIcon(r)}" alt=""></td></tr>`;
    }).join('')}</tbody></table>`;
  }
  const score = scoreHtml(g, a, b, roles, mine);
  return pgTableHtml(g, as, mine) + h2h + (score ? `<div class="det-h">${t('det.score')}</div>${score}` : '');
}

// Stats: every figure of the ten players side by side, in groups; the best of a row stands out,
// your own column is gold
const ST_ROWS = [
  ['det.gFight', [['det.kills', p => p.k], ['det.deaths', p => p.d, true], ['det.assists', p => p.a],
    ['KDA', p => Stats.kda(p.k, p.d, p.a), false, v => v.toFixed(1)], ['det.spree', p => p.x && p.x.spree], ['det.multi', p => p.multi]]],
  ['det.gDmg', [['det.dmg', p => p.dmg], ['det.phys', p => p.x && p.x.phys], ['det.magic', p => p.x && p.x.magic],
    ['det.true', p => p.x && p.x.true], ['det.turretDmg', p => p.x && p.x.turretDmg], ['det.obj', p => p.x && p.x.obj]]],
  ['det.gTaken', [['det.taken', p => p.x && p.x.taken], ['det.mitig', p => p.x && p.x.mitig], ['det.heal', p => p.x && p.x.heal],
    ['det.cc', p => p.x && p.x.cc, false, v => v + ' s']]],
  ['det.gVision', [['det.vision', p => p.vis], ['det.wards', p => p.x && p.x.wards], ['det.wardsKilled', p => p.x && p.x.wardsKilled]]],
  ['det.gIncome', [['mh.gold', p => p.gold], ['det.spent', p => p.x && p.x.spent], ['CS', p => p.cs],
    ['det.csMin', (p, g) => Stats.csMin(g, p), false, v => v.toFixed(1)], ['det.jungleCs', p => p.x && p.x.jungle]]],
  ['det.gObj', [['det.towers', p => p.x && p.x.towers], ['det.inhibs', p => p.x && p.x.inhibs]]],
];
function statsTableHtml(g, mine, a, b) {
  const ps = [...a, ...b].filter(Boolean);
  if (ps.length < 2) return '';
  const fmtN = v => Math.round(v).toLocaleString(locale());
  const head = ps.map((p, i) => `<th class="${i < a.length ? 'tb' : 'tr'}${mine.has(p.puuid) ? ' me' : ''}" title="${esc(p.name || '?')}"><img src="${CHAMP_ICON(p.champ)}" alt=""></th>`).join('');
  const body = ST_ROWS.map(([group, rows]) => {
    const lines = rows.map(([key, f, lowBetter, fmt]) => {
      const vs = ps.map(p => f(p, g));
      if (vs.every(v => v == null)) return '';
      const nums = vs.map(v => v || 0);
      const best = lowBetter ? Math.min(...nums) : Math.max(...nums);
      return `<tr><th>${key.includes('.') ? t(key) : key}</th>${vs.map((v, i) => {
        const cls = [mine.has(ps[i].puuid) ? 'me' : '', (v || 0) === best && best !== 0 ? 'best' : ''].filter(Boolean).join(' ');
        return `<td class="${cls}">${v == null ? '–' : fmt ? fmt(v) : fmtN(v)}</td>`;
      }).join('')}</tr>`;
    }).join('');
    return lines ? `<tr class="st-g"><th colspan="${ps.length + 1}">${t(group)}</th></tr>${lines}` : '';
  }).join('');
  return `<div class="st-wrap"><table class="st-table"><thead><tr><th></th>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
}

// Timeline: what happened to you, one line each – your kills, deaths (with the killer), assists,
// the objectives you were in on. Another player's game: everything.
function timelineHtml(g, mine) {
  const me = g.players.findIndex(p => mine.has(p.puuid));
  const evs = kmEvents(g).filter(e => me < 0 || (e.k === 'kill' ? e.killer === me || e.victim === me || e.help.includes(me) : e.who.includes(me)));
  if (!evs.length) return `<p class="fine">${t('det.tlNone')}</p>`;
  const left = Math.min(...g.players.map(p => p.team));
  // yours: kill, death, assist, objective; another player's game: the side that did it
  const kind = e => (me < 0 ? (e.team === left ? 'tb' : 'tr') : e.k !== 'kill' ? 'obj' : e.victim === me ? 'death' : e.killer === me ? 'kill' : 'assist');
  return `<div class="det-tll">${evs.map(e => `<div class="det-tl ${kind(e)}">${kmPop(g, e)}</div>`).join('')}</div>`;
}

// Graphs: each player's line over the game (gold, CS, level), yours in gold and on top; the champion
// at each line's end; at the right all ten by the figure at the end, best on top, each in its team's
// colour, and the teams' sums. Below, your lead over your lane opponent in the
// chosen figure, then the teams' gold lead. (The client's timeline has no damage per minute.)
const GR_METRICS = {
  gold: { key: 'mh.gold', at: (g, m, i) => Stats.val(g.gold, m, i) },
  // "csm" already counts the jungle monsters (matches.rs) – adding "jcs" counted them twice
  cs: { key: 'CS', at: (g, m, i) => (g.csm ? Stats.val(g.csm, m, i) ?? null : null) },
  xp: { key: 'XP', at: (g, m, i) => (g.xp ? Stats.val(g.xp, m, i) ?? null : null) },
  lvl: { key: 'Level', at: (g, m, i) => { const x = Stats.val(g.xp, m, i); return x == null ? null : levelOf(x); } },
};
// total XP needed for each level (2 … 18)
const XP_AT = [280, 660, 1140, 1720, 2400, 3180, 4060, 5040, 6120, 7300, 8580, 9960, 11440, 13020, 14700, 16480, 18360];
const levelOf = xp => 1 + XP_AT.filter(n => xp >= n).length;
function graphsHtml(g, mine) {
  const id = String(g.id);
  const have = Object.keys(GR_METRICS).filter(k => GR_METRICS[k].at(g, 1, 0) != null);
  const metric = have.includes(mh.graph.get(id)) ? mh.graph.get(id) : have[0];
  const M = GR_METRICS[metric];
  const n = Stats.mins(g.gold);
  const lines = g.players.map((p, i) => Array.from({ length: n }, (_, m) => M.at(g, m, i) ?? null));
  // the last point is the end of the game: the final figures where the game has them
  const end = { gold: p => p.gold, cs: p => p.cs, lvl: p => p.lvl }[metric];
  lines.forEach((l, i) => { if (end && g.players[i][metric === 'lvl' ? 'lvl' : metric] != null) l.push(end(g.players[i])); });
  const max = Math.max(1, ...lines.flat().filter(v => v != null));
  const W = 600, H = 180, len = Math.max(...lines.map(l => l.length));
  const x = j => (j / Math.max(1, len - 1)) * W, y = v => H - 4 - (v / max) * (H - 8);
  const left = Math.min(...g.players.map(p => p.team));
  const me = g.players.findIndex(p => mine.has(p.puuid));
  const order = g.players.map((_, i) => i).sort((p, q) => (p === me) - (q === me));
  const polys = order.map(i => {
    const pts = lines[i].map((v, j) => (v == null ? null : `${x(j).toFixed(1)},${y(v).toFixed(1)}`)).filter(Boolean).join(' ');
    const cls = i === me ? 'me' : g.players[i].team === left ? 'tb' : 'tr';
    return `<polyline points="${pts}" class="gr-ln ${cls}"><title>${esc(g.players[i].name || '?')}</title></polyline>`;
  }).join('');
  const ms = [5, 10, 15, 20, 25, 30, 35, 40].filter(m => m < len - 1);
  // the pictures at the lines' ends: pushed apart where the ends are close (they lay on top of each
  // other), within the plot's 200 px
  const PLOT = 200, PIC = 19;
  const ends = g.players.map((p, i) => { const l = lines[i], v = l[l.length - 1]; return v == null ? null : { i, at: (PLOT * y(v)) / H }; }).filter(Boolean)
    .sort((a, b) => a.at - b.at);
  ends.forEach((e, k) => { e.at = Math.max(e.at, PIC / 2, k ? ends[k - 1].at + PIC : 0); });
  for (let k = ends.length - 1; k >= 0; k--) ends[k].at = Math.min(ends[k].at, PLOT - PIC / 2 - (ends.length - 1 - k) * PIC);
  const pics = ends.map(({ i, at }) => `<img class="gr-pic${i === me ? ' me' : ''}" src="${CHAMP_ICON(g.players[i].champ)}" alt="" title="${esc(g.players[i].name || '?')}" style="top:${at.toFixed(1)}px">`).join('');
  const fmt = v => (metric === 'lvl' ? String(v) : k1(v));
  const endOf = i => lines[i][lines[i].length - 1] || 0;
  const ranked = g.players.map((_, i) => i).sort((a, b) => endOf(b) - endOf(a));
  const rows = ranked.map(i => `<span class="gr-row ${g.players[i].team === left ? 'tb' : 'tr'}${i === me ? ' me' : ''}" title="${esc(g.players[i].name || '?')}"><img src="${CHAMP_ICON(g.players[i].champ)}" alt="">${fmt(endOf(i))}</span>`).join('');
  const sum = tm => g.players.reduce((s, p, i) => s + (p.team === tm ? endOf(i) : 0), 0);
  const right = g.players.find(p => p.team !== left);
  const sums = metric === 'lvl' || !right ? '' : `<div class="gr-sums"><b class="tb">${fmt(sum(left))}</b><b class="tr">${fmt(sum(right.team))}</b></div>`;
  return `<div class="gr-bar"><div class="seg">${have.map(k => `<button type="button" data-graph="${k}" class="${k === metric ? 'on' : ''}">${esc(GR_METRICS[k].key.includes('.') ? t(GR_METRICS[k].key) : GR_METRICS[k].key)}</button>`).join('')}</div></div>
    <div class="gr-wrap"><div class="gr-chart"><div class="gr-plot"><svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">${ms.map(m => `<line x1="${x(m)}" x2="${x(m)}" y1="0" y2="${H}" class="gl"/>`).join('')}${polys}</svg>${pics}</div>
      <div class="det-mins">${ms.map(m => `<span style="left:${(100 * m / Math.max(1, len - 1)).toFixed(2)}%">${m}′</span>`).join('')}</div></div>
      <div class="gr-teams">${rows}${sums}</div></div>
    ${laneLead(g, mine, me, lines, metric)}<div class="det-h">${t('det.goldDiff')}</div>${goldChart(g, left)}`;
}
// you minus your lane opponent, per minute, in the chosen figure (not for the level)
function laneLead(g, mine, me, lines, metric) {
  if (me < 0 || metric === 'lvl') return '';
  const { a, b, roles } = lineUp(g, mine);
  if (!roles) return '';
  const p = g.players[me];
  const k = a.indexOf(p) >= 0 ? a.indexOf(p) : b.indexOf(p);
  const opp = k < 0 ? null : (a.includes(p) ? b : a)[k];
  const o = opp ? g.players.indexOf(opp) : -1;
  if (o < 0) return '';
  const n = Math.min(lines[me].length, lines[o].length);
  const diff = Array.from({ length: n }, (_, m) => (lines[me][m] || 0) - (lines[o][m] || 0));
  return `<div class="det-h">${t('det.laneLead')} · ${esc(opp.name || '?')}</div>${diffChart(diff, 'l' + g.id, 'team')}`;
}

// Win chance: the left team's chance to win at each minute from its gold lead, as Riot's own
// broadcasts show it. Fitted on 7,835 stored Summoner's Rift games (2026-12-08, logistic, the lead
// in thousands over the square root of the game's tenth minutes): right 71 % of the time.
const WIN_K = 0.4984;
function winChance(g) {
  if (g.mode !== 'CLASSIC' || Stats.mins(g.gold) < 3) return null;
  const left = Math.min(...g.players.map(p => p.team));
  if (g.players.every(p => p.team === left)) return null;
  return goldLead(g, left).map((d, m) => 1 / (1 + Math.exp(-WIN_K * (d / 1000) / Math.sqrt(Math.max(1, m) / 10))));
}
function winHtml(g) {
  const ps = winChance(g);
  const left = Math.min(...g.players.map(p => p.team));
  const won = g.players.find(p => p.team === left)?.win;
  const lead = goldLead(g, left);
  const bars = ps.map((p, m) => {
    const up = p >= 0.5, h = Math.abs(p - 0.5) * 200, d = lead[m];
    // the minute, both chances, and the gold lead they come from
    const gold = d ? ` · ${esc(t(d > 0 ? 'det.winBlue' : 'det.winRed'))}: +${k1(Math.abs(d))} ${esc(t('mh.gold'))}` : '';
    return `<i class="${up ? 'up' : 'dn'}" style="--h:${h.toFixed(1)}%" title="${m}′ · ${Math.round(100 * p)} % : ${100 - Math.round(100 * p)} %${gold}"></i>`;
  }).join('');
  const ms = [5, 10, 15, 20, 25, 30, 35, 40].filter(m => m < ps.length);
  return `<div class="wc-chart"><span class="wc-axis"><i>100 %</i><i>50 %</i><i>100 %</i></span><div class="wc-bars">${bars}</div></div>
    <div class="det-mins wc-mins">${ms.map(m => `<span style="left:${(100 * (m + 0.5) / ps.length).toFixed(2)}%">${m}′</span>`).join('')}</div>
    <div class="det-scale"><span class="wc-k tb">${t('det.winBlue')}</span><span>${t(won ? 'det.winWonBlue' : 'det.winWonRed')}</span><span class="wc-k tr">${t('det.winRed')}</span></div>
    <p class="fine">${t('det.winNote')}</p>`;
}

// ---------- the replay of an opened game (through the League client) ----------
// state per game from the background part: download → downloading (progress) → watch; or why not.
// Final answers stay; the others are asked again after 30 s (League opened, a game ended).
// st: id → { state, progress, at, follow (after "download": keep asking until then, the client may
// still say "download" for a moment) }; asking: "id|action" in flight; timer: id → the next check
const rp = { st: new Map(), asking: new Set(), timer: new Map() };
const RP_FINAL = ['incompatible', 'missingOrExpired', 'lost', 'unsupported'];
const RP_ICON = '<svg viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg>';
const rpBusy = s => s && (s.state === 'downloading' || s.state === 'checking' || Date.now() < (s.follow || 0));
function rpHtml(id) {
  const s = rp.st.get(id);
  // new, old, or on its way (a game opened again while downloading: the checks go on)
  if (!s || rpBusy(s) || (!RP_FINAL.includes(s.state) && Date.now() - s.at > 30000)) rpAsk(id);
  return `<div class="rp-bar" data-replay="${esc(id)}">${s ? rpInner(id, s) : ''}</div>`;
}
function rpInner(id, s) {
  const btn = (act, label, cls = '') => `<button class="btn ${cls}" data-rpact="${act}" data-rpid="${esc(id)}">${RP_ICON}${esc(label)}</button>`;
  const p = Math.round(s.progress || 0);
  const note = key => `<span class="fine">${esc(t(key, { p }))}</span>`;
  const body = {
    watch: () => btn('watch', t('rp.watch'), 'gold'),
    download: () => btn('download', t('rp.download')),
    retry: () => btn('download', t('rp.download')),
    error: () => btn('download', t('rp.download')),
    downloading: () => `<span class="rp-prog"><i style="width:${p}%"></i></span>${note('rp.downloading')}`,
    checking: () => note('rp.checking'),
    incompatible: () => note('rp.old'),
    noClient: () => note('rp.noClient'),
    inGame: () => note('rp.inGame'),
    disabled: () => note('rp.disabled'),
  }[s.state];
  return `<span class="rp-l">${t('rp.title')}</span>${body ? body() : note('rp.none')}`;
}
function rpPaint(id) {
  const s = rp.st.get(id);
  document.querySelectorAll(`[data-replay="${CSS.escape(id)}"]`).forEach(el => { el.innerHTML = s ? rpInner(id, s) : ''; });
  document.querySelectorAll(`[data-rprow="${CSS.escape(id)}"]`).forEach(el => { el.innerHTML = rpRowInner(id); });
}

// ---------- the replay in the folded row: a column of its own at the right, the same place in every
// row (empty where there is nothing to do) – download, watch, cut a clip (highlights.js hlClip) ----------
// Only own games of the last 15 days are asked about (League keeps replays of the current patch
// only), two at a time – a long list doesn't flood the client.
const RP_ROW_DAYS = 15;
const RP_DL_ICON = '<svg viewBox="0 0 24 24"><path d="M12 4v10m0 0l-4-4m4 4l4-4M5 19h14"/></svg>';
const RP_CLIP_ICON = '<svg viewBox="0 0 24 24"><circle cx="6" cy="7" r="2.6"/><circle cx="6" cy="17" r="2.6"/><path d="M8.2 8.4L20 16M8.2 15.6L20 8"/></svg>';
const rpq = { list: [], n: 0 };
function rpPump() {
  while (rpq.n < 2 && rpq.list.length) {
    const id = rpq.list.shift();
    rpq.n++;
    rpAsk(id).finally(() => { rpq.n--; rpPump(); });
  }
}
function rpRowAsk(id) {
  const s = rp.st.get(id);
  if (s && (RP_FINAL.includes(s.state) || rpBusy(s) || Date.now() - s.at < 30000)) return;
  if (!rpq.list.includes(id)) { rpq.list.push(id); rpPump(); }
}
function rpRowHtml(g) {
  const id = String(g.id);
  const own = (g.owners || []).some(o => S.accounts.some(a => a.puuid === o));
  if (g.lite || !own || Date.now() - g.t > RP_ROW_DAYS * 864e5) return '<div class="mh-rp"></div>';
  rpRowAsk(id);
  return `<div class="mh-rp" data-rprow="${esc(id)}">${rpRowInner(id)}</div>`;
}
function rpRowInner(id) {
  const s = rp.st.get(id);
  if (!s) return '';
  const b = (act, icon, tip, cls = '') => `<button type="button" class="mh-rpb${cls}" data-rpact="${act}" data-rpid="${esc(id)}" title="${esc(tip)}">${icon}</button>`;
  if (s.state === 'watch') {
    const busy = typeof hlClipNow !== 'undefined' && hlClipNow;
    const clip = typeof hlClip === 'function'
      ? `<button type="button" class="mh-rpb${busy && hlClipNow.id === id ? ' busy' : ''}" data-hlclip="${esc(id)}" title="${esc(hlClipLabel(id) + ' – ' + t('hl.clipT'))}"${busy ? ' disabled' : ''}>${RP_CLIP_ICON}</button>` : '';
    return b('watch', RP_ICON, t('rp.watch'), ' gold') + clip;
  }
  if (['download', 'retry', 'error'].includes(s.state)) return b('download', RP_DL_ICON, t('rp.download'));
  if (rpBusy(s)) return `<span class="mh-rpb prog" style="--p:${Math.round(s.progress || 0)}" title="${esc(t('rp.downloading', { p: Math.round(s.progress || 0) }))}"></span>`;
  return '';
}
// action: 'state' (also while downloading, every 1.5 s) or 'download'
function rpAsk(id, action = 'state') {
  const key = id + '|' + action;
  if (rp.asking.has(key)) return Promise.resolve();
  rp.asking.add(key);
  clearTimeout(rp.timer.get(id));
  return api.replay(id, action).then(r => {
    rp.asking.delete(key);
    if (!r || !r.state) return;
    const before = rp.st.get(id) || {};
    const follow = before.follow || 0;
    // right after "download" the client may still say "download": keep showing the download
    const s = r.state === 'download' && Date.now() < follow ? { ...before, at: Date.now() } : { ...r, at: Date.now(), follow };
    rp.st.set(id, s);
    rpPaint(id);
    // still on its way: ask again while the game is open
    if (rpBusy(s) && document.querySelector(`[data-replay="${CSS.escape(id)}"], [data-rprow="${CSS.escape(id)}"]`)) rp.timer.set(id, setTimeout(() => rpAsk(id), 1500));
  }, () => rp.asking.delete(key));
}
document.addEventListener('click', e => {
  const b = e.target.closest('[data-rpact]');
  if (!b) return;
  const id = b.dataset.rpid;
  if (b.dataset.rpact === 'download') {
    rp.st.set(id, { state: 'downloading', progress: 0, at: Date.now(), follow: Date.now() + 8000 });
    rpPaint(id);
    rpAsk(id, 'download');
  } else {
    b.disabled = true;
    api.replay(id, 'watch').then(r => {
      b.disabled = false;
      if (r && r.state === 'inGame') return toast(t('rp.inGame'), true);
      toast(t(r && r.started ? 'rp.started' : 'rp.failed'), !(r && r.started));
    }, () => { b.disabled = false; toast(t('rp.failed'), true); });
  }
});

// ---------- two players side by side (freely chosen) ----------
const CMP_ROWS = [
  ['det.kills', p => p.k], ['det.deaths', p => p.d, true], ['det.assists', p => p.a],
  ['KDA', p => Stats.kda(p.k, p.d, p.a), false, v => v.toFixed(2)],
  ['det.dmg', p => p.dmg], ['det.phys', p => p.x && p.x.phys], ['det.magic', p => p.x && p.x.magic], ['det.true', p => p.x && p.x.true],
  ['det.taken', p => p.x && p.x.taken], ['det.mitig', p => p.x && p.x.mitig], ['det.heal', p => p.x && p.x.heal],
  ['mh.gold', p => p.gold], ['det.spent', p => p.x && p.x.spent],
  ['CS', p => p.cs], ['det.csMin', (p, g) => Stats.csMin(g, p), false, v => v.toFixed(1)],
  ['det.vision', p => p.vis], ['det.wards', p => p.x && p.x.wards], ['det.wardsKilled', p => p.x && p.x.wardsKilled], ['det.pinks', p => p.x && p.x.pinks],
  ['det.cc', p => p.x && p.x.cc, false, v => v + ' s'], ['det.turretDmg', p => p.x && p.x.turretDmg], ['det.obj', p => p.x && p.x.obj],
  ['det.spree', p => p.x && p.x.spree], ['det.crit', p => p.x && p.x.crit], ['Level', p => p.lvl],
];
// the two players side by side (Compare, and the score over the game): first me against my lane
// opponent (or the first of the other team), then whoever was picked; with the two pickers
function cmpPair(g, a, b, roles, mine) {
  const ps = [...a, ...b];
  if (ps.length < 2) return null;
  let pair = mh.cmp.get(String(g.id));
  if (!pair) {
    const me = ps.find(p => mine.has(p.puuid)) || ps[0];
    const mySide = a.includes(me) ? a : b, other = mySide === a ? b : a;
    const vs = (roles && other[mySide.indexOf(me)]) || other.find(p => p.pos && p.pos === me.pos) || other[0] || ps.find(p => p !== me);
    pair = [ps.indexOf(me), ps.indexOf(vs)];
  }
  const [P, Q] = [ps[pair[0]] || ps[0], ps[pair[1]] || ps[1]];
  const pick = (which, sel) => `<label class="cmp-pick ${which}"><img src="${CHAMP_ICON(sel.champ)}" alt=""><select data-cmp="${which === 'l' ? 0 : 1}">${ps.map((p, i) => `<option value="${i}" ${p === sel ? 'selected' : ''}>${esc((p.name || '?') + (champName(p.champ) ? ' – ' + champName(p.champ) : ''))}</option>`).join('')}</select></label>`;
  return { P, Q, head: `<div class="cmp-head">${pick('l', P)}<span class="cmp-vs">VS</span>${pick('r', Q)}</div>` };
}
// the score over the game (ui/mvp.js, 0–10 per minute): the two players' curves, 5 = an average game;
// hovering shows both at that minute. Worked out once per game.
const mhTimelines = new WeakMap();
function scoreTimeline(g) {
  if (!mhTimelines.has(g)) mhTimelines.set(g, Mvp.timeline(g));
  return mhTimelines.get(g);
}
function scoreHtml(g, a, b, roles, mine) {
  const tl = scoreTimeline(g);
  const pr = tl && cmpPair(g, a, b, roles, mine);
  if (!pr) return '';
  const s1 = tl[g.players.indexOf(pr.P)], s2 = tl[g.players.indexOf(pr.Q)];
  if (!s1 || !s2) return '';
  const W = 600, H = 140, n = s1.length;
  const x = j => (j / Math.max(1, n - 1)) * W, y = v => H - 6 - (v / 10) * (H - 12);
  const line = s => s.map((v, j) => `${x(j).toFixed(1)},${y(v).toFixed(1)}`).join(' ');
  // point j is minute j + 1, the last one the end of the game
  const ms = [5, 10, 15, 20, 25, 30, 35, 40].filter(m => m - 1 < n - 1);
  const labels = ms.map(m => `<span style="left:${(100 * (m - 1) / Math.max(1, n - 1)).toFixed(2)}%">${m}′</span>`).join('');
  const end = (p, v, cls) => `<span class="${cls}">${esc(p.name || '?')} <b>${pgRate(v)}</b></span>`;
  // point j is minute j + 1: a second's place on that scale
  const pos = s => (100 * (s / 60 - 1)) / Math.max(1, n - 1);
  return `${pr.head}<div class="det-chart sc-chart">${killMarks(g, pr.P, pos, 'l')}
    <div class="sc-plot" data-a="${s1.join(',')}" data-b="${s2.join(',')}"><svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">
      ${ms.map(m => `<line x1="${x(m - 1)}" x2="${x(m - 1)}" y1="0" y2="${H}" class="gl"/>`).join('')}
      <line x1="0" x2="${W}" y1="${y(5)}" y2="${y(5)}" class="mid"/>
      <polyline points="${line(s2)}" class="ln2"/><polyline points="${line(s1)}" class="ln1"/></svg>
      <span class="sc-axis"><i>10</i><i>5</i><i>0</i></span><i class="dc-cur" hidden></i><span class="dc-tip" hidden></span></div>${killMarks(g, pr.Q, pos, 'r')}
    <div class="det-mins">${labels}</div>
    <div class="det-scale sc-end"><span>${t('det.scoreEnd')}</span>${end(pr.P, s1[n - 1], 'l')}${end(pr.Q, s2[n - 1], 'r')}</div></div>
    <p class="fine">${t('det.scoreNote')}</p>`;
}
document.addEventListener('mousemove', e => {
  const plot = e.target.closest && e.target.closest('.sc-plot');
  document.querySelectorAll('.sc-plot.hov').forEach(p => { if (p !== plot) { p.classList.remove('hov'); p.querySelector('.dc-cur').hidden = p.querySelector('.dc-tip').hidden = true; } });
  if (!plot) return;
  const a = plot.dataset.a.split(',').map(Number), b = plot.dataset.b.split(',').map(Number);
  const r = plot.getBoundingClientRect();
  const j = Math.max(0, Math.min(a.length - 1, Math.round(((e.clientX - r.left) / Math.max(1, r.width)) * (a.length - 1))));
  const left = (100 * j) / Math.max(1, a.length - 1);
  const cur = plot.querySelector('.dc-cur'), tip = plot.querySelector('.dc-tip');
  plot.classList.add('hov');
  cur.hidden = tip.hidden = false;
  cur.style.left = left + '%';
  tip.innerHTML = `${j === a.length - 1 ? t('det.scoreEndShort') : j + 1 + '′'} <b class="l">${pgRate(a[j])}</b> · <b class="r">${pgRate(b[j])}</b>`;
  tip.style.left = Math.min(90, Math.max(10, left)) + '%';
});
function compareHtml(g, a, b, roles, mine) {
  const pr = cmpPair(g, a, b, roles, mine);
  if (!pr) return '';
  const { P, Q } = pr;
  const fmtN = v => Math.round(v).toLocaleString(locale());
  const rows = CMP_ROWS.map(([key, f, lowBetter, fmt]) => {
    const x = f(P, g), y = f(Q, g);
    if (x == null && y == null) return '';
    const v1 = x || 0, v2 = y || 0, max = Math.max(v1, v2) || 1;
    const better = v1 === v2 ? 0 : (v1 > v2) !== !!lowBetter ? 1 : 2;
    const show = v => (fmt ? fmt(v) : fmtN(v));
    return `<div class="cmp-row"><span class="cmp-bar l"><i style="width:${Math.round(100 * v1 / max)}%"></i></span><b class="v1 ${better === 1 ? 'up' : ''}">${show(v1)}</b>
      <span class="cmp-l">${key.includes('.') ? t(key) : key}</span><b class="v2 ${better === 2 ? 'up' : ''}">${show(v2)}</b><span class="cmp-bar r"><i style="width:${Math.round(100 * v2 / max)}%"></i></span></div>`;
  }).join('');
  // their gold over the game (from the timeline)
  let chart = '';
  const i1 = g.players.indexOf(P), i2 = g.players.indexOf(Q);
  if (Stats.mins(g.gold) > 2) {
    const s1 = Stats.col(g.gold, i1).map(v => v || 0), s2 = Stats.col(g.gold, i2).map(v => v || 0);
    const at = m => `<span>${t('det.goldAt', { m })} <b class="${s1[m] > s2[m] ? 'up' : s1[m] < s2[m] ? 'down' : ''}">${sign(s1[m] - s2[m])}</b></span>`;
    const pos = s => (100 * s) / 60 / Math.max(1, s1.length - 1);
    chart = `<div class="det-h cmp-gh">${t('det.goldLead', { a: esc(P.name || '?'), b: esc(Q.name || '?') })}</div>${diffChart(s1.map((v, i) => v - s2[i]), 'c' + g.id, 'cmp-chart', { top: killMarks(g, P, pos, 'l'), bottom: killMarks(g, Q, pos, 'r') })}
      <div class="det-scale cmp-at">${[10, 15, 20].filter(m => m < s1.length).map(at).join('')}</div>`;
  }
  return `${pr.head}<div class="cmp-rows">${rows}</div>${chart}`;
}

// ---------- the ten players ----------
const POSITIONS = Stats.POSITIONS;
// the position of every player of a Summoner's Rift game, or null (stats.js)
function gameRoles(g) { return Stats.roles(g); }
const POS_FILE = { top: 'top', jungle: 'jungle', mid: 'middle', bot: 'bottom', support: 'utility' };
const posIcon = p => 'https://raw.communitydragon.org/latest/plugins/rcp-fe-lol-clash/global/default/assets/images/position-selector/positions/icon-position-' + POS_FILE[p] + '.png';
// blue side (100) left, red side (200) right – like the client. Positions (and the icons in the middle) only when both teams have all five –
// they are Riot's guess from the game, so anything less is shown in the client's order.
function lineUp(g, mine) {
  const ids = [...new Set(g.players.map(p => p.team))];
  let a, b;
  if (ids.length === 2) {
    const left = Math.min(...ids);
    a = g.players.filter(p => p.team === left); b = g.players.filter(p => p.team !== left);
  } else { const h = Math.ceil(g.players.length / 2); a = g.players.slice(0, h); b = g.players.slice(h); }
  const ro = gameRoles(g);
  if (ro && a.length === 5 && b.length === 5) return { a: POSITIONS.map(p => a.find(x => ro.get(x) === p)), b: POSITIONS.map(p => b.find(x => ro.get(x) === p)), roles: POSITIONS };
  return { a, b, roles: null };
}
// The parties of a game: [[puuid, …], …] – what Live kept while it ran (parties.rs), else the own one
// by the stored games around it.
function mhPartiesOf(g) {
  const kept = (mh.parties || {})[String(g.id)] || [];
  const me = g.owners && g.owners[0];
  if (kept.some(x => x.includes(me))) return kept;
  const all = (mh.data || {}).games;
  if (!all) return kept;
  if (!mh.near || mh.near.of !== all) mh.near = { of: all, find: Insights.ownParties(all) };
  const own = mh.near.find(g, me);
  return own.length ? [own, ...kept] : kept;
}
// each member's badge for the table, between the champion and the position: as many heads as the party
// has, a team's first party in one colour, its second in another → Map(puuid → html)
function mhPartyBadges(g, teams) {
  const groups = mhPartiesOf(g), out = new Map();
  for (const team of teams) {
    groups.map(x => team.filter(p => p && x.includes(p.puuid))).filter(x => x.length > 1).forEach((x, i) => {
      const tip = t('mh.partyT', { names: x.map(p => shownPlayer(p.puuid, p.name, p.tag).name).join(', ') });
      for (const p of x) out.set(p.puuid, `<span class="mh-pa p${i % 2 + 1}" title="${esc(tip)}">${scPeople(x.length)}</span>`);
    });
  }
  return out;
}
function teamsTable(g, mine) {
  const { a, b, roles } = lineUp(g, mine);
  const shownName = p => (hides('name') && mine.has(p.puuid) ? dispName(S.accounts.find(x => x.puuid === p.puuid) || {}) : p.name || '?');
  const parties = mhPartyBadges(g, [a, b]);
  // one player = 6 cells: Solo, Flex (wide), chips (narrow), name, champion, party – mirrored on the right
  const player = (p, side) => {
    const r = side === 'r';
    if (!p) return (r ? ['pt', 'im', 'nm', 'n', 'w', 'w'] : ['w', 'w', 'n', 'nm', 'im', 'pt']).map(c => `<span class="mh-c ${c} ${side}"></span>`).join('');
    const rk = mh.ranks[p.puuid];
    const who = shownPlayer(p.puuid, p.name, p.tag);
    const tip = who.name + (who.tag ? '#' + who.tag : '') + (rk ? `\nSolo/Duo: ${rankTip(rk.s)}\nFlex: ${rankTip(rk.f)}\n(${t('mh.rankNow')})` : '');
    const at = `data-player="${esc(JSON.stringify({ puuid: p.puuid, gameName: p.name, tagLine: p.tag }))}" title="${esc(tip)}"`;
    const cells = [
      `<span class="mh-c w rk ${side}" ${at}>${rankCell(rk && rk.s)}</span>`,
      `<span class="mh-c w rk ${side}" ${at}>${rankCell(rk && rk.f)}</span>`,
      `<span class="mh-c n ${side}" ${at}>${rk ? rankChip(rk.s, 'solo') + rankChip(rk.f, 'flex') : ''}</span>`,
      `<span class="mh-c nm ${side}${mine.has(p.puuid) ? ' me' : ''}" ${at}>${esc(shownName(p))}</span>`,
      `<span class="mh-c im ${side}" ${at}><img src="${CHAMP_ICON(p.champ)}" alt=""></span>`,
      `<span class="mh-c pt ${side}">${parties.get(p.puuid) || ''}</span>`,
    ];
    // right side: party, champion, name | Solo/Duo, Flex (the ranks keep their order on both sides)
    return (r ? [cells[5], cells[4], cells[3], cells[2], cells[0], cells[1]] : cells).join('');
  };
  const ranks = ['Solo/Duo', 'Flex'].map(x => `<span class="mh-h w">${x}</span>`).join('');
  const head = ranks + '<span class="mh-h w mid"></span>' + ranks;
  let html = head;
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const role = roles ? `<img src="${posIcon(roles[i])}" alt="" title="${esc(t('pos.' + roles[i]))}">` : '';
    html += player(a[i], 'l') + `<span class="mh-c role">${role}</span>` + player(b[i], 'r');
  }
  return html;
}
function rankTip(r) {
  if (!r) return t('tile.unranked');
  const [tier, div, lp] = r;
  return tierName(tier) + (['MASTER', 'GRANDMASTER', 'CHALLENGER'].includes(tier) ? '' : ' ' + div) + ' · ' + lp + ' LP';
}
let mh = { open: new Set(), tabs: new Map(), graph: new Map(), cmp: new Map(), pin: 0, ranks: {}, more: {}, filter: { queues: new Set() }, f: { ...MH_DEFAULT }, show: 40, adv: false, data: null, loading: false };
// the match history is a tab of the Overview (mastery.js showDashTab); its accounts are the Overview's
// choice (ovfilter.js) – every account chosen = all games
const mhOn = () => view === 'dash' && typeof dashTab === 'function' && dashTab() === 'matches';
function mhAccSet() {
  const all = ovAccs(), ch = ovChosen();
  return ch.length && ch.length < all.length ? new Set(ch.map(a => a.puuid)) : new Set();
}

// custom games: Riot's own queues for them (matches.rs CUSTOM_QUEUES) or marked when stored
const CUSTOM_QUEUES = [0, 3220, 3270];
const isCustom = g => !!g.custom || CUSTOM_QUEUES.includes(g.q);
function queueLabel(g) {
  // the Practice Tool is a custom game to Riot (queue 0): told apart by its mode
  if (g.mode === 'PRACTICETOOL') return t('mh.practice');
  if (isCustom(g)) return t('mh.custom');
  if (QUEUE_NAMES[g.q]) return QUEUE_NAMES[g.q] + ([420, 440, 710, 4310].includes(g.q) ? ' ' + t('mh.ranked') : '');
  if (NORMAL_QUEUES.includes(g.q)) return t('mh.normal');
  if (g.mode && MODE_NAMES[g.mode]) return MODE_NAMES[g.mode];
  return g.mode ? g.mode.charAt(0) + g.mode.slice(1).toLowerCase() : t('mh.other');
}
const dur = s => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
const short = n => (n >= 1000 ? (n / 1000).toFixed(1).replace(/\.0$/, '') + 'k' : String(n));

// storage of the saved games (no limit: they stay until deleted here)
const fmtBytes = b => (b >= 1048576 ? (b / 1048576).toFixed(1) + ' MB' : b >= 1024 ? Math.round(b / 1024) + ' KB' : b + ' B');
async function loadStorage() {
  const s = await api.matchesStorage();
  if (!s) return;
  $('mhStoreText').textContent = fmtBytes(s.bytes) + ' · ' + t('mh.storeGames', { n: s.games.toLocaleString(locale()) });
  $('mhClear').disabled = !s.games && !s.bytes;
}
$('mhClear').onclick = async () => {
  const s = (await api.matchesStorage()) || { bytes: 0, games: 0 };
  const ok = await confirmBox(t('mh.clearTitle'), t('mh.clearText', { n: s.games.toLocaleString(locale()), size: fmtBytes(s.bytes) }),
    t('mh.clearYes'), t('mh.clearWarn'));
  if (!ok) return;
  await api.matchesClear();
  mh.pin = 0; mh.ranks = {}; mh.cache.clear();
  toast(t('mh.cleared'));
  loadMatches();
};

// The page keeps every game it has seen (mh.cache, by id). It asks the app for the small list of
// all games ([id, time, queue, owners…]) and then only for the games it doesn't have yet –
// so even years of history load once, and a new game is one small request.
mh.cache = new Map();
let assets = null;
// the games of an index ([id, time, queue, owners…]): the ones not in the cache are fetched first
async function mhGames(index) {
  const lack = index.map(r => r[0]).filter(id => !mh.cache.has(id));
  for (let i = 0; i < lack.length; i += 500) {
    // packed small (stats.js packGame): the window keeps them all
    for (const g of (await api.matchesGet(lack.slice(i, i + 500))) || []) mh.cache.set(String(g.id), Stats.packGame(g));
  }
  return index.filter(r => mh.cache.has(r[0])).map(r => ({ ...mh.cache.get(r[0]), owners: r.slice(3) }));
}
// LP won or lost per game and account. First what League's end screen said (the ranked
// notification, noted by the background part as the account's "lp"); else worked out from the LP
// history (ui/lpgain.js) with the account's games – the shown ones and its ranked games from the
// client's list. Fetched again only when one of the two grew.
async function mhLpLoad(games) {
  const n = S.accounts.map(a => (a.historyLen || 0) + '/' + (a.lpLen || 0)).join();
  if (!mh.lpDash || mh.lpDash.n !== n) {
    const d = await api.dashboard();
    mh.lpDash = { n, list: Array.isArray(d) ? d : [] };
  }
  const lp = new Map();
  for (const d of mh.lpDash.list) {
    if ((d.history || []).length) {
      const mine = [];
      for (const g of games) {
        if (!g.owners.includes(d.puuid)) continue;
        const p = (g.players || []).find(x => x.puuid === d.puuid);
        if (p) mine.push({ id: g.id, t: g.t, dur: g.dur, q: g.q, win: !!p.win, remake: Stats.isRemake(g) });
      }
      for (const [id, v] of LpGain.forAccount([...mine, ...(d.games || [])], d.history)) lp.set(id + '|' + d.puuid, { v });
    }
    for (const [id, e] of Object.entries(d.lp || {})) if (typeof e.d === 'number') lp.set(id + '|' + d.puuid, { v: e.d, x: true });
  }
  mh.lp = lp;
}
// the LP of a game for its account, in the gap before the champion – the place is kept in every
// row (empty when it isn't known), so the champions stand in one line
function mhLpHtml(g, puuid) {
  const e = !Stats.isRemake(g) && mh.lp && mh.lp.get(String(g.id) + '|' + puuid);
  if (!e) return '<div class="mh-lp"></div>';
  const v = e.v, k = v > 0 ? 'up' : v < 0 ? 'down' : 'zero';
  const arrow = v ? `<svg viewBox="0 0 10 8"><path d="${v > 0 ? 'M5 0L10 8H0z' : 'M0 0H10L5 8z'}"/></svg>` : '';
  return `<div class="mh-lp ${k}" title="${esc(t(e.x ? 'mh.lpTx' : 'mh.lpT'))}"><b>${arrow}${Math.abs(v)}</b><small>LP</small></div>`;
}
// every stored game of every account – the Overview's numbers come from the same games
async function allGames() {
  const d = await api.matches({ puuid: null, queue: null });
  return d && Array.isArray(d.index) ? mhGames(d.index) : null;
}
async function loadMatches() {
  loadStorage();
  if (mh.loading) { mh.again = true; return; }
  mh.loading = true;
  try {
    if (!champs.length) champs = (await api.champions()) || [];   // names for the champion filter
    if (!assets || !Object.keys(assets.items || {}).length) assets = (await api.matchesAssets()) || null;
    // one account: the app filters already; several: all games – kept when one of the chosen played
    // (and that one counts as "me" in the game); filtered here in both cases
    const accs = mhAccSet();
    const d = await api.matches({ puuid: accs.size === 1 ? [...accs][0] : null, queue: [...mh.filter.queues].join(',') || null });
    if (d) {
      const index = accs.size
        ? d.index.filter(r => r.slice(3).some(o => accs.has(o))).map(r => [r[0], r[1], r[2], ...r.slice(3).filter(o => accs.has(o))])
        : d.index;
      const games = await mhGames(index);
      await mhLpLoad(games);
      mh.parties = (await api.parties()) || {};
      mh.data = { games, waiting: d.waiting, clientUp: d.clientUp, assets: assets || {} };
    }
  } catch (e) { console.warn('matches', e); }
  mh.loading = false;
  renderMatches();
  if (mh.again) { mh.again = false; loadMatches(); }
}

function renderMatches() {
  if (!mhOn()) return;
  const d = mh.data;
  document.querySelectorAll('[data-mhq]').forEach(b => b.classList.toggle('on', b.dataset.mhq ? mh.filter.queues.has(b.dataset.mhq) : !mh.filter.queues.size));
  // the shared "Load" (views.js) loads everything, the whole match history too
  refreshLoadBtns();
  if (!d) { $('mhList').innerHTML = `<div class="mh-empty">${t('mh.loading')}</div>`; return; }
  $('mhSub').textContent = d.waiting && d.clientUp ? t('mh.fetching', { n: d.waiting }) : !d.clientUp ? t('mh.offline') : t('mh.sub');
  syncFilterInputs();
  if (!d.games.length) { $('mhSummary').innerHTML = ''; $('mhList').innerHTML = `<div class="mh-empty">${t(d.clientUp ? 'mh.empty' : 'mh.emptyOffline')}</div>`; return; }
  const list = MatchFilter.filterGames(d.games, mh.f);
  $('mhSummary').innerHTML = summaryHtml(list);
  if (!list.length) { $('mhList').innerHTML = `<div class="mh-empty">${t('mh.noMatch')}</div>`; return; }
  // pinned: games of a multikill kind, or a set of games (a row of the Overview)
  const isPinned = g => (mh.pinIds ? mh.pinIds.has(String(g.id)) : mh.pin && !g.remake && Math.min(5, MatchFilter.me(g).multi || 0) === mh.pin);
  const pinned = mh.pin || mh.pinIds ? list.filter(isPinned) : [];
  const rest = pinned.length ? list.filter(g => !isPinned(g)) : list;
  const shown = rest.slice(0, mh.show);
  loadRanks(pinned.concat(shown));
  const rows = gs => gs.map(g => gameRow(g, d.assets || {})).join('');
  $('mhList').innerHTML = (pinned.length
      ? `<div class="mh-sec pin"><span>${esc(mh.pinIds ? mh.pinLabel : t(MULTI[mh.pin]))} · ${pinned.length}</span><button class="mh-unpin" data-pin="${mh.pinIds ? 'ids' : mh.pin}" title="${esc(t('mh.unpin'))}">✕</button></div>`
        + rows(pinned) + (rest.length ? `<div class="mh-sec">${esc(t('mh.otherGames'))}</div>` : '')
      : '')
    + rows(shown)
    + (rest.length > shown.length ? `<div class="mh-more"><button class="btn" id="mhShowMore">${t('mh.showMore', { n: Math.min(40, rest.length - shown.length) })}</button>`
      + `<button class="btn" id="mhShowAll">${t('mh.showAll', { n: num(rest.length) })}</button></div>` : '');
}

// ---------- ranks of the players ----------
let ranksBusy = false;
async function loadRanks(games) {
  // players grouped by the server of the game (= the server of the own account that played it)
  const byReg = new Map();
  for (const g of games) {
    const owner = S.accounts.find(a => a.puuid === g.owners[0]);
    const reg = (owner && owner.region) || '';
    const set = byReg.get(reg) || new Set();
    for (const p of g.players) if (p.puuid) set.add(p.puuid);
    byReg.set(reg, set);
  }
  const ids = [...byReg.values()].flatMap(s => [...s]);
  if (ranksBusy || !ids.length) return;
  const missing = ids.filter(p => !mh.ranks[p]);
  if (!missing.length && mh.ranksChecked) return;
  ranksBusy = true;
  try {
    const r = await api.playerRanks([...byReg].map(([region, set]) => ({ region, ids: [...set] })));
    mh.ranksChecked = true;
    const before = Object.keys(mh.ranks).length;
    Object.assign(mh.ranks, (r && r.ranks) || {});
    const grew = Object.keys(mh.ranks).length > before;
    ranksBusy = false;
    if (grew) mhRedraw();
    else if (r && r.pending && (mhOn() || view === 'player')) setTimeout(() => loadRanks(games), 500);
  } catch { ranksBusy = false; }
}

// ---------- filters ----------
// the seasons (calendar years) of the games, the current one always, each followed by its ranked
// splits that have begun – for the time filters here and on the Overview
function seasonRanges(years) {
  const now = Date.now();
  const sp = MatchFilter.splits().filter(x => x.start <= now);
  return [...new Set([new Date().getFullYear(), ...years])].sort((a, b) => b - a)
    .flatMap(y => [['y' + y, t('perf.season', { y })], ...sp.filter(x => x.y === y).map(x => ['sp' + y + '-' + x.n, t('mh.rSplit', { n: x.n, y })])]);
}
function mhRangeOpts() {
  const years = mh.data ? [...new Set(mh.data.games.map(g => new Date(g.t).getFullYear()))] : [];
  const list = [['all', t('mh.rAll')], ['today', t('mh.rToday')], ['7', t('mh.r7')], ['30', t('mh.r30')], ['90', t('mh.r90')], ...seasonRanges(years), ['custom', t('mh.rCustom')]];
  const key = list.map(x => x.join('=')).join('|');
  if (mh.rangeKey === key) return;
  mh.rangeKey = key;
  $('mhRange').innerHTML = list.map(([k, l]) => `<option value="${esc(k)}">${esc(l)}</option>`).join('');
}
const champName = id => ((typeof champById === 'function' && champById(id)) || {}).name || '';
function syncFilterInputs() {
  const f = mh.f;
  mhRangeOpts();
  $('mhRange').value = f.range; $('mhSort').value = f.sort;
  $('mhDates').hidden = f.range !== 'custom';
  if (document.activeElement !== $('mhFrom')) $('mhFrom').value = f.from;
  if (document.activeElement !== $('mhTo')) $('mhTo').value = f.to; $('mhMulti').value = String(f.minMulti || '');
  document.querySelectorAll('[data-mhr]').forEach(b => b.classList.toggle('on', b.dataset.mhr === f.result));
  if (document.activeElement !== $('mhChamp')) $('mhChamp').value = f.champ ? champName(f.champ) : '';
  for (const [id, k] of [['mhMinK', 'minKills'], ['mhMaxD', 'maxDeaths'], ['mhMinKda', 'minKda']]) if (document.activeElement !== $(id)) $(id).value = f[k];
  $('mhAdv').hidden = !mh.adv;
  $('mhAdvBtn').classList.toggle('open', mh.adv);
  const advOn = ['minKills', 'maxDeaths', 'minKda', 'minMulti'].some(k => f[k] !== '' && f[k] != null);
  $('mhAdvBtn').classList.toggle('active', advOn);
  // champions you actually played, for the suggestions
  if (mh.data && !$('mhChampList').childElementCount) {
    const ids = [...new Set(mh.data.games.map(g => MatchFilter.me(g).champ))];
    $('mhChampList').innerHTML = ids.map(champName).filter(Boolean).sort().map(n => `<option value="${esc(n)}">`).join('');
  }
}
function setFilter(patch) { Object.assign(mh.f, patch); mh.show = 40; renderMatches(); }
$('mhRange').onchange = () => {
  const range = $('mhRange').value;
  // custom: start with the last 7 days so both fields have something sensible
  if (range === 'custom' && !mh.f.from && !mh.f.to) {
    const iso = d => new Date(d - new Date(d).getTimezoneOffset() * 60000).toISOString().slice(0, 10);
    return setFilter({ range, from: iso(Date.now() - 6 * 86400000), to: iso(Date.now()) });
  }
  setFilter({ range });
};
$('mhFrom').onchange = () => setFilter({ from: $('mhFrom').value });
$('mhTo').onchange = () => setFilter({ to: $('mhTo').value });
$('mhSort').onchange = () => setFilter({ sort: $('mhSort').value });
$('mhMulti').onchange = () => setFilter({ minMulti: $('mhMulti').value });
document.querySelectorAll('[data-mhr]').forEach(b => (b.onclick = () => setFilter({ result: b.dataset.mhr })));
$('mhChamp').oninput = () => {
  const v = $('mhChamp').value.trim();
  const c = v && typeof champByName === 'function' ? champByName(v) : null;
  if (!v) setFilter({ champ: 0 }); else if (c && c.id !== mh.f.champ) setFilter({ champ: c.id });
};
for (const [id, k] of [['mhMinK', 'minKills'], ['mhMaxD', 'maxDeaths'], ['mhMinKda', 'minKda']]) $(id).oninput = () => setFilter({ [k]: $(id).value });
$('mhAdvBtn').onclick = () => { mh.adv = !mh.adv; renderMatches(); };
$('mhReset').onclick = () => { mh.pin = 0; mh.pinIds = null; mh.f = { ...MH_DEFAULT }; $('mhChamp').value = ''; renderMatches(); };

// totals of what the filters show, plus a few records (click one to jump to that game)
// "34 h 12 min" / "48 min"
function playTime(sec) {
  const m = Math.round(sec / 60);
  return m >= 60 ? `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min` : `${m} min`;
}
// opts.player: another player's list – multikills only to read, no accounts; opts.f: the filter
// whose champion and teammate are marked (the player page's own, else the match history's)
function summaryHtml(list, opts = {}) {
  const pl = !!opts.player;
  const mf = opts.f || mh.f;
  const s = MatchFilter.summarize(list, 1000);
  if (!s) return '';
  // 5 of each list, "+5" shows five more, "less" goes back to 5
  const cut = (key, arr) => arr.slice(0, mh.more[key] || 5);
  const more = (key, arr) => {
    const n = mh.more[key] || 5;
    return (arr.length > n ? `<button class="mh-more" data-mhmore="${key}">${t('mh.showMore', { n: Math.min(5, arr.length - n) })}</button>` : '')
      + (n > 5 ? `<button class="mh-more" data-mhless="${key}">${t('mh.showLess')}</button>` : '');
  };
  const f1 = x => x.toFixed(1);
  // records: never mixed between modes – those of the mode with the most games here, with their scope
  // every other mode (Swiftplay, ARAM: Mayhem …) is one of its own – with the records it is played like
  const modeOf = g => (g.mode === 'CLASSIC' ? 'sr' : g.mode === 'ARAM' ? 'aram' : g.mode === 'CHERRY' ? 'arena' : g.mode || 'other');
  const counts = new Map();
  for (const g of list) if (!Stats.isRemake(g)) counts.set(modeOf(g), (counts.get(modeOf(g)) || 0) + 1);
  const mode = [...counts].sort((a, b) => b[1] - a[1])[0];
  // Key Numbers (ui/keynums.js): eight at once, every other one behind "All"
  const kn = mode && typeof KeyNums !== 'undefined' ? KeyNums.records(Stats.byGame(list.filter(g => modeOf(g) === mode[0])), mode[0], { others: pl }) : [];
  const knAll = !!mh.more.kn;
  const knShown = knAll ? kn : kn.filter(x => x.def);
  // the record whose game is pinned on top of the list right now (marked)
  const knPinned = pl ? (typeof plv !== 'undefined' && plv.pinId ? plv.pinKn : '') : mh.pinIds ? mh.pinKn : '';
  const knPinId = pl ? (typeof plv !== 'undefined' ? plv.pinId : '') : mh.pinIds && mh.pinIds.size === 1 ? [...mh.pinIds][0] : '';
  const modeName = mode ? (mode[0] === 'sr' ? "Summoner's Rift" : mode[0] === 'aram' ? 'ARAM' : mode[0] === 'arena' ? 'Arena' : MODE_NAMES[mode[0]] || (mode[0] === 'other' ? t('mh.other') : mode[0].charAt(0) + mode[0].slice(1).toLowerCase())) : '';
  return `<div class="mh-sum">
    <div class="mh-tot">
      <span><b>${s.games}</b> ${t('mh.sumGames')}</span>
      <span class="${s.winrate >= 50 ? 'good' : 'bad'}"><b>${s.winrate}%</b> ${t('mh.sumWins', { w: s.wins, l: s.games - s.wins })}</span>
      <span>Ø <b>${f1(s.avg.k)} / <i>${f1(s.avg.d)}</i> / ${f1(s.avg.a)}</b> (${s.avg.kda == null ? t('mh.perfect') : s.avg.kda.toFixed(2) + ' KDA'})</span>
      <span>Ø <b>${f1(s.avg.csMin)}</b> CS/min</span>
      <span>Ø <b>${short(Math.round(s.avg.dmg))}</b> ${t('mh.dmg')}</span>
      ${s.time ? `<span title="${esc(t('mh.timeT'))}">⏱ <b>${playTime(s.time)}</b> ${t('mh.time')}</span>` : ''}
      ${s.streak && s.streak.n >= 2 ? `<span class="${s.streak.win ? 'good' : 'bad'}">${t(s.streak.win ? 'mh.streakW' : 'mh.streakL', { n: s.streak.n })}</span>` : ''}
    </div>
    ${mhActivityHtml(list, pl)}
    ${[5, 4, 3, 2].some(m => s.multis[m]) ? `<div class="mh-multis">${[5, 4, 3, 2].filter(m => s.multis[m]).map(m => (pl
      ? `<span class="mh-multi m${m}">${s.multis[m]}× ${esc(t(MULTI[m]))}</span>`
      : `<button class="mh-multi m${m}${mh.pin === m ? ' on' : ''}" data-pin="${m}">${s.multis[m]}× ${esc(t(MULTI[m]))}</button>`)).join('')}</div>` : ''}
    ${s.accounts.length > 1 && !pl ? `<div class="mh-champs mh-accs"><span class="mh-ch-t">${t('mh.perAccount')}</span>${cut('acc', s.accounts).map(a => {
      const acc = S.accounts.find(x => x.puuid === a.puuid);
      return `<button class="mh-ch" data-mhacc="${esc(a.puuid)}" title="${esc(t('mh.perAccountT'))}">
      ${acc && acc.iconId != null && !hides('icon') ? `<img src="${iconUrl(acc.iconId)}" alt="">` : ''}<span class="mh-ch-n">${esc(acc ? dispName(acc) : '?')}</span>
      <b>${a.games}</b><span class="${a.winrate >= 50 ? 'good' : 'bad'}">${a.winrate}% WR</span><span class="muted">${a.share}%</span><span class="muted">⏱ ${playTime(a.time)}</span></button>`;
    }).join('')}${more('acc', s.accounts)}</div>` : ''}
    ${s.duos.length ? `<div class="mh-champs mh-duos"><span class="mh-ch-t">${t('mh.duos')}</span>${cut('duo', s.duos).map(d => `<button class="mh-ch${mf.with === d.puuid ? ' on' : ''}" data-mhduo="${esc(d.puuid)}" title="${esc(t('mh.duosT'))}">
      <img src="${CHAMP_ICON(d.champ)}" alt=""><span class="mh-ch-n">${esc(S.accounts.some(a => a.puuid === d.puuid) ? dispName(S.accounts.find(a => a.puuid === d.puuid)) : d.name)}</span>
      <b>${d.games}</b><span class="${d.winrate >= 50 ? 'good' : 'bad'}">${d.winrate}% WR</span></button>`).join('')}${more('duo', s.duos)}</div>` : ''}
    ${(s.champs.length > 1 || mf.champ) ? `<div class="mh-champs"><span class="mh-ch-t">${t('mh.topChamps')}</span>${cut('champ', s.champs).map(c => `<button class="mh-ch${mf.champ === c.champ ? ' on' : ''}" data-mhchamp="${c.champ}" title="${esc(t('mh.topChampT'))}">
      <img src="${CHAMP_ICON(c.champ)}" alt=""><span class="mh-ch-n">${esc(champName(c.champ) || '#' + c.champ)}</span>
      <b>${c.games}</b><span class="${c.winrate >= 50 ? 'good' : 'bad'}">${c.winrate}% WR</span><span class="muted">${c.playrate}% ${t('mh.playrate')}</span>
      <span class="muted">${c.kda == null ? t('mh.perfect') : c.kda.toFixed(1) + ' KDA'}</span></button>`).join('')}${more('champ', s.champs)}</div>` : ''}
    <div class="mh-recs">
      ${mode ? `<span class="mh-rec-scope">${esc(t('mh.recScope', { n: num(mode[1]), mode: modeName }))}</span>` : ''}
      ${knShown.map(x => knChip(x, knPinned === x.id && knPinId === String(x.g.id))).join('')}
      ${kn.length > knShown.length || knAll ? `<button class="mh-more mh-kn-all" data-mhkn>${esc(knAll ? t('mh.showLess') : t('kn.all', { n: kn.length }))}</button>` : ''}
    </div>
  </div>`;
}

// one Key Number: the champion of that game, what it is, the value – a click opens the game
const knTime = s => `${Math.floor(s / 60)}:${String(Math.round(s % 60)).padStart(2, '0')}`;
function knValue(x) {
  const v = x.v;
  switch (x.fmt) {
    case 'score': return pgRate(v);
    case 'kda': return Stats.perfect(x.p) ? t('mh.perfect') : v.toFixed(2);
    case 'big': return short(Math.round(v));
    case 'gold': return '+' + short(Math.round(v));
    case 'dec1': return v.toFixed(1);
    case 'pct': return Math.round(100 * v) + ' %';
    case 'time': return knTime(v);
    default: return num(Math.round(v));
  }
}
function knChip(x, on) {
  const when = new Date(x.g.t).toLocaleString(locale());
  // (not "more": that class is the tiles' menu button – absolute and invisible)
  return `<button class="mh-rec${x.def ? '' : ' kn-extra'}${on ? ' on' : ''}" data-goto="${esc(x.g.id)}" data-kn="${x.id}" title="${esc(t('kn.' + x.id + '.t') + '\n' + when)}">
      <img src="${CHAMP_ICON(x.p.champ)}" alt=""><span>${esc(t('kn.' + x.id))}</span><b>${esc(knValue(x))}</b></button>`;
}
// the activity of what the filters show (matchfilter.js activity): the usual game length, days
// played (games a day), the busiest and quietest weekday, the busiest hour (the time played stands
// in the totals above) – and the account's records: streaks, the most games in a day, the longest
// session, the best day, the longest break; a click puts their games on top (not for another player)
const mhAR = new Map();
const MH_AR = [['winStreak', 'good'], ['lossStreak', 'bad'], ['mostInDay', ''], ['session', ''], ['bestDay', 'good'], ['longestBreak', '']];
function mhActivityHtml(list, pl = false) {
  const a = MatchFilter.activity(list);
  if (!a) return '';
  const wdName = d => new Date(2024, 0, 7 + d).toLocaleDateString(locale(), { weekday: 'long' });
  const hh = h => String(h % 24).padStart(2, '0') + ':00';
  const item = (label, v, tip = '') => `<span${tip ? ` title="${esc(tip)}"` : ''}><span class="muted">${esc(label)}</span> <b>${esc(v)}</b></span>`;
  const wdTip = a.wd.map((n, d) => `${wdName(d)}: ${n}`).slice(1).concat(`${wdName(0)}: ${a.wd[0]}`).join('\n');
  const act = `<div class="mh-act">${item(t('ov.avgLen'), t('ov.min', { m: Math.round(a.avgSec / 60) }))}
    ${item(t('ov.days'), t('ov.daysV', { d: a.days, g: a.perDay.toLocaleString(locale(), { maximumFractionDigits: 1, minimumFractionDigits: 1 }) }))}
    ${item(t('ov.weekday'), wdName(a.busyDay), wdTip)}
    ${a.days >= 3 ? item(t('ov.quietDay'), wdName(a.quietDay) + (a.quietN ? '' : ' (0)'), wdTip) : ''}
    ${item(t('ov.hour'), `${hh(a.busyHour)}–${hh(a.busyHour + 1)}`, t('ov.hourT', { n: a.hours[a.busyHour] }))}</div>`;
  const r = a.records;
  const span = (x, y) => (dayStartOf(x) === dayStartOf(y) ? fmtDate(x) : `${fmtDate(x)} – ${fmtDate(y)}`);
  const val = {
    winStreak: x => [t('mh.ar.nWins', { n: x.n }), span(x.from, x.to)],
    lossStreak: x => [t('mh.ar.nLosses', { n: x.n }), span(x.from, x.to)],
    mostInDay: x => [t('mh.ar.nGames', { n: x.n }), `${fmtDate(x.day)} · ${x.w}W ${x.l}L`],
    session: x => [t('mh.ar.sessionV', { n: x.n, time: playTime(x.sec) }), fmtDate(x.from)],
    bestDay: x => [`${x.w}W ${x.l}L`, fmtDate(x.day)],
    longestBreak: x => [t('mh.ar.nDays', { n: x.days }), span(x.from, x.to)],
  };
  mhAR.clear();
  const chips = MH_AR.filter(([k]) => r[k]).map(([k, tone]) => {
    const [v, when] = val[k](r[k]);
    mhAR.set(k, r[k].ids);
    const on = !pl && mh.pinIds && mh.pinKn === 'ar:' + k;
    const inner = `<span>${esc(t('mh.ar.' + k))}</span><b class="${tone}">${esc(v)}</b><small>${esc(when)}</small>`;
    return pl ? `<span class="mh-ar" title="${esc(t('mh.ar.' + k + 'T'))}">${inner}</span>`
      : `<button class="mh-ar${on ? ' on' : ''}" data-mhar="${k}" title="${esc(t('mh.ar.' + k + 'T') + '\n' + t('mh.ar.click'))}">${inner}</button>`;
  });
  return act + (chips.length ? `<div class="mh-ars"><span class="mh-ch-t" title="${esc(t('mh.ar.titleT'))}">${esc(t('mh.ar.title'))}</span>${chips.join('')}</div>` : '');
}
const dayStartOf = ts => { const d = new Date(ts); return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime(); };
// the augments a player took (Arena, ARAM: Mayhem), with their rarity's colour
function augIcons(p, as, cls) {
  if (!p.aug || !p.aug.length) return '';
  return `<span class="${cls}">${p.aug.map(id => {
    const a = as && as.augments && as.augments[id];
    return a && a[0] ? `<img class="aug r-${esc(a[2] || '')}" src="${esc(a[0])}" title="${esc(a[1] || '')}" alt="">` : `<span class="aug none" title="#${id}"></span>`;
  }).join('')}</span>`;
}
// the role quest's item in a slot of its own (the ADC's boots, the top's Teleport …), after the
// trinket – '' when the game has none (older games were stored without it)
function rqIcon(p, as, cls) {
  if (!p.rq) return '';
  const x = as && as.items && as.items[p.rq];
  const tip = t('mh.roleQuest') + (x && x[1] ? ': ' + x[1] : '');
  return x && x[0] ? `<img class="${cls} rq" src="${esc(x[0])}" title="${esc(tip)}" alt="">` : `<span class="${cls} rq none" title="${esc(tip)}"></span>`;
}
function icon(map, id, cls) {
  const x = map && map[id];
  return x && x[0] ? `<img class="${cls}" src="${esc(x[0])}" title="${esc(x[1] || '')}" alt="">` : `<span class="${cls} none"></span>`;
}

// the placement of a game's player among all of them – MVP or #n (the best loser's in colour) and
// the score, the same as in its details (ui/mvp.js); none without every player's numbers (a game
// read from a list only) or in a remake
function mhPlaceChip(g, p) {
  if (g.lite || Stats.isRemake(g) || !g.players || g.players.length < 2) return '';
  const r = Mvp.placements(g), i = g.players.indexOf(p);
  if (i < 0) return '';
  const k = i === r.mvp ? 'mvp' : i === r.ace ? 'best-loss' : '';
  // hovering it: the score's window with the curve (postgame.js pgscPop)
  return `<span class="mh-pl ${k}" data-pgsc="${esc(pgscRegister(g))}|${i}">${k === 'mvp' ? 'MVP' : '#' + r.place(i)}<b>${pgRate(r.rating(i))}</b></span>`;
}
function gameRow(g, as) {
  const ownerId = g.owners[0];
  const me = g.players.find(p => p.puuid === ownerId) || g.players[0];
  const st = Stats.perGame(g, me);
  // no team kill: KP can't be told ("–"), never 0 %
  const kp = st.kp == null ? '–' : Math.round(100 * st.kp) + '%';
  const ratio = st.perfect ? t('mh.perfect') : st.kda.toFixed(2) + ':1';
  const res = g.remake ? 'remake' : me.win ? 'win' : 'loss';
  const owner = S.accounts.find(a => a.puuid === ownerId);
  const others = g.owners.slice(1).map(id => S.accounts.find(a => a.puuid === id)).filter(Boolean);
  const mine = new Set(g.owners);
  return `<div class="mh-row ${res}${g.lite ? ' lite' : ''}${mh.open.has(String(g.id)) && !g.lite ? ' open' : ''}" data-owner="${esc(ownerId)}" data-gid="${esc(g.id)}">
    <svg class="mh-chev" viewBox="0 0 24 24"><path d="M6 9l6 6 6-6"/></svg>
    <div class="mh-meta">
      <b class="mh-q">${esc(queueLabel(g))}</b>
      <span title="${esc(new Date(g.t).toLocaleString(locale()))}">${esc(ago(g.t))}</span>
      <hr>
      <b class="mh-res">${t('mh.' + res)}</b>
      <span>${dur(g.dur)}</span>
      ${owner ? `<div class="mh-acc" title="${esc(fullName(owner))}">
        <span class="mh-av">${owner.iconId != null && !hides('icon') ? `<img src="${iconUrl(owner.iconId)}" alt="">` : ''}${owner.level && !hides('level') ? `<i>${owner.level}</i>` : ''}</span>
        <span class="mh-an">${esc(dispName(owner))}${others.length ? ` <small>+${others.length}</small>` : ''}</span>
      </div>` : ''}
    </div>
    <div class="mh-main">
      <div class="mh-top">
        ${mhLpHtml(g, ownerId)}
        <div class="mh-champ"><img src="${CHAMP_ICON(me.champ)}" alt=""><span>${me.lvl}</span></div>
        <div class="mh-col">${icon(as.spells, (me.spells || [])[0], 'mh-ic')}${icon(as.spells, (me.spells || [])[1], 'mh-ic')}</div>
        <div class="mh-col">${icon(as.perks, me.keystone, 'mh-ic round')}${icon(as.styles, me.sub, 'mh-ic round small')}</div>
        <div class="mh-kda">
          <div class="mh-k">${me.k} / <i>${me.d}</i> / ${me.a}</div>
          <div class="mh-ratio">${ratio} ${t('mh.kda')}</div>
        </div>
        <div class="mh-stats">
          <span>${t('mh.kp')} <b>${kp}</b></span>
          <span>CS <b>${me.cs}</b> (${st.csMin.toFixed(1)})</span>
          <span>${t('mh.dmg')} <b>${short(me.dmg)}</b></span>
          <span>${t('mh.gold')} <b>${short(me.gold)}</b></span>
        </div>
      </div>
      <div class="mh-items">${(me.items || [0, 0, 0, 0, 0, 0, 0]).map((id, i) => (id ? icon(as.items, id, 'mh-it' + (i === 6 ? ' trinket' : '')) : `<span class="mh-it none${i === 6 ? ' trinket' : ''}"></span>`)).join('')}${rqIcon(me, as, 'mh-it')}</div>
      <div class="mh-aug-col">${augIcons(me, as, 'mh-augs')}</div>
      <div class="mh-badges">${mhPlaceChip(g, me)}${me.place ? `<span class="mh-badge place p${me.place}">${t('mh.place', { n: me.place })}</span>` : ''}${MULTI[me.multi] ? `<span class="mh-badge">${t(MULTI[me.multi])}</span>` : ''}</div>
    </div>
    <div class="mh-teams">${teamsTable(g, mine)}</div>
    ${rpRowHtml(g)}
    ${mh.open.has(String(g.id)) && !g.lite ? detailsHtml(g, as, mine) : ''}
  </div>`;
}

// The game row, compact: the same game with only what fits a narrow place – champion, result,
// queue, when, K/D/A, KDA, CS/min. "Last game" on the Live page and in the account panel.
// A click opens the game in the match history.
function gameRowShort(g) {
  const me = MatchFilter.me(g);
  const st = Stats.perGame(g, me);
  const res = Stats.isRemake(g) ? 'remake' : me.win ? 'win' : 'loss';
  return `<button class="mh-short ${res}" data-opengame="${esc(g.id)}" title="${esc(t('last.open'))}">
    <img src="${CHAMP_ICON(me.champ)}" alt="">
    <span class="ms-a"><b>${t('mh.' + res)}</b><small>${esc(queueLabel(g))} · ${esc(ago(g.t))}</small></span>
    <span class="ms-b"><b>${me.k} / <i>${me.d}</i> / ${me.a}</b><small>${st.perfect ? t('mh.perfect') : st.kda.toFixed(2) + ':1'} · ${st.csMin.toFixed(1)} CS/min</small></span>
  </button>`;
}
// a game opened in the match history: every filter off, the game unfolded and scrolled to
async function openGame(id) {
  id = String(id);
  ovAll();
  showView('matches');
  mh.filter.queues.clear(); mh.f = { ...MH_DEFAULT }; mh.pin = 0; mh.pinIds = null; mh.show = 40;
  $('mhChamp').value = '';
  mh.open.add(id);
  await loadMatches();
  const find = () => document.querySelector(`.mh-row[data-gid="${CSS.escape(id)}"]`);
  if (!find()) { mh.show = 5000; renderMatches(); }
  const row = find();
  if (row) { row.scrollIntoView({ behavior: 'smooth', block: 'center' }); row.classList.add('flash'); setTimeout(() => row.classList.remove('flash'), 1200); }
}
// the match history with a set of games on top (a row of the Overview), every filter off
function openMatchesPinned(ids, label) {
  ovAll();
  mh.filter.queues = new Set();
  mh.f = { ...MH_DEFAULT }; mh.pin = 0; mh.show = 40;
  mh.pinIds = new Set(ids.map(String)); mh.pinLabel = label; mh.pinKn = '';
  $('mhChamp').value = '';
  showView('matches');
  setTimeout(() => { const l = $('mhList'); if (l) l.scrollIntoView({ block: 'start' }); }, 50);
}
// the match history with some filters set (from Performance): queue groups, champion, time – the
// accounts are the Overview's choice already (puuid: just that one)
function openMatchesWith({ puuid = '', queues = [], champ = 0, range = 'all', from = '', to = '' } = {}) {
  if (puuid) ovOnly(puuid);
  mh.filter.queues = new Set(queues);
  mh.f = { ...MH_DEFAULT, champ, range, from, to }; mh.pin = 0; mh.pinIds = null; mh.show = 40;
  $('mhChamp').value = champ ? champName(champ) : '';
  showView('matches');
}
document.addEventListener('click', e => {
  const b = e.target.closest('[data-opengame]');
  if (b) openGame(b.dataset.opengame);
});

// filters (the accounts: the Overview's chips)
// queues: any combination ("All" clears it); a click adds or removes one
document.querySelectorAll('[data-mhq]').forEach(b => (b.onclick = () => {
  const q = b.dataset.mhq, set = mh.filter.queues;
  if (!q) set.clear(); else if (set.has(q)) set.delete(q); else set.add(q);
  loadMatches();
}));
// "show more" and jumping to a record's game
$('viewMatches').addEventListener('click', e => {
  if (e.target.closest('#mhShowMore')) { mh.show += 40; renderMatches(); return; }
  if (e.target.closest('#mhShowAll')) { mh.show = Infinity; renderMatches(); return; }
  if (e.target.closest('[data-mhkn]')) { mh.more.kn = !mh.more.kn; renderMatches(); return; }
  const mo = e.target.closest('[data-mhmore], [data-mhless]');
  if (mo) {
    const k = mo.dataset.mhmore || mo.dataset.mhless;
    mh.more[k] = mo.dataset.mhmore ? (mh.more[k] || 5) + 5 : 5;
    renderMatches();
    return;
  }
  // a champion of the top list: only his games (again: all games)
  // an account of the breakdown: only its games
  const ac = e.target.closest('[data-mhacc]');
  if (ac) { ovToggle(ac.dataset.mhacc, true); return; }
  const ch = e.target.closest('[data-mhchamp]');
  if (ch) { const id = +ch.dataset.mhchamp; setFilter({ champ: mh.f.champ === id ? 0 : id }); return; }
  // a teammate of "Played with": only the games with them (again: all games)
  const du = e.target.closest('[data-mhduo]');
  if (du) { const id = du.dataset.mhduo; setFilter({ with: mh.f.with === id ? '' : id }); return; }
  const pin = e.target.closest('[data-pin]');
  if (pin) {
    if (pin.dataset.pin === 'ids' || mh.pinIds) { mh.pinIds = null; mh.pin = pin.dataset.pin === 'ids' ? 0 : Number(pin.dataset.pin); renderMatches(); return; }
    mh.pin = mh.pin === Number(pin.dataset.pin) ? 0 : Number(pin.dataset.pin);
    renderMatches();
    if (mh.pin) $('mhList').scrollIntoView({ behavior: 'smooth', block: 'start' });
    return;
  }
  // an account record: its games on top of the list – again: unpinned
  const ar = e.target.closest('[data-mhar]');
  if (ar) {
    const k = ar.dataset.mhar, same = mh.pinIds && mh.pinKn === 'ar:' + k;
    mh.pin = 0;
    mh.pinIds = same ? null : new Set(mhAR.get(k) || []);
    mh.pinKn = same ? '' : 'ar:' + k;
    mh.pinLabel = t('mh.ar.' + k);
    renderMatches();
    if (!same) $('mhList').scrollIntoView({ behavior: 'smooth', block: 'start' });
    return;
  }
  const go = e.target.closest('[data-goto]');
  if (!go) return;
  // a Key Number: its game pinned on top of the list (like the multikills) – again: unpinned
  if (go.dataset.kn) {
    const id = String(go.dataset.goto), same = mh.pinIds && mh.pinIds.has(id) && mh.pinKn === go.dataset.kn;
    mh.pin = 0;
    mh.pinIds = same ? null : new Set([id]);
    mh.pinKn = same ? '' : go.dataset.kn;
    mh.pinLabel = t('kn.' + go.dataset.kn);
    renderMatches();
    return;
  }
  const find = () => document.querySelector(`.mh-row[data-gid="${CSS.escape(go.dataset.goto)}"]`);
  if (!find()) { mh.show = 2000; renderMatches(); }
  const row = find();
  if (row) { row.scrollIntoView({ behavior: 'smooth', block: 'center' }); row.classList.add('flash'); setTimeout(() => row.classList.remove('flash'), 1200); }
});
$('mhList').addEventListener('click', e => {
  if (e.target.closest('[data-player], [data-pin], [data-goto], [data-mhchamp], [data-mhacc], [data-mhduo], button, a, input, .mh-det')) return;
  const row = e.target.closest('.mh-row');
  if (!row) return;
  const id = row.dataset.gid;
  if (mh.open.has(id)) mh.open.delete(id); else mh.open.add(id);
  renderMatches();
});
// a game's details live in the match history, on the player page and on the Live page (after a
// game): redraw that one
const detRedraw = el => (el.closest('#liveBody') ? renderLive(true) : el.closest('#plBody') ? renderPlayer() : renderMatches());
// the match list that is shown: the own one (Overview) or a player's
const mhRedraw = () => (mhOn() ? renderMatches() : view === 'player' && typeof renderPlayer === 'function' ? renderPlayer() : null);
// details: a tab, and the graph's figure
function detPick(el) {
  const det = el.closest('[data-det]');
  if (el.dataset.dtab) mh.tabs.set(det.dataset.det, el.dataset.dtab);
  else mh.graph.set(det.dataset.det, el.dataset.graph);
  detRedraw(el);
}
for (const host of [$('mhList'), $('liveBody'), $('plBody')]) {
  host.addEventListener('click', e => { const h = e.target.closest('[data-det] [data-dtab], [data-det] [data-graph]'); if (h) detPick(h); });
  host.addEventListener('change', e => {
    const sel = e.target.closest('[data-cmp]');
    if (!sel) return;
    const det = sel.closest('[data-det]');
    // the two pickers of this section (Compare and the score have a pair each, for the same two)
    const both = [...(sel.closest('.det-pane') || det).querySelectorAll('[data-cmp]')].map(s => Number(s.value));
    mh.cmp.set(det.dataset.det, both);
    detRedraw(sel);
  });
  host.addEventListener('click', playerMenu);
}
// a player's name: "open with" menu (op.gg, Porofessor …), region of the owning account (Live: the
// signed-in one)
function playerMenu(e) {
  const b = e.target.closest('[data-player]');
  if (!b) return;
  e.stopPropagation();
  const p = JSON.parse(b.dataset.player);
  const row = b.closest('.mh-row');
  const owner = S.accounts.find(a => a.puuid === (row ? row.dataset.owner : S.live && S.live.puuid)) || selected();
  const region = (owner && owner.region) || (S.live && S.live.region) || 'EUW';
  if (p.puuid) return openPlayer({ ...p, region });
  if (!p.gameName) return;
  openSiteMenu(b, `<div class="menu-label">${esc(p.gameName + (p.tagLine ? '#' + p.tagLine : ''))}</div>`
    + SITES.map(([k, n]) => `<button data-site="${k}">${n}</button>`).join(''), { player: { ...p, region } });
}
let mhChanged = null;
api.onMatchesChanged(p => {
  // games already shown were changed in place (the role quest's items filled in): read them again
  if (p && p.reload) { mh.cache.clear(); if (typeof scv !== 'undefined') scv.own = null; }
  clearTimeout(mhChanged);
  mhChanged = setTimeout(() => { if (mhOn()) loadMatches(); }, 1200);
});
