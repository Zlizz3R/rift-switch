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
    const look = { team: 'plate', diff: 'gem', row: 'gem' };
    p.on.overlay({ payload: { show: true, look, d: { rows: [{ diff: 850 }, { diff: -2550 }, { diff: 0 }, { diff: 12400 }], blue: 76500, red: 77800, total: -1300, right: false } } });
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
    p.on.overlay({ payload: { show: true, look, d: { rows: [{ diff: 850 }], blue: 500, red: 500, total: 0, right: true } } });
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

// Settings › Overlays: each part's look on its own (user 2026-12-11), the classic diamond and the
// strokes by default, another look drawn at once
test('the scoreboard: every look of the teams\' gold, their difference and a row\'s', () => {
  const p = page('overlay');
  try {
    const d = { rows: [{ diff: 850 }, { diff: -2550 }], blue: 57425, red: 57200, right: false };
    p.on.overlay({ payload: { show: true, d } });
    const box = p.doc.getElementById('box');
    // the defaults: a gold plate, the strokes, the classic diamond with its number under it
    assert.ok(box.querySelector('.plate.plate'));
    assert.equal(box.querySelector('.st').textContent, '225');
    assert.ok(box.querySelector('.st').classList.contains('me'));
    assert.deepEqual([...box.querySelectorAll('.nb')].map(n => n.textContent), ['850', '2550']);
    assert.deepEqual([...box.querySelectorAll('.dm')].map(n => n.classList.contains('me') ? 'me' : 'foe'), ['me', 'foe']);
    const shown = { team: { plate: '.plate.plate', dark: '.plate.dark', plain: '.plate.plain' },
      diff: { strokes: '.st', bar: '.war', medal: '.medal', banner: '.ban', gem: '.gem.tot', diamond: '.dm.tot' },
      row: { diamond: '.dm:not(.tot)', gem: '.gem.row', bar: '.rb', plain: '.pl', pill: '.pill' } };
    for (const [part, looks] of Object.entries(shown)) {
      for (const [name, sel] of Object.entries(looks)) {
        p.on['overlay-look']({ payload: { [part]: name } });
        assert.ok(box.querySelector(sel), part + ' ' + name);
        // the numbers stay what they are
        if (part === 'row') assert.ok(box.textContent.includes('2550'), name);
      }
    }
    // the tug of war: your team's share wider (225 ahead: 52 %)
    p.on['overlay-look']({ payload: { diff: 'bar' } });
    assert.equal(box.querySelector('.war .w .me').style.width, '52.25%');
    // the banner points to the richer side; the row bar's number stands at its end
    p.on['overlay-look']({ payload: { diff: 'banner', row: 'bar' } });
    assert.ok(box.querySelector('.ban').classList.contains('l'));
    assert.deepEqual([...box.querySelectorAll('.rb')].map(r => r.classList.contains('l') ? 'l' : 'r'), ['l', 'r']);
    // the dark plate keeps its numbers; none at all keeps them too
    p.on['overlay-look']({ payload: { team: 'plain' } });
    assert.deepEqual([...box.querySelectorAll('.plate .tg')].map(x => x.textContent), ['57.4k', '57.2k']);
    assert.ok(!box.querySelector('.plate > i'));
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
