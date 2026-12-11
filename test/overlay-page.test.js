// The Tab overlay's page (ui/overlay.html + overlay.js) and the benchmarks' menu (ui/bench.html + bench.js).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const { JSDOM } = require('jsdom');

const UI = path.join(__dirname, '..', 'ui');

function page(name, invoked = []) {
  const html = fs.readFileSync(path.join(UI, name + '.html'), 'utf8').replace(new RegExp(`<script src="${name}.js"></script>`), '');
  const dom = new JSDOM(html, { pretendToBeVisual: true, runScripts: 'dangerously', url: 'http://tauri.localhost/' });
  const w = dom.window;
  const on = {};
  w.__TAURI__ = {
    event: { listen: (n, f) => { on[n] = f; return Promise.resolve(() => {}); }, emit: () => Promise.resolve() },
    core: { invoke: (cmd, a) => { invoked.push(a); return Promise.resolve(); } },
  };
  w.eval(fs.readFileSync(path.join(UI, name + '.js'), 'utf8'));
  return { w, on, doc: w.document, close: () => w.close() };
}

test('the scoreboard: gems point to the column with more gold, the teams on a plate', () => {
  const p = page('overlay');
  try {
    p.on.overlay({ payload: { show: true, d: { rows: [{ diff: 850 }, { diff: -2550 }, { diff: 0 }, { diff: 12400 }], blue: 76500, red: 77800, total: -1300, right: false } } });
    const rows = [...p.doc.querySelectorAll('.gem.row')];
    assert.deepEqual(rows.map(g => g.textContent), ['850', '2550', '=', '12.4k']);
    assert.deepEqual(rows.map(g => g.classList.contains('l') ? 'l' : g.classList.contains('r') ? 'r' : 'e'), ['l', 'r', 'e', 'l']);
    assert.deepEqual([...p.doc.querySelectorAll('.plate .tg')].map(x => x.textContent), ['76.5k', '77.8k']);
    const tot = p.doc.querySelector('.gem.tot');
    assert.equal(tot.textContent, '1300');
    assert.ok(tot.classList.contains('r'));
    // the left column yours: your leads blue, theirs red
    assert.deepEqual(rows.map(g => g.classList.contains('me') ? 'me' : g.classList.contains('foe') ? 'foe' : '-'), ['me', 'foe', '-', 'me']);
    assert.ok(tot.classList.contains('foe'));
    assert.ok(p.doc.querySelector('.plate .tg.l').classList.contains('me'));
    assert.ok(p.doc.getElementById('box').classList.contains('on'));
    // your team the right column: more for you is more for the right column
    p.on.overlay({ payload: { show: true, d: { rows: [{ diff: 850 }], blue: 500, red: 500, total: 0, right: true } } });
    assert.ok(p.doc.querySelector('.gem.row').classList.contains('r'));
    // and blue all the same: it is yours (on the red side your lead showed red, user 2026-12-11)
    assert.ok(p.doc.querySelector('.gem.row').classList.contains('me'));
    assert.ok(p.doc.querySelector('.plate .tg.r').classList.contains('me'));
    assert.ok(p.doc.querySelector('.plate .tg.l').classList.contains('foe'));
    assert.equal(p.doc.querySelector('.gem.tot').textContent, '=');
    p.on.overlay({ payload: { show: false } });
    assert.ok(!p.doc.getElementById('box').classList.contains('on'));
  } finally { p.close(); }
});

test('the benchmarks: "back under the ping" stays in the menu, greyed while it is there', () => {
  const calls = [];
  const p = page('bench', calls);
  try {
    let at = null;
    p.doc.elementFromPoint = () => at;
    const show = layout => p.on.bench({ payload: { show: true, horiz: true, b: { opts: { layout }, wait: true } } });
    show({ horiz: true });
    // before minute 2: the note as wide as a cell in a row
    assert.ok(p.doc.getElementById('wait') && !p.doc.getElementById('wait').hidden);
    assert.match(fs.readFileSync(path.join(UI, 'bench.html'), 'utf8'), /body\.h #col > #wait \{ width: 5\.4rem;/);
    at = p.doc.getElementById('gear');
    p.on['bench-click']({ payload: { x: 0, y: 0 } });
    const home = p.doc.querySelector('#menu [data-act="home"]');
    assert.ok(home && home.classList.contains('off'));
    at = home;
    p.on['bench-click']({ payload: { x: 0, y: 0 } });
    assert.equal(calls.filter(c => c.ch === 'set-setting').length, 0);
    assert.ok(p.doc.querySelector('#menu [data-act="home"]'));
    // moved elsewhere: it can be clicked
    show({ horiz: true, x: 0.5, y: 0.5 });
    at = p.doc.getElementById('gear');
    p.on['bench-click']({ payload: { x: 0, y: 0 } });
    p.on['bench-click']({ payload: { x: 0, y: 0 } });
    const back = p.doc.querySelector('#menu [data-act="home"]');
    assert.ok(back && !back.classList.contains('off'));
    at = back;
    p.on['bench-click']({ payload: { x: 0, y: 0 } });
    const set = calls.filter(c => c.ch === 'set-setting');
    assert.equal(set.length, 1);
    assert.equal(set[0].args[1].x, undefined);
    assert.ok(p.doc.querySelector('#menu [data-act="home"]').classList.contains('off'));
  } finally { p.close(); }
});
