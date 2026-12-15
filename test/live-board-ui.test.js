// Live in a game: team colours (own = blue, enemies = red, blue side always on top), the average ranks in the
// band, the summoner spells on the cards of both teams (live-spells.js) and no second tab any more.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, P, sampleState } = require('./harness');

const card = (puuid, name, champ, position, solo) => ({ puuid, gameName: name, tagLine: 'EUW', championId: champ, position, iconId: 1, level: 120, solo: solo || null, flex: null });
const rank = (tier, division) => ({ tier, division, lp: 0, wins: 10, losses: 10 });
// blue side (teamOne): Gold IV and Platinum IV known, the rest without a rank; red side without any
const teamOne = () => [card('a5', 'Tp', 86, 'TOP', rank('GOLD', 'IV')), card('a2', 'Jg', 64, 'JUNGLE'), card(P(1), 'Me', 103, 'MIDDLE', rank('PLATINUM', 'IV')), card('a3', 'Ad', 222, 'BOTTOM'), card('a4', 'Sup', 412, 'UTILITY')];
const teamTwo = () => [card('e1', 'Enemy Top', 24, 'TOP'), card('e2', 'Enemy Jg', 266, 'JUNGLE'), card('e3', 'Enemy Mid', 238, 'MIDDLE'), card('e4', 'Enemy Ad', 51, 'BOTTOM'), card('e5', 'Enemy Sup', 117, 'UTILITY')];
const champions = [{ id: 86, name: 'Garen' }, { id: 64, name: 'Lee Sin' }, { id: 103, name: 'Ahri' }, { id: 222, name: 'Jinx' }, { id: 412, name: 'Thresh' },
  { id: 24, name: 'Jax' }, { id: 266, name: 'Aatrox' }, { id: 238, name: 'Zed' }, { id: 51, name: 'Caitlyn' }, { id: 117, name: 'Lulu' }];
const assets = { items: {}, perks: {}, styles: {}, spells: { 4: ['http://x/flash.png', 'Flash'], 14: ['http://x/ignite.png', 'Ignite'] } };
const entry = (p, left) => ({ who: `${p.gameName}#${p.tagLine}`, champ: champions.find(c => c.id === p.championId).name, alias: champions.find(c => c.id === p.championId).name, haste: 0,
  spells: [{ id: 4, name: 'Flash', cd: 300, left }, { id: 14, name: 'Ignite', cd: 180, left: null }] });
// the answer of the background part: the enemies in `foes` (index 0…), the own team in `mates` (100 + index)
const spellsFor = (foes, mates, left = null) => ({ t: 1, pings: true, maxed: '', foes: foes.map((p, i) => entry(p, i === 0 ? left : null)), mates: mates.map((p, i) => entry(p, i === 1 ? left : null)) });
const bootGame = async (side, extra = {}) => {
  const st = sampleState();
  st.settings = { ...st.settings, ...(extra.settings || {}) };
  // the own team (with the player) and the enemies; on red side the sides are swapped
  const own = teamOne(), foe = teamTwo();
  const game = side === 'blue' ? { queueId: 420, teamOne: own, teamTwo: foe } : { queueId: 420, teamOne: foe, teamTwo: own };
  const answer = { current: spellsFor(foe, own) };
  const app = await boot({ state: st, replies: { live: { clientUp: true, phase: 'InProgress', me: P(1), inGame: game }, champions, 'mh-assets': assets,
    'foe-spells': () => answer.current, 'foe-spell': () => answer.current, 'spells-share': { text: 'Jax Flash 2:00' }, ...(extra.replies || {}) } });
  app.answer = answer;
  await app.click('#navLive');
  for (let i = 0; i < 3; i++) await app.settle();
  return app;
};

test('live board: colours go by team – the own team is blue on either side, blue side stays on top', async () => {
  let app = await bootGame('blue');
  try {
    assert.ok(app.$('.lv-row.up').classList.contains('tm-own') && app.$('.lv-row.low').classList.contains('tm-foe'));
    assert.deepEqual([...app.$('.lv-band').querySelectorAll('.lv-bg')].map(x => [...x.classList].filter(c => c.startsWith('tm-'))[0]), ['tm-own', 'tm-foe']);
    // the own card is in the upper row
    assert.ok(app.$('.lv-row.up .sc-card.me'));
    assert.match(app.$('.lv-half.up .lv-label').textContent, /Your team/i);
    assert.match(app.$('.lv-half.low .lv-label').textContent, /Enemy team/i);
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
  app = await bootGame('red');
  try {
    // red side: the upper row (blue side) is the enemies' and red, the lower row the own team's and blue
    assert.ok(app.$('.lv-row.up').classList.contains('tm-foe') && app.$('.lv-row.low').classList.contains('tm-own'));
    assert.ok(app.$('.lv-row.low .sc-card.me'));
    assert.ok(app.$('.lv-bg.up').classList.contains('tm-foe') && app.$('.lv-bg.low').classList.contains('tm-own'));
    assert.match(app.$('.lv-half.up .lv-label').textContent, /Enemy team/i);
    assert.match(app.$('.lv-half.low .lv-label').textContent, /Your team/i);
    assert.match(app.$('.lv-side.b').textContent, /Blue side/i);
    assert.match(app.$('.lv-side.r').textContent, /Red side/i);
  } finally { app.close(); }
});

test('live board: the average rank of the known ranks per queue, "–" without any, never called MMR', async () => {
  const app = await bootGame('blue');
  try {
    const [solo, flex] = [...app.$('.lv-half.up').querySelectorAll('.lv-elo')];
    // Gold IV (1200) and Platinum IV (1600): Gold II
    assert.match(solo.querySelector('b').textContent, /Gold II/);
    assert.match(solo.title, /2 known ranks \(of 5 players\)/);
    assert.ok(solo.querySelector('img'));
    assert.equal(flex.querySelector('b').textContent, '–');
    const foeElo = [...app.$('.lv-half.low').querySelectorAll('.lv-elo')];
    assert.deepEqual(foeElo.map(e => e.querySelector('b').textContent), ['–', '–']);
    // the maths is the visible ranks' mean (live-more.js), no estimate
    const avg = app.w.eval(`JSON.stringify(lmAvgElo([{ p: { solo: { tier: 'DIAMOND', division: 'I', lp: 0 } } }, { p: { solo: { tier: 'MASTER', lp: 300 } } }], 'solo'))`);
    assert.match(avg, /"tier":"MASTER","plus":true/);
    assert.equal(app.w.eval(`lmAvgElo([{ hidden: true, p: { solo: { tier: 'GOLD', division: 'I', lp: 0 } } }], 'solo')`), null);
  } finally { app.close(); }
});

test('live board: the spells of both teams sit on their cards, a click on a mate counts 100 + index', async () => {
  const app = await bootGame('blue');
  try {
    // 10 cards, each with its two spells, matched by the Riot ID (the order of the answer is not the board's)
    assert.equal(app.$$('.sc-card .sc-sp').length, 10);
    assert.equal(app.$$('.sc-sp .lp-sp').length, 20);
    // the enemy top is foes[0]: his Flash is down
    app.answer.current = spellsFor(teamTwo(), teamOne(), 120);
    app.w.eval('lpTick()');
    await app.settle();
    const foe = app.$('.sc-card[data-sc="e1"] .lp-sp');
    assert.equal(foe.dataset.lpsp, '0,0,0');
    assert.equal(foe.querySelector('b').textContent, '2:00');
    // the own jungler (second of the own team's list): the click index is 100 + 1
    const mate = app.$('.sc-card[data-sc="a2"] .lp-sp');
    assert.equal(mate.dataset.lpsp, '101,0,0');
    const free = app.$('.sc-card[data-sc="a5"] .lp-sp');
    assert.equal(free.dataset.lpsp, '100,0,1');
    // the own team's: a click starts it, nothing is copied
    await app.click(free);
    assert.deepEqual(app.called('foe-spell').pop().args, [100, 0, true]);
    assert.equal(app.called('spells-share').length, 0);
    const right = async el => { el.dispatchEvent(new app.w.MouseEvent('contextmenu', { bubbles: true, cancelable: true })); await app.settle(); };
    // an enemy's running one: the click only copies the line for the team chat – by Windows (copy-text) …
    app.answer.current = spellsFor(teamTwo(), teamOne(), 120);
    const spells = app.called('foe-spell').length;
    await app.click(app.$('.sc-card[data-sc="e1"] .lp-sp'));
    await app.settle();
    assert.equal(app.called('foe-spell').length, spells);
    assert.equal(app.called('spells-share').length, 1);
    assert.equal(app.called('copy-text').length, 1);
    assert.match(app.$('.sc-card[data-sc="e1"] .lp-sp').title, /right-click: up again/);
    // … the right click takes it away, copying nothing
    await right(app.$('.sc-card[data-sc="e1"] .lp-sp'));
    assert.deepEqual(app.called('foe-spell').pop().args, [0, 0, false]);
    assert.equal(app.called('spells-share').length, 1);
    // a ready enemy spell: the click starts it and copies
    await app.click(app.$('.sc-card[data-sc="e2"] .lp-sp'));
    assert.deepEqual(app.called('foe-spell').pop().args, [1, 0, true]);
    await app.settle();
    assert.equal(app.called('spells-share').length, 2);
    // the right click on a ready one starts it without copying
    await right(app.$('.sc-card[data-sc="e3"] .lp-sp'));
    assert.deepEqual(app.called('foe-spell').pop().args, [2, 0, true]);
    assert.equal(app.called('spells-share').length, 2);
    // the pings box stays, small
    assert.ok(app.$('[data-lppings]'));
  } finally { app.close(); }
});

test('live board: the spell buttons stay while their times run, a full redraw has them at once', async () => {
  const app = await bootGame('blue');
  try {
    const paint = left => { app.w.eval(`lp.data = ${JSON.stringify(spellsFor(teamTwo(), teamOne(), left))}; lpPaint()`); };
    const b = app.$('.sc-card[data-sc="e1"] .lp-sp');
    paint(null);
    assert.equal(app.$('.sc-card[data-sc="e1"] .lp-sp'), b);
    paint(120);
    assert.equal(app.$('.sc-card[data-sc="e1"] .lp-sp'), b, 'the same button');
    assert.equal(b.dataset.lpsp, '0,0,0');
    assert.ok(b.classList.contains('down'));
    assert.equal(b.querySelector('b').textContent, '2:00');
    paint(119);
    assert.equal(b.querySelector('b').textContent, '1:59');
    paint(null);
    assert.ok(!b.querySelector('b') && !b.classList.contains('down'));
    // the board drawn anew: the spells are in the first paint (from the last answer), no empty moment
    paint(60);
    const html = app.w.eval(`scoutBoardHtml(liveData)`);
    assert.match(html, /data-lpsp="0,0,0"/);
    assert.match(html, /data-lpsp="100,0,1"/);
    // before an answer the place is there, empty (no jump when it comes)
    app.w.eval('lp.data = null');
    assert.equal((app.w.eval(`scoutBoardHtml(liveData)`).match(/class="sc-sp"/g) || []).length, 10);
  } finally { app.close(); }
});

test('live: no second tab; an old saved Live+ choice does no harm', async () => {
  const app = await bootGame('blue', { settings: { uiTabs: { live: 'plus' } } });
  try {
    assert.equal(app.$('#liveTabs'), null);
    assert.equal(app.$('[data-lt]'), null);
    assert.ok(app.$('.lv-board'));
    assert.equal(app.$$('.sc-card').length, 10);
    // the status line above the board is gone in a game
    assert.ok(app.$('#viewLive').classList.contains('lv-game'));
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});

test('live: Neeko in another shape keeps her face, a full skill leaves the order', async () => {
  const app = await boot({ replies: { champions: [{ id: 518, name: 'Neeko', alias: 'Neeko' }, { id: 103, name: 'Ahri', alias: 'Ahri' }] } });
  try {
    await app.click('#navLive');
    await app.settle();
    const names = foes => app.w.eval(`liveData = { me: 'm', inGame: { teamOne: [{ puuid: 'm', championId: 1 }], teamTwo: [{ championId: 103 }, { championId: 518 }] } };
      lp.data = { foes: ${JSON.stringify(foes.map(c => ({ champ: c, alias: c, haste: 0, spells: [] })))} }; lpChamps(lp.data.foes)`);
    assert.deepEqual([...names(['Neeko', 'Ahri'])], [518, 103]);
    assert.deepEqual([...names(['SRU_ChaosMinionSiege', 'Ahri'])], [518, 103]);
    assert.deepEqual([...names(['Ahri', 'Ahri'])], [103, 518]);
    // (as the skill order's filter: builds-view.js)
    const src = require('node:fs').readFileSync(require('node:path').join(__dirname, '..', 'ui', 'builds-view.js'), 'utf8');
    assert.match(src, /o\.maxed/);
  } finally { app.close(); }
});
