// Key Numbers (ui/keynums.js): the record games of one mode – the best for every figure.
const test = require('node:test');
const assert = require('node:assert/strict');
const K = require('../ui/keynums');
const St = require('../ui/stats');

const POS = ['top', 'jungle', 'mid', 'bot', 'support'];
// a Summoner's Rift game: the own player (index 0, "me") with some figures, nine others
function game(id, me = {}, over = {}) {
  const players = Array.from({ length: 10 }, (_, i) => ({ puuid: i === 0 ? 'me' : 'o' + i, team: i < 5 ? 100 : 200, champ: i + 1, pos: POS[i % 5],
    k: 2, d: 3, a: 4, cs: 150, gold: 9000, dmg: 15000, vis: 20, win: i < 5, spells: i % 5 === 1 ? [11, 4] : [4, 14], items: i % 5 === 4 ? [3877] : [],
    x: { taken: 12000 } }));
  players[0] = { ...players[0], ...me, x: { ...players[0].x, ...(me.x || {}) } };
  return { id: String(id), t: 1000 * id, dur: 1800, q: 420, mode: 'CLASSIC', players, owners: ['me'], ...over };
}
const rows = games => St.byGame(games);
const byId = list => Object.fromEntries(list.map(x => [x.id, x]));

test('key numbers: the best game for every figure, eight marked to show at once', () => {
  const games = [
    game(1, { k: 15, dmg: 40000, x: { alive: 1500, dead: 30, spree: 9 } }),
    // no death: alive the whole game (Riot says 0 or anything there)
    game(2, { k: 3, d: 0, a: 10, vis: 70, x: { alive: 0, dead: 0 } }, { dur: 1300 }),
    game(3, { k: 1, d: 9, a: 0, dmg: 4000, win: false }, { dur: 2700 }),
  ];
  const r = byId(K.records(rows(games), 'sr'));
  assert.equal(r.kills.g.id, '1');
  assert.equal(r.kills.v, 15);
  assert.equal(r.kda.g.id, '2', 'no death: perfect, above every KDA');
  assert.equal(r.vis.g.id, '2');
  assert.equal(r.alive.v, 1500);
  assert.ok(!r.aliveShort, 'no "shortest longest stretch" any more');
  assert.equal(r.firstDeath, undefined, 'no deaths stored with a time');
  assert.equal(r.dead.g.id, '2', 'no time dead at all');
  assert.equal(r.deaths.g.id, '3');
  assert.equal(r.leastDmg.g.id, '3');
  assert.equal(r.long.g.id, '3');
  assert.equal(r.short.g.id, '2');
  assert.equal(r.shortWin.g.id, '2');
  assert.equal(r.spree.v, 9);
  // the eight shown at once
  const defs = K.records(rows(games), 'sr').filter(x => x.def).map(x => x.id);
  assert.deepEqual(defs, ['score', 'kills', 'kda', 'dmg', 'csMin', 'vis', 'alive'], 'no lane stomp without a timeline');
  // another player: nothing that shows them up
  const others = byId(K.records(rows(games), 'sr', { others: true }));
  assert.ok(!others.deaths && !others.leastDmg && !others.firstDeath && others.kills);
  // a Summoner's Rift record isn't one in ARAM
  assert.ok(!byId(K.records(rows(games.map(g => ({ ...g, q: 450, mode: 'ARAM' }))), 'aram')).vis);
  // Swiftplay has the Rift's records, ARAM: Mayhem the ARAM ones, a mode nobody knows the common ones
  assert.ok(byId(K.records(rows(games), 'SWIFTPLAY')).vis);
  const mayhem = byId(K.records(rows(games), 'KIWI'));
  assert.ok(mayhem.kills && mayhem.csMin && !mayhem.vis);
  const odd = byId(K.records(rows(games), 'STRAWBERRY'));
  assert.ok(odd.kills && !odd.csMin && !odd.vis);
});

test('key numbers: lane stomp, CS lead and the comeback come from the timeline', () => {
  const g = game(4);
  // gold per minute: me (0) far ahead of my lane opponent (5, the enemy top) at 15; my team 3,000 behind at 8, then won
  g.gold = Array.from({ length: 20 }, (_, m) => g.players.map((p, i) => (i === 0 ? 500 * m + (m >= 15 ? 4000 : 0) : i < 5 ? (m === 8 ? 400 * m - 750 : 400 * m) : 400 * m)));
  g.csm = Array.from({ length: 20 }, (_, m) => g.players.map((p, i) => (i === 0 ? 9 * m : 7 * m)));
  // kills: [seconds, killer, victim, assists] – me (0) dies at 2:10 and 7:00, kills at 4:00
  g.kills = [[130, 5, 0, []], [240, 0, 6, []], [420, 7, 0, []]];
  const r = byId(K.records(rows([g]), 'sr'));
  assert.equal(r.firstDeath.v, 130);
  assert.equal(r.firstKill.v, 240);
  assert.equal(r.stomp.v, 500 * 15 + 4000 - 400 * 15);
  assert.equal(r.csLead.v, 20);
  assert.ok(r.comeback && r.comeback.v > 0);
});
