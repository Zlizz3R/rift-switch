// MVP and the placement (ui/mvp.js with the figures of ui/mvp-rules.js).
const test = require('node:test');
const assert = require('node:assert/strict');
const Mvp = require('../ui/mvp');
const R = require('../ui/mvp-rules');

// a Summoner's Rift game: per team top, jungle (smite), mid, bot, support (support item); o: changes
const ROLES = ['top', 'jungle', 'mid', 'bot', 'support'];
const base = { top: { k: 4, d: 4, a: 4, cs: 220, dmg: 20000, vis: 20, gold: 11000 }, jungle: { k: 5, d: 4, a: 7, cs: 170, dmg: 16000, vis: 25, gold: 11000 },
  mid: { k: 6, d: 4, a: 5, cs: 230, dmg: 22000, vis: 18, gold: 11500 }, bot: { k: 7, d: 4, a: 5, cs: 250, dmg: 23000, vis: 15, gold: 12500 },
  support: { k: 1, d: 5, a: 12, cs: 30, dmg: 8000, vis: 70, gold: 7500 } };
function game(o = {}, extra = {}) {
  const players = [];
  for (const team of [100, 200]) for (const r of ROLES) {
    const id = `${team}-${r}`;
    players.push({ puuid: id, name: id, team, win: team === 100, pos: r, spells: r === 'jungle' ? [4, 11] : [4, 14], items: r === 'support' ? [3870] : [1055],
      ...base[r], x: { taken: 20000, mitig: 15000, obj: r === 'jungle' ? 20000 : 4000, cc: 20 }, ...(o[id] || {}) });
  }
  return { id: '1', t: 1, dur: 1800, q: 420, mode: 'CLASSIC', players, ...extra };
}
const at = (g, id) => g.players.findIndex(p => p.puuid === id);

test('the figures: every role, every part, quantiles in order, small offsets, usual values per champion', () => {
  for (const k of ROLES) {
    for (const f of Mvp.FEAT) assert.ok(R.norm[k][f] && R.norm[k][f][1] > 0, `${k} ${f}`);
    const q = R.quant[k];
    assert.ok(q.every((v, i) => !i || v >= q[i - 1]), k);
    const ch = Object.values(R.champ[k]);
    assert.ok(ch.length > 20 && ch.every(a => a.length === Mvp.FEAT.length), k + ': champions');
  }
  for (const r of ROLES) assert.ok(Math.abs(R.offset[r]) < 0.3, r);
});

test('more kills and kill participation beat a better KDA (the Yorick game)', () => {
  // top 5/2/10 against mid 17/6/7 in the same won team, both with ~29k damage
  const g = game({ '100-top': { k: 5, d: 2, a: 10, cs: 300, dmg: 28000, gold: 15000 }, '100-mid': { k: 17, d: 6, a: 7, dmg: 29800, gold: 17800 },
    '100-jungle': { k: 9, d: 1, a: 23 }, '100-bot': { k: 10, d: 6, a: 6 }, '100-support': { k: 0, d: 5, a: 18 } });
  const pl = Mvp.placements(g);
  assert.ok(pl.place(at(g, '100-mid')) < pl.place(at(g, '100-top')));
});

test('a support can be MVP: vision, kill participation, few deaths', () => {
  const g = game({ '100-support': { k: 2, d: 1, a: 22, vis: 120 } });
  assert.equal(Mvp.placements(g).mvp, at(g, '100-support'));
});

test('won or lost plays no part: the same game with the result turned round gives the same scores', () => {
  const g = game({ '100-mid': { k: 12, d: 2, a: 9 }, '200-bot': { k: 1, d: 9, a: 2 } });
  const turned = { ...g, players: g.players.map(p => ({ ...p, win: !p.win })) };
  const a = Mvp.placements(g), b = Mvp.placements(turned);
  for (let i = 0; i < 10; i++) { assert.equal(a.rating(i), b.rating(i)); assert.equal(a.place(i), b.place(i)); }
  // only the titles change: the one who was MVP is the best loser then, with the same place and score
  assert.equal(b.ace, a.mvp);
  assert.equal(b.mvp, a.ace);
});

test('a champion is measured by what is usual for it: a support\'s damage', () => {
  // the same figures on Senna (a lot of damage is usual) and on Thresh (it is not)
  const on = champ => { const g = game({ '200-support': { champ, k: 2, d: 6, a: 14, dmg: 20000 } }); return Mvp.placements(g).rating(at(g, '200-support')); };
  assert.ok(R.champ.support[235] && R.champ.support[412]);
  assert.ok(on(412) > on(235));
});

test('the Senna game: a 2/8/17 damage support of the beaten team is not first, the winner\'s 1/6/13 Thresh not next to last', () => {
  const P = (team, pos, champ, k, d, a, dmg, gold, cs, vis, taken, mitig, obj, cc) => ({ puuid: `${team}-${pos}`, team, win: team === 100, pos, champ, k, d, a, dmg, gold, cs, vis,
    spells: pos === 'jungle' ? [4, 11] : [4, 14], items: pos === 'support' ? [3870] : [1055], x: { taken, mitig, obj, cc } });
  const g = { id: '2', t: 1, dur: 1567, q: 440, mode: 'CLASSIC', players: [
    P(100, 'top', 420, 5, 5, 3, 18503, 13518, 263, 15, 35491, 37040, 27051, 3), P(100, 'jungle', 35, 11, 3, 7, 20283, 12528, 210, 17, 21006, 12169, 14612, 30),
    P(100, 'mid', 805, 13, 5, 8, 31987, 12347, 113, 18, 28636, 17486, 9174, 15), P(100, 'bot', 51, 9, 3, 9, 30742, 14464, 221, 25, 16465, 9835, 13901, 14),
    P(100, 'support', 412, 1, 6, 13, 5388, 7213, 15, 64, 18326, 23459, 945, 26),
    P(200, 'top', 24, 2, 7, 6, 10507, 7879, 106, 16, 23022, 20820, 4373, 17), P(200, 'jungle', 950, 10, 6, 3, 15181, 12605, 131, 17, 27484, 17396, 23089, 3),
    P(200, 'mid', 112, 2, 11, 10, 20368, 9348, 189, 15, 21962, 13088, 0, 25), P(200, 'bot', 81, 6, 7, 6, 22393, 12675, 203, 7, 22779, 11407, 6889, 2),
    P(200, 'support', 235, 2, 8, 17, 22971, 9119, 32, 70, 26775, 11587, 0, 36)] };
  const pl = Mvp.placements(g), n = id => pl.place(at(g, id));
  assert.equal(n('100-bot'), 1, 'Caitlyn 9/3/9');
  assert.ok(n('100-mid') < n('200-support'), 'Locke 13/5/8 before Senna');
  assert.ok(n('100-support') < 9);
  assert.ok(pl.rating(at(g, '200-support')) - pl.rating(at(g, '100-support')) < 1.5, 'the two supports close together');
});

test('kill participation is set against the kills of both teams', () => {
  // 100: 23 kills, the support in on 13 of them – the others with as many kills, then with twice as many
  const even = game(), behind = game(Object.fromEntries(ROLES.map(r => [`200-${r}`, { k: base[r].k * 2 }])));
  const kp = g => Mvp.features(g)[at(g, '100-support')].kp;
  assert.ok(Math.abs(kp(even) - 13 / 23) < 1e-9, 'an even game: the plain share');
  assert.ok(Math.abs(kp(behind) - 13 / ((23 + 34.5) / 2)) < 1e-9, 'a beaten team: a smaller one');
});

test('crowd control counts for a support', () => {
  const on = cc => { const g = game({ '100-support': { x: { taken: 20000, mitig: 15000, obj: 4000, cc } } }); return Mvp.placements(g).rating(at(g, '100-support')); };
  assert.ok(on(70) - on(20) > 0.5);
});

test('a loser with the best score: MVP is still the best winner, the loser keeps place 1', () => {
  const g = game({ '200-mid': { k: 20, d: 0, a: 12, dmg: 45000 } });
  const pl = Mvp.placements(g);
  assert.equal(pl.ace, at(g, '200-mid'));
  assert.equal(pl.place(pl.ace), 1);
  assert.equal(g.players[pl.mvp].win, true);
  assert.equal(pl.place(pl.mvp), 2);
});

test('MVP is the best winner, ace the best loser', () => {
  const g = game({ '100-mid': { k: 12, d: 1, a: 8 } });
  const pl = Mvp.placements(g);
  assert.equal(pl.mvp, at(g, '100-mid'));
  assert.equal(g.players[pl.ace].win, false);
  assert.equal(pl.place(pl.mvp), 1);
  assert.deepEqual([...Array(10).keys()].map(pl.place).sort((a, b) => a - b), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
});

test('the end screen (only damage taken) and the lane factor', () => {
  const g = game({ '100-mid': { k: 12, d: 1, a: 8 } });
  for (const p of g.players) p.x = { taken: 20000 };
  const rows = Mvp.features(g);
  assert.equal(rows[0].tsh, null);
  assert.equal(rows[0].obj, null);
  const pl = Mvp.placements(g);
  assert.equal(pl.mvp, at(g, '100-mid'));
  const l = pl.lane(at(g, '100-mid'));
  assert.equal(l.opp.puuid, '200-mid');
  assert.ok(l.mult > 1 && l.mult <= 1.4);
});

test('the score from 0 to 10, and minute by minute (the last minute is the game\'s own score)', () => {
  const g = game({ '100-mid': { k: 9, d: 0, a: 6, dmg: 30000, gold: 14000 }, '200-mid': { k: 0, d: 9, a: 1, dmg: 12000, gold: 8500 } });
  const pl = Mvp.placements(g);
  for (let i = 0; i < 10; i++) assert.ok(pl.rating(i) >= 0 && pl.rating(i) <= 10);
  assert.ok(pl.rating(at(g, '100-mid')) > 7, 'a great winner far above 5');
  assert.ok(pl.rating(at(g, '200-mid')) < 3, 'a bad loser far below');
  assert.equal(Mvp.timeline(g), null, 'no timeline: no curve');
  // a timeline: 26 frames; the mid kills the enemy mid at minutes 2, 4 … 18
  g.gold = Array.from({ length: 26 }, (_, m) => g.players.map(() => 500 + m * 380));
  g.csm = Array.from({ length: 26 }, (_, m) => g.players.map(p => (p.pos === 'support' ? m : m * 7)));
  const mid = at(g, '100-mid'), enemy = at(g, '200-mid');
  g.kills = Array.from({ length: 9 }, (_, k) => [120 + k * 120, mid, enemy, [], 70, 70]);
  const tl = Mvp.timeline(g);
  assert.equal(tl.length, 10);
  assert.equal(tl[mid].length, 25);
  assert.equal(tl[mid][24], +pl.rating(mid).toFixed(1));
  assert.ok(tl[mid][10] > 5 && tl[enemy][10] < 5, 'ahead and behind from the kills on');
  // the first minutes stay near 5
  assert.ok(Math.abs(tl[mid][0] - 5) < Math.abs(tl[mid][10] - 5));
  // the game at a minute: the kills so far, gold from the timeline
  const at5 = Mvp.atMinute(g, 5);
  assert.equal(at5.players[mid].k, 2, 'the kills at minute 2 and 4');
  assert.equal(at5.players[mid].gold, 500 + 5 * 380);
  assert.equal(at5.dur, 300);
});

test('ARAM (no roles): every figure against the best of the ten', () => {
  const g = game({ '100-mid': { k: 20, d: 2, a: 20, dmg: 50000 } }, { q: 450, mode: 'ARAM' });
  const pl = Mvp.placements(g);
  assert.equal(pl.lane(0), null);
  assert.equal(pl.mvp, at(g, '100-mid'));
  assert.equal(g.players[pl.ace].win, false);
});
