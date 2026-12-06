// Tools → Game settings (gamecfg-view.js): profiles, the profile at sign-in, backups and restoring.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, P } = require('./harness');

// the last action (every action reloads the page's data with 'get' afterwards)
const lastCall = (app, ch) => app.called(ch).filter(c => c.args[0] !== 'get').slice(-1)[0];
async function withApp(opts, fn) {
  const app = await boot(opts);
  try {
    await fn(app);
    assert.deepEqual(app.errors.map(String), [], 'no script errors');
  } finally { app.close(); }
}
// the 'gs' channel: the page's data for 'get', ok for the rest
const gsReply = (data) => (action) => (action === 'get' ? data : { ok: true });
const DATA = {
  me: P(1), why: null,
  profiles: [{ id: 'p1', name: 'Main', at: 1700000000000, from: P(1), parts: ['interface', 'gameplay', 'sound', 'hotkeys'], diff: 0 },
    { id: 'p2', name: 'Keys only', at: 1700000000000, from: P(2), parts: ['hotkeys'], diff: 7 }],
  autoAll: 'p1', auto: { [P(3)]: 'none' },
  backups: { [P(1)]: [{ at: 1700000500000, why: 'before', name: 'Keys only' }, { at: 1700000000000, why: 'original', name: null }], [P(2)]: [{ at: 1, why: 'original' }] },
};

test('game settings: profiles with their parts and differences, the profile at sign-in per account, backups', () =>
  withApp({ replies: { gs: gsReply(DATA) } }, async (app) => {
    await app.click('#navTools');
    assert.ok(app.visible('#gsBox .gs-status.ok'), 'League open on an account');
    const cards = app.$$('#gsBox .gs-prof');
    assert.equal(cards.length, 2);
    assert.match(cards[0].textContent, /same as now/);
    assert.match(cards[1].textContent, /7 differences/);
    assert.deepEqual([...cards[1].querySelectorAll('.chip.on')].map(c => c.dataset.gspart), ['hotkeys']);
    // every account at sign-in: Main; Player3 keeps its own
    assert.equal(app.$('#gsBox select[data-gsauto="all"]').value, 'p1');
    assert.equal(app.$(`#gsBox select[data-gsauto="${P(3)}"]`).value, 'none');
    assert.equal(app.$(`#gsBox select[data-gsauto="${P(2)}"]`).value, 'p1', 'what every account gets');
    assert.ok(!app.$(`#gsBox select[data-gsauto="${P(2)}"] option[value=""]`), 'no "like all"');
    // the signed-in account's backups: the original can't be thrown away
    const bks = app.$$('#gsBox .gs-bk');
    assert.equal(bks.length, 2);
    assert.match(bks[0].textContent, /Before “Keys only”/);
    assert.ok(bks[1].classList.contains('orig') && !bks[1].querySelector('[data-gs="drop"]'));
  }));

test('game settings: put a profile on, change its parts, set the profile at sign-in, restore a backup', () =>
  withApp({ replies: { gs: gsReply(DATA) } }, async (app) => {
    await app.click('#navTools');
    assert.equal(app.$('#gsBox [data-gsid="p2"] [data-gs="apply"]').textContent, 'Apply to Player1');
    assert.equal(app.$('#gsBox [data-gsid="p2"] [data-gs="update"]').textContent, "Override with Player1's settings");
    assert.equal(app.$('#gsBox [data-gs="save"]').textContent, "Save Player1's settings");
    await app.click('#gsBox [data-gsid="p2"] [data-gs="apply"]');
    assert.deepEqual(lastCall(app, 'gs').args, ['apply', 'p2']);
    await app.click('#gsBox [data-gsid="p2"] [data-gspart="sound"]');
    assert.deepEqual(lastCall(app, 'gs').args, ['parts', 'p2', ['hotkeys', 'sound']]);
    // the last part can't go
    const before = app.called('gs').length;
    await app.click('#gsBox [data-gsid="p2"] [data-gspart="hotkeys"]');
    await app.click('#gsBox [data-gsid="p2"] [data-gspart="hotkeys"]');
    assert.ok(app.called('gs').every((c, i) => i < before || c.args[0] !== 'parts' || c.args[2].length));
    await app.type(`#gsBox select[data-gsauto="${P(2)}"]`, 'none');
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', P(2), 'none']);
    // restoring asks first
    await app.click('#gsBox .gs-bk.orig [data-gs="restore"]');
    assert.ok(!app.$('#confirm').hidden);
    await app.click('#confirmYes');
    assert.deepEqual(lastCall(app, 'gs').args, ['restore', 1700000000000]);
  }));

test('game settings: without League nothing can be written, and the page says why', () =>
  withApp({ replies: { gs: gsReply({ ...DATA, me: null, why: 'inGame', profiles: DATA.profiles.map(p => ({ ...p, diff: null })) }) } }, async (app) => {
    await app.click('#navTools');
    assert.match(app.$('#gsBox .gs-status').textContent, /Not during a game/);
    assert.ok(app.$('#gsBox [data-gs="save"]').disabled);
    assert.ok(app.$('#gsBox [data-gsid="p1"] [data-gs="apply"]').disabled);
    assert.ok(!app.$('#gsBox .gs-bk'), 'backups only for the signed-in account');
    assert.ok(!app.$('#gsBox .gs-diff'));
  }));

test('game settings: "Nothing (off)" for every account sticks – also when the page is redrawn while the list is open, or a slow answer comes late', async () => {
  const st = { me: P(1), why: null, profiles: [{ id: 'p1', name: 'Main', at: 1, from: P(1), parts: ['interface'], diff: 0 }], autoAll: 'p1', auto: {}, backups: {} };
  let slow = null;
  const reply = (a, who, v) => {
    if (a === 'get') {
      const copy = JSON.parse(JSON.stringify(st));
      if (slow) { const s = slow; slow = null; return new Promise(r => setTimeout(() => r(copy), s)); }
      return copy;
    }
    if (a === 'auto' && who === 'all') st.autoAll = st.profiles.some(p => p.id === v) ? v : null;
    return { ok: true };
  };
  await withApp({ replies: { gs: reply } }, async (app) => {
    await app.click('#navTools');
    const sel = () => app.$('#gsBox select[data-gsauto="all"]');
    assert.equal(sel().value, 'p1');
    // the list is open (focused) when the page is drawn again: it stays the same element
    const open = sel();
    open.focus();
    slow = 80;
    const late = app.w.loadGs();     // an answer that comes late, with Main still in it
    app.w.renderGs();
    assert.equal(sel(), open, 'not swapped while in use');
    await app.type(open, '');
    await late;
    await new Promise(r => setTimeout(r, 150));
    await app.settle();
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', 'all', '']);
    assert.equal(st.autoAll, null);
    assert.equal(sel().value, '', 'shows "Nothing (off)"');
  });
});

test('game settings: the choice for every account goes onto every account – also those set on their own', async () => {
  const st = { me: P(1), why: null, profiles: [{ id: 'p1', name: 'Main', at: 1, from: P(1), parts: ['interface'], diff: 0 },
    { id: 'p2', name: 'ARAM', at: 1, from: P(1), parts: ['hotkeys'], diff: 0 }], autoAll: 'p1', auto: { [P(3)]: 'none' }, backups: {} };
  const reply = (a, who, v) => {
    if (a === 'get') return JSON.parse(JSON.stringify(st));
    if (a === 'auto' && who === 'all') { st.autoAll = st.profiles.some(p => p.id === v) ? v : null; st.auto = {}; }
    else if (a === 'auto') { if (v === (st.autoAll || 'none')) delete st.auto[who]; else st.auto[who] = v; }
    return { ok: true };
  };
  await withApp({ replies: { gs: reply } }, async (app) => {
    await app.click('#navTools');
    const acc = id => app.$(`#gsBox select[data-gsauto="${id}"]`).value;
    assert.equal(acc(P(3)), 'none');
    await app.type('#gsBox select[data-gsauto="all"]', 'p2');
    // at once, before any answer
    assert.deepEqual([P(1), P(2), P(3)].map(acc), ['p2', 'p2', 'p2']);
    await new Promise(r => setTimeout(r, 60));
    await app.settle();
    assert.deepEqual([P(1), P(2), P(3)].map(acc), ['p2', 'p2', 'p2']);
    assert.deepEqual(st.auto, {});
    // one account apart, then "Nothing" for all: that one too
    await app.type(`#gsBox select[data-gsauto="${P(2)}"]`, 'p1');
    await new Promise(r => setTimeout(r, 60));
    await app.settle();
    assert.deepEqual(st.auto, { [P(2)]: 'p1' });
    await app.type('#gsBox select[data-gsauto="all"]', '');
    await new Promise(r => setTimeout(r, 60));
    await app.settle();
    assert.deepEqual([P(1), P(2), P(3)].map(acc), ['none', 'none', 'none']);
    assert.equal(st.autoAll, null);
  });
});
