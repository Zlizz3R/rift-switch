// Mastery across accounts: the table, milestones and the play time estimate.
const test = require('node:test');
const assert = require('node:assert/strict');
const M = require('../ui/mastmath');
const R = require('../ui/playtime-rules');

test('table: points add up over accounts, levels stay per account, the best account is marked', () => {
  const rows = M.masteryTable([
    { puuid: 'a', champs: { 420: [1800000, 161], 74: [200000, 22] } },
    { puuid: 'b', champs: { 420: [400000, 40], 1: [0, 0] } },
    { puuid: 'c', champs: {} },
  ]);
  assert.equal(rows.length, 2);              // a champion with 0 points is no row
  assert.equal(rows[0].id, 420);
  assert.equal(rows[0].total, 2200000);
  assert.equal(rows[0].n, 2);
  assert.equal(rows[0].best, 'a');
  assert.deepEqual(rows[0].accs.b, { pts: 400000, lvl: 40 });
  assert.equal(rows[1].total, 200000);
  assert.deepEqual(M.masteryTable(null), []);
});

test('milestones: the highest one reached', () => {
  assert.equal(M.milestone(99999), 0);
  assert.equal(M.milestone(100000), 100000);
  assert.equal(M.milestone(2214330), 2000000);
  assert.equal(M.milestone(5000000), 5000000);
  assert.equal(M.milestone(12000000), 10000000);
});

test('estimate: points ÷ points per game (before / after May 2024) × minutes per game, one number', () => {
  assert.equal(R.pointsBefore, 600);
  assert.equal(R.pointsAfter, 1075);
  assert.equal(M.pointsPerGame(1), 600);
  assert.equal(M.pointsPerGame(0), 1075);
  assert.equal(M.pointsPerGame(), 837.5, 'half and half by default');
  const e = M.estimate(2200000, { before: 1 });
  assert.equal(e.games, 2200000 / 600);
  // 28.5 min in the game + 7 for queue, champ select, loading and the post-game screen
  assert.equal(e.hours, (2200000 / 600) * (28.5 + 7) / 60);     // ≈ 2,170 h
  assert.equal(M.roundNice(e.hours), 2200);
  // all after the rework: fewer games for the same points
  assert.equal(M.estimate(2150000, { before: 0 }).games, 2000);
  // ARAM is shorter; half ARAM: the mean of both lengths
  assert.ok(M.estimate(2200000, { aram: 1 }).hours < e.hours);
  assert.equal(M.estimate(850, { aram: 0.5 }).mins, (28.5 + 20) / 2 + 7);
  // the account's own game length once it has enough games
  const own = [...Array(10)].map((_, i) => game(i, 5, { dur: 2100 }));
  assert.equal(M.gameMinutes(M.avgMinutes(own)).sr, 35);
  assert.equal(M.gameMinutes(M.avgMinutes(own.slice(0, 9))).sr, 28.5);
  assert.equal(M.estimate(0).hours, 0);
  assert.equal(M.roundNice(902), 900);
  assert.equal(M.roundNice(3080), 3100);
  assert.equal(M.roundNice(47.4), 47);
});

test('the share before the rework from the age of the account', () => {
  const at = Date.parse('2026-12-02');
  const old = M.shareBefore('2010-10-23', at);
  assert.ok(old > 0.77 && old < 0.8, String(old)); // spring 2015 – May 2024 of spring 2015 – December 2026
  assert.equal(M.shareBefore('2015-01-01', at), old, 'no points before spring 2015');
  assert.ok(M.shareBefore('2022-01-01', at) < 0.5);
  assert.equal(M.shareBefore('2025-01-01', at), 0, 'newer than the rework');
  assert.equal(M.shareBefore('2012-01-01', Date.parse('2024-01-01')), 1, 'read before the rework');
  assert.equal(M.shareBefore(undefined, at), null);
  assert.equal(M.shareBefore('2012-01-01', undefined), null);
});

test('the years before mastery existed: the average per year since', () => {
  // a million points in ten years: 100,000 a year, for the five years before March 2015 too
  const at = Date.parse('2025-03-01'), y = M.earlyYears(1000000, '2010-03-01', at);
  assert.ok(Math.abs(y.years - 5) < 0.01);
  assert.ok(Math.abs(y.perYear - 100000) < 100);
  assert.ok(Math.abs(y.pts - 500000) < 500);
  assert.equal(M.earlyYears(1000000, '2016-01-01', at), null);
  assert.equal(M.earlyYears(1000000, undefined, at), null);
  assert.equal(M.earlyYears(1000000, '2010-03-01', undefined), null);
  assert.equal(M.earlyYears(0, '2010-03-01', at), null);
});

test('the XP behind a level', () => {
  assert.equal(M.xpBetween(1, 30), 39936);
  assert.equal(M.xpBetween(1, 50), 101088);
  assert.equal(M.xpBetween(391, 392), 3360, 'as the client says');
  assert.equal(M.xpBetween(58, 59), 3072, 'as the client says');
  assert.equal(M.xpBetween(50, 75), M.xpBetween(375, 400), 'the same 25 levels again and again');
  assert.equal(M.xpBetween(30, 12), 0);
});

test('the whole play time: mastery and level checked against each other, per month', () => {
  const at = Date.parse('2026-12-02'), o = { level: 391, since: '2010-10-23', at, mins: 22, perDay: 5 };
  const l = M.lifetime({ ...o, games: 6400 });
  assert.ok(Math.abs(l.months - 193.3) < 0.2);
  assert.ok(Math.abs(l.mast - 6400 / 141) < 0.2, 'mastery covers spring 2015 until now');
  assert.ok(l.used && l.lvl > 40 && l.lvl < 65, String(l.lvl)); // 1,14 million XP in the 109 months since November 2017
  assert.ok(Math.abs(l.perMonth - (l.mast + l.lvl) / 2) < 1e-9);
  assert.ok(Math.abs(l.games - l.perMonth * l.months) < 1e-6);
  // far too few mastery points for the level (bots): mastery alone
  const bots = M.lifetime({ ...o, games: 1000 });
  assert.equal(bots.used, false);
  assert.ok(Math.abs(bots.perMonth - bots.mast) < 1e-9);
  // an old account still at 30 or below: its level says nothing about the time since
  assert.equal(M.lifetime({ ...o, level: 30, games: 1000 }).lvl, null);
  // a newer account: every level counts, both for the same months
  const young = M.lifetime({ ...o, since: '2022-01-01', level: 60, games: 600 });
  assert.ok(young.lvl > 0 && young.used);
  // no age: the average of both as it is
  const n = M.lifetime({ ...o, since: undefined, level: 60, games: 600 });
  assert.equal(n.months, null);
  assert.equal(n.perMonth, null);
  assert.ok(n.used && Math.abs(n.games - (600 + n.lvl) / 2) < 1e-9);
  // created just now
  const fresh = M.lifetime({ ...o, since: '2026-11-30', level: 3, games: 2 });
  assert.ok(Number.isFinite(fresh.games) && fresh.games > 0);
});

// [time, seconds, queue, champion, win, remake]
function game(t, champ, o = {}) { return [t, o.dur ?? 1800, o.q ?? 420, champ, true, !!o.remake]; }

test('ARAM share and own game length', () => {
  const g = [game(1, 5), game(2, 5, { q: 450, dur: 1200 }), game(3, 7), game(4, 5, { remake: true })];
  assert.equal(M.aramShare(g, 5), 0.5);
  assert.equal(M.aramShare(g, 99), null);
  const len = M.avgMinutes(g);
  assert.equal(len.sr, 30);
  assert.equal(len.aram, 20);
  assert.equal(len.n, 3);
});

