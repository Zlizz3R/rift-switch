// Key figures in one place (ui/stats.js) – and the match history summary built on it.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const St = require('../ui/stats');
const MF = require('../ui/matchfilter');
const GAMES = require('./fixtures/stat-games');

const p = (o) => ({ puuid: 'me', team: 100, k: 0, d: 0, a: 0, cs: 0, dmg: 0, vis: 0, win: true, ...o });
const g = (players, o = {}) => ({ id: o.id || '1', t: 1, dur: 1800, q: 420, owners: o.owners || ['me'], players, ...o });

test('the summary gives the same numbers as before stats.js (snapshot)', () => {
  const s = MF.summarize(GAMES, 1000);
  const strip = (x) => x && { id: x.g.id };
  const now = { ...s, records: Object.fromEntries(Object.entries(s.records).map(([k, v]) => [k, strip(v)])) };
  const before = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'summary-before.json'), 'utf8'));
  assert.deepEqual(JSON.parse(JSON.stringify(now)), before);
});

test('no games: nothing, not zeros', () => {
  assert.equal(St.aggregate([]), null);
  assert.equal(St.aggregate(St.byGame([])), null);
  assert.equal(MF.summarize([]), null);
  assert.equal(St.winPct(0, 0), null);
});

test('KDA = (K + A) / max(1, D); 0 deaths is "perfect", not infinite', () => {
  assert.equal(St.kda(4, 2, 6), 5);
  assert.equal(St.kda(4, 0, 6), 10);
  const one = St.perGame(g([p({ k: 4, d: 0, a: 6 }), p({ puuid: 'x', k: 1 })]), p({ k: 4, d: 0, a: 6 }));
  assert.equal(one.perfect, true);
  assert.equal(one.kda, 10);
  // over several games: the sums
  const ag = St.aggregate(St.byGame([g([p({ k: 2, d: 1, a: 2 })], { id: 'a' }), g([p({ k: 4, d: 3, a: 0 })], { id: 'b' })]));
  assert.equal(ag.kda, 2);
  assert.deepEqual(ag.avg, { k: 3, d: 2, a: 1 });
});

test('missing team kills: KP is unknown (null), never 0 %, and left out of the average', () => {
  const noKills = g([p({ k: 0, a: 0 }), p({ puuid: 'x', k: 0 })], { id: 'a' });
  assert.equal(St.kp(noKills, noKills.players[0]), null);
  const withKills = g([p({ k: 2, a: 1 }), p({ puuid: 'x', k: 4 })], { id: 'b' });
  assert.equal(St.kp(withKills, withKills.players[0]), 0.5);
  const ag = St.aggregate(St.byGame([noKills, withKills]));
  assert.equal(ag.kp, 0.5);
  assert.equal(ag.kpN, 1);
  // vision missing in a game: averaged over the games that have it
  const noVis = g([p({ vis: undefined })], { id: 'c' });
  assert.equal(St.visMin(noVis, noVis.players[0]), null);
});

test('remakes count nowhere', () => {
  const remake = g([p({ k: 9 })], { id: 'r', dur: 200 });
  const flagged = g([p({ k: 9 })], { id: 'f', remake: true });
  const real = g([p({ k: 1, d: 1 })], { id: 'ok' });
  assert.equal(St.isRemake(remake), true);
  assert.equal(St.byGame([remake, flagged, real]).length, 1);
  assert.equal(St.aggregate(St.byGame([remake, real])).k, 1);
});

test('one game, two own accounts: once as a game, twice as performance', () => {
  const both = g([p({ puuid: 'o1', k: 2, d: 1 }), p({ puuid: 'o2', k: 6, d: 1 }), p({ puuid: 'x', team: 200, win: false })], { id: 'duo', owners: ['o1', 'o2'] });
  const solo = g([p({ puuid: 'o1', k: 4, d: 2 })], { id: 'solo', owners: ['o1'] });
  const games = St.byGame([both, solo]);
  assert.equal(games.length, 2);                      // each game once (its first own account)
  const parts = St.byParticipation([both, solo]);
  assert.equal(parts.length, 3);                      // every own account's part
  const ag = St.aggregate(parts);
  assert.equal(ag.n, 3);
  assert.equal(ag.games, 2);                          // still two games
  assert.equal(ag.k, 12);
  // grouped per account
  const by = St.groupBy(parts, (x) => x.p.puuid);
  assert.equal(by.get('o1').n, 2);
  assert.equal(by.get('o2').k, 6);
});

test('damage share and per-minute figures', () => {
  const x = g([p({ dmg: 3000, cs: 240, vis: 30 }), p({ puuid: 'y', dmg: 1000 }), p({ puuid: 'e', team: 200, dmg: 9000 })], { dur: 1800 });
  const s = St.perGame(x, x.players[0]);
  assert.equal(s.dmgShare, 0.75);
  assert.equal(s.csMin, 8);
  assert.equal(s.dmgMin, 100);
  assert.equal(s.visMin, 1);
});

test('a lite game (one player from a match list): no team figures, Riot\'s position, no lane opponent', () => {
  const p = { puuid: 'a', team: 100, k: 4, d: 2, a: 6, cs: 180, dmg: 15000, pos: 'mid', spells: [4, 14], win: true };
  const g = { id: '1', dur: 1800, q: 420, mode: 'CLASSIC', lite: true, players: [p] };
  const Stats = St;
  const x = Stats.perGame(g, p);
  assert.equal(x.kp, null);
  assert.equal(x.dmgShare, null);
  assert.equal(Stats.role(g, p), 'mid');
  assert.equal(Stats.role(g, { ...p, spells: [11, 4] }), 'jungle');
  assert.equal(Stats.laneOpponent(g, p), null);
});

test('the window\'s store: a game packed small reads the same (places, series per minute, kills, Riot IDs)', () => {
  const players = Array.from({ length: 10 }, (_, i) => ({ puuid: 'p' + i, name: 'Name', tag: 'EUW', team: i < 5 ? 100 : 200, k: 1, d: 1, a: 1 }));
  const series = f => Array.from({ length: 11 }, (_, m) => players.map((_, i) => f(m, i)));
  const g = { id: 'x', dur: 600, players, at: series((m, i) => (i === 3 && m === 4 ? null : [m * 10 + i, 140 - m])),
    // gold past 32,767 needs 32 bits; CS fits in 16
    gold: series((m, i) => 500 + m * 4000 + i), xp: series((m, i) => m * 300 + i), csm: series((m, i) => m * 7 + i), jcs: series((m, i) => (i === 1 ? m * 5 : 0)),
    kills: [[90, 0, 5, [], 70, 70], [130, 1, 6, [2, 3], 30, 20], [200, -1, 7, [9]]] };
  const plain = JSON.parse(JSON.stringify(g));
  const p = St.packGame(g);
  assert.ok(!Array.isArray(p.at), 'the places are one typed array');
  for (let m = 0; m < 11; m++) for (let i = 0; i < 10; i++) assert.deepEqual(St.posAt(p, m, i), St.posAt(plain, m, i));
  assert.equal(St.posAt(p, 4, 3), null);
  assert.equal(St.posAt(p, 11, 0), null, 'past the end');
  assert.deepEqual(St.placeAt(p, 2, 150), St.placeAt(plain, 2, 150));
  // the series: one typed array each, the same values, null past the end
  assert.ok(p.gold.d instanceof Int32Array && p.csm.d instanceof Int16Array && p.jcs.d instanceof Int16Array);
  for (const key of ['gold', 'xp', 'csm', 'jcs']) {
    assert.equal(St.mins(p[key]), St.mins(plain[key]));
    for (let m = -1; m < 12; m++) for (let i = -1; i < 11; i++) assert.equal(St.val(p[key], m, i), St.val(plain[key], m, i), `${key} ${m} ${i}`);
    assert.deepEqual(St.col(p[key], 4), St.col(plain[key], 4));
  }
  assert.equal(St.val(p.gold, 10, 9), 40509);
  assert.equal(St.val(p.gold, 11, 0), null);
  assert.equal(St.mins(undefined), 0);
  // the kills: the same in order, the assists as bits, no place → null
  const list = gm => { const out = []; St.eachKill(gm, (...k) => { out.push(k); }); return out; };
  assert.ok(p.kills.d instanceof Int16Array, 'ten players: 16 bits are enough');
  assert.deepEqual(list(p), list(plain));
  // Arena: 16 players – the assists need more than 16 bits
  const arena = Array.from({ length: 16 }, (_, i) => ({ puuid: 'a' + i, team: 100 + i }));
  const ak = St.packGame({ id: 'ar', players: arena, kills: [[60, 0, 1, [15], 5, 6], [70, 2, 3, []]] });
  assert.ok(ak.kills.d instanceof Int32Array);
  assert.deepEqual(list(ak), [[60, 0, 1, 1 << 15, 5, 6], [70, 2, 3, 0, null, null]]);
  assert.deepEqual(list(p)[1], [130, 1, 6, (1 << 2) | (1 << 3), 30, 20]);
  assert.deepEqual(list(p)[2], [200, -1, 7, 1 << 9, null, null]);
  assert.ok(St.helped(list(p)[1][3], 3) && !St.helped(list(p)[1][3], 1) && !St.helped(list(p)[1][3], -1));
  assert.equal(St.nHelp(list(p)[1][3]), 2);
  assert.equal(St.countKills(p, (s, by) => by >= 0), 2);
  assert.ok(St.someKill(p, (s, by, v, h, x) => x == null) && !St.someKill(p, s => s > 999));
  assert.deepEqual(St.firstKill(p), { s: 90, by: 0, victim: 5, help: 0 });
  assert.equal(St.packGame(p), p, 'once is enough');
  assert.equal(St.packGame({ id: 'y', players: [] }).id, 'y', 'a game without places');
  // what isn't whole numbers stays as it is (read the same way)
  const odd = St.packGame({ id: 'z', players, gold: [players.map(() => 1.5)], kills: [[1.5, 0, 5, []]] });
  assert.ok(Array.isArray(odd.gold) && Array.isArray(odd.kills));
  assert.equal(St.val(odd.gold, 0, 2), 1.5);
  assert.ok(St.hasKills(odd) && !St.hasKills({ players }) && !St.hasKills(null));
});

test('positions: the draft order and the mid quest\'s boots beat the timeline\'s guess; Smite and support items beat the order', () => {
  // the Flex game of 26.11.2026: the timeline said Lux (tier-3 boots, Teleport, listed third) was top and Mordekaiser jungle
  const q = (team, champ, pos, spells, items, cs) => p({ puuid: `${team}-${champ}`, team, champ, pos, spells, items, cs });
  const blue = [q(100, 83, 'jungle', [4, 12], [3009], 356), q(100, 102, 'jungle', [6, 11], [], 328), q(100, 518, 'mid', [4, 14], [], 183),
    q(100, 777, 'bot', [4, 3], [], 269), q(100, 143, 'support', [4, 14], [3871], 56)];
  const red = [q(200, 82, 'jungle', [14, 4], [3047], 303), q(200, 11, 'jungle', [4, 11], [], 221), q(200, 99, 'top', [4, 12], [3175], 298),
    q(200, 81, 'bot', [21, 4], [], 296), q(200, 7, 'mid', [4, 14], [3871], 45)];
  const game = { mode: 'CLASSIC', q: 440, players: [...blue, ...red] };
  const at = c => St.role(game, game.players.find(x => x.champ === c));
  assert.deepEqual([82, 11, 99, 81, 7].map(at), ['top', 'jungle', 'mid', 'bot', 'support']);
  assert.deepEqual([83, 102, 518, 777, 143].map(at), ['top', 'jungle', 'mid', 'bot', 'support']);
  // a swap: the jungler (Smite) listed in the mid slot, the mid player (boots) in the jungle slot
  const sw = [q(100, 1, 'top', [4, 12], [], 200), q(100, 2, 'mid', [4, 14], [3170], 220), q(100, 3, 'jungle', [4, 11], [], 180),
    q(100, 4, 'bot', [4, 21], [], 230), q(100, 5, 'support', [4, 3], [3877], 30)];
  const swap = { mode: 'CLASSIC', q: 420, players: [...sw, ...red.map(x => ({ ...x }))] };
  assert.deepEqual(sw.map(x => St.role(swap, x)), ['top', 'mid', 'jungle', 'bot', 'support']);
  // a lite game: tier-3 boots = mid, whatever the timeline said
  assert.equal(St.role({ mode: 'CLASSIC', lite: true, players: [] }, q(100, 99, 'top', [4, 12], [3175], 0)), 'mid');
});

test('positions: the role quest\'s item is certain – against every other sign', () => {
  const q = (team, champ, pos, spells, items, cs, rq) => ({ ...p({ puuid: `${team}-${champ}`, team, champ, pos, spells, items, cs }), rq });
  // everything says the listed order – the quest items say otherwise: the "jungler" with Smite is
  // top (Teleport quest), the support item holder is bot (boots in the quest slot) …
  const blue = [q(100, 1, 'top', [4, 12], [], 200, 1209), q(100, 2, 'jungle', [4, 11], [], 180, 1220), q(100, 3, 'mid', [4, 14], [], 220, 2055),
    q(100, 4, 'bot', [4, 21], [], 230, 1206), q(100, 5, 'support', [4, 3], [3877], 30, 3158)];
  const red = [1, 2, 3, 4, 5].map((c, i) => q(200, 10 + c, ['top', 'jungle', 'mid', 'bot', 'support'][i], [4, i === 1 ? 11 : 14], [], 200 - i * 30));
  const game = { mode: 'CLASSIC', q: 420, players: [...blue, ...red] };
  assert.deepEqual(blue.map(x => St.role(game, x)), ['jungle', 'top', 'support', 'mid', 'bot']);
  // a lite game too
  assert.equal(St.role({ mode: 'CLASSIC', lite: true, players: [] }, q(100, 1, 'top', [4, 11], [], 0, 1202)), 'bot');
});

test("activity and the account's records: streaks, the busiest day, sessions, the best day, the longest break", () => {
  const H = 3600000, at = (d, h, m = 0) => new Date(2026, 10, d, h, m).getTime();
  // [day of November, hour, minute, win]
  const plan = [[2, 20, 0, true], [2, 20, 35, true], [2, 21, 10, true], [2, 23, 0, false], // 3 in a session, then a break
    [3, 18, 0, true], [3, 18, 40, false], [3, 19, 20, false], [3, 20, 0, false], [3, 20, 40, true], // 5 in a session
    [10, 20, 5, true], [10, 20, 40, true]];
  const games = plan.map(([d, h, m, win], i) => g([p({ win })], { id: 'g' + i, t: at(d, h, m), dur: 1800 }));
  games.push(g([p({ win: false })], { id: 'remake', t: at(10, 22), dur: 120, remake: true }));
  const a = MF.activity(games);
  assert.equal(a.days, 3);
  assert.equal(a.busyHour, 20, '20:00 – 21:00: six games');
  assert.equal(a.wd[1], 4, 'Monday, 2 November');
  const r = a.records;
  assert.deepEqual([r.winStreak.n, r.winStreak.ids], [3, ['g0', 'g1', 'g2']]);
  assert.deepEqual([r.lossStreak.n, r.lossStreak.ids], [3, ['g5', 'g6', 'g7']]);
  assert.deepEqual([r.mostInDay.n, r.mostInDay.w, r.mostInDay.l], [5, 2, 3]);
  // 18:00 to 21:10: five games, 30 minutes each with 10 minutes between
  assert.deepEqual([r.session.n, r.session.sec, r.session.ids[0]], [5, 3 * H / 1000 + 10 * 60, 'g4']);
  assert.deepEqual([r.bestDay.w, r.bestDay.l, r.bestDay.ids.length], [3, 1, 4]);
  assert.deepEqual([r.longestBreak.days, r.longestBreak.ids], [6, ['g8', 'g9']], 'no game from the 4th to the 9th');
  // too little: nothing
  assert.equal(MF.activity(games.slice(0, 1)), null);
  assert.equal(MF.activity([games[0], games[1]]).records.lossStreak, undefined);
});
