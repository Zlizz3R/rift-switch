// tools/stats/collect.js: retries on broken connections, 429 and 5xx; atomic writes; logs without ids
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const os = require('os');
const path = require('path');
const c = require('../tools/stats/collect.js');

const waits = [];
c._setSleep(ms => { waits.push(ms); return Promise.resolve(); });
const ok = body => ({ ok: true, status: 200, headers: new Map(), json: async () => body });
const status = (n, h = {}) => ({ ok: false, status: n, headers: new Map(Object.entries(h)), json: async () => ({}) });
// undici's error when the connection breaks while the answer is coming
const terminated = () => Object.assign(new TypeError('terminated'), { cause: Object.assign(new Error('other side closed'), { code: 'UND_ERR_SOCKET' }) });

async function withFetch(answers, fn) {
  const real = global.fetch;
  const warn = console.warn;
  const logs = [];
  let calls = 0;
  global.fetch = async () => { const a = answers[Math.min(calls++, answers.length - 1)]; if (a instanceof Error) throw a; return a; };
  console.warn = m => logs.push(m);
  waits.length = 0;
  try { return await fn(() => calls, logs); } finally { global.fetch = real; console.warn = warn; }
}

test('a broken connection ("terminated") is tried again, not a crash', async () => {
  await withFetch([terminated(), terminated(), ok({ a: 1 })], async (calls, logs) => {
    const r = await c.getJson('https://europe.api.riotgames.com/lol/match/v5/matches/EUW1_123');
    assert.deepStrictEqual(r, { ok: true, status: 200, json: { a: 1 } });
    assert.strictEqual(calls(), 3);
    assert.strictEqual(waits.length, 2);
    assert.ok(waits[1] > waits[0], 'the wait grows');
    assert.match(logs[0], /europe\.api\.riotgames\.com.*terminated.*UND_ERR_SOCKET/);
    assert.ok(!logs.join('\n').includes('EUW1_123'), 'no match id in the log');
  });
});

test('a body that breaks while it is read is tried again', async () => {
  const half = { ok: true, status: 200, headers: new Map(), json: async () => { throw terminated(); } };
  await withFetch([half, ok([1])], async calls => {
    assert.deepStrictEqual((await c.getJson('https://kr.api.riotgames.com/x')).json, [1]);
    assert.strictEqual(calls(), 2);
  });
});

test('429 waits as long as Retry-After says, 5xx backs off', async () => {
  await withFetch([status(429, { 'retry-after': '7' }), status(503), ok(1)], async () => {
    assert.strictEqual((await c.getJson('https://na1.api.riotgames.com/x')).json, 1);
    assert.strictEqual(waits[0], 7250);
    assert.ok(waits[1] >= 4000 && waits[1] < 4500, "second retry: 4 s");
  });
});

test('after 5 retries it gives up with cause and host', async () => {
  await withFetch([terminated()], async calls => {
    await assert.rejects(c.getJson('https://europe.api.riotgames.com/lol/match/v5/matches/by-puuid/SECRETPUUID/ids?count=20'),
      e => /failed 6 times.*terminated.*UND_ERR_SOCKET.*europe\.api\.riotgames\.com/s.test(e.message) && !e.message.includes('SECRETPUUID'));
    assert.strictEqual(calls(), 6);
  });
});

test('404 is an answer, not a retry; other errors are not retried', async () => {
  await withFetch([status(404)], async calls => {
    assert.deepStrictEqual(await c.getJson('https://x.test/a'), { ok: false, status: 404 });
    assert.strictEqual(calls(), 1);
  });
  await withFetch([new RangeError('bad')], async calls => {
    await assert.rejects(c.getJson('https://x.test/a'), /bad/);
    assert.strictEqual(calls(), 1);
  });
});

test('network errors are recognised by message and cause code', () => {
  assert.ok(c.isNetError(terminated()));
  assert.ok(c.isNetError(Object.assign(new Error('read'), { code: 'ECONNRESET' })));
  assert.ok(c.isNetError(Object.assign(new TypeError('fetch failed'), { cause: { code: 'ETIMEDOUT' } })));
  assert.ok(c.isNetError(Object.assign(new Error('x'), { name: 'TimeoutError' })));
  assert.ok(!c.isNetError(new Error('Riot API refused the key (403)')));
});

test('files are written whole or not at all', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rs-stats-'));
  const f = path.join(dir, 'state.json.gz');
  c.writeAtomic(f, 'one');
  c.writeAtomic(f, 'two');
  assert.strictEqual(fs.readFileSync(f, 'utf8'), 'two');
  assert.deepStrictEqual(fs.readdirSync(dir), ['state.json.gz']);
  fs.rmSync(dir, { recursive: true });
});

test("the key's windows are read from Riot's count", () => {
  assert.deepStrictEqual(c.fill('3:1,45:120', '20:1,100:120'), { count: 45, limit: 100, secs: 120 });
  assert.strictEqual(c.fill(null, '20:1,100:120'), null);
  const l = c.newLimiter();
  const f = count => ({ count, limit: 100, secs: 120 });
  // three windows of 2 minutes: only the middle one is whole
  for (let i = 1; i <= 40; i++) c.meter(l, f(i), i * 1000);
  for (let i = 1; i <= 97; i++) c.meter(l, f(i), 130000 + i * 1200);
  c.meter(l, f(1), 260000);
  c.meter(l, f(2), 261000);
  assert.deepStrictEqual(l.windows.map(w => w.count), [40, 97, 2]);
  assert.match(c.meterLine('europe', l), /1 windows of 120 s, 97\.0 of 100 used on average, at most 97 /);
});

test('each host has a pace of its own', async () => {
  const limited = { ...ok({}), headers: new Map([['x-app-rate-limit', '20:1,100:120'], ['x-app-rate-limit-count', '1:1,1:120']]) };
  await withFetch([limited], async () => {
    await c.riot('europe', '/a');
    await c.riot('asia', '/a');
    assert.strictEqual(waits.length, 0, 'another region: no wait');
    await c.riot('europe', '/b');
    assert.strictEqual(waits.length, 1);
    assert.ok(waits[0] > 1100 && waits[0] <= 1224, `the gap of 100 in 2 minutes, not ${waits[0]}`);
  });
});
