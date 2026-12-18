// The stats job's state in files, one per patch (tools/stats/store.js): a run reads and writes only
// the patches it counts into, the app's file is the same as from one state.
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');
const zlib = require('zlib');
const A = require('../tools/stats/agg');
const S = require('../tools/stats/store');

// one game of Yorick (top) against Darius, on the given patch
function game(patch, win = true, foe = 122) {
  const parts = [];
  for (let i = 1; i <= 10; i++) {
    parts.push({ participantId: i, teamId: i <= 5 ? 100 : 200, championId: i === 1 ? 83 : i === 6 ? foe : 300 + i,
      teamPosition: ['TOP', 'JUNGLE', 'MIDDLE', 'BOTTOM', 'UTILITY'][(i - 1) % 5], win: i <= 5 ? win : !win,
      summoner1Id: 4, summoner2Id: 12, item0: 0, item1: 0, item2: 0, item3: 0, item4: 0, item5: 0,
      perks: { statPerks: { offense: 5005, flex: 5008, defense: 5011 }, styles: [
        { style: 8400, selections: [{ perk: 8437 }, { perk: 8446 }, { perk: 8444 }, { perk: 8242 }] },
        { style: 8200, selections: [{ perk: 8234 }, { perk: 8237 }] }] } });
  }
  return [{ info: { gameDuration: 1800, gameVersion: `${patch}.1`, queueId: 420, gameCreation: Date.now(), participants: parts } }, { info: { frames: [] } }];
}
const NOW = Date.UTC(2026, 11, 18);
const dirs = [];
function tmp() {
  const d = fs.mkdtempSync(path.join(os.tmpdir(), 'stats-store-'));
  dirs.push(d);
  return d;
}
test.after(() => { for (const d of dirs) fs.rmSync(d, { recursive: true, force: true }); });
const gunzip = f => zlib.gunzipSync(fs.readFileSync(f)).toString();
// the first run: two patches counted, saved to out
function firstRun(out) {
  const st = S.openState(path.join(out, 'nothing-yet.json.gz'), out);
  for (const [patch, win] of [['16.23', true], ['16.24', false], ['16.24', true]]) {
    const [m, tl] = game(patch, win);
    S.loadPatch(st, patch);
    A.addGame(st.tallies, m, tl, {}, {});
    A.stamp(st.times, m);
    S.markDirty(st, patch);
  }
  S.save(st, out, { now: NOW, at: 1 });
}

test('the app file of a run from the patch files is the same as one state with every patch', () => {
  const out1 = tmp();
  firstRun(out1);
  // the next run gets the state and the patches the way the workflow downloads them
  const shards = tmp();
  for (const f of fs.readdirSync(out1)) if (/^(state\.json\.gz|tally-.*\.json\.gz)$/.test(f)) fs.copyFileSync(path.join(out1, f), path.join(shards, f));
  const st = S.openState(path.join(shards, 'state.json.gz'), shards);
  const out2 = tmp();
  S.save(st, out2, { now: NOW, at: 1 });
  for (const name of ['builds.json.gz', 'builds-30d.json.gz', 'builds-patch.json.gz']) {
    assert.equal(gunzip(path.join(out2, name)), gunzip(path.join(out1, name)), name);
  }
  // and the same as the old single-state way of making the file
  const t = {};
  A.addGame(t, ...game('16.23', true), {}, {});
  A.addGame(t, ...game('16.24', false), {}, {});
  A.addGame(t, ...game('16.24', true), {}, {});
  const times = { '16.23': NOW, '16.24': NOW };
  const old = A.spans(t, times, NOW)['builds.json.gz'];
  assert.deepEqual(JSON.parse(gunzip(path.join(out1, 'builds.json.gz'))).champs, JSON.parse(JSON.stringify({ ...old, at: 1 })).champs);
});

test('a run writes only the patches it counted into', () => {
  const out1 = tmp();
  firstRun(out1);
  const shards = tmp();
  for (const f of fs.readdirSync(out1)) if (/^(state\.json\.gz|tally-.*\.json\.gz)$/.test(f)) fs.copyFileSync(path.join(out1, f), path.join(shards, f));
  const st = S.openState(path.join(shards, 'state.json.gz'), shards);
  const out2 = tmp();
  S.save(st, out2, { now: NOW, at: 1 });
  assert.equal(fs.readFileSync(path.join(out2, 'changed.txt'), 'utf8'), '', 'nothing counted: nothing changed');
  const [m, tl] = game('16.24', true);
  S.loadPatch(st, '16.24');
  A.addGame(st.tallies, m, tl, {}, {});
  A.stamp(st.times, m);
  S.markDirty(st, '16.24');
  S.save(st, out2, { now: NOW, at: 1 });
  assert.equal(fs.readFileSync(path.join(out2, 'changed.txt'), 'utf8'), 'tally-16.24.json.gz\n');
  assert.equal(fs.existsSync(path.join(out2, 'tally-16.23.json.gz')), false, 'the other patch is not written');
});

test('a patch whose counts are missing stops the run before anything is written', () => {
  const out1 = tmp();
  firstRun(out1);
  const shards = tmp();
  for (const f of fs.readdirSync(out1)) if (/^(state\.json\.gz|tally-.*\.json\.gz)$/.test(f) && f !== 'tally-16.23.json.gz') fs.copyFileSync(path.join(out1, f), path.join(shards, f));
  assert.throws(() => S.openState(path.join(shards, 'state.json.gz'), shards), /counts of 16\.23 are missing/);
});

test('an old state with the counts inside is split into the patch files on the first save', () => {
  const dir = tmp();
  const t = {};
  A.addGame(t, ...game('16.23', true), {}, {});
  A.addGame(t, ...game('16.24', false), {}, {});
  const times = { '16.23': NOW, '16.24': NOW };
  fs.writeFileSync(path.join(dir, 'state.json.gz'), zlib.gzipSync(JSON.stringify({ seen: {}, tallies: t, times })));
  const st = S.openState(path.join(dir, 'state.json.gz'), dir);
  const out = tmp();
  S.save(st, out, { now: NOW, at: 1 });
  assert.deepEqual(fs.readFileSync(path.join(out, 'changed.txt'), 'utf8').split('\n').filter(Boolean).sort(), ['tally-16.23.json.gz', 'tally-16.24.json.gz']);
  const state = JSON.parse(gunzip(path.join(out, 'state.json.gz')));
  assert.equal(state.tallies, undefined, 'the counts are no longer in the state');
  assert.deepEqual(Object.keys(JSON.parse(gunzip(path.join(out, 'tally-16.23.json.gz')))), Object.keys(t['16.23']));
});

test('a patch older than 90 days leaves the state and is named for removal', () => {
  const dir = tmp();
  const shards = tmp();
  const cells = { '83|top': { n: 1, w: 1 } };
  fs.writeFileSync(path.join(shards, 'tally-16.10.json.gz'), zlib.gzipSync(JSON.stringify(cells)));
  fs.writeFileSync(path.join(dir, 'state.json.gz'), zlib.gzipSync(JSON.stringify({ seen: {}, times: { '16.10': NOW - 100 * 86400000 } })));
  const st = S.openState(path.join(dir, 'state.json.gz'), shards);
  const out = tmp();
  S.save(st, out, { now: NOW, at: 1, keepDays: 90 });
  assert.equal(fs.readFileSync(path.join(out, 'removed.txt'), 'utf8'), 'tally-16.10.json.gz\n');
  assert.deepEqual(Object.keys(JSON.parse(gunzip(path.join(out, 'state.json.gz'))).times), []);
});
