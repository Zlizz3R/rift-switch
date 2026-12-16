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

const limited = { ...ok({}), headers: new Map([['x-app-rate-limit', '20:1,100:120'], ['x-app-rate-limit-count', '1:1,1:120']]) };

test('each host has a pace of its own', async () => {
  await withFetch([limited], async () => {
    await c.riot('europe', '/a');
    await c.riot('asia', '/a');
    assert.strictEqual(waits.length, 0, 'another region: no wait');
    await c.riot('europe', '/b');
    assert.strictEqual(waits.length, 1);
    assert.ok(waits[0] > 0 && waits[0] < 67, `only the RATE gap while the windows have room, not ${waits[0]}`);
  });
});

// a clock that moves only with the waits, and late by `late` ms each time (a busy event loop)
async function withClock(late, fn) {
  const real = Date.now;
  let now = 1e12;
  Date.now = () => now;
  c._setSleep(ms => { waits.push(ms); now += ms + late; return Promise.resolve(); });
  try { return await fn(ms => { now += ms; }); } finally {
    Date.now = real;
    c._setSleep(ms => { waits.push(ms); return Promise.resolve(); });
  }
}

test('a window takes all its requests, and not one more', async () => {
  await withFetch([limited], () => withClock(0, async () => {
    for (let i = 0; i < 101; i++) await c.riot('americas', '/m');
    // at 15 a second the 1-second window (20) never binds; the 101st waits for the 2-minute one
    const long = waits.filter(w => w > 1000);
    assert.strictEqual(long.length, 1, `long waits: ${long.map(Math.round)}`);
    assert.ok(long[0] > 110000, `the 101st waits for the 2-minute window, not ${Math.round(long[0])}`);
    assert.strictEqual(waits.indexOf(long[0]), waits.length - 1, 'the 2-minute wait comes only for the 101st');
  }));
});

test('waits that run late are made up: 100 in every 2 minutes, never 101', async () => {
  await withFetch([limited], () => withClock(150, async pass => {
    const starts = [];
    const real = global.fetch;
    global.fetch = async (...a) => { starts.push(Date.now()); pass(300); return real(...a); };
    for (let i = 0; i < 400; i++) await c.riot('sea', '/m');
    // never more than 100 in any 120 seconds
    let most = 0;
    for (let i = 0; i < starts.length; i++) {
      let j = i; while (j < starts.length && starts[j] < starts[i] + 120000) j++;
      most = Math.max(most, j - i);
    }
    assert.strictEqual(most, 100, 'never more than the key allows');
    // Riot's windows: one starts with the first request after the last one ended
    const wins = [];
    for (const t of starts) {
      const w = wins[wins.length - 1];
      if (w && t < w.at + 120000) w.n++; else wins.push({ at: t, n: 1 });
    }
    const whole = wins.slice(0, -1);
    assert.ok(whole.length >= 3 && whole.every(w => w.n === 100), `every window full: ${whole.map(w => w.n)}`);
    const lost = Math.max(...whole.slice(1).map((w, i) => w.at - whole[i].at - 120000));
    assert.ok(lost < 2000, `under 2 s between windows, not ${lost} ms`);
  }));
});

test('a retry counts as a request of its own', async () => {
  await withFetch([status(503), limited], async calls => {
    await c.riot('esports', '/x');
    assert.strictEqual(calls(), 2);
    assert.ok(waits.length >= 2, 'the backoff, then the gate before the second try');
  });
});
