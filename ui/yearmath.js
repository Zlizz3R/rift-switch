// Overview → Year, the maths: one calendar year of the chosen own accounts in numbers – the games,
// the win rate and the play time, the champions played most, the roles, the totals (kills, damage …)
// and every mode side by side by games, hours, kills or damage (user 2026-12-18, after "Year in
// LoL"). Only the stored games count; the Practice Tool doesn't (no opponents). No DOM; window and
// tests.
(function (root) {
  const node = typeof module !== 'undefined' && module.exports;
  const St = node ? require('./stats.js') : root.Stats;
  const PM = node ? require('./perfmath.js') : root.PerfMath;

  // what the modes can be compared by
  const METRICS = ['n', 'hours', 'k', 'dmg'];

  // every own account's part in the year's games (accs: puuids, none = all; remakes out)
  const parts = (games, accs, year) =>
    PM.select(games, { accs, queues: [], range: 'y' + year }).filter(x => x.g.mode !== 'PRACTICETOOL');

  // the sums of some participations: games, wins and the win rate, seconds played, kills, deaths,
  // assists and the KDA (all from stats.js aggregate), damage, gold, CS, pentakills
  function sums(rows) {
    const ag = St.aggregate(rows);
    const total = f => rows.reduce((s, x) => s + (f(x.p) || 0), 0);
    return {
      n: rows.length, wins: ag ? ag.wins : 0, winrate: ag ? ag.winrate : null, secs: ag ? ag.secs : 0,
      k: ag ? ag.k : 0, d: ag ? ag.d : 0, a: ag ? ag.a : 0, kda: ag ? ag.kda : null,
      dmg: total(p => p.dmg), gold: total(p => p.gold), cs: total(p => p.cs),
      pentas: rows.filter(x => (x.p.multi || 0) >= 5).length,
    };
  }

  // rows grouped by a key, each group's sums, most games first (ties: more wins)
  function grouped(rows, key) {
    const m = new Map();
    for (const x of rows) {
      const k = key(x);
      if (k == null) continue;
      if (!m.has(k)) m.set(k, []);
      m.get(k).push(x);
    }
    return [...m].map(([k, r]) => ({ key: k, ...sums(r) })).sort((a, b) => b.n - a.n || b.wins - a.wins);
  }

  // the year: { all: sums, games: different games, champs: the most played (top), champN: how many
  // champions, roles: the five positions (with none left out), modes: every mode by `label` }
  function year(rows, label = x => x.g.q, top = 6) {
    const champs = grouped(rows, x => x.p.champ);
    const roles = grouped(rows, x => St.role(x.g, x.p) || null);
    return {
      all: sums(rows),
      games: new Set(rows.map(x => String(x.g.id))).size,
      champs: champs.slice(0, top),
      champN: champs.length,
      roles: St.POSITIONS.map(r => roles.find(x => x.key === r) || { key: r, ...sums([]) }),
      modes: grouped(rows, label),
    };
  }

  // a mode's value for a metric (hours from seconds)
  const value = (m, metric) => (metric === 'hours' ? m.secs / 3600 : m[metric] || 0);
  // the modes sorted by a metric, largest first; modes worth nothing there left out
  const byMetric = (modes, metric) =>
    modes.map(m => ({ ...m, v: value(m, metric) })).filter(m => m.v > 0).sort((a, b) => b.v - a.v);

  const api = { METRICS, parts, sums, year, value, byMetric };
  if (node) module.exports = api;
  else root.YearMath = api;
})(typeof window !== 'undefined' ? window : this);
