// A friend request to another player with one click (friends.js): on the Live rows, the player page;
// none at your own accounts, friends and players without a name.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, sampleState, P } = require('./harness');

async function withApp(opts, fn) {
  const app = await boot(opts);
  try {
    await fn(app);
    assert.deepEqual(app.errors.map(String), [], 'no script errors');
  } finally { app.close(); }
}
const m = (puuid, name) => ({ puuid, summonerId: name, gameName: name, tagLine: 'EUW', iconId: 1, position: 'TOP', solo: null, flex: null });
const lobby = { clientUp: true, phase: 'Lobby', me: P(1), lobby: { queueId: 420, members: [m(P(1), 'Me'), m('f1', 'Buddy'), m('f2', 'Clean'), m('f3', 'Asked'), m('f4', '')] } };
const st = (clientUp = true) => sampleState({ live: { clientUp, puuid: P(1), phase: clientUp ? 'Lobby' : null, waits: [] } });
const later = async (app) => { await new Promise((r) => setTimeout(r, 60)); await app.settle(); };
const btn = (app, id) => app.$(`[data-fr="${id}"]`);

test('friends: one click asks a stranger; none at yourself, friends and hidden names; a sent one shows', () =>
  withApp({ state: st(), replies: { live: lobby, friends: { friends: ['f1'], asked: ['f3'] }, 'friend-add': { ok: true, now: 'asked' } } }, async (app) => {
    await app.click('#navLive');
    await later(app);
    assert.equal(app.$$('.p-row').length, 5);
    assert.ok(!btn(app, P(1)) && !btn(app, 'f4'));
    assert.equal(btn(app, 'f2').previousElementSibling.textContent, 'Clean'); // right beside the name
    assert.ok(btn(app, 'f1').hidden && !btn(app, 'f2').hidden && !btn(app, 'f2').disabled);
    assert.ok(btn(app, 'f3').disabled);
    assert.equal(app.called('friend-add').length, 0); // nothing goes out by itself
    await app.click(btn(app, 'f2'));
    assert.deepEqual(app.called('friend-add').map((c) => c.args), [['f2']]);
    assert.ok(btn(app, 'f2').disabled);
    assert.equal(btn(app, 'f2').title, 'Friend request sent');
    assert.equal(app.$('#toast').textContent.trim(), 'Friend request sent');
    // the row is drawn again: still sent, and the player page didn't open
    app.w.eval('renderLive(true)');
    await app.settle();
    assert.ok(btn(app, 'f2').disabled);
    assert.ok(app.$('#viewPlayer').hidden);
  }));

test('friends: one who had asked you is a friend then; League refusing or closed says so, the button stays', () => {
  let reply = { ok: false, why: 'refused' };
  return withApp({ state: st(), replies: { live: lobby, friends: null, 'friend-add': () => reply } }, async (app) => {
    await app.click('#navLive');
    await later(app);
    const says = async () => { await app.click(btn(app, 'f2')); return app.$('#toast').textContent.trim(); };
    assert.equal(await says(), "League didn't take the request.");
    assert.ok(!btn(app, 'f2').disabled);
    reply = { ok: false, why: 'noClient' };
    assert.equal(await says(), 'Open League first.');
    reply = { ok: true, now: 'friends' };
    assert.equal(await says(), "You're friends");
    assert.ok(btn(app, 'f2').hidden);
  });
});

test('friends: the player page has it with its words, none while League is closed', async () => {
  const open = (app) => app.w.eval("openPlayer({ puuid: 'f2', gameName: 'Clean', tagLine: 'EUW', region: 'EUW' })");
  const replies = { live: lobby, friends: { friends: [], asked: [] }, 'friend-add': { ok: true, now: 'asked' } };
  await withApp({ state: st(), replies }, async (app) => {
    open(app);
    await later(app);
    const b = app.$('#plHead .ov-nl [data-fr="f2"]'); // right beside the name
    assert.equal(app.$('#plHead h1').dataset.cp, 'Clean#EUW');
    assert.equal(b.textContent, 'Add friend');
    await app.click(b);
    assert.equal(app.$('#plHead [data-fr="f2"]').textContent, 'Friend request sent');
  });
  await withApp({ state: st(false), replies: { ...replies, live: { clientUp: false } } }, async (app) => {
    open(app);
    await later(app);
    assert.ok(!app.$('#plHead [data-fr]'));
    assert.equal(app.called('friends').length, 0);
  });
});
