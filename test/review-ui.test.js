// What the review of 2026-12-12 found in the window, each with the click that showed it.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, P } = require('./harness');

test('the small menu: a closed menu of several accounts never acts on them later', async () => {
  const app = await boot();
  try {
    app.w.eval('picked.add(S.accounts[0].puuid); picked.add(S.accounts[1].puuid); render()');
    await app.settle();
    await app.click('[data-m="move"]');
    assert.ok(app.visible('#siteMenu'));
    // closed without a pick, then the menu of one account
    await app.click('#board');
    assert.ok(!app.visible('#siteMenu'));
    app.w.eval('picked.clear(); selectedId = S.accounts[2].puuid; render()');
    await app.settle();
    await app.click('[data-d="open"]');
    const m = app.$('#siteMenu');
    assert.equal(m.dataset.id, app.w.eval('S.accounts[2].puuid'));
    assert.equal(m.dataset.many, '');
    assert.equal(m.dataset.player, '');
  } finally { app.close(); }
});

test('Enter on a button presses the button and signs in to no account', async () => {
  const app = await boot();
  try {
    app.w.eval('selectedId = S.accounts[1].puuid; render()');
    await app.settle();
    await app.key('Enter', app.$('#navTools'));
    assert.ok(!app.visible('#confirm'), 'no question to switch');
    await app.key('Enter');
    assert.ok(app.visible('#confirm'));
  } finally { app.close(); }
});

test('a trait that is met says so, with its numbers', async () => {
  const app = await boot();
  try {
    const html = app.w.eval(`tagDetail({ id: 'cs', state: 'met', level: 'good', value: 8, th: 7, n: 20 })`);
    assert.ok(!html.includes(app.w.eval(`esc(t('tags.not'))`)), html);
    assert.ok(app.w.eval(`tagDetail({ id: 'cs', state: 'not', value: 5, th: 7, n: 20 })`).includes(app.w.eval(`esc(t('tags.not'))`)));
  } finally { app.close(); }
});

test('streamer mode: the own account is hidden on the live cards too', async () => {
  const app = await boot();
  try {
    const me = { puuid: P(1), gameName: 'RealName', tagLine: 'EUW1', iconId: 1 };
    app.w.eval('S.settings = { ...S.settings, streamer: false }');
    assert.match(app.w.eval(`playerRow(${JSON.stringify(me)}).replace(/data-player="[^"]*"/, '')`), /RealName/);
    app.w.eval('S.settings = { ...S.settings, streamer: true }');
    const row = app.w.eval(`playerRow(${JSON.stringify(me)}).replace(/data-(player|opgg)="[^"]*"/g, '')`);
    assert.doesNotMatch(row, /RealName|EUW1/);
    // everyone else stays
    assert.match(app.w.eval(`playerRow(${JSON.stringify({ ...me, puuid: 'x1' })})`), /RealName/);
  } finally { app.close(); }
});

test('the live page: a ticked box does not hold it up, a half-typed name survives a forced redraw', async () => {
  const app = await boot({ replies: { live: { clientUp: true, phase: 'ChampSelect', me: P(1), champSelect: { myPosition: 'middle', allies: [], enemies: [], hiddenNames: false } }, champions: [{ id: 103, name: 'Ahri', alias: 'Ahri', roles: ['mage'] }] } });
  try {
    await app.click('#navLive');
    for (let i = 0; i < 4; i++) await app.settle();
    const add = app.$('#hAdd');
    assert.ok(add, 'the helper is there');
    add.focus(); add.value = 'Ah';
    app.w.eval(`$('liveBody').dataset.html = ''; renderLive(true)`);
    assert.notEqual(app.$('#hAdd'), add);
    assert.equal(app.$('#hAdd').value, 'Ah');
    assert.equal(app.d.activeElement, app.$('#hAdd'));
    // the lane picked in champ select: for this one, shown and used
    assert.equal(app.$('#hLane').value, 'mid');
    app.$('#hAdd').blur();
    await app.type('#hLane', 'top');
    assert.equal(app.$('#hLane').value, 'top');
    assert.equal(app.w.eval('lane()'), 'top');
    assert.equal(app.called('set-setting').filter(c => c.args[0] === 'lane').length, 0);
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});
