// LP per game from the LP history (ui/lpgain.js) – and the badge in the match history's rows.
const test = require('node:test');
const assert = require('node:assert/strict');
const L = require('../ui/lpgain');
const { boot, P } = require('./harness');

const H = 3600000;
const flex = (lp, tier = 'DIAMOND', division = 'IV') => ({ tier, division, lp });
// three flex games an hour apart, 30 minutes each; the LP recorded 2 minutes after each ended
const games = [
  { id: 1, t: 0 * H, dur: 1800, q: 440, win: true },
  { id: 2, t: 1 * H, dur: 1800, q: 440, win: false },
  { id: 3, t: 2 * H, dur: 1800, q: 440, win: true },
];
const hist = [
  { t: -5 * H, solo: null, flex: flex(30) },
  { t: 0.55 * H, solo: null, flex: flex(52) },
  { t: 1.55 * H, solo: null, flex: flex(34) },
  { t: 2.55 * H, solo: null, flex: flex(56) },
];

test('lp: each game the change after it; the first one has no game before to vouch for its LP', () => {
  const m = L.forAccount(games, hist);
  assert.equal(m.get('1'), undefined);
  assert.equal(m.get('2'), -18);
  assert.equal(m.get('3'), 22);
});

test('lp: over a division and into Master', () => {
  const g = [{ id: 1, t: 0, dur: 1800, q: 420, win: true }, { id: 2, t: H, dur: 1800, q: 420, win: true }, { id: 3, t: 2 * H, dur: 1800, q: 420, win: true }];
  const h = [
    { t: -H, solo: flex(90, 'DIAMOND', 'II') },
    { t: 0.6 * H, solo: flex(95, 'DIAMOND', 'I') },
    { t: 1.6 * H, solo: flex(15, 'MASTER', 'I') },
    { t: 2.6 * H, solo: flex(37, 'MASTER', 'I') },
  ];
  const m = L.forAccount(g, h);
  assert.equal(m.get('2'), 20);       // Diamond I 95 -> Master 15
  assert.equal(m.get('3'), 22);
});

test('lp: unknown when Rift Switch missed a game, when it changed during a game, or does not fit the result', () => {
  // game 2's change never recorded: game 3 would show two games together
  const missed = L.forAccount(games, [hist[0], hist[1], hist[3]]);
  assert.equal(missed.get('2'), undefined);
  assert.equal(missed.get('3'), undefined);
  // game 2's change recorded while game 3 ran (Rift Switch started late)
  const late = L.forAccount(games, [hist[0], hist[1], { ...hist[2], t: 2.2 * H }, hist[3]]);
  assert.equal(late.get('3'), undefined);
  // a win that lost LP (decay)
  const wrong = L.forAccount([games[0], { ...games[1], win: true }], hist);
  assert.equal(wrong.get('2'), undefined);
  // another queue changed in between: that entry still has the old flex value
  const other = L.forAccount(games, [hist[0], hist[1], { t: 1.55 * H, solo: flex(10, 'GOLD', 'I'), flex: flex(52) }, hist[3]]);
  assert.equal(other.get('3'), undefined);
});

test('lp: remakes neither count nor cut the chain; other queues and ids as text', () => {
  const g = [games[0], { id: 9, t: 0.7 * H, dur: 200, q: 440, win: false }, games[1], { id: 5, t: 1.2 * H, dur: 1500, q: 450, win: true }];
  const m = L.forAccount(g, hist);
  assert.equal(m.get('9'), undefined);
  assert.equal(m.get('5'), undefined);
  assert.equal(m.get('2'), -18);
  assert.equal(L.forAccount([{ ...games[0], id: '1' }, { ...games[1], id: '2', q: 'flex' }], hist).get('2'), -18);
});

test('match history: the LP badge sits before the champion, only where it is known', async () => {
  const now = Date.now();
  const pl = (i, o = {}) => ({ puuid: 'x' + i, name: 'N' + i, tag: 'EUW', team: i < 5 ? 100 : 200, champ: 10 + i, pos: '', win: i < 5,
    k: 2, d: 3, a: 4, cs: 150, gold: 9000, dmg: 15000, vis: 20, lvl: 14, items: [0, 0, 0, 0, 0, 0, 0], spells: [4, 14], keystone: 0, sub: 0, ...o });
  const game = (id, t, win) => ({ id, t, dur: 1800, q: 440, mode: 'CLASSIC', remake: false, v: 3,
    players: [pl(0, { puuid: P(1), win }), ...Array.from({ length: 9 }, (_, i) => pl(i + 1, { win: i < 4 ? win : !win }))] });
  const g = [game('10', now - 4 * H, true), game('11', now - 3 * H, true), game('12', now - 2 * H, false), game('13', now - H, true)];
  g[0].q = 450;    // ARAM: no LP, but the same empty place
  const history = [
    { t: now - 9 * H, solo: null, flex: flex(30) },
    { t: now - 2.4 * H, solo: null, flex: flex(52) },
    { t: now - 1.4 * H, solo: null, flex: flex(34) },
    { t: now - 0.4 * H, solo: null, flex: flex(56) },
  ];
  const app = await boot({ replies: {
    matches: { index: g.map(x => [x.id, x.t, 440, P(1)]), waiting: 0, loadingOlder: false, clientUp: true },
    'matches-get': g,
    // League's end screen said -17 for game 12 (it wins over the LP history's -18)
    dashboard: [{ puuid: P(1), history, games: [], lp: { 12: { d: -17, q: 'RANKED_FLEX_SR', t: now } } }],
  } });
  try {
    await app.openMatches();
    await app.settle();
    const lp = id => app.$(`.mh-row[data-gid="${id}"] .mh-top > .mh-lp`);
    for (const id of ['10', '11']) {
      assert.equal(lp(id).textContent, '', 'not known: an empty place, so the champions stay in line');
      assert.ok(lp(id).nextElementSibling.classList.contains('mh-champ'));
    }
    assert.ok(lp('12').classList.contains('down'));
    assert.match(lp('12').textContent, /^17\s*LP$/);
    assert.match(lp('12').title, /after the game/);
    assert.ok(lp('13').classList.contains('up'));
    assert.match(lp('13').textContent, /22\s*LP/);
    assert.match(lp('13').title, /recorded before and after/);
    assert.ok(lp('13').nextElementSibling.classList.contains('mh-champ'), 'right before the champion');
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});
