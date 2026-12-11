// The stats job's counting (tools/stats/agg.js): purchase order with undo, skill order, rune pages
// with shards, the app's file format – no PUUIDs in it.
const test = require('node:test');
const assert = require('node:assert/strict');
const A = require('../tools/stats/agg');

const items = { data: {
  1055: { gold: { total: 450, purchasable: true }, into: [3071], tags: [] },
  2003: { gold: { total: 50, purchasable: true }, tags: ['Consumable'] },
  3047: { gold: { total: 1200, purchasable: true }, tags: ['Boots'] },
  3071: { gold: { total: 3000, purchasable: true }, tags: [] },
  3053: { gold: { total: 3000, purchasable: true }, tags: [] },
  6333: { gold: { total: 3300, purchasable: true }, tags: [] },
  3748: { gold: { total: 3300, purchasable: true }, tags: [] },
} };

function game(win, extra = {}) {
  const parts = [];
  for (let i = 1; i <= 10; i++) {
    parts.push({ participantId: i, puuid: 'secret-' + i, championId: i === 1 ? 122 : 200 + i, teamPosition: ['TOP', 'JUNGLE', 'MIDDLE', 'BOTTOM', 'UTILITY'][(i - 1) % 5], win: i <= 5 ? win : !win,
      summoner1Id: 14, summoner2Id: 4, item0: 3071, item1: 3047, item2: 3053, item3: 0, item4: 0, item5: 0,
      perks: { statPerks: { offense: 5008, flex: 5008, defense: 5011 }, styles: [
        { style: 8000, selections: [{ perk: 8010 }, { perk: 9111 }, { perk: 9104 }, { perk: 8299 }] },
        { style: 8400, selections: [{ perk: 8473 }, { perk: 8242 }] }] } });
  }
  const ev = (t, type, more) => ({ participantId: 1, timestamp: t, type, ...more });
  const tl = { info: { frames: [
    { events: [ev(5000, 'ITEM_PURCHASED', { itemId: 1055 }), ev(6000, 'ITEM_PURCHASED', { itemId: 2003 }), ev(6500, 'ITEM_PURCHASED', { itemId: 2003 }),
      ev(7000, 'ITEM_PURCHASED', { itemId: 6333 }), ev(7500, 'ITEM_UNDO', { beforeId: 6333, afterId: 0 }),
      ...[1, 3, 2, 1, 1, 3, 1, 1, 3, 3, 3].map((s, i) => ev(8000 + i, 'SKILL_LEVEL_UP', { skillSlot: s }))] },
    { events: [ev(600000, 'ITEM_PURCHASED', { itemId: 3071 }), ev(700000, 'ITEM_PURCHASED', { itemId: 3047 }),
      ev(900000, 'ITEM_PURCHASED', { itemId: 3053 }), ev(1200000, 'ITEM_PURCHASED', { itemId: 3748 })] }] } };
  return [{ info: { gameDuration: 1800, gameVersion: '16.23.841.1', queueId: 420, participants: parts, ...extra } }, tl];
}

test('stats job: start, item order, boots, skill order and whole rune pages per champion and position', () => {
  const kinds = A.itemKinds(items);
  assert.equal(kinds[3047], 'b');
  assert.equal(kinds[3071], 'l');
  assert.equal(kinds[1055], '');
  assert.equal(kinds[2003], '');
  const t = {};
  A.addGame(t, ...game(true), kinds);
  A.addGame(t, ...game(false), kinds);
  // a remake: not counted
  assert.equal(A.addGame(t, ...game(true, { gameDuration: 200 }), kinds), false);
  const f = A.finish(t, { at: 1 });
  const c = f.champs['122'].top;
  assert.deepEqual([c.n, c.w], [2, 1]);
  assert.deepEqual(c.patches, { '16.23': 2 });
  // the undone Eclipse is not part of the start
  assert.deepEqual(c.start, [[[1055, 2003, 2003], 2, 1]]);
  // every finished item in buying order, one step each; steps no game reached are left out
  assert.deepEqual(c.order, [[[3071, 2, 1]], [[3053, 2, 1]], [[3748, 2, 1]]]);
  // the first boots bought, also when sold before the end (3748 isn't in the end inventory either)
  assert.deepEqual(c.boots, [[3047, 2, 1]]);
  assert.deepEqual(c.skills, [['QEW', 2, 1]]);
  // every skill point in order (the games end at level 11 here)
  assert.equal(c.seq, 'QEWQQEQQEEE');
  assert.deepEqual(c.spells, [[[4, 14], 2, 1]]);
  assert.deepEqual(c.pages, [[8000, [8010, 9111, 9104, 8299, 8473, 8242, 5008, 5008, 5011], 8400, 2, 1]]);
  assert.deepEqual(c.ks, [[8010, 8400, 2, 1]]);
  assert.equal(f.n, 2);
  assert.ok(!JSON.stringify(f).includes('secret'), 'no PUUIDs in the file');
  // only the newest patches stay
  A.addGame(t, ...game(true, { gameVersion: '16.21.1' }), kinds);
  A.addGame(t, ...game(true, { gameVersion: '16.22.1' }), kinds);
  A.addGame(t, ...game(true, { gameVersion: '16.20.1' }), kinds);
  A.prune(t, 3);
  assert.deepEqual(Object.keys(t).sort(), ['16.21', '16.22', '16.23']);
  assert.deepEqual(A.finish(t).patches, ['16.22', '16.23']);
  // by time: a patch stays while its newest game is at most 90 days old
  const DAY = 86400000, now = 200 * DAY;
  const times = {};
  A.stamp(times, { info: { gameVersion: '16.21.1', gameCreation: now - 95 * DAY } });
  A.stamp(times, { info: { gameVersion: '16.22.1', gameCreation: now - 100 * DAY } });
  A.stamp(times, { info: { gameVersion: '16.22.1', gameCreation: now - 80 * DAY } });
  A.prune(t, { times, days: 90, at: now });
  assert.deepEqual(Object.keys(t).sort(), ['16.22', '16.23'], '16.21 too old; 16.23 has no time: new');
  assert.deepEqual(Object.keys(times), ['16.22'], 'the dropped patch\'s time goes too');
  assert.deepEqual(A.finish(t, { keep: Infinity }).patches, ['16.22', '16.23']);
  // the spans the app lets the user pick: 90 days, 30 days, the newest patch
  A.stamp(times, { info: { gameVersion: '16.23.1', gameCreation: now - 2 * DAY } });
  const s = A.spans(t, times, now);
  assert.deepEqual(s['builds.json.gz'].patches, ['16.22', '16.23']);
  assert.deepEqual(s['builds-30d.json.gz'].patches, ['16.23'], '16.22 ended 80 days ago');
  assert.deepEqual(s['builds-patch.json.gz'].patches, ['16.23']);
});

test('stats job: the skill order 1-18 takes the most taken skill a level that still has a rank', () => {
  // level 2: W twice, E once; level 6: R; Q is maxed after five, the sixth Q vote goes to the next skill
  const lv = [[3, 0, 0, 0], [0, 2, 1, 0], [0, 0, 3, 0], [3, 0, 0, 0], [3, 0, 0, 0], [0, 0, 0, 3], [3, 0, 0, 0], [3, 0, 0, 0], [3, 1, 0, 0], [0, 1, 2, 0]];
  assert.equal(A.skillSeq(lv, 3), 'QWEQQRQQWE');
  // a level only one game reached: left out, and all after it
  assert.equal(A.skillSeq([[3, 0, 0, 0], [1, 0, 0, 0], [3, 0, 0, 0]], 3), 'Q');
  assert.equal(A.skillSeq(undefined, 0), '');
});

test('stats job: five items after the boots, six for marksmen; up to 8 choices a step', () => {
  const data = { 3047: { gold: { total: 1200 }, tags: ['Boots'] } };
  for (let id = 4000; id < 4020; id++) data[id] = { gold: { total: 3000 }, tags: [] };
  const kinds = A.itemKinds({ data });
  const t = {};
  // ten games each: top (participant 1) and bot (participant 4) buy boots and six finished items;
  // game g starts with item 4000+g, so the first step has ten different choices
  for (let g = 0; g < 10; g++) {
    const parts = [1, 4].map(i => ({ participantId: i, championId: 100 + i, teamPosition: i === 1 ? 'TOP' : 'BOTTOM', win: true }));
    const ev = [];
    for (const i of [1, 4]) {
      ev.push({ participantId: i, timestamp: 300000, type: 'ITEM_PURCHASED', itemId: 3047 });
      for (let s = 0; s < 6; s++) ev.push({ participantId: i, timestamp: 400000 + s, type: 'ITEM_PURCHASED', itemId: s === 0 ? 4000 + g : 4010 + s });
    }
    A.addGame(t, { info: { gameDuration: 1800, gameVersion: '16.23.1', participants: parts } }, { info: { frames: [{ events: ev }] } }, kinds);
  }
  const f = A.finish(t, { at: 1 });
  // the first step: each opener once – seen once is left out, so only steps 2.. carry choices
  const top = f.champs['101'].top, bot = f.champs['104'].bot;
  assert.equal(top.order.length, 5);
  assert.equal(bot.order.length, 6);
  assert.deepEqual(bot.order[5], [[4015, 10, 10]]);
  // repeat the openers so every one is seen twice: at most 8 of the 10 stay
  for (let g = 0; g < 10; g++) {
    const parts = [{ participantId: 4, championId: 104, teamPosition: 'BOTTOM', win: false }];
    const ev = [{ participantId: 4, timestamp: 400000, type: 'ITEM_PURCHASED', itemId: 4000 + g }];
    A.addGame(t, { info: { gameDuration: 1800, gameVersion: '16.23.1', participants: parts } }, { info: { frames: [{ events: ev }] } }, kinds);
  }
  assert.equal(A.finish(t).champs['104'].bot.order[0].length, 8);
});

test('stats job: ARAM games go into the column "aram", not into the lanes', () => {
  const kinds = A.itemKinds(items);
  const t = {};
  A.addGame(t, ...game(true), kinds);
  A.addGame(t, ...game(false, { queueId: A.ARAM_QUEUE, gameDuration: 1100 }), kinds);
  const f = A.finish(t, { at: 1 });
  assert.deepEqual([f.champs['122'].top.n, f.champs['122'].aram.n, f.champs['122'].aram.w], [1, 1, 0]);
  assert.equal(f.champs['204'].bot.n, 1);
  assert.equal(f.champs['204'].aram.n, 1);
  assert.equal(f.n, 1, 'n counts ranked games only');
});

test('stats job: ARAM: Mayhem games go into the column "mayhem"', () => {
  const kinds = A.itemKinds(items);
  const t = {};
  A.addGame(t, ...game(true, { queueId: A.MAYHEM_QUEUE, gameDuration: 1100 }), kinds);
  const f = A.finish(t, { at: 1 });
  assert.equal(f.champs['122'].mayhem.n, 1);
  assert.equal(f.champs['122'].aram, undefined);
  assert.equal(f.n, 0, 'n counts ranked games only');
});

test('a cell from an older state (without spells) takes a new game', () => {
  const A = require('../tools/stats/agg.js');
  const t = { '16.1': { '1|mid': { n: 3, w: 1, pages: {}, ks: {}, boots: {}, items: {}, start: {}, order: [], skills: {} } } };
  const m = { info: { gameDuration: 1500, queueId: 420, gameVersion: '16.1.5', participants: [{ championId: 1, teamPosition: 'MIDDLE', participantId: 1, win: true, summoner1Id: 4, summoner2Id: 12 }] } };
  A.addGame(t, m, { info: { frames: [] } }, {});
  assert.equal(t['16.1']['1|mid'].n, 4);
  assert.deepEqual(Object.keys(t['16.1']['1|mid'].spells), ['4,12']);
});

test('stats job: build styles – each game also in its style cell; a style shows with enough games and a fair share', () => {
  const tagged = { data: {
    3071: { tags: ['Damage', 'Health'] }, 3053: { tags: ['Health', 'Damage'] },
    3089: { tags: ['SpellDamage'] }, 3157: { tags: ['SpellDamage', 'Armor'] },
    3075: { tags: ['Armor', 'Health'] }, 3142: { tags: ['Damage', 'ArmorPenetration'] },
  } };
  const st = A.itemStyles(tagged);
  assert.deepEqual([st[3071], st[3089], st[3157], st[3075], st[3142]], ['bruiser', 'ap', 'ap', 'tank', 'leth']);
  assert.equal(A.styleOf([3071, 3053, 3089], st), 'bruiser');
  // a tie or a single item: no style
  assert.equal(A.styleOf([3071, 3089], st), '');
  assert.equal(A.styleOf([3089], st), '');
  // two AP items and two attack damage ones: hybrid
  assert.equal(A.styleOf([3089, 3157, 3071, 3142], st), 'hybrid');
  const kinds = { ...A.itemKinds(items), 3089: 'l', 3157: 'l' };
  const t = {};
  // 30 bruiser games, 25 AP games, 2 tank-ish ones with too few items
  for (let i = 0; i < 30; i++) { const [m, tl] = game(true); A.addGame(t, m, tl, kinds, st); }
  for (let i = 0; i < 25; i++) {
    const [m, tl] = game(false);
    Object.assign(m.info.participants[0], { item0: 3089, item2: 3157 });
    A.addGame(t, m, tl, kinds, st);
  }
  const cell = A.finish(t).champs[122].top;
  assert.equal(cell.n, 55);
  assert.deepEqual(Object.keys(cell.styles).sort(), ['ap', 'bruiser']);
  assert.equal(cell.styles.bruiser.n, 30);
  assert.equal(cell.styles.ap.n, 25);
  assert.equal(cell.styles.ap.w, 0);
  assert.deepEqual(cell.styles.ap.items.map(x => x[0]).sort(), [3089, 3157]);
  // the other champions: one style only – no styles
  assert.equal(A.finish(t).champs[202].jungle.styles, undefined);
});

// Feature 1 (keystone groups) and Feature 2 (matchups), handover of 2026-12-10
function yorick(win, row2, foe = 86, sub = 8200) {
  const parts = [];
  for (let i = 1; i <= 10; i++) {
    parts.push({ participantId: i, teamId: i <= 5 ? 100 : 200, championId: i === 1 ? 83 : i === 6 ? foe : 300 + i,
      teamPosition: ['TOP', 'JUNGLE', 'MIDDLE', 'BOTTOM', 'UTILITY'][(i - 1) % 5], win: i <= 5 ? win : !win,
      summoner1Id: 4, summoner2Id: 12, item0: 3071, item1: 3047, item2: 3053, item3: 0, item4: 0, item5: 0,
      perks: { statPerks: { offense: 5005, flex: 5008, defense: 5011 }, styles: [
        { style: 8400, selections: [{ perk: 8437 }, { perk: 8446 }, { perk: row2 }, { perk: 8242 }] },
        { style: sub, selections: [{ perk: 8234 }, { perk: 8237 }] }] } });
  }
  return [{ info: { gameDuration: 1800, gameVersion: '16.24.1', queueId: 420, participants: parts } }, { info: { frames: [] } }];
}

test('stats job: rune pages grouped by keystone, every slot counted on its own', () => {
  const kinds = A.itemKinds(items);
  const t = {};
  // two Yorick games with Grasp: one with Second Wind, one with Bone Plating
  A.addGame(t, ...yorick(true, 8444), kinds);
  A.addGame(t, ...yorick(false, 8473), kinds);
  const c = A.finish(t).champs['83'].top;
  assert.equal(c.rk.length, 1, 'one entry: Grasp');
  const [ks, ps, n, w, slots] = c.rk[0];
  assert.deepEqual([ks, ps, n, w], [8437, 8400, 2, 1]);
  assert.deepEqual(slots.p[1], [[8444, 1, 1], [8473, 1, 0]], 'Second Wind and Bone Plating, one game each');
  assert.deepEqual(slots.p[0], [[8446, 2, 1]]);
  assert.deepEqual(slots.sub, [[8200, 2, 1]]);
  assert.deepEqual(slots.sec['8200'], [[8234, 2, 1], [8237, 2, 1]]);
  assert.deepEqual(slots.sh.map(s => s[0][0]), [5005, 5008, 5011]);
  // the exact pages are still two
  assert.equal(c.pages.length, 0, 'pages of one game each are left out');
  // another keystone: a separate entry
  A.addGame(t, ...yorick(true, 8444), kinds);
  const other = yorick(true, 8444);
  other[0].info.participants[0].perks.styles[0].selections[0].perk = 8439;
  A.addGame(t, ...other, kinds);
  A.addGame(t, ...other, kinds);
  assert.deepEqual(A.finish(t).champs['83'].top.rk.map(r => [r[0], r[2]]), [[8437, 3], [8439, 2]]);
});

test('stats job: matchups against the enemy on the same position, slim, from two games on', () => {
  const kinds = A.itemKinds(items);
  const t = {};
  A.addGame(t, ...yorick(true, 8444, 122), kinds);
  A.addGame(t, ...yorick(false, 8473, 122), kinds);
  A.addGame(t, ...yorick(true, 8444, 24), kinds);
  const c = A.finish(t).champs['83'].top;
  assert.deepEqual(Object.keys(c.mu), ['122'], 'one game against Jax is too few');
  const m = c.mu['122'];
  assert.deepEqual([m.n, m.w], [2, 1]);
  assert.equal(m.rk[0][0], 8437);
  assert.deepEqual(m.spells, [[[4, 12], 2, 1]]);
  assert.ok(Array.isArray(m.items) && Array.isArray(m.order));
  assert.equal(m.pages, undefined, 'no whole pages, skills or ks in a matchup');
  assert.equal(m.seq, undefined);
  // Darius sees Yorick as his matchup too; no matchup keys leak into styles or the positions
  assert.ok(A.finish(t).champs['122'].top.mu['83']);
  assert.ok(!Object.keys(A.finish(t).champs['83']).some(k => k.includes('@')));
  // ARAM has no matchups
  const t2 = {};
  for (const win of [true, false]) { const g = yorick(win, 8444, 122); g[0].info.queueId = A.ARAM_QUEUE; A.addGame(t2, ...g, kinds); }
  assert.equal(A.finish(t2).champs['83'].aram.mu, undefined);
});
