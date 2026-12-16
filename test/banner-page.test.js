// The Baron and Elder banner's page (ui/banner.html + banner.js), and what every overlay window needs.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const { JSDOM } = require('jsdom');

const ROOT = path.join(__dirname, '..');
const UI = path.join(ROOT, 'ui');

function page(hash = '') {
  const html = fs.readFileSync(path.join(UI, 'banner.html'), 'utf8').replace('<script src="banner.js"></script>', '');
  const dom = new JSDOM(html, { pretendToBeVisual: true, runScripts: 'dangerously', url: 'http://tauri.localhost/banner.html' + hash });
  const w = dom.window, on = {};
  w.document.elementFromPoint = () => null;
  if (!hash) w.__TAURI__ = { event: { listen: (n, f) => { on[n] = f; return Promise.resolve(() => {}); } } };
  w.eval(fs.readFileSync(path.join(UI, 'banner.js'), 'utf8'));
  return { w, on, doc: w.document, close: () => w.close() };
}
// A bar's width: the page counts down from when the list came, so a slow machine is a few
// hundredths of a percent further (CI saw 49.99 % for 50 % on 2026-12-16).
const near = (width, want) => assert.ok(Math.abs(parseFloat(width) - want) < 0.5, `${width} is not about ${want}%`);
const LIST = [{ kind: 'baron', mine: true, until: 1680, total: 180, champs: [{ id: 103 }, { id: 62 }] },
  { kind: 'elder', mine: false, until: 1605, total: 150, champs: [{ id: 238 }] }];

test('the banner: who has the buff, the exact time and the bar', () => {
  const p = page();
  try {
    p.on['banner-art']({ payload: { baron: 'data:image/jpeg;base64,AAAA' } });
    p.on.banner({ payload: { show: true, now: 1590, mini: false, list: LIST } });
    const [a, b] = p.doc.querySelectorAll('.b');
    assert.ok(a.classList.contains('baron') && a.classList.contains('me') && b.classList.contains('foe'));
    assert.deepEqual([...p.doc.querySelectorAll('.time')].map(x => x.textContent), ['1:30', '0:15']);
    near(a.querySelector('.bar b').style.width, 50);
    assert.ok(b.querySelector('.time').classList.contains('soon'));
    assert.equal(a.querySelectorAll('.champs i').length, 2);
    assert.match(a.querySelector('.pic').style.backgroundImage, /data:image\/jpeg/);
    // no picture yet: the round one stands in
    assert.match(b.querySelector('.pic').style.backgroundImage, /dragon_circle_elder/);
    // the mouse on the button: it lights up
    p.doc.elementFromPoint = () => a.querySelector('.min');
    p.on['banner-hover']({ payload: { x: 0.95, y: 0.1 } });
    assert.ok(a.classList.contains('hov') && a.querySelector('.min').classList.contains('hot') && !b.classList.contains('hov'));
    // one dies: the list comes again without them
    p.on.banner({ payload: { show: true, now: 1600, mini: false, list: [{ ...LIST[0], champs: [{ id: 62 }] }] } });
    assert.deepEqual([...p.doc.querySelectorAll('.champs i')].map(x => x.dataset.id), ['62']);
    p.on.banner({ payload: { show: false } });
    assert.ok(!p.doc.getElementById('box').classList.contains('on'));
  } finally { p.close(); }
});

test('the small banner: the round picture with a bar or a ring, the time where the shape has one', () => {
  const p = page();
  try {
    const small = form => p.on.banner({ payload: { show: true, now: 1590, mini: true, look: { form }, list: LIST } });
    for (const [form, time] of [['right', false], ['under', false], ['ring', false], ['ringin', true], ['ringtime', true]]) {
      small(form);
      assert.equal(p.doc.querySelectorAll(`.m.${form} .ic`).length, 2, form);
      assert.equal(p.doc.querySelectorAll('.champs, .time').length, 0, form);
      assert.deepEqual([...p.doc.querySelectorAll('.t')].map(x => x.textContent), time ? ['1:30', '0:15'] : [], form);
      if (form === 'right' || form === 'under') near(p.doc.querySelector('.bar b').style.width, 50);
      else near(p.doc.querySelector('.rg').style.getPropertyValue('--p'), 50);
      // the upright ones side by side
      assert.equal(p.doc.getElementById('box').classList.contains('row'), form !== 'right');
    }
    // the time in the ring
    small('ringin');
    assert.ok(p.doc.querySelector('.rg .t'));
    // a shape that isn't there: the first one
    small('x');
    assert.ok(p.doc.querySelector('.m.ringin'));
  } finally { p.close(); }
});

test('the big shapes, the gold since the kill and the fallen', () => {
  const p = page();
  try {
    const list = [{ ...LIST[0], gold: 2140, champs: [{ id: 103 }, { id: 62, out: true }, { id: 86 }] }, { ...LIST[1], gold: -350 }];
    const big = look => p.on.banner({ payload: { show: true, now: 1590, mini: false, unit: 5, look, list } });
    const ids = () => [...p.doc.querySelectorAll('.b.baron .champs i')].map(x => x.dataset.id + (x.classList.contains('out') ? '-' : ''));
    const widths = () => [...p.doc.querySelectorAll('.b')].map(x => Number(x.style.getPropertyValue('--w')).toFixed(1));
    for (const form of ['full', 'mirror', 'frame']) {
      big({ big: form });
      assert.equal(p.doc.querySelectorAll('.b.' + form).length, 2);
      assert.deepEqual(widths(), ['100.0', '100.0']);
      assert.deepEqual(ids(), ['103', '86']);
      assert.equal(p.doc.querySelectorAll('.gain').length, 0);
      // the bar, or the frame itself
      assert.equal(p.doc.querySelectorAll('.bar').length, form === 'frame' ? 0 : 2);
    }
    near(p.doc.querySelector('.run rect').getAttribute('stroke-dasharray'), 50);
    // compact: from the time to the last portrait, the fallen count when they stay, the gold has its place
    big({ big: 'slim' });
    assert.deepEqual(widths(), ['42.8', '32.1']);
    big({ big: 'slim', fallen: true, gold: true, side: 'r' });
    assert.deepEqual(ids(), ['103', '62-', '86']);
    assert.deepEqual(widths(), ['71.1', '49.7']);
    assert.equal(p.doc.getElementById('box').dataset.side, 'r');
    assert.deepEqual([...p.doc.querySelectorAll('.gain')].map(x => x.textContent), ['+2.1k', '−350']);
    assert.ok(p.doc.querySelectorAll('.gain')[1].classList.contains('less'));
    // the gold isn't known (the app came after the kill): none
    p.on.banner({ payload: { show: true, now: 1590, mini: false, look: { gold: true }, list: LIST.map(x => ({ ...x, gold: null })) } });
    assert.equal(p.doc.querySelectorAll('.gain').length, 0);
    assert.ok(p.doc.querySelector('.b.full'));
    // the same widths in banner.rs
    const rs = fs.readFileSync(path.join(ROOT, 'src-tauri', 'src', 'banner.rs'), 'utf8');
    const m = rs.match(/([\d.]+) \+ ([\d.]+) \* n\.min\(5\) as f64 \+ if gold \{ ([\d.]+) \}/);
    assert.deepEqual(m.slice(1).map(x => (x * 100).toFixed(1)), ['21.4', '10.7', '17.6']);
  } finally { p.close(); }
});

test('a big one keeps its size while its window changes', () => {
  const p = page();
  try {
    const box = p.doc.getElementById('box');
    const show = n => p.on.banner({ payload: { show: true, now: 1590, mini: false, unit: 5, shape: n === 5 ? 500 / 85 : 572 / 170, look: { big: 'slim' },
      list: [{ ...LIST[0], champs: [1, 2, 3, 4, 5].slice(0, n).map(id => ({ id })) }] } });
    p.w.innerWidth = 500; p.w.innerHeight = 85;
    show(5);
    assert.equal(box.style.getPropertyValue('--v'), '5.0000px');
    // four fall: narrower at once, no waiting for the window, and not blown up in the old one
    show(1);
    assert.equal(box.style.visibility, '');
    assert.equal(box.style.getPropertyValue('--v'), '5.0000px');
  } finally { p.close(); }
});

test('small and big change places: nothing shows until the window has its new size', () => {
  const p = page();
  try {
    const box = p.doc.getElementById('box');
    const size = (w, h) => { p.w.innerWidth = w; p.w.innerHeight = h; };
    size(475, 81);
    p.on.banner({ payload: { show: true, now: 1590, mini: false, shape: 475 / 81, look: { bg: 'dark', colors: 'bo', alpha: '70' }, list: LIST.slice(0, 1) } });
    assert.equal(box.style.visibility, '');
    assert.deepEqual([box.dataset.bg, box.dataset.colors, box.style.opacity], ['dark', 'bo', '0.7']);
    // Tab up: the small one, the window still as wide as the big one
    p.on.banner({ payload: { show: true, now: 1591, mini: true, shape: 70 / 85, list: LIST.slice(0, 1) } });
    assert.equal(box.style.visibility, 'hidden');
    size(70, 85);
    p.w.dispatchEvent(new p.w.Event('resize'));
    assert.equal(box.style.visibility, '');
  } finally { p.close(); }
});

test('its pictures in Settings: sample banners without a game, as big as banner.rs makes them', () => {
  const p = page('#preview');
  try {
    assert.equal(p.doc.querySelectorAll('.b').length, 2);
    const rs = fs.readFileSync(path.join(ROOT, 'src-tauri', 'src', 'banner.rs'), 'utf8');
    const cells = rs.slice(rs.indexOf('pub fn cell('), rs.indexOf('w: w * size'));
    for (const form of ['right', 'under', 'ring', 'ringin', 'ringtime']) {
      const m = cells.match(new RegExp(`(?:"${form}"\\)${form === 'ringtime' ? '|        _' : ''}) => \\(([\\d.]+), ([\\d.]+), ([\\d.]+), (true|false)\\)`));
      const [w, h, gap] = m.slice(1, 4).map(Number);
      const want = m[4] === 'true' ? [2 * w + gap, h] : [w, 2 * h + gap];
      assert.deepEqual([...p.w.preview({}, true, { form })].map(x => x.toFixed(4)), want.map(x => x.toFixed(4)), form);
      assert.equal(p.doc.querySelectorAll('.m.' + form).length, 2);
    }
    assert.deepEqual([...p.w.preview({}, false)].map(x => x.toFixed(4)), ['0.3300', (0.33 * (2 * 0.152 + 0.018)).toFixed(4)]);
  } finally { p.close(); }
});

// The alert's window was missing there from 1.4.6 on: its page heard no event, so no alert ever showed.
test('every overlay window may listen to the app (capabilities/default.json)', () => {
  const src = path.join(ROOT, 'src-tauri', 'src');
  const all = fs.readdirSync(src).filter(f => f.endsWith('.rs')).map(f => fs.readFileSync(path.join(src, f), 'utf8'));
  const may = JSON.parse(fs.readFileSync(path.join(ROOT, 'src-tauri', 'capabilities', 'default.json'), 'utf8')).windows;
  let seen = 0;
  for (const s of all) {
    for (const m of s.matchAll(/overlay_window\(\s*([A-Z_]+|"[a-z]+")/g)) {
      const label = m[1].startsWith('"') ? m[1].slice(1, -1) : (s.match(new RegExp('const ' + m[1] + ': &str = "([a-z]+)"')) || [])[1];
      assert.ok(label && may.includes(label), `${m[1]} (${label}) is missing in capabilities/default.json`);
      seen++;
    }
  }
  assert.ok(seen >= 7, 'found ' + seen);
});
