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
      item0: 3071, item1: 3047, item2: 3053, item3: 0, item4: 0, item5: 0,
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
  assert.deepEqual(c.first, [[3071, 2, 1]]);
  assert.deepEqual(c.second, [[3053, 2, 1]]);
  assert.deepEqual(c.third, [[3748, 2, 1]]);
  assert.deepEqual(c.core, [[[3071, 3053, 3748], 2, 1]]);
  assert.deepEqual(c.boots, [[3047, 2, 1]]);
  assert.deepEqual(c.skills, [['QEW', 2, 1]]);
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
});
