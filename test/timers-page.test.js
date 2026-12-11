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
      { heal: true, x: 0.694, y: 0.388, until: null, mark: 'exp' },
      { heal: true, plant: true, x: 0.548, y: 0.564, until: null, mark: '?' },
    ] } });
    const t = [...p.w.document.querySelectorAll('.t')];
    assert.deepEqual(t.map(e => e.textContent), ['45', '~30', '~1:30Tab', '0', '?']);
    assert.ok(t[2].querySelector('.tab'));
    assert.ok(t[3].classList.contains('exp') && !t[3].hidden);
    assert.ok(t[4].classList.contains('unk') && t[4].classList.contains('plant'));
    // an inhibitor's timer as before
    p.on.timers({ payload: { show: true, now: 100, team: 100, list: [{ x: 0.3, y: 0.3, until: 160, team: 100, inhib: true }] } });
    assert.equal(p.w.document.querySelector('.t').textContent, '1:00');
  } finally { p.close(); }
});

test('the objective alert shows in its own window only, and a click closes it', () => {
  const alert = { text: 'Dragon 0:19', key: 'dragon@600' };
  // the timers' window on the minimap: never the alert (it covered the teammates' health bars)
  const m = page();
  try {
    m.on.timers({ payload: { show: true, now: 100, team: 100, list: [], alert } });
    assert.ok(!m.w.document.getElementById('strip').classList.contains('on'));
  } finally { m.close(); }
  const a = page('#alert');
  try {
    assert.ok(a.w.document.body.classList.contains('solo'));
    a.on.timers({ payload: { show: true, alert } });
    const strip = a.w.document.getElementById('strip');
    assert.ok(strip.classList.contains('on'));
    assert.match(strip.textContent, /Dragon 0:19/);
    // a click on it: closed, also when the same spawn is sent again
    a.w.document.elementFromPoint = () => strip.querySelector('.alert');
    a.on['timers-click']({ payload: { x: 0.9, y: 0.5 } });
    assert.ok(!strip.classList.contains('on'));
    a.on.timers({ payload: { show: true, alert } });
    assert.ok(!strip.classList.contains('on'));
  } finally { a.close(); }
});
