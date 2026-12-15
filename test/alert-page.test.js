// The objective alert's page (ui/alert.html + alert.js): a big monster within a minute, in the Baron
// banner's style.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const { JSDOM } = require('jsdom');

const UI = path.join(__dirname, '..', 'ui');

function page(hash = '') {
  const html = fs.readFileSync(path.join(UI, 'alert.html'), 'utf8').replace('<script src="alert.js"></script>', '');
  const dom = new JSDOM(html, { pretendToBeVisual: true, runScripts: 'dangerously', url: 'http://tauri.localhost/alert.html' + hash });
  const w = dom.window;
  const on = {};
  const sent = [];
  w.__TAURI__ = { core: { invoke: (_, a) => { sent.push(a); return Promise.resolve(); } }, event: { listen: (name, f) => { on[name] = f; return Promise.resolve(() => {}); } } };
  w.eval(fs.readFileSync(path.join(UI, 'alert.js'), 'utf8'));
  const q = s => w.document.querySelector(s);
  return { w, on, q, sent, close: () => w.close() };
}
const ALERT = { kind: 'mountain', name: 'Mountain', until: 600, total: 60, key: 'dragon600' };

test('the alert: time, name, picture and a bar', () => {
  const p = page();
  try {
    p.on.alert({ payload: { show: true, now: 558.2, alert: ALERT } });
    const box = p.q('#a');
    assert.ok(box.classList.contains('on') && box.classList.contains('mountain'));
    assert.deepEqual([p.q('.time').textContent, p.q('.name').textContent], ['0:42', 'Mountain']);
    assert.match(p.q('.bar b').style.width, /^69\.\d+%$/);
    // the round portrait until the big picture is there
    assert.ok(p.q('.pic').classList.contains('round'));
    assert.match(p.q('.pic').style.backgroundImage, /dragon_circle_earth/);
    p.on['alert-art']({ payload: { mountain: 'data:image/jpeg;base64,AAAA' } });
    assert.ok(!p.q('.pic').classList.contains('round'));
    assert.match(p.q('.pic').style.backgroundImage, /base64,AAAA/);
    // the last ten seconds stand out; spawned: gone
    p.on.alert({ payload: { show: true, now: 591, alert: ALERT } });
    assert.ok(p.q('.time').classList.contains('last'));
    p.on.alert({ payload: { show: true, now: 600.5, alert: ALERT } });
    assert.ok(!box.classList.contains('on'));
  } finally { p.close(); }
});

test('only its × closes it, and that spawn stays closed', () => {
  const p = page();
  try {
    const box = p.q('#a');
    p.on.alert({ payload: { show: true, now: 550, alert: ALERT } });
    p.w.document.elementFromPoint = () => p.q('.name');
    p.on['alert-hover']({ payload: { x: 0.5, y: 0.5 } });
    assert.ok(box.classList.contains('hov'));
    p.on['alert-hover']({ payload: null });
    assert.ok(!box.classList.contains('hov'));
    // its box goes to the background part: a press in it may drag it
    assert.equal(p.sent.filter(a => a.ch === 'alert-box').length, 1);
    // beside the ×: nothing happens (the user wanted to move it, 2026-12-14)
    p.on['alert-click']({ payload: { x: 0.5, y: 0.5 } });
    assert.ok(box.classList.contains('on'));
    p.w.document.elementFromPoint = () => p.q('.x');
    p.on['alert-click']({ payload: { x: 0.95, y: 0.5 } });
    assert.ok(!box.classList.contains('on'));
    // sent again (its kind read in the Tab strip meanwhile): still closed; the next one shows
    p.on.alert({ payload: { show: true, now: 552, alert: { ...ALERT, kind: 'cloud', name: 'Cloud' } } });
    assert.ok(!box.classList.contains('on'));
    p.on.alert({ payload: { show: true, now: 850, alert: { ...ALERT, until: 900, key: 'dragon900' } } });
    assert.ok(box.classList.contains('on'));
  } finally { p.close(); }
});

test('every monster has its colours and its round portrait', () => {
  const css = fs.readFileSync(path.join(UI, 'alert.html'), 'utf8');
  const rs = fs.readFileSync(path.join(__dirname, '../src-tauri/src/art.rs'), 'utf8');
  const kinds = [...rs.matchAll(/pic\(\s*"(\w+)"/g)].map(m => m[1]);
  assert.equal(kinds.length, 10);
  const p = page();
  try {
    const seen = new Set();
    for (const [i, kind] of [...kinds, 'dragon'].entries()) {
      if (kind !== 'dragon') assert.ok(css.includes(`#a.${kind} {`), kind);
      p.on.alert({ payload: { show: true, now: 0, alert: { ...ALERT, kind, until: 50, key: 'k' + i } } });
      seen.add(p.q('.pic').style.backgroundImage);
    }
    assert.equal(seen.size, 11);
  } finally { p.close(); }
});

test('in Settings every monster comes in turn, and nothing runs while Settings is closed', async () => {
  const p = page('#preview');
  try {
    let runs = 0;
    const set = p.w.setInterval;
    p.w.setInterval = (...a) => { runs++; return set(...a); };
    p.w.preview({ infernal: 'x.jpg' }, { infernal: 'Infernal spawnt' }, { form: 'wide' }, true);
    assert.equal(p.q('.name').textContent, 'Infernal spawnt');
    assert.match(p.q('.pic').style.backgroundImage, /x\.jpg/);
    assert.equal(runs, 1);
    // the pill: the round portrait
    p.w.preview({ infernal: 'x.jpg' }, {}, { form: 'slim' }, false);
    assert.ok(p.q('#a').classList.contains('slim'));
    assert.match(p.q('.pic').style.backgroundImage, /dragon_circle_fire/);
    assert.equal(runs, 1);
  } finally { p.close(); }
});

test('every look: the round picture only in its own, the frame runs down in "frame"', () => {
  const rs = fs.readFileSync(path.join(__dirname, '../src-tauri/src/alert.rs'), 'utf8');
  const forms = [...rs.match(/"alertLook",\s*"form",\s*&\[([^\]]*)\]/)[1].matchAll(/"(\w+)"/g)].map(m => m[1]);
  assert.deepEqual(forms, ['compact', 'slim', 'wide', 'mirror', 'frame']);
  const html = fs.readFileSync(path.join(UI, 'index.html'), 'utf8');
  const picks = html.match(/data-pick="alertLook">(.*?)<\/select>/)[1];
  const p = page();
  try {
    p.on['alert-art']({ payload: { mountain: 'data:image/jpeg;base64,AAAA' } });
    for (const form of forms) {
      assert.ok(picks.includes(`value="${form}"`), form);
      p.on.alert({ payload: { show: true, now: 570, look: { form, side: 'r' }, alert: ALERT } });
      assert.ok(p.q('#a').classList.contains(form));
      assert.equal(p.q('.pic').classList.contains('round'), form === 'slim', form);
      assert.match(p.q('.run .go').getAttribute('stroke-dasharray'), /^(50\.00|49\.\d+) 100$/);
    }
  } finally { p.close(); }
});
