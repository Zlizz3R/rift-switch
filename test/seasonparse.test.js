// Earlier seasons pasted as text (ui/seasonparse.js).
const test = require('node:test');
const assert = require('node:assert/strict');
const SP = require('../ui/seasonparse');

test('season lines in many shapes, English and German', () => {
  const { entries, bad } = SP.parseSeasons([
    '2023 Solo Gold II 54W 50L',
    'S2024-1 Flex Platin 3 20-18',
    '2022; Diamond 4; 100 90',
    'S13 Meister 210/190',
    '2021 Silber IV',
    '',
    'nonsense here',
    '2020 gm 5001 3',
  ].join('\n'));
  assert.deepEqual(entries[0], { season: '2023', queue: 'solo', tier: 'GOLD', division: 'II', lp: null, elo: null, wins: 54, losses: 50 });
  assert.deepEqual(entries[1], { season: '2024-1', queue: 'flex', tier: 'PLATINUM', division: 'III', lp: null, elo: null, wins: 20, losses: 18 });
  assert.deepEqual(entries[2], { season: '2022', queue: 'solo', tier: 'DIAMOND', division: 'IV', lp: null, elo: null, wins: 100, losses: 90 });
  assert.deepEqual(entries[3], { season: '2023', queue: 'solo', tier: 'MASTER', division: '', lp: null, elo: null, wins: 210, losses: 190 });
  assert.deepEqual(entries[4], { season: '2021', queue: 'solo', tier: 'SILVER', division: 'IV', lp: null, elo: null, wins: null, losses: null });
  assert.equal(entries.length, 5);
  assert.deepEqual(bad, [7, 8]);
  // back to a line and parsed again: the same
  assert.deepEqual(SP.parseLine(SP.lineOf(entries[1])), entries[1]);
});

// op.gg's season table, copied from the profile: season, tier and LP each on a line of their own
const OPGG = 'Saison\tTier\tLP\nS2025 \t\nPlatin 4\n\t10\nS2024 S3\t\nPlatin 4\n\t54\nS2024 S2\t\nSmaragd 4\n\t15\nS2024 S1\t\nPlatin 1\n\t66\n'
  + 'S2023 S1\t\nPlatin 4\n\t1\nS2022 \t\nPlatin 4\n\t0\nS9 \t\nDiamant 4\n\t50\nS8 \t\nDiamant 5\n\t84\nS4 \t\nSilber 1\n\t\nS3 \t\nSilber\n';

test("op.gg's season table pasted as it is: every season with tier and LP, old fifth divisions too", () => {
  const { entries, bad } = SP.parseSeasons(OPGG);
  assert.deepEqual(bad, []);
  assert.deepEqual(entries.map(e => [SP.label(e.season), e.tier, e.division, e.lp]), [
    ['S2025', 'PLATINUM', 'IV', 10], ['S2024 S3', 'PLATINUM', 'IV', 54], ['S2024 S2', 'EMERALD', 'IV', 15], ['S2024 S1', 'PLATINUM', 'I', 66],
    ['S2023 S1', 'PLATINUM', 'IV', 1], ['S2022', 'PLATINUM', 'IV', 0], ['S9', 'DIAMOND', 'IV', 50], ['S8', 'DIAMOND', 'V', 84],
    ['S4', 'SILVER', 'I', null], ['S3', 'SILVER', '', null]]);
  assert.ok(entries.every(e => e.queue === 'solo' && e.wins == null));
  // to edit: one line each, and read again the same
  const text = entries.map(SP.lineOf).join('\n');
  assert.match(text, /^S2024 S3 Solo Platinum IV 54 LP$/m);
  assert.deepEqual(SP.parseSeasons(text).entries, entries);
  // the same in English, a line typed between them
  const en = SP.parseSeasons('S2024 S2\nEmerald 4\n15\nS9 Diamond 4 50 LP\nS2021 Platinum 4 30W 20L');
  assert.deepEqual(en.entries.map(e => [e.season, e.tier, e.lp, e.wins]), [['2024-2', 'EMERALD', 15, null], ['S9', 'DIAMOND', 50, null], ['2021', 'PLATINUM', null, 30]]);
});

test('seasons in order, newest first: splits after their year, S9 = 2019', () => {
  const list = ['S9', '2024-1', '2025', '2024-3', 'S3', '2020'];
  assert.deepEqual([...list].sort((a, b) => SP.order(b) - SP.order(a)), ['2025', '2024-3', '2024-1', '2020', 'S9', 'S3']);
});

test('Elo of seasons 1 and 2, the year of every old season, S10 and later by their year', () => {
  const { entries } = SP.parseSeasons('S1 998 Elo 1W 1L\nS2\n1320 Elo\nS10 Gold 2\nS13 Platin 4 20 LP');
  assert.deepEqual(entries.map(e => [e.season, e.elo, e.wins, e.losses, e.tier]), [['S1', 998, 1, 1, ''], ['S2', 1320, null, null, ''], ['2020', null, null, null, 'GOLD'], ['2023', null, null, null, 'PLATINUM']]);
  assert.equal(SP.lineOf(entries[0]), 'S1 Solo 998 Elo 1W 1L');
  assert.deepEqual(SP.parseLine(SP.lineOf(entries[0])), entries[0]);
  assert.equal(SP.eloTier(998).tier, 'BRONZE');
  assert.equal(SP.eloTier(1320).tier, 'SILVER');
  assert.equal(SP.eloTier(2400).tier, 'DIAMOND');
  assert.deepEqual(['S1', 'S2', 'S5', 'S9', '2023-1'].map(SP.yearOf), ['2010–11', '2011–12', '2015', '2019', '']);
  assert.deepEqual(SP.seasonList(2026).map(x => x.key).slice(8), ['S9', '2020', '2021', '2022', '2023-1', '2023-2', '2024-1', '2024-2', '2024-3', '2025', '2026']);
  assert.ok(SP.covers('2023', '2023-2') && !SP.covers('2023-1', '2023-2'));
});
