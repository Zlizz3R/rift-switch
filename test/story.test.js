// The score window's story (ui/story.js): a sentence about the game from the team's gold lead per
// minute, one about the player from the score curve – other players only neutral or good ones.
const test = require('node:test');
const assert = require('node:assert/strict');
const Story = require('../ui/story');
const I18N = require('../ui/i18n');

// a Summoner's Rift game, team 100 wins; lead: the blue team's gold lead per minute (minute 0 … end)
const ROLES = ['top', 'jungle', 'mid', 'bot', 'support'];
function game(lead = null, extra = {}) {
  const players = [];
  for (const team of [100, 200]) ROLES.forEach((r, k) => players.push({ puuid: `${team}-${r}`, name: `${team}-${r}`, team, win: team === 100, pos: r, champ: team + k,
    spells: r === 'jungle' ? [4, 11] : [4, 14], items: r === 'support' ? [3870] : [1055], k: 3, d: 3, a: 3, cs: 150, gold: 10000, dmg: 15000, vis: 20 }));
  const g = { id: 'g1', t: 1, dur: lead ? (lead.length - 1) * 60 : 1800, q: 420, mode: 'CLASSIC', players, kills: [], obj: [], ...extra };
  if (lead) g.gold = lead.map((d, m) => players.map(p => 500 + m * 400 + (p.team === 100 ? d / 5 : 0)));
  return g;
}
const at = (g, id) => g.players.findIndex(p => p.puuid === id);
// curves: every player 5 all game unless given; n points (minute 1 … the end)
const flat = (n, v = 5) => Array.from({ length: n }, () => v);
const curves = (g, n, set = {}) => g.players.map(p => set[p.puuid] || flat(n));
const keys = lines => lines.map(x => x.k);
const BAD = new Set(['st.thrown', 'st.quickLoss', 'st.crushed', 'st.crushed0', 'st.weakAll', 'st.laneLost', 'st.laneLost0', 'st.faded', 'st.carried']);
const pl0 = { ace: -1, mvp: -1, rating: () => 5, place: () => 1 };
const range = (n, f) => Array.from({ length: n }, (_, m) => f(m));

test('the game: a comeback for the winners, a lead lost for the losers – that one only for the own accounts', () => {
  // blue: 4,000 behind at minute 12, ahead for good from minute 22, 30 minutes
  const g = game(range(31, m => (m < 6 ? -100 * m : m < 22 ? -4000 + (m >= 13 ? 0 : 0) : 1500 + m * 50)));
  const tl = curves(g, 30);
  const win = Story.of(g, at(g, '100-mid'), { own: true, tl, pl: pl0 });
  assert.equal(win[0].k, 'st.comeback');
  assert.deepEqual(win[0].v, { gold: 4000, m: 22 });
  assert.equal(win[0].tone, 'good');
  const lost = Story.of(g, at(g, '200-mid'), { own: true, tl, pl: pl0 });
  assert.equal(lost[0].k, 'st.thrown');
  assert.deepEqual(lost[0].v, { gold: 4000, m: 22 });
  assert.ok(!keys(Story.of(g, at(g, '200-mid'), { own: false, tl, pl: pl0 })).includes('st.thrown'), 'not for another player');
});

test('the game: ahead from the start, ahead from a minute, a quick win', () => {
  const dom = game(range(31, m => m * 300));
  const tl = curves(dom, 30);
  const w = Story.of(dom, 0, { own: true, tl, pl: pl0 })[0];
  assert.equal(w.k, 'st.dominant0');
  assert.equal(w.v.gold, 9000);
  assert.equal(Story.of(dom, 5, { own: true, tl, pl: pl0 })[0].k, 'st.crushed0');
  assert.deepEqual(keys(Story.of(dom, 5, { own: false, tl, pl: pl0 })), ['st.steady'], 'another player: nothing about the game, a steady 5');
  // even for six minutes, then ahead for good
  const later = game(range(31, m => (m < 6 ? -100 : (m - 5) * 400)));
  assert.deepEqual(Story.of(later, 0, { own: true, tl, pl: pl0 })[0], { k: 'st.dominant', v: { m: 6, gold: 10000 }, tone: 'good', who: 'game' });
  // over after 17 minutes
  const quick = game(range(18, m => m * 100));
  const tq = curves(quick, 17);
  assert.deepEqual(Story.of(quick, 0, { own: true, tl: tq, pl: pl0 })[0], { k: 'st.quick', v: { m: 17 }, tone: 'good', who: 'game' });
  assert.equal(Story.of(quick, 5, { own: true, tl: tq, pl: pl0 })[0].k, 'st.quickLoss');
  assert.deepEqual(keys(Story.of(quick, 5, { own: false, tl: tq, pl: pl0 })), ['st.steady']);
});

test('the game: even until late – what decided it (Baron, a fight, or nothing known), back and forth', () => {
  const lead = range(32, m => (m < 29 ? (m % 2 ? 300 : -300) : 3000 + (m - 29) * 1000));
  const tl = curves(game(lead), 31);
  const baron = game(lead, { obj: [[1700, 'B', 100, [0, 1], 0, 0]] });
  assert.deepEqual(Story.of(baron, 3, { own: false, tl, pl: pl0 })[0], { k: 'st.lateObj', v: { m: 29, obj: 'B', t: 28 }, tone: '', who: 'game' });
  // a Baron of the losers doesn't count
  const theirs = game(lead, { obj: [[1700, 'B', 200, [5], 5, 0]] });
  assert.equal(Story.of(theirs, 3, { own: false, tl, pl: pl0 })[0].k, 'st.late');
  // four kills of the winners within 40 seconds
  const fight = game(lead, { kills: [[1600, 0, 5, []], [1610, 1, 6, []], [1625, 2, 7, [0]], [1638, 3, 8, []], [1700, 6, 0, []]] });
  assert.deepEqual(Story.of(fight, 3, { own: false, tl, pl: pl0 })[0], { k: 'st.lateFight', v: { m: 29, t: 27, n: 4 }, tone: '', who: 'game' });
  // never more than 2,000 apart
  const even = game(range(32, m => (m % 2 ? 900 : -900)));
  assert.deepEqual(Story.of(even, 0, { own: false, tl, pl: pl0 })[0], { k: 'st.even', v: { m: 31, gold: 2000 }, tone: '', who: 'game' });
  // the lead changes sides twice
  const swing = game(range(31, m => (m < 4 ? 0 : m < 12 ? 2500 : m < 20 ? -2500 : 2500)));
  assert.deepEqual(Story.of(swing, 7, { own: false, tl: curves(swing, 30), pl: pl0 })[0], { k: 'st.swing', v: { n: 2 }, tone: '', who: 'game' });
});

test('the player: strong all game, a tough game (own only), grew into it, one strong phase, steady', () => {
  const g = game();       // no gold per minute: no sentence about the game
  const n = 30, mid = at(g, '100-mid');
  // the lane opponent alike: nothing about the lane
  const one = (curve, own = true, p = pl0) => Story.of(g, mid, { own, tl: curves(g, n, { '100-mid': curve, '200-mid': curve }), pl: p });
  assert.deepEqual(keys(one(flat(n, 7.5))), ['st.strongAll']);
  assert.deepEqual(keys(one(flat(n, 2.5))), ['st.weakAll']);
  assert.deepEqual(keys(one(flat(n, 2.5), false)), [], 'another player: neither the tough game nor a steady low score');
  const grew = one(range(n, j => (j < 14 ? 3 : 7)));
  assert.deepEqual(grew, [{ k: 'st.grew', v: { m: 15 }, tone: 'good', who: 'player' }]);
  assert.deepEqual(keys(one(range(n, j => (j < 14 ? 7 : 5)))), ['st.ph.e']);
  assert.deepEqual(keys(one(range(n, j => (j < 14 ? 5.5 : 7)), false)), ['st.ph.ml'], 'up by less than 2: strong later, not "grew"');
  assert.deepEqual(one(flat(n, 5.2), false), [{ k: 'st.steady', v: { r: 5.2 }, tone: '', who: 'player' }]);
  // a win at 4.0: carried by the team – for the own account only
  assert.deepEqual(keys(one(flat(n, 4))), ['st.carried']);
  assert.deepEqual(keys(one(flat(n, 4), false)), []);
});

test('the player: the lane opponent, the best of the losers', () => {
  const g = game();
  const n = 30, mid = at(g, '100-mid'), opp = at(g, '200-mid');
  const lane = Story.of(g, mid, { own: false, tl: curves(g, n, { '100-mid': flat(n, 6), '200-mid': flat(n, 4) }), pl: pl0 });
  assert.deepEqual(lane, [{ k: 'st.lane0', v: { m: 1, champ: 202 }, tone: 'good', who: 'player' }]);
  const later = Story.of(g, mid, { own: false, tl: curves(g, n, { '100-mid': range(n, j => (j < 5 ? 4 : 6)), '200-mid': flat(n, 4) }), pl: pl0 });
  assert.deepEqual(later, [{ k: 'st.lane', v: { m: 6, champ: 202 }, tone: 'good', who: 'player' }]);
  // the other side of it: for the own account only
  const behind = { '100-mid': flat(n, 6), '200-mid': flat(n, 4) };
  assert.equal(Story.of(g, opp, { own: true, tl: curves(g, n, behind), pl: pl0 })[0].k, 'st.laneLost0');
  assert.ok(!keys(Story.of(g, opp, { own: false, tl: curves(g, n, behind), pl: pl0 })).some(k => BAD.has(k)));
  // the best loser, ahead of four of the five winners
  const pl = { ace: opp, mvp: 0, place: () => 1, rating: j => (j === opp ? 8 : j === 0 ? 9 : j < 5 ? 3 : 2) };
  assert.deepEqual(Story.of(g, opp, { own: false, tl: curves(g, n), pl }), [{ k: 'st.bestLoser', v: { w: 4, n: 5 }, tone: 'good', who: 'player' }]);
  const top = { ...pl, rating: j => (j === opp ? 9.5 : j < 5 ? 3 : 2) };
  assert.equal(Story.of(g, opp, { own: false, tl: curves(g, n), pl: top })[0].k, 'st.bestLoserAll', 'ahead of every winner');
});

test('other players never get a bad sentence; Arena has no team line; remakes and games without a curve none', () => {
  const games = [game(range(31, m => (m < 22 ? -4000 : 2000))), game(range(31, m => m * 300)), game(range(18, m => m * 100))];
  const shapes = [flat(30, 2), range(30, j => (j < 14 ? 7 : 3)), flat(30, 4), range(30, j => 8 - j / 5)];
  for (const g of games) {
    const n = Math.round(g.dur / 60);
    for (const s of shapes) {
      const tl = curves(g, n, Object.fromEntries(g.players.map((p, i) => [p.puuid, s.slice(0, n).map(v => v + (i % 3) * 0.5)])));
      for (let i = 0; i < 10; i++) for (const x of Story.of(g, i, { own: false, tl, pl: pl0 })) assert.ok(!BAD.has(x.k), x.k);
    }
  }
  const arena = game(range(31, m => m * 300), { q: 1750, mode: 'CHERRY' });
  assert.deepEqual(keys(Story.of(arena, 0, { own: true, tl: curves(arena, 30, { '100-top': flat(30, 7) }), pl: pl0 })), ['st.strongAll']);
  assert.deepEqual(Story.of(game(range(31, m => m * 300), { remake: true }), 0, { own: true, tl: curves(game(), 30), pl: pl0 }), []);
  assert.deepEqual(Story.of(game(), 0, { own: true }), [], 'no timeline: no curve, no story');
});

test('every sentence has a text in every language, with the same placeholders', () => {
  const ks = ['st.comeback', 'st.comebackGold', 'st.thrown', 'st.quick', 'st.quickLoss', 'st.lateObj', 'st.lateFight', 'st.late', 'st.even', 'st.swing',
    'st.dominant', 'st.dominant0', 'st.crushed', 'st.crushed0', 'st.bestLoser', 'st.bestLoserAll', 'st.strongAll', 'st.weakAll', 'st.lane', 'st.lane0', 'st.laneLost', 'st.laneLost0',
    'st.grew', 'st.faded', 'st.ph.e', 'st.ph.m', 'st.ph.l', 'st.ph.em', 'st.ph.ml', 'st.ph.el', 'st.carried', 'st.steady', 'st.obj.E', 'st.obj.B', 'st.obj.A'];
  const ph = s => (s.match(/\{\w+\}/g) || []).sort().join();
  for (const lang of ['en', 'de', 'zh', 'es', 'fr', 'pt', 'ru', 'ar', 'hi', 'bn', 'ur']) {
    const L = lang === 'en' || lang === 'de' ? I18N.STRINGS[lang] : require('../ui/lang/' + lang + '.js');
    for (const k of ks) {
      assert.ok(L[k], `${lang} ${k}`);
      assert.equal(ph(L[k]), ph(I18N.STRINGS.en[k]), `${lang} ${k}`);
    }
  }
});
