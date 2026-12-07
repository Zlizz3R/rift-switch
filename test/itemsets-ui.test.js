// Tools → For every account → Item sets (itemsets-view.js): the shared list, taking sets, the choice at
// sign-in per account, putting them on now, own sets back.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, P } = require('./harness');

const lastCall = (app, ch) => app.called(ch).filter(c => c.args[0] !== 'get').slice(-1)[0];
async function withApp(opts, fn) {
  const app = await boot(opts);
  try {
    await fn(app);
    assert.deepEqual(app.errors.map(String), [], 'no script errors');
  } finally { app.close(); }
}
const DATA = () => ({
  me: P(1), why: null, all: true, off: [P(3)], original: true, originals: [P(1)],
  sets: [{ uid: 'LOL_a', title: 'Ahri mid', champs: [103], maps: [11], blocks: 3, from: P(1), at: 1700000000000, here: true },
    { uid: 'LOL_b', title: 'ARAM', champs: [], maps: [12], blocks: 2, from: P(2), at: 1700000000000, here: false }],
  own: [{ uid: 'LOL_c', title: 'Garen top', champs: [86] }],
});

test('item sets: a card of their own next to the game settings; the shared list, own sets to take, the accounts at sign-in', () => {
  const st = DATA();
  const reply = (a, v) => { if (a === 'get') return JSON.parse(JSON.stringify(st)); if (a === 'all') st.all = v; return a === 'take' ? { ok: true, n: 1 } : { ok: true }; };
  return withApp({ replies: { is: reply } }, async (app) => {
    await app.click('#navTools');
    await app.settle();
    assert.ok(app.visible('#gsBox') && app.visible('#isBox'), 'both cards at once');
    assert.match(app.$('#isBox [data-is="takeAll"]').textContent, /Take all from /);
    // one card; single accounts and the own sets back folded under More
    assert.equal(app.$$('#isBox .gs-main').length, 1);
    assert.ok(app.$('#isBox details.gs-more [data-isoff]'));
    assert.ok(app.visible('#isBox .gs-status.ok'));
    assert.deepEqual(app.$$('#isBox .is-set:not(.own) .is-t b').map(b => b.textContent), ['Ahri mid', 'ARAM']);
    // which ones the signed-in account has
    assert.ok(app.$('#isBox [data-isuid="LOL_a"] .gs-diff.same'));
    assert.ok(!app.$('#isBox [data-isuid="LOL_b"] .gs-diff'));
    // one own set taken
    await app.click('#isBox [data-isuid="LOL_c"] [data-is="take"]');
    assert.deepEqual(lastCall(app, 'is').args, ['take', 'LOL_c']);
    // the accounts: all ticked but the one left out
    assert.equal(app.$(`#isBox [data-isoff="${P(3)}"]`).checked, false);
    assert.equal(app.$(`#isBox [data-isoff="${P(2)}"]`).checked, true);
    const box = app.$(`#isBox [data-isoff="${P(2)}"]`);
    box.checked = false;
    box.dispatchEvent(new app.w.Event('change', { bubbles: true }));
    await app.settle();
    assert.deepEqual(lastCall(app, 'is').args, ['off', P(2), true]);
    // every account gets them, this one too: they go on by themselves – no button
    assert.ok(!app.$('#isBox [data-is="apply"]'));
    app.$('#isAll').checked = false;
    app.$('#isAll').dispatchEvent(new app.w.Event('change', { bubbles: true }));
    await app.settle();
    assert.deepEqual(lastCall(app, 'is').args, ['all', false]);
    // off: on now by a click
    await app.click('#isBox [data-is="apply"]');
    assert.deepEqual(lastCall(app, 'is').args, ['apply']);
  });
});

test('item sets: League closed – nothing to take or put on, the list stays', () =>
  withApp({ replies: { is: (a) => (a === 'get' ? { ...DATA(), me: null, why: 'noClient', own: null, original: false } : { ok: true }) } }, async (app) => {
    await app.click('#navTools');
    await app.settle();
    assert.ok(app.$('#isBox [data-is="takeAll"]').disabled);
    assert.ok(!app.$('#isBox [data-is="apply"]'));
    assert.equal(app.$$('#isBox .is-set').length, 2);
  }));
