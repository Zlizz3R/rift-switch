// The timers' window on the minimap (ui/timers.html + timers.js): the relics' marks – "~" about,
// "≤" at the latest, a greyed 0:00 when due, "?" when unknown, a Tab key as a hint.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const { JSDOM } = require('jsdom');

const UI = path.join(__dirname, '..', 'ui');

function page(hash = '') {
  const html = fs.readFileSync(path.join(UI, 'timers.html'), 'utf8').replace(/<script src="timers.js"><\/script>/, '');
  const dom = new JSDOM(html, { pretendToBeVisual: true, runScripts: 'dangerously', url: 'http://tauri.localhost/timers.html' + hash });
  const w = dom.window;
  const on = {};
  w.__TAURI__ = { event: { listen: (name, f) => { on[name] = f; return Promise.resolve(() => {}); } } };
  w.eval(fs.readFileSync(path.join(UI, 'timers.js'), 'utf8'));
  return { w, on, close: () => w.close() };
}

test('the relics show how sure their time is', () => {
  const p = page();
  try {
    p.on.timers({ payload: { show: true, now: 100, team: 100, list: [
      { heal: true, x: 0.376, y: 0.694, until: 145 },
      { heal: true, x: 0.459, y: 0.6, until: 130, mark: '~' },
      { heal: true, x: 0.588, y: 0.471, until: 190, mark: '~', tab: true },
      { heal: true, plant: true, x: 0.548, y: 0.564, until: null, mark: '?' },
    ] } });
    const t = [...p.w.document.querySelectorAll('.t')];
    assert.deepEqual(t.map(e => e.textContent), ['45', '~30', '~1:30Tab', '?']);
    assert.ok(t[2].querySelector('.tab'));
    assert.ok(t[3].classList.contains('unk') && t[3].classList.contains('plant') && !t[3].hidden);
    // an inhibitor's timer as before
    p.on.timers({ payload: { show: true, now: 100, team: 100, list: [{ x: 0.3, y: 0.3, until: 160, team: 100, inhib: true }] } });
    assert.equal(p.w.document.querySelector('.t').textContent, '1:00');
  } finally { p.close(); }
});

test('the cannon minions walk their path until the waves meet, and the time to the next ones counts', () => {
  const p = page();
  try {
    const path = [[0.1, 0.8, 92], [0.1, 0.4, 102], [0.3, 0.2, 112]];
    const at = now => {
      p.on.timers({ payload: { show: true, now, team: 200, list: [{ obj: 'cannon', team: 100, path, until: 112 }, { obj: 'cnext', x: 0.15, y: 0.04, until: 204 }] } });
      return p.w.document.querySelector('.cannon');
    };
    // half of the first leg, then half of the second (the window is 1024 wide here); between the
    // pixels too, as a layer of its own
    const spot = c => c.style.transform.match(/[\d.]+px/g).map(v => Math.round(parseFloat(v) / 10.24));
    let c = at(97);
    assert.deepEqual([c.hidden, ...spot(c)], [false, 10, 60]);
    assert.match(c.style.transform, /^translate\(\d+(\.\d+)?px, \d+(\.\d+)?px\) translate\(-50%, -50%\)$/);
    c = at(107);
    assert.deepEqual(spot(c), [20, 30]);
    // you are on the red side: the blue side's are the enemies', so red – as the minimap draws their dots
    assert.ok(c.classList.contains('red'));
    assert.match(c.style.backgroundImage, /red_minion_classic_siege/);
    // met: gone; the next ones' time stays, your own (blue) picture before it
    assert.ok(at(113).hidden);
    const n = p.w.document.querySelector('.cnext');
    assert.equal(n.textContent, '1:31');
    assert.match(n.querySelector('.ci').style.backgroundImage, /blue_minion_classic_siege/);
    // under a minute the seconds with their "s" (a bare "13" beside a cannon said little)
    at(191);
    assert.equal(p.w.document.querySelector('.cnext').textContent, '13s');
  } finally { p.close(); }
});

test('a cannon on its way glides on: its element stays, a corrected clock never makes it jump', async () => {
  const p = page();
  try {
    const path = [[0.1, 0.8, 92], [0.1, 0.4, 112]];
    const send = (now, more = []) => p.on.timers({ payload: { show: true, now, team: 100, list: [{ obj: 'cannon', team: 100, path, until: 112 }, ...more] } });
    const c = () => p.w.document.querySelectorAll('.cannon');
    const y = () => Number(c()[0].style.transform.match(/, ([\d.]+)px/)[1]);
    send(97);
    const el = c()[0], y0 = y();
    // many steps a second, each less than a pixel or two (20 px a second here)
    const seen = new Set();
    for (let i = 0; i < 20; i++) { await new Promise(r => setTimeout(r, 25)); seen.add(y()); }
    assert.ok(seen.size >= 8, String(seen.size));
    assert.ok(y() < y0 && y() > y0 - 25);
    // a buff's time came (a new list), the clock half a second on: the same element, no jump (that
    // would be 10 px)
    const before = y();
    send(98, [{ obj: 'buff', x: 0.5, y: 0.5, until: 300 }]);
    assert.equal(c().length, 1);
    assert.equal(c()[0], el);
    assert.ok(Math.abs(y() - before) < 3, `${before} ${y()}`);
    assert.equal(p.w.document.querySelector('.buff').textContent, '3:22');
    // gone from the list: gone from the map
    p.on.timers({ payload: { show: true, now: 99, team: 100, list: [] } });
    assert.equal(c().length, 0);
  } finally { p.close(); }
});

test('the time to the next cannon\'s spawn stands at the base', () => {
  const p = page();
  try {
    p.on.timers({ payload: { show: true, now: 100, team: 100, list: [{ obj: 'cnext', x: 0.2, y: 0.24, until: 117.4 }, { obj: 'cnext', spawn: true, x: 0.235, y: 0.957, until: 180 }] } });
    const t = [...p.w.document.querySelectorAll('.cnext')];
    assert.deepEqual(t.map(e => [e.textContent, e.classList.contains('spawn'), e.style.top]), [['18s', false, '24%'], ['1:20', true, '95.7%']]);
  } finally { p.close(); }
});

test('the times are bare: no bar, no ring (user 2026-12-12)', () => {
  const p = page();
  try {
    p.on.timers({ payload: { show: true, now: 100, team: 100, list: [
      { obj: 'buff', x: 0.26, y: 0.47, until: 340, blue: true }, { obj: 'wisp', x: 0.52, y: 0.73, until: 130, blue: false },
      { x: 0.3, y: 0.3, until: 250, team: 200, inhib: true }] } });
    assert.deepEqual([...p.w.document.querySelectorAll('.t')].map(e => [e.textContent, e.children.length]), [['4:00', 0], ['30', 0], ['2:30', 0]]);
  } finally { p.close(); }
});

test('a cannon with another way keeps its element and glides over; a single point: it stands; gone: it goes', async () => {
  const p = page();
  try {
    const send = (now, path) => p.on.timers({ payload: { show: true, now, team: 100, list: path ? [{ obj: 'cannon', team: 100, id: '100-1-2', path }] : [] } });
    const el = () => p.w.document.querySelector('.cannon');
    const x = () => Number(/translate\(([-\d.]+)px/.exec(el().style.transform)[1]);
    send(100, [[0, 0.5, 90], [1, 0.5, 190]]);
    const first = el(), at = x();
    assert.ok(at > 0);
    // its wave stands a little behind: first where it was, then there
    send(100.1, [[0.05, 0.5, 0]]);
    assert.ok(el() === first && Math.abs(x() - at) < at * 0.1, `${at} ${x()}`);
    await new Promise(r => setTimeout(r, 1700));
    assert.ok(Math.abs(x() - at / 2) < at * 0.03, `${at} ${x()}`);
    assert.ok(!el().hidden);
    send(102, null);
    assert.equal(el(), null);
  } finally { p.close(); }
});

test('the small minimap in Settings shows what is picked, and rests while Settings is closed', async () => {
  const p = page('#preview');
  try {
    const n = s => p.w.document.querySelectorAll(s).length;
    p.w.preview({ icons: true, time: 'mid' }, true);
    assert.deepEqual([n('.cannon'), n('.cnext'), n('.cnext.spawn')], [2, 1, 0]);
    p.w.preview({ icons: true, time: 'both' }, true);
    assert.deepEqual([n('.cannon'), n('.cnext'), n('.cnext.spawn')], [2, 2, 1]);
    p.w.preview({ icons: false, time: 'spawn' }, true);
    assert.deepEqual([n('.cannon'), n('.cnext'), n('.cnext.spawn')], [0, 1, 1]);
    p.w.preview({ icons: true, time: 'none' }, true);
    assert.deepEqual([n('.cannon'), n('.cnext')], [2, 0]);
    p.w.preview({ icons: true, time: 'both' }, false);
    assert.deepEqual([n('.cannon'), n('.cnext')], [0, 0]);
  } finally { p.close(); }
});

test('the time to the next cannon stands outside the map: beside it, or in the gap under it', () => {
  const p = page();
  try {
    const d = p.w.document;
    const send = (out, flip) => p.on.timers({ payload: { show: true, now: 100, team: 100,
      pad: { side: 0.2, below: 0.05, flip }, list: [{ obj: 'cnext', out, x: 0.76, y: 0.79, until: 130 }] } });
    // the window is 1024 wide here: the map 1024 / 1.2 wide, in the right corner, above the gap
    send('side', false);
    const map = d.getElementById('map');
    const s = 1024 / 1.2;
    assert.equal(parseFloat(map.style.left).toFixed(1), (0.2 * s).toFixed(1));
    assert.equal(parseFloat(map.style.bottom).toFixed(1), (0.05 * s).toFixed(1));
    assert.equal(d.documentElement.style.getPropertyValue('--u'), s / 100 + 'px');
    let t = d.querySelector('.cnext');
    assert.ok(t.classList.contains('side') && !t.classList.contains('flip'));
    assert.deepEqual([t.style.left, t.style.top], ['0%', '79%']);
    // the minimap on the left: beside it on its right
    send('side', true);
    t = d.querySelector('.cnext');
    assert.ok(t.classList.contains('flip'));
    assert.equal(t.style.left, '100%');
    assert.equal(map.style.left, '0px');
    // bottom lane: under the map, below the waves' meeting point
    send('below', false);
    t = d.querySelector('.cnext');
    assert.ok(t.classList.contains('below'));
    assert.deepEqual([t.style.left, t.style.top], ['76%', '102.5%']);
  } finally { p.close(); }
});
