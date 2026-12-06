// Your own notes on other players (pnotes.js): written on the player page or with the pencil in
// the lobby, shown wherever you meet the player again; never on your own accounts, never in
// streamer mode.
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
// a fake background part that keeps the notes like pnotes.rs
function notesReplies(start = {}) {
  const notes = { ...start };
  return {
    pnotes: () => notes,
    'pnote-set': (id, n) => {
      if (!n.t && !n.tone) delete notes[id];
      else notes[id] = { t: n.t, tone: n.tone, at: Date.now(), n: n.n };
      return { ...notes };
    },
  };
}
const m = (puuid, name, o = {}) => ({ puuid, summonerId: name, gameName: name, tagLine: 'EUW', iconId: 1, position: 'TOP', solo: null, flex: null, ...o });
const lobby = { clientUp: true, phase: 'Lobby', me: P(1), lobby: { queueId: 420, members: [m(P(1), 'Me'), m('f1', 'Flamer'), m('f2', 'Clean')] } };
const st = () => sampleState({ live: { clientUp: true, puuid: P(1), phase: 'Lobby', waits: [] } });

test('notes: the lobby shows a note with its mark, a pencil writes one, your own row has none', () =>
  withApp({ state: st(), replies: { live: lobby, ...notesReplies({ f1: { t: 'flames in chat', tone: 'bad', at: 1, n: 'Flamer#EUW' } }) } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    const rows = app.$$('.p-row');
    assert.equal(rows.length, 3);
    assert.ok(!rows[0].querySelector('.pnote, button.pn-pen'), 'no note on your own account');
    assert.equal(rows[1].querySelector('.pnote.bad').textContent.trim(), 'flames in chat');
    // the pencil on a player without a note: write one, mark it good
    await app.click(rows[2].querySelector('button.pn-pen'));
    assert.ok(!app.$('#pnBox').hidden);
    assert.match(app.$('#pnBox h2').textContent, /Clean#EUW/);
    app.$('#pnText').value = 'strong jungler';
    await app.click('#pnBox [data-pntone="good"]');
    await app.submit('#pnBox form');
    const set = app.called('pnote-set').slice(-1)[0];
    assert.deepEqual(set.args, ['f2', { t: 'strong jungler', tone: 'good', n: 'Clean#EUW' }]);
    assert.ok(app.$('#pnBox').hidden);
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    assert.equal(app.$$('.p-row')[2].querySelector('.pnote.good').textContent.trim(), 'strong jungler');
  }));

test('notes: a click on a note edits it, "Delete" takes it away; streamer mode hides every note', () =>
  withApp({ state: st(), replies: { live: lobby, ...notesReplies({ f1: { t: 'flames in chat', tone: 'bad', at: 1 } }) } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    await app.click('.p-row .pnote');
    assert.equal(app.$('#pnText').value, 'flames in chat');
    assert.ok(app.$('#pnBox [data-pntone="bad"]').classList.contains('on'));
    await app.click('#pnBox [data-pndel]');
    assert.deepEqual(app.called('pnote-set').slice(-1)[0].args[1], { t: '', tone: '', n: 'Flamer#EUW' });
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    assert.ok(!app.$('.p-row .pnote'));
    // streamer mode: nothing of it on screen
    const s = app.S.state;
    app.w.eval(`PNOTES = { f1: { t: 'secret', tone: '', at: 1 } }`);
    await app.push({ ...s, settings: { ...s.settings, streamer: true } });
    app.w.eval('renderLive(true)');
    await app.settle();
    assert.ok(!app.$('.pnote') && !app.$('button.pn-pen'));
  }));

test('notes: the player page shows the whole note, or a button to write one', () =>
  withApp({ replies: { ...notesReplies({ x1: { t: 'duo with Sam\nplays Ahri', tone: '', at: 1 } }),
    'player-games': () => ({ ids: [], games: [], info: { puuid: 'x1', gameName: 'Faker', tagLine: 'KR1' }, mastery: null, progress: { listed: true, done: 0, total: 0 } }) } }, async (app) => {
    app.w.eval(`openPlayer({ puuid: 'x1', gameName: 'Faker', tagLine: 'KR1', region: 'EUW' })`);
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    assert.equal(app.$('#plHead .pnote.big p').textContent, 'duo with Sam\nplays Ahri');
    app.w.eval(`openPlayer({ puuid: 'x9', gameName: 'Nobody', tagLine: 'EUW', region: 'EUW' })`);
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    assert.ok(app.$('#plHead .pn-add'));
  }));
