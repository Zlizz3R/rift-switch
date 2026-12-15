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

test('effective gold counts the levels too, in every number; real gold only the items', () => {
  const p = page('overlay');
  try {
    const d = { total: 100, blue: 3850, red: 3750, right: false, lv: [[7, 1], [9, 1]],
      rows: [{ diff: 2950, own: 3400, foe: 450, lv: [7, 9] }, { diff: -2850, own: 450, foe: 3300, lv: [1, 1] }] };
    const all = gold => ({ goldteam: gold, goldrow: gold, goldside: gold });
    const nums = gold => {
      p.on.overlay({ payload: { show: true, d, look: { ...(typeof gold === 'string' ? all(gold) : gold), num: 'exact' } } });
      return [...p.doc.querySelectorAll('#box .n, #box .tg b')].map(x => x.textContent.replace(/\D/g, ''));
    };
    const real = nums('items');
    for (const n of ['3400', '450', '2950', '2850', '3850', '3750']) assert.ok(real.includes(n), n + ' ' + real);
    // level 7: 576 x 6 x 0.8075 = 2791; level 9: 576 x 8 x 0.8425 = 3882; level 1: nothing
    const eff = nums('level');
    for (const n of ['6191', '4332', '1859', '2850', '6641', '7632']) assert.ok(eff.includes(n), n + ' ' + eff);
    // 1000 of the own 3400 and 400 of the other's 450 in components: they count three quarters
    d.part = [1000, 400];
    d.rows[0].part = [1000, 400];
    const parts = nums('level');
    for (const n of ['5941', '4232', '1709', '6391', '7532']) assert.ok(parts.includes(n), n + ' ' + parts);
    assert.deepEqual(nums('items'), real);
    // each place on its own: the teams and each player real, head to head effective
    const at = { team: nums({ ...all('items'), goldteam: 'level' }), row: nums({ ...all('items'), goldrow: 'level' }), side: nums({ ...all('items'), goldside: 'level' }) };
    const has = (l, yes, no) => { for (const n of yes) assert.ok(l.includes(n), n + ' ' + l); for (const n of no) assert.ok(!l.includes(n), 'not ' + n + ' ' + l); };
    has(at.row, ['1709', '3400', '450', '3850', '3750'], ['2950', '5941', '6391']);
    has(at.side, ['5941', '4232', '2950', '3850', '3750'], ['3400', '1709', '6391']);
    has(at.team, ['6391', '7532', '2950', '3400'], ['3850', '1709', '5941']);
    // the teams' difference on its own (user 2026-12-15): effective 6391 − 7532, the teams' gold real
    const gap = nums({ ...all('items'), golddiff: 'level' });
    has(gap, ['1141', '3850', '3750'], ['100', '6391']);
    has(nums({ ...all('level'), golddiff: 'items' }), ['100', '6391', '7532'], ['1141']);
  } finally { p.close(); }
});

test('the mouse on a gold difference: items and levels, yours minus theirs', () => {
  const p = page('overlay');
  try {
    const d = { total: 100, blue: 3850, red: 3750, right: true, lv: [[7, 1], [9, 1]],
      rows: [{ diff: 2950, own: 3400, foe: 450, lv: [7, 9] }, { diff: -2850, own: 450, foe: 3300, lv: [1, 1] }] };
    const why = (gold, i) => {
      p.on.overlay({ payload: { show: true, d, look: { goldteam: gold, goldrow: gold, goldside: gold } } });
      p.doc.elementFromPoint = () => p.doc.querySelector(`[data-why="${i}"]`);
      p.on['overlay-hover']({ payload: { x: 0.5, y: 0.5 } });
      return [...p.doc.querySelectorAll('.why > *')].map(x => x.textContent).join(' ');
    };
    // level 7: 2791, level 9: 3882 – the same whichever gold is counted
    for (const gold of ['items', 'level']) assert.equal(why(gold, 0), 'Items +2950 · Level −1091 (7 : 9) = +1859');
    assert.equal(why('items', 1), 'Items −2850 · Level 0 (1 : 1) = −2850');
    // the teams: yours is the right column here
    assert.equal(why('items', 5), 'Items −100 · Level +1091 (10 : 8) = +991');
    // components count less: what that takes off is named, when there is any
    d.part = [400, 1000];
    d.rows[0].part = [1000, 400];
    assert.equal(why('level', 0), 'Items +2950 · Components −150 · Level −1091 (7 : 9) = +1709');
    assert.equal(why('level', 5), 'Items −100 · Components −150 · Level +1091 (10 : 8) = +841');
    p.on['overlay-hover']({ payload: null });
    assert.equal(p.doc.querySelector('.why'), null);
  } finally { p.close(); }
});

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
    // the defaults: a gold plate, the strokes, the dark pill (user 2026-12-11)
    assert.ok(box.querySelector('.plate.plate'));
    assert.equal(box.querySelector('.st').textContent, '225');
    assert.ok(box.querySelector('.st').classList.contains('me'));
    assert.deepEqual([...box.querySelectorAll('.pill')].map(n => n.textContent), ['850', '2550']);
    assert.deepEqual([...box.querySelectorAll('.pill')].map(n => n.classList.contains('me') ? 'me' : 'foe'), ['me', 'foe']);
    assert.equal(box.dataset.colors, 'br');
    assert.equal(box.dataset.frame, 'gold');
    const shown = { team: { plate: '.plate.plate', dark: '.plate.dark', team: '.plate.team.ml', split: '.shield.l.me', line: '.plate.line', plain: '.plate.plain' },
      diff: { strokes: '.st', bar: '.war', medal: '.medal', banner: '.ban', gem: '.gem.tot', diamond: '.dm.tot', pill: '.pill.big', plain: '.pl.big' },
      row: { pill: '.pill:not(.big)', diamond: '.dm:not(.tot)', gem: '.gem.row', bar: '.rb', plain: '.pl:not(.big)', chevron: '.chev' } };
    for (const [part, looks] of Object.entries(shown)) {
      for (const [name, sel] of Object.entries(looks)) {
        p.on['overlay-look']({ payload: { [part]: name } });
        assert.ok(box.querySelector(sel), part + ' ' + name);
        // the numbers stay what they are
        if (part === 'row') assert.ok(box.textContent.includes('2550'), name);
        if (part === 'team') assert.ok(box.textContent.includes('57.4k'), name);
      }
    }
    // each player's item gold at the outer sides: your column's in your colour, the coin next to the board
    const g = { rows: [{ diff: 1625, own: 13125, foe: 11500 }, { diff: -1000, own: 10050, foe: 11050 }], blue: 57425, red: 57200 };
    p.on.overlay({ payload: { show: true, look: { side: 'tag', num: 'auto' }, d: { ...g, right: false } } });
    const sg = () => [...box.querySelectorAll('.sg')].map(x => [x.classList.contains('l') ? 'l' : 'r', x.classList.contains('me') ? 'me' : 'foe', x.textContent].join(' '));
    assert.deepEqual(sg(), ['l me 13.1k', 'r foe 11.5k', 'l me 10.1k', 'r foe 11.1k']);
    assert.ok(box.querySelector('.sg.l .in').lastElementChild.classList.contains('coin'));
    // on the red side your numbers stand on the right
    p.on.overlay({ payload: { show: true, d: { ...g, right: true } } });
    assert.deepEqual(sg(), ['l foe 11.5k', 'r me 13.1k', 'l foe 11.1k', 'r me 10.1k']);
    // the bar: as long as the share of the richest player's items
    p.on['overlay-look']({ payload: { side: 'bar' } });
    assert.deepEqual([...box.querySelectorAll('.sg .bar')].map(b => b.style.width), ['10.51vh', '12vh', '10.1vh', '9.19vh']);
    p.on['overlay-look']({ payload: { side: 'hidden' } });
    assert.equal(box.querySelectorAll('.sg').length, 0);
    p.on.overlay({ payload: { show: true, d } });
    // hidden: no team gold, the difference stays
    p.on['overlay-look']({ payload: { team: 'hidden', diff: 'strokes' } });
    assert.ok(!box.querySelector('.tg') && box.querySelector('.st'));
    // the tug of war: your team's share wider (225 ahead: 52 %)
    p.on['overlay-look']({ payload: { diff: 'bar' } });
    assert.equal(box.querySelector('.war .w .me').style.width, '52.25%');
    // the banner points to the richer side; the row bar's number stands at its end; chevrons by the lead
    p.on['overlay-look']({ payload: { diff: 'banner', row: 'bar' } });
    assert.ok(box.querySelector('.ban').classList.contains('l'));
    assert.deepEqual([...box.querySelectorAll('.rb')].map(r => r.classList.contains('l') ? 'l' : 'r'), ['l', 'r']);
    p.on['overlay-look']({ payload: { row: 'chevron' } });
    assert.deepEqual([...box.querySelectorAll('.chev')].map(c => c.querySelectorAll('.cv').length), [2, 3]);
    // colours, metal, size and opacity on the box
    p.on['overlay-look']({ payload: { team: 'plate', colors: 'bo', frame: 'hextech', size: '130', alpha: '70' } });
    assert.equal(box.dataset.colors, 'bo');
    assert.equal(box.dataset.frame, 'hextech');
    assert.equal(box.style.getPropertyValue('--s'), '1.3');
    assert.equal(box.style.opacity, '0.7');
    // the numbers: short and exact; the coins can go
    p.on['overlay-look']({ payload: { num: 'short', row: 'pill' } });
    assert.deepEqual([...box.querySelectorAll('.pill')].map(n => n.textContent), ['850', '2.5k']);
    p.on['overlay-look']({ payload: { num: 'exact' } });
    assert.deepEqual([...box.querySelectorAll('.plate .tg')].map(x => x.textContent), ['57\u2009425', '57\u2009200']);
    assert.ok(box.querySelector('.coin'));
    p.on['overlay-look']({ payload: { coin: false } });
    assert.ok(!box.querySelector('.coin'));
  } finally { p.close(); }
});

test('the benchmarks: next to the lane opponent "v", in ARAM the enemy team\'s average "Ø"', () => {
  const p = page('bench', []);
  try {
    const foe = { cs: 4, gold: 400, kda: 2, kp: 50 };
    const b = { cs: 5, gold: 380, kda: 1, kp: 50, vs: foe, t: foe, opts: {} };
    const marks = () => [...p.doc.querySelectorAll('.n i')].map(x => x.textContent);
    p.on.bench({ payload: { show: true, b: { ...b, avg: true } } });
    assert.deepEqual(marks(), ['Ø', 'Ø', 'Ø', 'Ø']);
    assert.deepEqual([...p.doc.querySelectorAll('.n span')].map(x => x.className), ['up', 'near', 'down', 'up']);
    p.on.bench({ payload: { show: true, b } });
    assert.deepEqual(marks(), ['v', 'v', 'v', 'v']);
    // the cell in its colour, the bar yours of both together (level: half)
    const cells = () => [...p.doc.querySelectorAll('.c')];
    const bar = c => Math.round(parseFloat(c.querySelector('u i').style.width));
    assert.deepEqual(cells().map(c => [c.className.split(' ').pop(), bar(c)]), [['up', 56], ['near', 49], ['down', 33], ['up', 50]]);
    // before minute 2 none
    p.on.bench({ payload: { show: true, b: { ...b, wait: true } } });
    assert.ok(cells().every(c => !/ (up|near|down)/.test(c.className) && c.querySelector('u.off') && bar(c) === 0));
  } finally { p.close(); }
});

test('the benchmarks: "back under the ping" stays in the menu, greyed while it is there', () => {
  const calls = [];
  const p = page('bench', calls);
  try {
    let at = null;
    p.doc.elementFromPoint = () => at;
    const show = layout => p.on.bench({ payload: { show: true, horiz: true, layout, b: { opts: {}, wait: true } } });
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
    // (the menu still open from before: its entry wakes up without opening it again)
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
