// Overview → Year, the maths (ui/yearmath.js): which games count, the sums, the champions, the roles,
// the modes by each figure.
const test = require('node:test');
const assert = require('node:assert/strict');
const YM = require('../ui/yearmath');

const POS = ['top', 'jungle', 'mid', 'bot', 'support'];
function player(team, i, o = {}) {
  return { puuid: `${team}-${i}`, team, champ: 100 + i, pos: POS[i], win: team === 100, k: 3, d: 2, a: 5, cs: i === 4 ? 30 : 200, dmg: 20000, gold: 10000, vis: 25,
    spells: i === 1 ? [11, 4] : [4, 14], items: i === 4 ? [3877] : [], ...o };
}
let nextId = 1;
function game({ q = 420, t = Date.UTC(2026, 5, 1), dur = 1800, mode = 'CLASSIC', me = {}, meAt = 2 } = {}) {
  const players = [...POS.map((_, i) => player(100, i)), ...POS.map((_, i) => player(200, i))];
  players[meAt] = { ...players[meAt], puuid: 'me', ...me };
  return { id: String(nextId++), t, dur, q, mode, owners: [players[meAt].puuid], players };
}

test('year: only that year, every queue, no remakes and no Practice Tool', () => {
  const games = [
    game(), game({ q: 450, mode: 'ARAM' }), game({ q: 0, mode: 'PRACTICETOOL' }), game({ dur: 200 }),
    game({ t: Date.UTC(2025, 5, 1) }), game({ me: { puuid: 'other' } }),
  ];
  assert.equal(YM.parts(games, ['me'], 2026).length, 2);
  assert.equal(YM.parts(games, ['me'], 2025).length, 1);
  assert.equal(YM.parts(games, [], 2026).length, 3, 'no accounts chosen: every own account (the other one too)');
});

test('year: sums, the champions played most, the roles in their order, the modes by each figure', () => {
  const games = [
    game({ me: { champ: 1, k: 10, d: 0, a: 0, multi: 5, win: true } }),
    game({ me: { champ: 1, k: 2, d: 4, a: 6, win: false, multi: 2 } }),
    game({ me: { champ: 2, k: 1, d: 1, a: 1 }, meAt: 0, q: 440 }),
    game({ me: { champ: 3, k: 20, d: 5, a: 30, dmg: 90000 }, q: 450, mode: 'ARAM', dur: 1200 }),
  ];
  const y = YM.year(YM.parts(games, ['me'], 2026), x => String(x.g.q), 2);
  assert.equal(y.games, 4);
  assert.deepEqual([y.all.n, y.all.wins, y.all.k, y.all.d, y.all.a, y.all.pentas, y.all.secs], [4, 3, 33, 10, 37, 1, 1800 * 3 + 1200]);
  assert.equal(y.all.dmg, 20000 * 3 + 90000);
  assert.equal(y.champN, 3);
  assert.deepEqual(y.champs.map(c => [c.key, c.n, c.wins, c.k]), [[1, 2, 1, 12], [2, 1, 1, 1]], 'the top two, most games first');
  // ARAM has no position; all five roles always, in their order
  assert.deepEqual(y.roles.map(r => [r.key, r.n]), [['top', 1], ['jungle', 0], ['mid', 2], ['bot', 0], ['support', 0]]);
  assert.equal(y.roles[2].winrate, 0.5);
  assert.deepEqual(y.modes.map(m => [m.key, m.n]), [['420', 2], ['440', 1], ['450', 1]]);
  // by kills ARAM leads; by hours Solo/Duo; a mode worth nothing is left out
  assert.deepEqual(YM.byMetric(y.modes, 'k').map(m => m.key), ['450', '420', '440']);
  assert.deepEqual(YM.byMetric(y.modes, 'hours').map(m => [m.key, m.v]), [['420', 1], ['440', 0.5], ['450', 1200 / 3600]]);
  assert.deepEqual(YM.byMetric([{ key: 'x', n: 1, k: 0 }], 'k'), []);
});
