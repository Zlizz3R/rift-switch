// The Stream page (stream-view.js), next to Tools: start, the room code, the viewers, end – and watching a friend's code.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot } = require('./harness');

async function withApp(opts, fn) {
  const app = await boot(opts);
  try {
    await fn(app);
    assert.deepEqual(app.errors.map(String), [], 'no script errors');
  } finally { app.close(); }
}

const ON = {
  on: true, ok: true, code: 'KRM7-X2QP', open: true, failed: false, direct: true, live: true, captureError: false,
  codec: 'AV1', size: '5120×1440', mbps: 14.2, since: 0,
  viewers: [{ id: 1, live: true, hidden: false, secs: 125, rtt: 31, loss: 0 }, { id: 2, live: true, hidden: true, secs: 20, rtt: 40, loss: 0 },
    { id: 3, live: false, hidden: false, secs: null, rtt: null, loss: null }],
};

test('stream: start opens a room and copies the code; the card shows it, who watches, and ends it', () => {
  let state = { on: false };
  const replies = {
    'stream-state': () => state,
    'stream-start': () => { state = ON; return ON; },
    'stream-stop': () => { state = { on: false }; return state; },
    'stream-kick': () => null,
  };
  return withApp({ replies }, async (app) => {
    await app.click('#navStream');
    await app.settle();
    // a page of its own, its button right after Tools; nothing of it left on Tools
    const navs = app.$$('.nav').map(b => b.id);
    assert.equal(navs[navs.indexOf('navTools') + 1], 'navStream');
    assert.ok(app.visible('#viewStream') && !app.visible('#viewTools'));
    assert.ok(app.$('#navStream').classList.contains('active'));
    assert.ok(!app.$('#viewTools #stBox'));
    assert.ok(app.visible('#stBox') && app.visible('#stWatchBox'));
    assert.ok(app.$('#streamDot').hidden);
    assert.ok(app.$('#stBox [data-st="start"]'));
    assert.ok(!app.$('#stBox .st-code'));
    await app.click('#stBox [data-st="start"]');
    await app.settle();
    assert.equal(app.called('stream-start').length, 1);
    // the code went to the clipboard
    assert.ok(app.called('copy-text').some(c => c.args[0] === 'KRM7-X2QP'));
    assert.equal(app.$('#stBox .st-code b').textContent, 'KRM7-X2QP');
    // the room is open: a dot on the nav button
    assert.ok(!app.$('#streamDot').hidden);
    assert.match(app.$('#stBox .gs-status.ok').textContent, /AV1 5120×1440 · 14\.2 Mbit\/s/);
    const rows = app.$$('#stBox .st-viewer');
    assert.equal(rows.length, 3);
    assert.match(rows[0].textContent, /Viewer 1[\s\S]*2 min · 31 ms/);
    // an opponent from the host's game: listed, sees nothing
    assert.ok(rows[1].classList.contains('hidden'));
    assert.match(rows[1].textContent, /other team/);
    assert.match(rows[2].textContent, /connecting/);
    await app.click('#stBox [data-st="kick"][data-stid="2"]');
    assert.deepEqual(app.called('stream-kick').slice(-1)[0].args, [2]);
    await app.click('#stBox [data-st="stop"]');
    await app.settle();
    assert.equal(app.called('stream-stop').length, 1);
    assert.ok(app.$('#stBox [data-st="start"]'));
    assert.ok(app.$('#streamDot').hidden);
  });
});

test('stream: waiting for a game, no outside address, the server out of reach', () => {
  let state = { ...ON, live: false, viewers: [], direct: false };
  return withApp({ replies: { 'stream-state': () => state } }, async (app) => {
    await app.click('#navStream');
    await app.settle();
    assert.match(app.$('#stBox .gs-status').textContent, /waiting for a game/);
    assert.match(app.$('#stBox').textContent, /only viewers in your own network/);
    assert.match(app.$('#stBox').textContent, /No one is watching yet/);
    state = { ...state, failed: true };
    await app.emit('stream-changed', null);
    await app.settle();
    assert.match(app.$('#stBox .gs-status').textContent, /can't be reached/);
  });
});

test('stream: the game sound is a switch before and while streaming; a refusal of Windows is said', () => {
  let state = { on: false };
  return withApp({ replies: { 'stream-state': () => state } }, async (app) => {
    await app.click('#navStream');
    await app.settle();
    // on by default, and the note says the sound goes with the picture
    assert.ok(app.$('#stSound').checked);
    assert.match(app.$('#stBox').textContent, /Game sound[\s\S]*Only League/);
    assert.doesNotMatch(app.$('#stBox').textContent, /no sound/);
    await app.click('#stSound');
    assert.deepEqual(app.called('set-setting').slice(-1)[0].args, ['streamSound', false]);
    // while streaming the switch stays, as it was set
    state = { ...ON, soundError: true };
    await app.emit('stream-changed', null);
    await app.settle();
    assert.ok(app.$('#stBox .st-code') && !app.$('#stSound').checked);
    assert.match(app.$('#stBox').textContent, /won't hand over the game's sound/);
    await app.click('#stSound');
    assert.deepEqual(app.called('set-setting').slice(-1)[0].args, ['streamSound', true]);
  });
});

test('stream: a friend\'s code opens the viewer\'s window; a bad code is said so', () => {
  const replies = {
    'stream-state': { on: false },
    watch: code => (code.replace(/[^A-Z0-9]/gi, '').length === 8 ? { ok: true } : { ok: false, why: 'code' }),
  };
  return withApp({ replies }, async (app) => {
    await app.click('#navStream');
    await app.settle();
    app.$('#stCode').value = 'krm7-x2qp';
    await app.click('#stWatchBox [data-st="watch"]');
    assert.deepEqual(app.called('watch').slice(-1)[0].args, ['krm7-x2qp']);
    app.$('#stCode').value = 'abc';
    await app.key('Enter', app.$('#stCode'));
    await app.settle();
    assert.match(app.$('#toast').textContent, /8 letters and digits/);
    assert.equal(app.$('#stCode').placeholder, 'ROOM CODE');
    assert.equal(app.$('#stWatchBox h2').textContent, 'Watch a friend');
  });
});
