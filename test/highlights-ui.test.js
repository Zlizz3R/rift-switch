// Highlights (highlights.js): after a game of your accounts the League client downloads the replay
// when one of your rules matches; the rules are edited in Settings → Highlights.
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
const wait = ms => new Promise(r => setTimeout(r, ms));
const lastHl = app => app.called('set-setting').filter(c => c.args[0] === 'highlights').slice(-1)[0].args[1];
// one game: your account (P(1)) with these numbers, nine others
function game(id, mine, o = {}) {
  const players = Array.from({ length: 10 }, (_, i) => ({ puuid: i === 0 ? P(1) : 'x' + i, team: i < 5 ? 100 : 200, champ: 10 + i,
    k: 2, d: 5, a: 3, cs: 150, gold: 9000, dmg: 15000, vis: 20, win: i < 5, multi: 1, pos: '' }));
  Object.assign(players[0], mine);
  return { id, t: Date.now() - 40 * 60000, dur: 1800, q: 420, players, ...o };
}
const withHl = (h) => { const s = sampleState(); s.settings.highlights = h; return s; };

test('highlights: a Penta Kill game is downloaded once Riot has the replay, then listed', () => {
  const games = { 701: game(701, { multi: 5, champ: 222 }), 702: game(702, { multi: 3 }), 600: { ...game(600, { multi: 5 }), t: Date.now() - 9 * 3600000 } };
  let state = 'checking';
  const replies = {
    matches: () => ({ index: Object.values(games).map(g => [g.id, g.t, g.q, P(1)]) }),
    'matches-get': ids => ids.map(id => games[id]),
    replay: (id, action) => (action === 'download' ? (state = 'downloading', { state }) : { state: id === '701' ? state : 'download' }),
  };
  const h = { on: true, done: [], rules: [{ id: 'penta', on: true, name: '', all: [{ k: 'multi', v: 5 }] }] };
  return withApp({ state: withHl(h), replies }, async (app) => {
    await app.emit('matches-changed');
    await wait(50);
    // 600 ended too long ago, 702 has no Penta: only 701 is asked for
    assert.deepEqual(app.called('replay').map(c => c.args[0]), ['701']);
    state = 'download';
    app.w.eval('hlLook()');
    await wait(50);
    assert.deepEqual(app.called('replay').filter(c => c.args[1] === 'download').map(c => c.args[0]), ['701']);
    state = 'watch';
    app.w.eval('hlLook()');
    await wait(50);
    const saved = lastHl(app);
    assert.equal(saved.done.length, 1);
    assert.equal(saved.done[0].id, '701');
    assert.equal(saved.done[0].champ, 222);
    assert.equal(saved.done[0].rule, 'Penta Kill');
    // never twice
    app.w.eval('hlLook()');
    await wait(50);
    assert.equal(app.called('replay').filter(c => c.args[1] === 'download').length, 1);
  });
});

test('highlights: own rules need all their conditions; off means nothing is looked at', async () => {
  const g = game(801, { k: 12, d: 1, a: 9, dmg: 52000 });
  const rule = all => ({ on: true, done: [], rules: [{ id: 'own1', on: true, name: 'x', all }] });
  const own = new Set([P(1)]);
  await withApp({}, async (app) => {
    const m = (h, x = g) => app.w.hlFirstMatch(x, h, own);
    assert.ok(m(rule([{ k: 'k', v: 10 }, { k: 'd', v: 2 }, { k: 'ranked', v: 1 }])));
    assert.equal(m(rule([{ k: 'k', v: 10 }, { k: 'd', v: 0 }])), null, 'one death too many');
    assert.equal(m(rule([{ k: 'kda', v: 22 }])), null, 'KDA 21');
    assert.ok(m(rule([{ k: 'kda', v: 21 }, { k: 'dmg', v: 50000 }, { k: 'win', v: 1 }])));
    assert.equal(m(rule([{ k: 'ranked', v: 1 }]), { ...g, q: 450 }), null, 'ARAM is not ranked');
    assert.equal(m(rule([{ k: 'k', v: 1 }]), { ...g, dur: 200 }), null, 'a remake');
    assert.equal(m(rule([])), null, 'a rule without conditions');
    assert.equal(m({ ...rule([{ k: 'k', v: 1 }]), rules: [{ id: 'a', on: false, name: '', all: [{ k: 'k', v: 1 }] }] }), null, 'turned off');
    const top = app.w.Mvp.placements(g);
    assert.equal(!!m(rule([{ k: 'mvp', v: 1 }])), top.mvp === 0);
    assert.equal(!!m(rule([{ k: 'score', v: 9 }])), top.rating(0) >= 9);
  });
  const p5 = game(802, { multi: 5 });
  await withApp({ state: withHl({ on: false, done: [], rules: [{ id: 'penta', on: true, name: '', all: [{ k: 'multi', v: 5 }] }] }),
    replies: { matches: () => ({ index: [[p5.id, p5.t, p5.q, P(1)]] }), 'matches-get': () => [p5], replay: () => ({ state: 'download' }) } }, async (app) => {
    await app.emit('matches-changed');
    await wait(30);
    assert.equal(app.called('replay').length, 0);
  });
});

test('highlights: the rules are edited right on their settings page – presets, conditions, own rules', () =>
  withApp({}, async (app) => {
    await app.click('#navSettings');
    const jump = [...app.$$('.set-nav [data-setjump]')].find(b => /Highlights/.test(b.textContent));
    await app.click(jump);
    assert.ok(!app.$('#hlPanel').closest('.set-sec').hidden, 'its page is shown');
    const P_ = s => app.$('#hlPanel ' + s);
    // the defaults: Penta Kill and Score 9, off
    assert.deepEqual([...app.$$('#hlPanel [data-hlr]')].map(r => r.dataset.hlr), ['penta', 'score9']);
    assert.ok(!app.$('#hlOn').checked);
    app.$('#hlOn').checked = true;
    app.$('#hlOn').dispatchEvent(new app.w.Event('change', { bubbles: true }));
    await app.settle();
    assert.equal(lastHl(app).on, true);
    await app.click(P_('[data-hlpreset="mvp"]'));
    assert.deepEqual(lastHl(app).rules.map(r => r.id), ['penta', 'score9', 'mvp']);
    // an own rule: name, two conditions, a value changed, one taken away
    await app.click(P_('[data-hlnew]'));
    const own = () => P_('[data-hlr="own1"]');
    await app.type(own().querySelector('[data-hlname]'), 'Clean carry');
    await app.type(own().querySelector('[data-hladd]'), 'kda');
    await app.type(own().querySelector('[data-hladd]'), 'd');
    await app.type(own().querySelector('[data-hlv="d"]'), '1');
    let r = lastHl(app).rules.find(x => x.id === 'own1');
    assert.equal(r.name, 'Clean carry');
    assert.deepEqual(r.all, [{ k: 'kda', v: 6 }, { k: 'd', v: 1 }]);
    await app.click(own().querySelector('[data-hlx="kda"]'));
    r = lastHl(app).rules.find(x => x.id === 'own1');
    assert.deepEqual(r.all, [{ k: 'd', v: 1 }]);
    await app.click(P_('[data-hlr="score9"] [data-hldel]'));
    assert.deepEqual(lastHl(app).rules.map(x => x.id), ['penta', 'mvp', 'own1']);
    // a state push while a field is in use doesn't redraw it
    const field = own().querySelector('[data-hlname]');
    field.focus();
    await app.push(app.S.state);
    assert.equal(own().querySelector('[data-hlname]'), field);
  }));

test('highlights: League’s replay and highlights folders – shown with their paths, each opened by its button', () =>
  withApp({ replies: { 'league-folders': { replays: 'D:\\LoL\\Replays', highlights: 'D:\\LoL\\Highlights' }, 'replay-folder': { ok: true } } }, async (app) => {
    await app.click('#navSettings');
    await app.click([...app.$$('.set-nav [data-setjump]')].find(b => /Highlights/.test(b.textContent)));
    await app.settle();
    assert.deepEqual(app.$$('#hlPanel .hl-fold small').map(x => x.textContent), ['D:\\LoL\\Replays', 'D:\\LoL\\Highlights']);
    await app.click('#hlPanel [data-hlfolder="highlights"]');
    assert.deepEqual(app.called('replay-folder').slice(-1)[0].args, ['highlights']);
    await app.click('#hlPanel [data-hlfolder="replays"]');
    assert.deepEqual(app.called('replay-folder').slice(-1)[0].args, ['replays']);
  }));

test('highlights: the clip window is the longest kill chain – 10 s between kills, a Penta up to 30 s after the Quadra', () =>
  withApp({}, async (app) => {
    const span = (g, i) => JSON.parse(JSON.stringify(app.w.hlClipSpan(g, i)));
    const K = (...secs) => ({ kills: secs.map(s => [s, 0, 5, []]).concat([[500, 3, 0, []]]) });
    assert.equal(span({ kills: [] }, 0), null);
    assert.deepEqual(span(K(100), 0), { start: 92, end: 104, kills: 1 });
    // a double at 100, then a triple 600–615: the triple
    assert.deepEqual(span(K(100, 105, 600, 608, 615), 0), { start: 592, end: 619, kills: 3 });
    // the Penta 25 s after the Quadra still belongs to it; a 6th kill 25 s later not
    assert.deepEqual(span(K(900, 905, 910, 915, 940, 965), 0), { start: 892, end: 944, kills: 5 });
    // another player's kills don't count
    assert.deepEqual(span(K(10), 3), { start: 492, end: 504, kills: 1 });
  }));

test('highlights: "Cut clip" sends the kill chain, the champion to follow and the clip name, then shows the progress', () => {
  const g = game('701', { multi: 5, name: 'Me' }, { kills: [[1200, 0, 5, []], [1204, 0, 6, []], [1209, 0, 7, []], [1215, 0, 8, []], [1222, 0, 9, []]] });
  const h = { on: true, rules: [], done: [{ id: '701', at: Date.now(), rule: 'Penta Kill', champ: 10 }] };
  return withApp({ state: withHl(h), replies: { 'matches-get': () => [g], champions: [{ id: 10, name: 'Jinx', alias: 'Jinx' }], clip: { ok: true } } }, async (app) => {
    await app.click('#navSettings');
    await app.click([...app.$$('.set-nav [data-setjump]')].find(b => /Highlights/.test(b.textContent)));
    await app.settle();
    const btn = () => app.$('#hlPanel [data-hlclip="701"]');
    assert.equal(btn().textContent, 'Cut clip');
    await app.click(btn());
    await app.settle();
    const c = JSON.parse(JSON.stringify(app.called('clip').slice(-1)[0].args));
    const d = new Date(g.t);
    const day = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    assert.deepEqual(c, ['701', 1192, 1226, 'Penta Kill', 'Jinx', day, ['Jinx', 'Me']]);
    assert.equal(btn().textContent, 'Loading replay …');
    assert.ok(btn().disabled);
    await app.emit('clip', { id: '701', step: 'recording', pct: 40 });
    assert.equal(btn().textContent, 'Recording 40 %');
    // one at a time
    await app.emit('clip', { id: '701', step: 'done', file: 'Rift Switch – Penta Kill – Jinx – ' + day + '.webm' });
    assert.equal(btn().textContent, 'Cut clip');
    assert.ok(!btn().disabled);
    assert.match(app.$('#toast').textContent, /Clip saved: Rift Switch – Penta Kill – Jinx/);
    await app.emit('clip', { id: '701', step: 'failed', why: 'replayOn' });
    assert.match(app.$('#toast').textContent, /A replay is playing already/);
  });
});

test('highlights: "Cut clip" without a kill in the timeline says so and asks nothing of League', () => {
  const g = game('702', { multi: 1 }, { kills: [[300, 4, 0, []]] });
  const h = { on: true, rules: [], done: [{ id: '702', at: Date.now(), rule: 'Score 9', champ: 10 }] };
  return withApp({ state: withHl(h), replies: { 'matches-get': () => [g], clip: { ok: true } } }, async (app) => {
    await app.click('#navSettings');
    await app.click([...app.$$('.set-nav [data-setjump]')].find(b => /Highlights/.test(b.textContent)));
    await app.click('#hlPanel [data-hlclip="702"]');
    await app.settle();
    assert.equal(app.called('clip').length, 0);
    assert.match(app.$('#toast').textContent, /No kill of yours/);
  });
});
