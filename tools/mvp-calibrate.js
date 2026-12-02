// node tools/mvp-calibrate.js [data folder] – the figures behind MVP and the placement (ui/mvp.js)
// from the stored Summoner's Rift games: for every role the usual value and spread of each part, for
// every champion on a role its own usual value (few games: pulled towards the role's), then the
// quantiles of the weighted sum, then a small offset per role so that every role is first of the ten
// equally often. Won or lost plays no part. Only the OTHER players set the figures – the own accounts
// are left out (a smurf would move them), and who is first is counted in games without an own
// account. Writes ui/mvp-rules.js and prints how often each role is first, how often a loser is and
// how far the champions' average scores lie apart. Reads the data folder only.
const fs = require('fs'), path = require('path');
const UI = path.join(__dirname, '..', 'ui') + path.sep;
const St = require(UI + 'stats.js');
const Mvp = require(UI + 'mvp.js');
const DATA = process.argv[2] || path.join(process.env.APPDATA || '', 'rift-switch');
const own = new Set(Object.keys(JSON.parse(fs.readFileSync(path.join(DATA, 'matches', 'by.json'), 'utf8'))));
const NQ = 40;
// a champion needs this many games on a role; the role's usual value counts like CHAMP_PULL games more
const CHAMP_MIN = 20, CHAMP_PULL = 25;

// every full Summoner's Rift game once: ten players with their details, 15 minutes or more
const games = new Map();
for (const f of [path.join(DATA, 'matches', 'games.jsonl'), path.join(DATA, 'matches-others', 'games.jsonl')]) {
  if (!fs.existsSync(f)) continue;
  for (const l of fs.readFileSync(f, 'utf8').split('\n')) {
    if (!l.trim()) continue;
    let g; try { g = JSON.parse(l); } catch { continue; }
    if (!g || g.lite || g.mode !== 'CLASSIC' || St.isRemake(g) || (g.dur || 0) < 900) continue;
    if (!g.players || g.players.length !== 10 || !g.players.every(p => p.x && Number.isFinite(p.k))) continue;
    if (!games.has(String(g.id))) games.set(String(g.id), g);
  }
}
const sets = [];
for (const g of games.values()) {
  const rows = Mvp.features(g);
  if (rows) sets.push({ g, rows: rows.map((x, i) => ({ ...x, own: own.has(g.players[i].puuid) })) });
}
const others = sets.flatMap(s => s.rows).filter(x => !x.own);
const roles = St.POSITIONS;
const sig = v => +v.toPrecision(4);
const mean = v => v.reduce((s, a) => s + a, 0) / v.length;
const values = (rows, f) => rows.map(x => x[f]).filter(x => x != null);

// 1. the usual value and spread of every part, per role – and the usual value per champion
const norm = {}, champ = {};
for (const r of roles) {
  const rows = others.filter(x => x.role === r);
  norm[r] = {}; champ[r] = {};
  for (const f of Mvp.FEAT) {
    const v = values(rows, f), m = mean(v);
    norm[r][f] = [sig(m), sig(Math.sqrt(mean(v.map(a => (a - m) ** 2))) || 1)];
  }
  const by = new Map();
  for (const x of rows) { if (!by.has(x.champ)) by.set(x.champ, []); by.get(x.champ).push(x); }
  for (const [id, xs] of by) {
    if (!id || xs.length < CHAMP_MIN) continue;
    champ[r][id] = Mvp.FEAT.map(f => {
      const v = values(xs, f);
      return v.length ? +((v.length * mean(v) + CHAMP_PULL * norm[r][f][0]) / (v.length + CHAMP_PULL)).toPrecision(3) : null;
    });
  }
}
// 2. the quantiles of the weighted sum
const quant = {};
for (const r of roles) {
  const v = others.filter(x => x.role === r).map(x => Mvp.raw(x, { norm, champ })).sort((a, b) => a - b);
  quant[r] = Array.from({ length: NQ + 1 }, (_, i) => +v[Math.round((i / NQ) * (v.length - 1))].toFixed(4));
}
// 3. the offset per role: first of the ten equally often (in the games without an own account)
const plain = sets.filter(s => !s.rows.some(x => x.own));
const base = plain.map(s => Mvp.scoreRows(s.rows, { norm, champ, quant }));
function firsts(offset) {
  const n = Object.fromEntries(roles.map(r => [r, 0]));
  let lost = 0;
  plain.forEach(({ rows }, j) => {
    const s = i => base[j][i] + offset[rows[i].role];
    let b = 0;
    for (let i = 1; i < rows.length; i++) if (s(i) > s(b)) b = i;
    n[rows[b].role]++;
    if (!rows[b].win) lost++;
  });
  return { n, lost };
}
const offset = Object.fromEntries(roles.map(r => [r, 0]));
const pct = v => `${(100 * v / plain.length).toFixed(1)} %`;
const pc = o => roles.map(r => `${r} ${pct(o[r])}`).join(', ');
const before = firsts(offset);
for (let it = 0; it < 60; it++) {
  const { n } = firsts(offset);
  for (const r of roles) offset[r] += 0.6 * (0.2 - n[r] / plain.length);
}
for (const r of roles) offset[r] = +offset[r].toFixed(3);
const after = firsts(offset);
console.log(`${sets.length} Summoner's Rift games, ${others.length} player games of other players, ${plain.length} games without an own account`);
console.log(`first of the ten, without the offsets: ${pc(before.n)}`);
console.log(`with them: ${pc(after.n)}; a player of the losing team: ${pct(after.lost)}`);
const avg = new Map();
plain.forEach(({ rows }, j) => rows.forEach((x, i) => {
  const k = x.role + x.champ;
  if (!avg.has(k)) avg.set(k, []);
  avg.get(k).push(Mvp.RATE.mid + Mvp.RATE.per * (base[j][i] + offset[x.role]));
}));
const avgs = [...avg.values()].filter(v => v.length >= 60).map(mean);
if (avgs.length) console.log(`average score of ${avgs.length} champions on a role: ${Math.min(...avgs).toFixed(1)} to ${Math.max(...avgs).toFixed(1)}`);

const day = new Date().toISOString().slice(0, 10);
const out = `// Generated by tools/mvp-calibrate.js on ${day} from ${sets.length} Summoner's Rift games
// (${others.length} player games of other players) – don't edit by hand, run the tool again.
// ui/mvp.js explains the figures: norm = the usual value and spread of each part per role, champ =
// the usual values of a champion on a role (in the order of FEAT), quant = the quantiles of the
// weighted sum, offset = per role, so that every role is first equally often.
(function (root) {
  const R = ${JSON.stringify({ games: sets.length, norm, champ, quant, offset })};
  if (typeof module !== 'undefined' && module.exports) module.exports = R;
  else root.MvpRules = R;
})(typeof window !== 'undefined' ? window : this);
`;
fs.writeFileSync(path.join(__dirname, '..', 'ui', 'mvp-rules.js'), out);
console.log('ui/mvp-rules.js written');
