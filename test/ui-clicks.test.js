// Click tests: the real window in jsdom (see harness.js), every feature clicked like a user would.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, sampleState, P } = require('./harness');

const tile = (app, i) => app.$(`#board .tile[data-id="${P(i)}"]`);
const lastCall = (app, ch) => app.called(ch).slice(-1)[0];
async function withApp(opts, fn) {
  const app = await boot(opts);
  try {
    await fn(app);
    assert.deepEqual(app.errors.map(String), [], 'no script errors');
  } finally { app.close(); }
}

// ---------- accounts page ----------
test('boots: every account is a tile, no count and no "click a tile" line', () => withApp({}, async (app) => {
  assert.equal(app.$$('#board .tile[data-id]').length, 4);
  assert.equal(app.$('#count'), null);
  assert.equal(app.$('[data-i18n="head.sub"]'), null);
  assert.ok(app.$('section.cat [data-cat-name], section.cat .cat-head'), 'categories are drawn');
}));

test('a click selects the tile and opens it in the detail panel', () => withApp({}, async (app) => {
  await app.click(tile(app, 3));
  assert.match(app.$('#detail').textContent, /Player3/);
  assert.ok(tile(app, 3).classList.contains('selected'));
}));

test('a double click asks and then switches', () => withApp({}, async (app) => {
  await app.click(tile(app, 3));
  await app.click(tile(app, 3));
  assert.ok(app.visible('#confirm'), 'confirmation shown');
  assert.ok(!app.visible('#confirmDanger'), 'no empty red bar in the switch question');
  await app.click('#confirmYes');
  assert.equal(lastCall(app, 'switch').args[0], P(3));
}));

test('the switch button in the detail panel switches; "Cancel" does nothing', () => withApp({}, async (app) => {
  await app.click(tile(app, 2));
  await app.click('#dSwitch');
  await app.click('#confirmNo');
  assert.equal(app.called('switch').length, 0);
  await app.click('#dSwitch');
  await app.click('#confirmYes');
  assert.equal(lastCall(app, 'switch').args[0], P(2));
}));

test('without "confirm switch" a double click switches right away', () => withApp({ state: sampleState({ settings: { ...sampleState().settings, confirmSwitch: false } }) }, async (app) => {
  await app.click(tile(app, 3));
  await app.click(tile(app, 3));
  assert.equal(lastCall(app, 'switch').args[0], P(3));
}));

test('the answer to a login says what happened: still signed in, already open, or a normal start', async () => {
  for (const [fast, text] of [['kept', /Still signed in/], ['open', /already logged in/], [undefined, /League is starting/], ['login', /League is starting/]]) {
    await withApp({ replies: { switch: () => ({ ok: true, fast }) } }, async (app) => {
      await app.click(tile(app, 3));
      await app.click('#dSwitch');
      await app.click('#confirmYes');
      assert.match(app.$('#toast').textContent, text);
    });
  }
});

test('the steps of a login that keeps the sign-in start with the Riot Client, not with closing', () => withApp({}, async (app) => {
  await app.push({ ...app.S.state, switching: { id: P(2), n: 1, steps: ['client', 'signin', 'play', 'launch'], step: 'client', detail: '' } });
  assert.ok(app.visible('#swBox'));
  assert.equal(app.$('#swSteps').children.length, 4);
  assert.match(app.$('#swSteps li.now').textContent, /Starting the Riot Client/);
}));

// ---------- several at once ----------
test('Ctrl+click picks several tiles; the panel offers note / move / open with / remove; Esc clears', () => withApp({}, async (app) => {
  await app.click(tile(app, 1));
  await app.click(tile(app, 3), { ctrlKey: true });
  assert.match(app.$('#detail').textContent, /2 accounts selected/);
  assert.ok(tile(app, 1).classList.contains('picked') && tile(app, 3).classList.contains('picked'));
  assert.deepEqual(app.$$('#detail [data-m]').map((b) => b.dataset.m), ['note', 'move', 'open', 'remove', 'clear']);
  await app.key('Escape');
  assert.doesNotMatch(app.$('#detail').textContent, /accounts selected/);
}));

test('Shift+click picks a range in board order', () => withApp({}, async (app) => {
  const order = app.$$('#board .tile[data-id]').map((t) => t.dataset.id);
  await app.click(app.$(`#board .tile[data-id="${order[0]}"]`));
  await app.click(app.$(`#board .tile[data-id="${order[2]}"]`), { shiftKey: true });
  assert.equal(app.$$('#board .tile.picked').length, 3);
}));

test('picked tiles: move them all into a category with one save', () => withApp({}, async (app) => {
  await app.click(tile(app, 1));
  await app.click(tile(app, 3), { ctrlKey: true });
  await app.click('#detail [data-m="move"]');
  await app.click('#siteMenu [data-cat="c1"]');
  const list = lastCall(app, 'arrange').args[0];
  assert.equal(list.find((x) => x.puuid === P(1)).category, 'c1');
  assert.equal(list.find((x) => x.puuid === P(3)).category, 'c1');
}));

test('picked tiles: removing asks with the red warning, then removes each', () => withApp({}, async (app) => {
  await app.click(tile(app, 1));
  await app.click(tile(app, 3), { ctrlKey: true });
  await app.click('#detail [data-m="remove"]');
  assert.ok(app.visible('#confirmDanger'), 'red warning');
  await app.click('#confirmYes');
  assert.deepEqual(app.called('remove').map((c) => c.args[0]).sort(), [P(1), P(3)].sort());
}));

test('picked tiles: "open with" – op.gg multi-search first, other sites a tab each', () => withApp({}, async (app) => {
  await app.click(tile(app, 1));
  await app.click(tile(app, 2), { ctrlKey: true });
  await app.click('#detail [data-m="open"]');
  assert.equal(app.$$('#siteMenu [data-site]')[0].dataset.site, 'multi', 'multi-search first');
  await app.click('#siteMenu [data-site="multi"]');
  assert.deepEqual(lastCall(app, 'open-multi').args[1], ['Player1#EUW', 'Player2#EUW']);
  const before = app.called('open-external').length;
  await app.click('#detail [data-m="open"]');
  await app.click('#siteMenu [data-site="poro"]');
  assert.equal(app.called('open-external').length - before, 2, 'one tab per account');
}));

test('every server gets its own site links: the client says LA1 / OC1 / SG2, the sites lan / oce / sg', () => withApp({}, async (app) => {
  const url = (region, site) => app.w.eval(`siteUrl(${JSON.stringify({ gameName: 'A', tagLine: '1', region })}, '${site}')`);
  assert.equal(url('LA1', 'opgg'), 'https://op.gg/lol/summoners/lan/A-1');
  assert.equal(url('LA2', 'ugg'), 'https://u.gg/lol/profile/la2/a-1/overview');
  assert.equal(url('OC1', 'poro'), 'https://porofessor.gg/live/oce/a-1');
  assert.equal(url('EUNE', 'ugg'), 'https://u.gg/lol/profile/eun1/a-1/overview');
  assert.equal(url('SG2', 'log'), 'https://www.leagueofgraphs.com/summoner/sg/A-1');
  assert.equal(url('ME1', 'opgg'), 'https://op.gg/lol/summoners/me/A-1');
  assert.equal(app.w.eval(`regionLabel('LA1')`), 'LAN', 'the tile says LAN, not LA1');
}));

test('the ranked split: days left at the top of the Accounts page, red in the last week, gone once over', () => withApp({}, async (app) => {
  const now = Date.now(), DAY = 86400000;
  assert.ok(app.$('#splitChip').hidden, 'nothing known yet');
  const st = app.S.state;
  await app.push({ ...st, settings: { ...st.settings, split: { start: now - 90 * DAY, end: now + 30.5 * DAY, n: 3, of: 3 } } });
  assert.equal(app.$('#splitChip').textContent, 'Split 3/3 · 31 days left');
  assert.ok(!app.$('#splitChip').classList.contains('soon'));
  await app.push({ ...st, settings: { ...st.settings, split: { end: now + 3 * DAY, n: 1, of: 3 } } });
  assert.ok(app.$('#splitChip').classList.contains('soon'));
  await app.push({ ...st, settings: { ...st.settings, split: { end: now - DAY, n: 1, of: 3 } } });
  assert.ok(app.$('#splitChip').hidden, 'an old split says nothing');
}));

test('picked tiles: one note for all of them', () => withApp({}, async (app) => {
  await app.click(tile(app, 1));
  await app.click(tile(app, 3), { ctrlKey: true });
  await app.click('#detail [data-m="note"]');
  assert.ok(app.visible('#textBox'));
  app.$('#textIn').value = 'Main';
  await app.submit('#textForm');
  assert.deepEqual(app.called('note').map((c) => c.args).sort(), [[P(1), 'Main'], [P(3), 'Main']]);
}));

test('a box drawn over the board picks every tile it touches', () => withApp({}, async (app) => {
  const { w } = app;
  // tiles 1-3 side by side, 200 px wide
  app.$$('#board .tile[data-id]').forEach((t, i) => (t.getBoundingClientRect = () => ({ left: i * 220, right: i * 220 + 200, top: 0, bottom: 200, width: 200, height: 200 })));
  const m = (type, x, y, target) => (target || w.document).dispatchEvent(new w.MouseEvent(type, { bubbles: true, button: 0, clientX: x, clientY: y }));
  m('mousedown', 5, 5, app.$('#board'));
  m('mousemove', 230, 190);   // all of tile 1, 10 px of tile 2, nothing of tile 3
  const hits = app.$$('.tile.box-hit').map((t) => t.dataset.id);
  assert.equal(hits.length, 2, 'shown while dragging');
  assert.ok(app.$('.select-box'));
  m('mouseup', 230, 190);
  await app.settle();
  assert.equal(app.$('.select-box'), null);
  assert.match(app.$('#detail').textContent, /2 accounts selected/);
}));

test('tiles: a PBE account shows the test server box instead of "Unranked"; a penalty shows its time left', () => {
  const st = sampleState();
  st.accounts[1].region = 'PBE';
  st.accounts[1].solo = null; st.accounts[1].flex = null;
  st.accounts[2].penalties = { at: Date.now(), list: [{ code: 'PlayerTimedRestriction', until: Date.now() + 5 * 60000 }] };
  st.accounts[0].lowPrio = { games: 2, perGame: 60, at: Date.now() };
  return withApp({ state: st }, async (app) => {
    const pbe = tile(app, 2);
    assert.ok(pbe.querySelector('.pbe-box'), 'test server box');
    assert.doesNotMatch(pbe.textContent, /Unranked/);
    const pen = tile(app, 3).querySelector('.tile-pen');
    assert.ok(pen, 'penalty on the tile');
    assert.match(pen.textContent, /Penalty/);
    assert.match(pen.textContent, /[45]:\d\d left/);
    const low = tile(app, 1).querySelector('.tile-pen');
    assert.match(low.textContent, /Low priority\s*2 games · 1 min each/, 'games and minutes, no countdown');
    assert.equal(tile(app, 4).querySelector('.tile-pen'), null);
  });
});

test('the board draws before views.js has loaded (the first state can come that early)', async () => {
  const st = sampleState();
  st.accounts[2].lowPrio = { games: 1, perGame: 60, at: Date.now() };
  st.accounts[1].region = 'PBE';
  const app = await boot({ state: st, upTo: 'renderer.js' });
  try {
    assert.deepEqual(app.errors.map(String), []);
    assert.equal(app.$$('#board .tile[data-id]').length, 4);
    assert.ok(app.$('.tile-pen') && app.$('.pbe-box'));
  } finally { app.close(); }
});

test('logging in shows every step; hide keeps it away, cancel stops it', () => withApp({}, async (app) => {
  const st = app.S.state;
  await app.push({ ...st, switching: { id: P(2), n: 1, steps: ['close', 'client', 'signin', 'play', 'launch'], step: 'signin', detail: 'typing' } });
  assert.ok(app.visible('#swBox'));
  const li = app.$$('#swSteps li');
  assert.equal(li.length, 5);
  assert.deepEqual(li.map((x) => x.className), ['done', 'done', 'now', '', '']);
  assert.match(li[2].textContent, /Entering the login/);
  assert.match(app.$('#swName').textContent, /Player2/);
  await app.click('#swHide');
  assert.ok(!app.visible('#swBox'), 'hidden for this login');
  await app.push({ ...st, switching: { id: P(2), n: 2, steps: ['play', 'launch'], step: 'play', detail: '' } });
  assert.ok(app.visible('#swBox'), 'the next login shows again');
  // League updating: no pressing, the step says so – with the progress
  await app.push({ ...st, switching: { id: P(2), n: 2, steps: ['play', 'launch'], step: 'play', detail: 'update', pct: 41 } });
  assert.match(app.$$('#swSteps li')[0].textContent, /League is updating \(41 %\) – Play follows right after/);
  await app.click('#swCancel');
  assert.equal(app.called('cancel-switch').length, 1);
}));

// ---------- drag & drop ----------
test('dragging shows a line before/after the tile and slides the tile in there', () => withApp({}, async (app) => {
  const { w } = app;
  const ev = (type, el, x) => {
    const e = new w.Event(type, { bubbles: true, cancelable: true });
    e.dataTransfer = { effectAllowed: '', setData() {} };
    e.clientX = x;
    el.dispatchEvent(e);
  };
  ev('dragstart', tile(app, 1), 0);
  await app.settle();   // the board is drawn again (drop zones): measure the new tile
  tile(app, 3).getBoundingClientRect = () => ({ left: 100, width: 200, top: 0, height: 100 });
  ev('dragover', tile(app, 3), 250);
  assert.ok(tile(app, 3).classList.contains('ins-after'), 'line after the tile');
  ev('dragover', tile(app, 3), 120);
  assert.ok(tile(app, 3).classList.contains('ins-before'), 'line before the tile');
  ev('drop', tile(app, 3), 250);
  await app.settle();
  const order = lastCall(app, 'arrange').args[0].map((x) => x.puuid);
  assert.ok(order.indexOf(P(1)) === order.indexOf(P(3)) + 1, 'dropped right after tile 3');
}));

// ---------- adding ----------
test('add: a Riot ID alone is enough; a half login is refused', () => withApp({ replies: { 'add-saved': { ok: true, noLogin: true, found: true, puuid: P(9) } } }, async (app) => {
  await app.click('#addAcc');
  app.$('#addUser').value = 'onlyuser';
  await app.submit('#addForm');
  assert.equal(app.called('add-saved').length, 0, 'user without password: not sent');
  assert.match(app.$('#toast').textContent, /.+/);
  app.$('#addUser').value = '';
  app.$('#addRiotId').value = 'https://op.gg/summoners/euw/Faker-KR1';
  await app.submit('#addForm');
  assert.deepEqual(lastCall(app, 'add-saved').args[0], { riotId: 'https://op.gg/summoners/euw/Faker-KR1', u: '', p: '' });
}));

test('add: with a login it is saved with user and password', () => withApp({}, async (app) => {
  await app.click('#addAcc');
  app.$('#addUser').value = 'me';
  app.$('#addPass').value = 'pw';
  await app.submit('#addForm');
  assert.deepEqual(lastCall(app, 'add-saved').args[0], { riotId: '', u: 'me', p: 'pw' });
}));

// ---------- login details ----------
test('login details: a known Riot ID shows read-only; a saved login without one can get it', () => withApp({ replies: { 'get-cred-user': 'me' } }, async (app) => {
  await app.click(tile(app, 1));
  await app.click('#detail [data-d="login"]');
  await app.click('#siteMenu [data-lg="edit"]');
  assert.ok(app.visible('#credBox'));
  assert.equal(app.$('#credRiotId').value, 'Player1#EUW');
  assert.ok(app.$('#credRiotId').readOnly);
  await app.click('#credCancel');
  await app.click(tile(app, 4));
  await app.click('#detail [data-d="login"]');
  await app.click('#siteMenu [data-lg="edit"]');
  assert.equal(app.$('#credRiotId').readOnly, false);
  app.$('#credRiotId').value = 'New#EUW';
  app.$('#credPass').value = 'pw';
  await app.submit('#credForm');
  assert.equal(lastCall(app, 'set-cred').args[1].riotId, 'New#EUW');
}));

test('login details: the eye shows the saved password after Windows confirms', () => withApp({ replies: { 'get-cred-user': 'me', 'reveal-pass': { ok: true, p: 'Müller€' } } }, async (app) => {
  await app.click(tile(app, 1));
  await app.click('#detail [data-d="login"]');
  await app.click('#siteMenu [data-lg="edit"]');
  await app.click('[data-eye="credPass"]');
  assert.equal(lastCall(app, 'reveal-pass').args[0], P(1));
  assert.equal(app.$('#credPass').value, 'Müller€');
  assert.equal(app.$('#credPass').type, 'text');
}));

test('login details: without Windows Hello the app password is asked', () => withApp({
  state: sampleState({ hasLock: true }),
  replies: { 'get-cred-user': 'me', 'reveal-pass': (id, pass) => (pass ? { ok: true, p: 'secret' } : { ok: false, noHello: true }) },
}, async (app) => {
  await app.click(tile(app, 1));
  await app.click('#detail [data-d="login"]');
  await app.click('#siteMenu [data-lg="edit"]');
  await app.click('[data-eye="credPass"]');
  assert.ok(app.visible('#passBox'), 'app password asked');
  app.$('#passIn').value = '1234';
  await app.submit('#passForm');
  assert.equal(lastCall(app, 'reveal-pass').args[1], '1234');
  assert.equal(app.$('#credPass').value, 'secret');
}));

test('login details: cancelling Windows Hello leaves the field empty', () => withApp({ replies: { 'get-cred-user': 'me', 'reveal-pass': { ok: false } } }, async (app) => {
  await app.click(tile(app, 1));
  await app.click('#detail [data-d="login"]');
  await app.click('#siteMenu [data-lg="edit"]');
  await app.click('[data-eye="credPass"]');
  assert.equal(app.$('#credPass').value, '');
  assert.equal(app.$('#credPass').type, 'password');
}));

// ---------- settings ----------
test('settings: one page per category – a click on the left shows that one alone; the last one comes back', () => withApp({}, async (app) => {
  await app.click('#navSettings');
  assert.ok(app.$('#settingsDrawer').classList.contains('open'));
  // the page covers the accounts, it doesn't push them aside
  assert.ok(!app.$('.body').classList.contains('pushed'));
  const heads = app.$$('.set-book .set-sec > .set-g');
  const jumps = app.$$('.set-nav [data-setjump]');
  assert.ok(heads.length >= 5);
  assert.equal(jumps.length, heads.length);
  const shown = () => app.$$('.set-sec').filter((s) => !s.hidden).map((s) => s.id);
  assert.ok(app.$('#setSec4 [data-setting="streamer"]'));
  assert.ok(app.$('#setSec2 [data-setting="augCards"]'));
  // overlays and the in-game imports: two pages
  assert.ok(app.$('#setSec3 [data-setting="runesAuto"]') && !app.$('#setSec2 [data-setting="runesAuto"]'));
  assert.match(jumps[3].textContent, /In-game import/);
  assert.match(jumps[4].textContent, /Privacy & Security/);
  assert.ok(jumps[0].classList.contains('on'));
  assert.deepEqual(shown(), ['setSec0']);
  await app.click(jumps[4]);
  assert.deepEqual(shown(), ['setSec4']);
  assert.deepEqual(jumps.filter((b) => b.classList.contains('on')), [jumps[4]]);
  // the legal note is on "About" only
  assert.ok(app.$(`#setSec${heads.length - 1} .legal`));
  // a page like the others: nothing else shows, and the arrow leads back to where one was
  assert.equal(app.w.eval('view'), 'settings');
  const others = () => ['Accounts', 'Dash', 'Coll', 'Live', 'Tools', 'Player'].filter(v => !app.$('#view' + v).hidden);
  assert.deepEqual(others(), []);
  assert.deepEqual(app.$$('.topnav .nav.active').map(b => b.id), ['navSettings']);
  await app.click('#navDash');
  assert.deepEqual([app.$('#settingsDrawer').classList.contains('open'), others()], [false, ['Dash']]);
  await app.click('#navSettings');
  await app.click('#navBack');
  assert.deepEqual([app.w.eval('view'), others()], ['dash', ['Dash']]);
  // adding an account from there: on the accounts
  await app.click('#navSettings');
  await app.click('#navAdd');
  assert.deepEqual([app.$('#drawer').classList.contains('open'), others()], [true, ['Accounts']]);
  // opened again: the same category
  await app.click('#navSettings');
  assert.deepEqual(shown(), ['setSec4']);
  // a language change: chapters and headings both
  await app.push({ ...app.S.state, settings: { ...app.S.state.settings, lang: 'de' } });
  assert.match(app.$$('.set-nav [data-setjump]')[4].textContent, /Privatsphäre & Sicherheit/);
  assert.match(app.$$('.set-g')[4].textContent, /Privatsphäre & Sicherheit/);
}));

test('settings: switches send their setting', () => withApp({}, async (app) => {
  await app.click('#navSettings');
  for (const cb of app.$$('[data-setting]')) {
    cb.checked = !cb.checked;
    cb.dispatchEvent(new app.w.Event('change', { bubbles: true }));
    await app.settle();
    assert.equal(lastCall(app, 'set-setting').args[0], cb.dataset.setting);
  }
}));

test('settings: a list of looks stays open unless its button scrolls away; the previews keep their place', () => withApp({}, async (app) => {
  await app.click('#navSettings');
  const sel = app.$('[data-pick="buffSize"]'), btn = sel.previousElementSibling;
  let top = 500;
  btn.getBoundingClientRect = () => ({ top, bottom: top + 30, left: 400, right: 530, width: 130, height: 30 });
  const scroll = () => app.$('#settingsDrawer').dispatchEvent(new app.w.Event('scroll'));
  btn.click();
  app.$('.pick-list [data-v="70"]').dispatchEvent(new app.w.MouseEvent('mouseover', { bubbles: true }));
  // the page made up for a smaller preview: the list went away at "70 %" (user, 2026-12-12)
  scroll();
  assert.ok(app.$('.pick-list'));
  top = 440;
  scroll();
  assert.equal(app.$('.pick-list'), null);
  const places = () => app.$$('.buff-card:not(.buff-where)').map(c => c.style.width + ' ' + c.querySelector('.buff-prev').style.minHeight);
  const before = places();
  assert.ok(before.every(x => /^\d+px \d+px$/.test(x)), before.join());
  sel.value = '130';
  sel.dispatchEvent(new app.w.Event('change', { bubbles: true }));
  await app.settle();
  assert.deepEqual(places(), before);
}));

test('settings: the banner dragged in the game: the place says "own spot" until another one is picked', () => withApp({}, async (app) => {
  const sel = app.$('[data-pick="buffPos"]'), shown = () => sel.previousElementSibling.textContent;
  const screen = app.$('#buffScreen'), bar = screen.querySelector('.at');
  await app.click('#navSettings');
  await app.click('[data-ovset="buff"]');
  const list = () => { sel.previousElementSibling.click(); return app.$$('.pick-list button').map(b => b.dataset.v); };
  assert.ok(!list().includes('own')); // never dragged: not offered
  app.$('.pick-list [data-v="hp"]').dispatchEvent(new app.w.MouseEvent('mouseover', { bubbles: true }));
  assert.equal(screen.dataset.pos, 'hp'); // the little screen follows the mouse
  app.$('.pick-list [data-v="hp"]').click();
  await app.settle();
  assert.deepEqual(lastCall(app, 'set-setting').args, ['buffPos', 'hp']);
  // dragged in the game
  await app.push({ ...app.S.state, settings: { ...app.S.state.settings, buffPos: 'hp', buffAt: { x: 0.4, y: 0.85 } } });
  assert.deepEqual([sel.value, shown(), screen.dataset.pos, bar.style.left], ['own', 'Your own spot', 'own', '40%']);
  assert.ok(list().includes('own'));
  app.$('.pick-list [data-v="hr"]').click();
  await app.settle();
  assert.deepEqual(lastCall(app, 'set-setting').args, ['buffAt', null]);
  assert.deepEqual([screen.dataset.pos, bar.style.left], ['hr', '']);
  assert.ok(!list().includes('own'));
}));

test('settings: the objective alert dragged in the game: "own spot" until another place is picked', () => withApp({}, async (app) => {
  const sel = app.$('[data-pick="alertPos"]'), own = sel.querySelector('[value="own"]');
  await app.click('#navSettings');
  assert.deepEqual([sel.value, own.hidden], ['tr', true]);
  await app.push({ ...app.S.state, settings: { ...app.S.state.settings, alertAt: { x: 0.4, y: 0.3 } } });
  assert.deepEqual([sel.value, own.hidden], ['own', false]);
  await app.type('[data-pick="alertPos"]', 'tl');
  assert.deepEqual(lastCall(app, 'set-setting').args, ['alertAt', null]);
  assert.deepEqual([sel.value, own.hidden], ['tl', true]);
}));

test('settings: the cannon waves: a time under the mouse shows on the small minimap at once; it rests while Settings is closed', () => withApp({}, async (app) => {
  const pic = app.$('#cannonPrev'), got = [];
  Object.defineProperty(pic, 'contentWindow', { value: { preview: (look, open) => got.push([look.icons, look.time, open]) } });
  const settings = { ...app.S.state.settings, cannons: true, cannonIcons: true, cannonTime: 'mid', objTimers: true, benchAlerts: true };
  await app.push({ ...app.S.state, settings });
  assert.equal(pic.getAttribute('src'), null); // nothing loads before Settings is open
  await app.click('#navSettings');
  assert.equal(pic.getAttribute('src'), null); // … and its looks
  await app.click('[data-ovset="cannons"]');
  pic.dispatchEvent(new app.w.Event('load'));
  assert.deepEqual(got.at(-1), [true, 'mid', true]);
  app.$('[data-pick="cannonTime"]').previousElementSibling.click();
  const both = app.$('.pick-list [data-v="both"]');
  both.dispatchEvent(new app.w.MouseEvent('mouseover', { bubbles: true }));
  assert.deepEqual(got.at(-1), [true, 'both', true]);
  app.$('.pick-list').dispatchEvent(new app.w.MouseEvent('mouseleave'));
  assert.deepEqual(got.at(-1), [true, 'mid', true]);
  both.click();
  await app.settle();
  assert.deepEqual(lastCall(app, 'set-setting').args, ['cannonTime', 'both']);
  // the icons off, the waves off
  const flip = async (k) => { const cb = app.$(`[data-setting="${k}"]`); cb.checked = !cb.checked; cb.dispatchEvent(new app.w.Event('change', { bubbles: true })); await app.settle(); };
  await flip('cannonIcons');
  assert.deepEqual(got.at(-1), [false, 'both', true]);
  assert.ok(!app.$('#cannonLook').hidden && app.$('#alertLook').hidden);
  await app.click('#navAccounts');
  assert.equal(got.at(-1)[2], false);
}));

test('settings: every overlay has a card: a picture that moves under the mouse, its switch, and its looks', () => withApp({}, async (app) => {
  const cards = app.$$('.ov-card');
  assert.deepEqual(cards.map((c) => c.querySelector('[data-setting]').dataset.setting),
    ['tabOverlay', 'objTimers', 'benchAlerts', 'cannons', 'buffBanner', 'bench', 'skillHint', 'benchTrinket', 'ultTimers', 'shopNums', 'augCards', 'loadRanks']);
  const got = {};
  for (const c of cards) {
    const pic = c.querySelector('iframe'), k = c.dataset.ov;
    assert.match(pic.dataset.src, /\.html#preview$/);
    got[k] = [];
    Object.defineProperty(pic, 'contentWindow', { value: { preview: (...a) => { got[k].push(a); } } });
  }
  await app.push({ ...app.S.state, settings: { ...app.S.state.settings, cannons: true, benchAlerts: true } });
  assert.ok(cards.every((c) => !c.querySelector('iframe').getAttribute('src'))); // nothing loads before Settings is open
  await app.click('#navSettings');
  cards.forEach((c) => c.querySelector('iframe').dispatchEvent(new app.w.Event('load')));
  assert.ok(Object.values(got).every((l) => l.length));
  // the alerts: still, moving under the mouse, still again
  const card = (k) => app.$('.ov-card[data-ov="' + k + '"]'), moves = () => got.alerts.at(-1)[3];
  assert.equal(moves(), false);
  card('alerts').dispatchEvent(new app.w.MouseEvent('mouseenter'));
  assert.equal(moves(), true);
  card('alerts').dispatchEvent(new app.w.MouseEvent('mouseleave'));
  assert.equal(moves(), false);
  // its looks fold out, the cards stay and go on showing their pictures
  const open = () => cards.filter((c) => c.classList.contains('open')).map((c) => c.dataset.ov).join();
  await app.click('[data-ovset="alerts"]');
  assert.ok(app.$('.ov-grid #ovDetail') && !app.$('#ovDetail').hidden && !app.$('#alertLook').hidden && app.$('#tabLook').hidden);
  assert.deepEqual([open(), app.$('#ovName').textContent, app.$('[data-ovset="alerts"]').getAttribute('aria-expanded')], ['alerts', 'Objective alerts', 'true']);
  card('alerts').dispatchEvent(new app.w.MouseEvent('mouseenter'));
  assert.equal(moves(), true);
  // after the last card of its row
  app.w.getComputedStyle = () => ({ gridTemplateColumns: '240px 240px 240px 240px' });
  const order = (el) => +el.style.order;
  app.w.dispatchEvent(new app.w.Event('resize'));
  assert.deepEqual([order(card('alerts')), order(card('cannons')), order(app.$('#ovDetail')), order(card('buff'))], [2, 3, 3, 4]);
  // another one's instead; the same button closes it, so does the ×
  await app.click('[data-ovset="bench"]');
  assert.deepEqual([open(), order(app.$('#ovDetail')), app.$('#benchLook').hidden], ['bench', 7, false]);
  await app.click('[data-ovset="bench"]');
  assert.ok(app.$('#ovDetail').hidden && !open());
  await app.click('[data-ovset="tab"]');
  await app.click('#ovBack');
  assert.ok(app.$('#ovDetail').hidden);
  // its switch is the card's
  await app.push({ ...app.S.state, settings: { ...app.S.state.settings, cannons: true, benchAlerts: false } });
  assert.ok(card('alerts').classList.contains('off') && !card('cannons').classList.contains('off'));
  // another page and back: closed
  await app.click('[data-ovset="tab"]');
  await app.click('[data-setjump="0"]');
  assert.ok(app.$('#ovDetail').hidden);
}));

test('settings: how long the cannon waves show: presets, or minutes typed in', () => withApp({}, async (app) => {
  await app.push({ ...app.S.state, settings: { ...app.S.state.settings, cannons: true, cannonUntil: '15', cannonMin: 25 } });
  await app.click('#navSettings');
  const sel = app.$('[data-pick="cannonUntil"]'), btn = sel.previousElementSibling, own = app.$('#cannonOwn'), min = app.$('#cannonMin');
  assert.equal(btn.textContent, '15 min');
  btn.click();
  assert.deepEqual(app.$$('.pick-list button').map((b) => b.textContent), ['10 min', '15 min', '20 min', 'First inhibitor', 'Full game', 'Custom']);
  assert.ok(own.hidden);
  app.$('.pick-list [data-v="own"]').click();
  await app.settle();
  assert.deepEqual(lastCall(app, 'set-setting').args, ['cannonUntil', 'own']);
  assert.ok(!own.hidden);
  assert.equal(min.value, '25');
  const type = async (v) => { min.value = v; min.dispatchEvent(new app.w.Event('change', { bubbles: true })); await app.settle(); return [min.value, ...lastCall(app, 'set-setting').args]; };
  assert.deepEqual(await type('18'), ['18', 'cannonMin', 18]);
  assert.deepEqual(await type('500'), ['90', 'cannonMin', 90]);
  assert.deepEqual(await type(''), ['90', 'cannonMin', 90]);
  btn.click();
  app.$('.pick-list [data-v="inhib"]').click();
  await app.settle();
  assert.deepEqual([own.hidden, btn.textContent], [true, 'First inhibitor']);
}));

test('settings: "In-game import" holds the auto-imports and opens the game settings and item sets',() => withApp({}, async (app) => {
  await app.click('#navSettings');
  for (const k of ['runesAuto', 'spellsAuto', 'statsAuto']) assert.ok(app.$(`[data-setting="${k}"]`), k);
  await app.click('[data-ingame="isBox"]');
  assert.ok(app.visible('#viewTools'));
  assert.ok(app.visible('#isBox'));
  await app.click('#navSettings');
  await app.click('[data-ingame="gsBox"]');
  assert.ok(app.visible('#gsBox'));
}));

test('settings: the seal switch only with an app lock, and asks the app password', () => withApp({}, async (app) => {
  assert.ok(!app.visible('#sealBtn'));
  await app.push(sampleState({ hasLock: true }));
  await app.click('#navSettings');
  assert.ok(app.$('#sealBtn').hidden === false);
  await app.click('#sealBtn');
  app.$('#passIn').value = '1234';
  await app.submit('#passForm');
  assert.deepEqual(lastCall(app, 'lock').args.slice(0, 2), ['seal', '1234']);
}));

test('settings: app lock set / now / off', () => withApp({}, async (app) => {
  await app.click('#lockBtn');
  app.$('#passIn').value = 'abcd';
  app.$('#passAgain').value = 'abcd';
  await app.submit('#passForm');
  assert.deepEqual(lastCall(app, 'lock').args.slice(0, 2), ['set', 'abcd']);
  await app.push(sampleState({ hasLock: true }));
  await app.click('#lockNow');
  assert.deepEqual(lastCall(app, 'lock').args.slice(0, 1), ['now']);
  await app.click('#lockOff');
  app.$('#passIn').value = 'abcd';
  await app.submit('#passForm');
  assert.deepEqual(lastCall(app, 'lock').args.slice(0, 2), ['off', 'abcd']);
}));

test('a locked app asks for the password and sends it', () => withApp({ state: sampleState({ locked: true, hasLock: true, accounts: [] }), replies: { unlock: true } }, async (app) => {
  assert.ok(app.visible('#passBox'));
  app.$('#passIn').value = '1234';
  await app.submit('#passForm');
  assert.equal(lastCall(app, 'unlock').args[0], '1234');
}));

// ---------- help ----------
test('every "?" opens its help page; Esc closes it', () => withApp({}, async (app) => {
  for (const topic of ['tools', 'live', 'mh']) {
    await app.click(`[data-help="${topic}"]`);
    assert.ok(app.visible('#helpBox'), topic);
    assert.ok(app.$$('#helpBody h3').length >= 2, topic + ' has sections');
    await app.key('Escape');
    assert.ok(!app.visible('#helpBox'));
  }
}));

// ---------- live page ----------
test('live page: only real penalties, with time left; a queue wait shows in the title bar', () => withApp({}, async (app) => {
  const st = sampleState({ live: { clientUp: true, puuid: P(1), phase: 'Lobby', waits: [{ code: 'LowPriorityQueue', until: Date.now() + 120000 }] } });
  st.accounts[0].penalties = { at: Date.now(), list: [{ code: 'LowPriorityQueue', until: Date.now() + 120000 }, { code: 'Unknown', until: 0 }, { code: 'GameVersionMissing', until: 0 }] };
  // another own account, not signed in and not in the lobby: its penalty is no concern here
  st.accounts[1].penalties = { at: Date.now(), list: [{ code: 'LEAVER_BUSTED', until: Date.now() + 3600000 }] };
  await app.push(st);
  assert.match(app.$('#live').textContent, /Wait \d:\d\d/);
  await app.click('#navLive');
  const rows = app.$$('.pen-row');
  assert.equal(rows.length, 1, 'Unknown / GameVersionMissing are no penalties; other accounts are left out');
  assert.doesNotMatch(app.$('.pen-card').textContent, /LeaverBuster/);
  assert.match(rows[0].textContent, /left/);
  // no champ select: the helper is the folded champion pool – unfolded, the help is there
  await app.click('[data-poolfold]');
  await app.click('[data-help="helper"]');
  assert.ok(app.visible('#helpBox'));
}));

test('live page: in the lobby each penalty sits on its player\'s row – own accounts and the others the client names', () => {
  const st = sampleState({ live: { clientUp: true, puuid: P(1), phase: 'Lobby', waits: [] } });
  st.accounts[0].lowPrio = { at: Date.now(), games: 2, perGame: 60 };
  const m = (puuid, name, o = {}) => ({ puuid, summonerId: name, gameName: name, tagLine: 'EUW', iconId: 1, position: 'TOP', solo: null, flex: null, ...o });
  const live = { clientUp: true, phase: 'Lobby', me: P(1), lobby: { queueId: 420, members: [m(P(1), 'Me'), m('f1', 'Friend', { penalties: [{ code: 'QueueDodger', until: Date.now() + 300000 }] }), m('f2', 'Clean')] } };
  return withApp({ state: st, replies: { live } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    // no separate penalty card: everything is in the lobby
    assert.ok(!app.$('.pen-card'));
    const wraps = app.$$('.p-pen-wrap');
    assert.equal(wraps.length, 2);
    assert.match(wraps[0].textContent, /Me/);
    assert.match(wraps[0].querySelector('.p-pens').textContent, /2 games/);
    assert.match(wraps[1].textContent, /Friend/);
    assert.match(wraps[1].querySelector('.p-pen .pen-left').textContent, /left/);
    assert.equal(app.$$('.p-row').length, 3);
    assert.match(app.$('.pen-badge').textContent, /2/);
  });
});

test('live page after a game: the last game with both teams, MVP, the best loser numbered in colour, a score each, bars with the best = 100 %; the match tabs; opens in the match history', () => {
  const pl = (i) => ({ puuid: i === 0 ? P(1) : 'x' + i, name: 'N' + i, tag: 'EUW', team: i < 5 ? 100 : 200, win: i < 5, champ: i + 1, lvl: 12, k: i === 4 ? 16 : i, d: 2, a: 3, cs: 150 + i,
    gold: 9000 + i * 100, dmg: 10000 + i * 1000, vis: 20, spells: [4, 14], keystone: 8112, sub: 8300, items: [3031, 0, 0, 0, 0, 0, 3340], x: { taken: 20000 + i * 500 } });
  const game = { id: '77', t: Date.now() - 40 * 60000, dur: 1800, q: 420, players: Array.from({ length: 10 }, (_, i) => pl(i)),
    teams: [{ id: 100, towers: 8, bans: [157, 238] }, { id: 200, towers: 3, bans: [] }] };
  const st = sampleState({ live: { clientUp: true, puuid: P(1), phase: 'EndOfGame', waits: [] } });
  return withApp({ state: st, replies: { live: { clientUp: true, phase: 'EndOfGame' }, matches: { index: [['77', game.t, 420, P(1)]], waiting: 0 }, 'matches-get': [game] } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    assert.ok(app.$('.pg-card'), 'the card shows');
    const rows = app.$$('.pg-row');
    assert.equal(rows.length, 10);
    assert.ok(rows[0].classList.contains('me'), 'my own row is marked');
    assert.equal(app.$$('.pg-pl.mvp').length, 1);
    assert.ok(rows.slice(0, 5).some((r) => r.querySelector('.pg-pl.mvp')), 'MVP is the winner with 16 kills');
    const best = rows.slice(5).map((r) => r.querySelector('.pg-pl.best-loss')).find(Boolean);
    assert.ok(best, 'the best loser is marked on the losing side');
    assert.match(best.firstChild.textContent, /^#\d+$/, 'with its number, no ACE');
    assert.doesNotMatch(app.$('.pg-table').textContent, /ACE/);
    // every player's score from 0 to 10 under the placement
    for (const r of rows) assert.match(r.querySelector('.pg-pl em').textContent, /^(10|\d)\.\d$/);
    // hovering it: the score's window – without a timeline only the score
    rows[3].querySelector('.pg-pl').dispatchEvent(new app.w.MouseEvent('mouseover', { bubbles: true }));
    assert.equal(app.$('#scPop').hidden, false);
    assert.ok(app.$('#scPop .sp-none'), 'no curve without a timeline');
    assert.equal(app.$('#scPop .sp-head em').textContent, rows[3].querySelector('.pg-pl em').textContent);
    assert.equal(app.$$('.pg-bans img').length, 2);
    assert.doesNotMatch(app.$('#liveBody').textContent, /Nothing going on/i);
    // the best damage (the last player) fills its bar
    const widths = app.$$('.pg-bar.red i').map((i) => i.style.width);
    assert.equal(widths[widths.length - 1], '100%');
    // the match tabs, like the match history: Overview is this table, Stats switches over and back
    assert.ok(app.$('#liveBody .pg-card .mh-det .pg-bar'));
    await app.click('#liveBody [data-dtab="stats"]');
    assert.ok(app.$('#liveBody [data-dtab="stats"]').classList.contains('on'));
    assert.ok(!app.$('#liveBody .pg-card .pg-bar'));
    await app.click('#liveBody [data-dtab="over"]');
    assert.ok(app.$('#liveBody .pg-card .pg-bar'));
    await app.click('#pgOpen');
    assert.equal(app.w.eval('view'), 'dash'); assert.equal(app.w.eval('dashTab()'), 'matches');
  });
});

test('live after a game: the overview from the end screen\'s numbers at once – before the match history has the game', () => {
  const pl = (i) => ({ puuid: i === 0 ? P(1) : 'x' + i, name: 'N' + i, tag: 'EUW', team: i < 5 ? 100 : 200, win: i >= 5, champ: i + 1, lvl: 14, k: i, d: 4, a: 5, cs: 120 + i,
    gold: 8000 + i * 100, dmg: 12000 + i * 900, vis: 18, spells: [4, 14], keystone: 8112, sub: 8300, items: [3031, 0, 0, 0, 0, 0, 3340], x: { taken: 18000 } });
  const old = { id: '70', t: Date.now() - 3 * 3600000, dur: 1500, q: 440, players: Array.from({ length: 10 }, (_, i) => pl(i)) };
  const eog = { id: '78', t: Date.now() - 31 * 60000, dur: 1800, q: 420, eog: true, players: Array.from({ length: 10 }, (_, i) => pl(i)) };
  const st = sampleState({ live: { clientUp: true, puuid: P(1), phase: 'PreEndOfGame', waits: [] } });
  return withApp({ state: st, replies: { live: { clientUp: true, phase: 'PreEndOfGame', me: P(1), eog }, matches: { index: [['70', old.t, 440, P(1)]], waiting: 0 }, 'matches-get': [old] } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    assert.ok(!app.$('.pg-wait'), 'no waiting: the numbers are there');
    assert.equal(app.$$('.pg-row').length, 10);
    assert.match(app.$('.pg-card h3').textContent, /Solo\/Duo/);
    assert.ok(app.$('.pg-card .pg-soon'), 'the details follow from the match history');
    assert.ok(!app.$('#pgOpen'));
    // the most damage at a glance: the last player's bar is full
    const widths = app.$$('.pg-bar.blue i, .pg-bar.red i').map((i) => i.style.width);
    assert.ok(widths.includes('100%'));
  });
});

test('live after a game: while the game that just ended is on its way, a "coming" card – not the game before', () => {
  const pl = (i, t0) => ({ puuid: i === 0 ? P(1) : 'x' + i, name: 'N' + i, tag: 'EUW', team: i < 5 ? 100 : 200, win: i < 5, champ: i + 1, lvl: 12, k: i, d: 2, a: 3, cs: 150,
    gold: 9000, dmg: 10000, vis: 20, spells: [4, 14], items: [0, 0, 0, 0, 0, 0, 0] });
  const old = { id: '70', t: Date.now() - 26 * 3600000, dur: 1800, q: 440, players: Array.from({ length: 10 }, (_, i) => pl(i)) };
  const st = sampleState({ live: { clientUp: true, puuid: P(1), phase: 'EndOfGame', waits: [] } });
  return withApp({ state: st, replies: { live: { clientUp: true, phase: 'EndOfGame' }, matches: { index: [['70', old.t, 440, P(1)]], waiting: 0 }, 'matches-get': [old] } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 60));
    await app.settle();
    assert.ok(app.$('.pg-wait'), 'the details are on their way');
    assert.match(app.$('.pg-wait').textContent, /details are on the way/);
    assert.doesNotMatch(app.$('#liveBody').textContent, /yesterday/, 'not the game before');
  });
});

test('the blue dot on "Live": a game is on (champion select or in game), on every page', () => withApp({}, async (app) => {
  await app.push(sampleState({ live: { clientUp: true, puuid: P(1), phase: 'Lobby', waits: [] } }));
  assert.ok(app.$('#liveDot').hidden);
  await app.push(sampleState({ live: { clientUp: true, puuid: P(1), phase: 'InProgress', waits: [] } }));
  assert.ok(!app.$('#liveDot').hidden, 'in game');
  assert.equal(app.w.eval('view'), 'accounts');
  await app.push(sampleState({ live: { clientUp: true, puuid: P(1), phase: 'ChampSelect', waits: [] } }));
  assert.ok(!app.$('#liveDot').hidden, 'champion select');
  await app.push(sampleState({ live: { clientUp: true, puuid: P(1), phase: 'EndOfGame', waits: [] } }));
  assert.ok(app.$('#liveDot').hidden);
}));

test('champ select helper: the pool ranked against the enemy from the stored games – nothing fetched from websites (Riot\'s policies)', () => {
  const POS = ['top', 'jungle', 'mid', 'bot', 'support'];
  const champs = [{ id: 1, name: 'Garen' }, { id: 2, name: 'Darius' }, { id: 3, name: 'Illaoi' }, { id: 4, name: 'Malphite' }, { id: 5, name: "Cho'Gath" }];
  // the lane table's matchups on top: Garen vs Darius 4–6 (10 games), Illaoi vs Darius 7–3; Darius vs Malphite
  const table = { v: 1, at: Date.now(), n: 0, months: {}, muN: 23, mu: { top: { '1-2': [10, 4], '2-3': [10, 3], '2-4': [3, 1] }, jungle: {}, mid: {}, bot: {}, support: {} } };
  // own games: P(1) on top with Garen against Darius twice (won both), Garen against someone else once (lost)
  const g = (i, champ, vs, win) => {
    const players = [...POS.map((r, j) => ({ puuid: j === 0 ? P(1) : `a${i}${j}`, team: 100, champ: j === 0 ? champ : 50 + j, pos: r, win, cs: j === 4 ? 30 : 200, spells: j === 1 ? [11, 4] : [4, 14], items: j === 4 ? [3877] : [] })),
      ...POS.map((r, j) => ({ puuid: `b${i}${j}`, team: 200, champ: j === 0 ? vs : 60 + j, pos: r, win: !win, cs: j === 4 ? 30 : 200, spells: j === 1 ? [11, 4] : [4, 14], items: j === 4 ? [3877] : [] }))];
    return { id: String(900 + i), t: Date.now() - (i + 1) * 86400000, dur: 1800, q: 420, mode: 'CLASSIC', players };
  };
  const games = [g(0, 1, 2, true), g(1, 1, 2, true), g(2, 1, 9, false)];
  const st = sampleState();
  st.settings.champPool = [1, 3];
  st.settings.lane = 'top'; st.settings.laneChosen = true;
  return withApp({ state: st, replies: { champions: champs, 'lane-stats': table, matches: { index: games.map(x => [x.id, x.t, x.q, P(1)]), waiting: 0 }, 'matches-get': games,
    'open-external': true } }, async (app) => {
    await app.click('#navLive');
    // outside champ select the helper is folded (kept as a setting); unfolded it is all there
    assert.ok(!app.$('.helper'));
    await app.click('[data-poolfold]');
    assert.deepEqual(lastCall(app, 'set-setting').args, ['uiTabs', { pool: 'open' }]);
    assert.match(app.$('.helper').textContent, /My champion pool/);
    assert.equal(app.$$('.h-chip').length, 2);
    await app.type('#hEnemy', 'Darius');
    await new Promise((r) => setTimeout(r, 150));
    await app.settle();
    app.w.eval('renderLive(true)');
    await app.settle();
    assert.equal(app.called('counters').length, 0, 'no website is asked');
    assert.deepEqual(app.$$('.h-res b').map((x) => x.textContent), ['Illaoi', 'Garen'], 'best matchup first');
    assert.deepEqual(app.$$('.h-res .wr').map((x) => x.textContent), ['70 %10 games', '40 %10 games']);
    // only the matchup: no own record, no note under the list (that is in the ? help)
    assert.doesNotMatch(app.$('.helper').textContent, /against him|stored on your PC/);
    assert.match(app.$('.helper').textContent, /Best picks against Darius/);
    // counterstats.net only as a link
    const pre = app.$$('.h-pre [data-url]');
    await app.click(pre[1]);
    assert.equal(lastCall(app, 'open-external').args[0], 'https://www.counterstats.net/league-of-legends/darius');
    // no own champion outside champ select: Lolalytics shows who counters him on the lane
    await app.click(pre[0]);
    assert.equal(lastCall(app, 'open-external').args[0], 'https://lolalytics.com/lol/darius/counters/?lane=top&patch=30');
    // Lolalytics: a pick of the pool against him, the enemy on the own lane, the last 30 days
    await app.click(app.$$('.h-res [data-url]')[0]);
    assert.equal(lastCall(app, 'open-external').args[0], 'https://lolalytics.com/lol/illaoi/vs/darius/build/?vslane=top&patch=30');
    // an enemy the table doesn't know: "–", sorted by the own games on the champion
    await app.type('#hEnemy', "Cho'Gath");
    await new Promise((r) => setTimeout(r, 50));
    await app.settle();
    assert.deepEqual(app.$$('.h-res .wr').map((x) => x.textContent), ['–', '–']);
    assert.deepEqual(app.$$('.h-res b').map((x) => x.textContent), ['Garen', 'Illaoi'], 'Garen: own games on it');
    assert.equal(app.$$('.h-pre [data-url]')[1].dataset.url, 'https://www.counterstats.net/league-of-legends/chogath');
  });
});

test('champ select helper: "from match history" adds the champions played 3+ times on the lane', () => {
  const POS = ['top', 'jungle', 'mid', 'bot', 'support'];
  const champs = [{ id: 1, name: 'Garen' }, { id: 2, name: 'Darius' }, { id: 3, name: 'Illaoi' }, { id: 4, name: 'Ahri' }];
  // P(1) on top: Garen 3 games, Darius 1; Ahri 4 games but on mid
  const g = (i, champ, pos) => {
    const players = [...POS.map((r, j) => ({ puuid: `a${i}${j}`, team: 100, champ: 100 + j, pos: r, cs: j === 4 ? 30 : 200, spells: j === 1 ? [11, 4] : [4, 14], items: j === 4 ? [3877] : [] })),
      ...POS.map((r, j) => ({ puuid: `b${i}${j}`, team: 200, champ: 110 + j, pos: r, cs: j === 4 ? 30 : 200, spells: j === 1 ? [11, 4] : [4, 14], items: j === 4 ? [3877] : [] }))];
    const k = POS.indexOf(pos);
    players[k] = { ...players[k], puuid: P(1), champ };
    return { id: String(900 + i), t: Date.now() - (i + 1) * 86400000, dur: 1800, q: 420, mode: 'CLASSIC', players };
  };
  const games = [g(0, 1, 'top'), g(1, 1, 'top'), g(2, 1, 'top'), g(3, 2, 'top'), ...[4, 5, 6, 7].map(i => g(i, 4, 'mid'))];
  const st = sampleState();
  st.settings.champPool = [3];
  st.settings.lane = 'top';
  st.settings.laneChosen = true;
  return withApp({ state: st, replies: { champions: champs, matches: { index: games.map(x => [x.id, x.t, x.q, P(1)]), waiting: 0 }, 'matches-get': games } }, async (app) => {
    await app.click('#navLive');
    await app.click('[data-poolfold]');
    await app.click('#hFromMh');
    await new Promise((r) => setTimeout(r, 50));
    await app.settle();
    assert.deepEqual(lastCall(app, 'set-setting').args, ['champPool', [3, 1]]);
    assert.equal(app.$$('.h-chip').length, 2);
  });
});

test('champ select helper: the lane follows the main role until one is picked', () => {
  const POS = ['top', 'jungle', 'mid', 'bot', 'support'];
  const champs = [{ id: 1, name: 'Garen' }, { id: 4, name: 'Ahri' }];
  const g = (i, champ, pos) => {
    const players = [...POS.map((r, j) => ({ puuid: `a${i}${j}`, team: 100, champ: 100 + j, pos: r, cs: j === 4 ? 30 : 200, spells: j === 1 ? [11, 4] : [4, 14], items: j === 4 ? [3877] : [] })),
      ...POS.map((r, j) => ({ puuid: `b${i}${j}`, team: 200, champ: 110 + j, pos: r, cs: j === 4 ? 30 : 200, spells: j === 1 ? [11, 4] : [4, 14], items: j === 4 ? [3877] : [] }))];
    const k = POS.indexOf(pos);
    players[k] = { ...players[k], puuid: P(1), champ };
    return { id: String(900 + i), t: Date.now() - (i + 1) * 86400000, dur: 1800, q: 420, mode: 'CLASSIC', players };
  };
  // mostly mid: 4 Ahri games on mid, 1 Garen on top
  const games = [g(0, 1, 'top'), ...[1, 2, 3, 4].map(i => g(i, 4, 'mid'))];
  const st = sampleState();
  st.settings.champPool = [];
  st.settings.lane = 'top';
  return withApp({ state: st, replies: { champions: champs, matches: { index: games.map(x => [x.id, x.t, x.q, P(1)]), waiting: 0 }, 'matches-get': games } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 50));
    await app.settle();
    await app.click('[data-poolfold]');
    app.w.eval('renderLive(true)');
    await app.settle();
    assert.equal(app.$('#hLane').value, 'mid');
    await app.click('#hFromMh');
    await new Promise((r) => setTimeout(r, 50));
    await app.settle();
    assert.deepEqual(lastCall(app, 'set-setting').args, ['champPool', [4]]);
    // picked by hand: it stays
    const sel = app.$('#hLane');
    sel.value = 'support';
    sel.dispatchEvent(new app.w.Event('change', { bubbles: true }));
    await app.settle();
    assert.deepEqual(app.called('set-setting').map(c => c.args).filter(x => x[0].startsWith('lane')), [['lane', 'support'], ['laneChosen', true]]);
    assert.equal(app.$('#hLane').value, 'support');
  });
});

test('champ select helper: both teams lane by lane – mine as assigned, the enemies guessed from the stored games', () => {
  const POS = ['top', 'jungle', 'mid', 'bot', 'support'];
  const champs = [{ id: 1, name: 'Garen' }, { id: 2, name: 'Darius' }, { id: 3, name: 'Lee Sin' }, { id: 4, name: 'Ahri' }];
  // stored games: Lee Sin (3) jungles, Ahri (4) mid, Darius (2) top
  const g = (i) => {
    const players = [...POS.map((r, j) => ({ puuid: `a${i}${j}`, team: 100, champ: [2, 3, 4, 50, 51][j], pos: r, cs: j === 4 ? 30 : 200, spells: j === 1 ? [11, 4] : [4, 14], items: j === 4 ? [3877] : [] })),
      ...POS.map((r, j) => ({ puuid: `b${i}${j}`, team: 200, champ: 110 + j, pos: r, cs: j === 4 ? 30 : 200, spells: j === 1 ? [11, 4] : [4, 14], items: j === 4 ? [3877] : [] }))];
    players[0] = { ...players[0], puuid: P(1) };
    return { id: String(700 + i), t: Date.now() - (i + 1) * 86400000, dur: 1800, q: 420, mode: 'CLASSIC', players };
  };
  const games = [g(0), g(1), g(2)];
  const st = sampleState();
  st.settings.champPool = [1];
  const live = { clientUp: true, phase: 'ChampSelect', region: 'EUW', me: P(1),
    champSelect: { myPosition: 'middle', hiddenNames: true, allies: [],
      team: [{ championId: 4, position: 'middle', me: true }, { championId: 1, position: 'top' }, { championId: 0, position: 'jungle' }],
      enemies: [{ championId: 3, position: '' }, { championId: 2, position: '' }] } };
  return withApp({ state: st, replies: { champions: champs, live, matches: { index: games.map(x => [x.id, x.t, x.q, P(1)]), waiting: 0 }, 'matches-get': games,
    counters: () => ({ ok: true, list: [] }) } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 100));
    await app.settle();
    app.w.eval('renderLive(true)');
    await app.settle();
    const rows = app.$$('.h-lane');
    assert.equal(rows.length, 5);
    // the assigned position decides the helper's lane
    assert.equal(app.$('#hLane').value, 'mid');
    assert.ok(rows[2].classList.contains('mine'));
    assert.match(rows[0].querySelector('.h-ally').textContent, /Garen/);
    assert.match(rows[0].querySelector('.h-foe').textContent, /Darius.*100 %/);
    assert.match(rows[1].querySelector('.h-foe').textContent, /Lee Sin/);
    assert.match(rows[1].querySelector('.h-foe').title, /100 % of 3 stored games on this lane/);
    assert.equal(rows[2].querySelector('.h-foe').textContent.trim(), '');
    assert.deepEqual(app.errors.map(String), []);
  });
});

test('champ select helper: "who are you playing against?" shows the enemy picks, a click chooses one', () => {
  const champs = [{ id: 1, name: 'Garen' }, { id: 2, name: 'Darius' }, { id: 4, name: 'Malphite' }];
  const st = sampleState();
  st.settings.champPool = [1];
  const live = { clientUp: true, phase: 'ChampSelect', region: 'EUW', me: 'x',
    champSelect: { myPosition: 'top', hiddenNames: true, allies: [], enemies: [{ championId: 2, position: 'jungle' }, { championId: 4, position: 'mid' }, { championId: 0 }] } };
  return withApp({ state: st, replies: { champions: champs, live, counters: () => ({ ok: true, list: [{ name: 'Garen', wr: 50 }] }) } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 100));
    await app.settle();
    assert.match(app.$('.helper').textContent, /Who are you playing against\?/);
    assert.equal(app.$$('.h-pick').length, 2, 'only champions already picked');
    await app.click('[data-hpick="4"]');
    assert.equal(app.$('#hEnemy').value, 'Malphite');
    assert.ok(app.$('[data-hpick="4"]').classList.contains('on'));
    // League's window out of step: rebuilt with one click, champ select goes on
    await app.click('.lc-head [data-uxfix]');
    await app.settle();
    assert.deepEqual(app.called('tool').slice(-1)[0].args, ['reloadUx']);
  });
});

test('champ select helper: the lane table of every stored game places the enemies (Riot hides their positions)', () => {
  const champs = [{ id: 1, name: 'Garen' }, { id: 2, name: 'Darius' }, { id: 4, name: 'Malphite' }, { id: 5, name: 'Ahri' }];
  const st = sampleState();
  st.settings.champPool = [1];
  st.settings.lane = 'top';
  // counterstats would say Darius (88 % top) – the table knows better: Darius jungles this patch,
  // Malphite is the top laner (40 games, 30 of them top), Ahri mid
  const share = { Darius: 88, Malphite: 40, Ahri: 2 };
  const now = new Date();
  const m = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`;
  const table = { v: 1, at: Date.now(), n: 160, months: { [m]: { 2: [8, 40, 0, 0, 0], 4: [30, 0, 4, 0, 6], 5: [0, 0, 70, 2, 0] } } };
  const live = { clientUp: true, phase: 'ChampSelect', region: 'EUW', me: 'x',
    champSelect: { myPosition: 'top', myChampion: 1, hiddenNames: true, allies: [], team: [{ championId: 1, position: 'top', me: true }],
      enemies: [{ championId: 4, position: '' }, { championId: 2, position: '' }, { championId: 5, position: '' }] } };
  return withApp({ state: st, replies: { champions: champs, live, 'lane-stats': table, counters: (n) => ({ ok: true, share: share[n], list: [{ name: 'Garen', wr: 50 }] }) } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 200));
    await app.settle();
    app.w.eval('renderLive(true)');
    await app.settle();
    assert.ok(app.called('lane-stats').length >= 1, 'the table is asked for');
    assert.ok(app.$('[data-hpick="4"] .h-guess'), 'Malphite marked as the likely laner');
    assert.equal(app.$('#hEnemy').value, 'Malphite');
    // the links right away: the own (pre-)pick against the likely laner, marked as a guess
    const links = app.$$('.h-pre [data-url]');
    assert.equal(links[0].textContent, 'Lolalytics: Garen vs Malphite? ↗');
    assert.equal(links[0].dataset.url, 'https://lolalytics.com/lol/garen/vs/malphite/build/?vslane=top&patch=30');
    assert.equal(links[1].dataset.url, 'https://www.counterstats.net/league-of-legends/garen/vs-malphite/top/all');
    assert.match(links[0].title, /likely laner/);
    await app.click(links[1]);
    assert.equal(lastCall(app, 'open-external').args[0], 'https://www.counterstats.net/league-of-legends/garen/vs-malphite/top/all');
    const rows = app.$$('.h-lane');
    assert.match(rows[0].querySelector('.h-foe').textContent, /Malphite/);
    assert.match(rows[0].querySelector('.h-foe').title, /75 % of 40 stored games on this lane/);
    assert.match(rows[1].querySelector('.h-foe').textContent, /Darius/);
    assert.match(rows[2].querySelector('.h-foe').textContent, /Ahri/);
    // you know better: Malphite hovered a support before – drag him onto support; the others are
    // placed again around him (Darius has top games too), the enemy and the links follow
    const drag = (type, el) => {
      const ev = new app.w.Event(type, { bubbles: true, cancelable: true });
      Object.defineProperty(ev, 'dataTransfer', { value: { setData() {}, effectAllowed: '' } });
      el.dispatchEvent(ev);
    };
    const support = () => app.$('[data-hrole="support"]');
    drag('dragstart', app.$('[data-hfoe="4"] img'));
    drag('dragover', support());
    assert.ok(support().classList.contains('drop'));
    drag('drop', support());
    await app.settle();
    // in a box with an ×; three enemies picked: Darius stays in the jungle, top is open – no enemy
    assert.match(support().querySelector('.h-foe.placed').textContent, /Malphite/);
    assert.ok(support().querySelector('.h-foe.placed [data-hunplace="4"]'));
    assert.match(app.$('[data-hrole="jungle"] .h-foe').textContent, /Darius/);
    assert.equal(app.$('[data-hrole="top"] .h-foe').textContent.trim(), '');
    assert.equal(app.$('#hEnemy').value, '', 'nobody on the own lane any more');
    assert.equal(app.$('.h-pre [data-url]').textContent, 'Lolalytics: Garen ↗');
    // stays like that with the next live update
    app.w.eval('renderLive(true)');
    await app.settle();
    assert.match(support().querySelector('.h-foe').textContent, /Malphite/);
    // dragged onto the own lane: him, and no guess any more
    drag('dragstart', app.$('[data-hfoe="5"]'));
    drag('drop', app.$('[data-hrole="top"]'));
    await app.settle();
    assert.equal(app.$('#hEnemy').value, 'Ahri');
    assert.equal(app.$('.h-pre [data-url]').textContent, 'Lolalytics: Garen vs Ahri ↗');
    // the × lets one go: Ahri is guessed again (mid), Malphite stays on support
    await app.click('[data-hunplace="5"]');
    assert.match(app.$('[data-hrole="mid"] .h-foe').textContent, /Ahri/);
    assert.ok(support().querySelector('.h-foe.placed'));
    assert.equal(app.$('#hEnemy').value, '');
    // and Malphite: all as Rift Switch guessed it
    await app.click('[data-hunplace="4"]');
    assert.match(app.$('[data-hrole="top"] .h-foe').textContent, /Malphite/);
    assert.equal(app.$('#hEnemy').value, 'Malphite');
    assert.ok(!app.$('[data-hunplace]') && !app.$('.h-foe.placed'));
    assert.deepEqual(app.errors.map(String), []);
  });
});

// ---------- tools ----------
test('tools: every card runs its tool', () => withApp({}, async (app) => {
  await app.click('#navTools');
  for (const b of app.$$('[data-tool]')) {
    await app.click(b);
    assert.equal(lastCall(app, 'tool').args[0], b.dataset.tool);
  }
  // each with its picture, the whole text as a tooltip (the card shows two lines of it)
  for (const c of app.$$('.tool-card')) {
    assert.ok(c.querySelector('svg') && c.title && c.title === c.querySelector('span').textContent, c.id || c.dataset.tool);
  }
}));

test('tools: "Fix Vanguard error" asks in champion select, says when it is done', () => withApp({ replies: { tool: { ok: true } } }, async (app) => {
  await app.push({ ...app.S.state, live: { ...app.S.state.live, clientUp: true, phase: 'ChampSelect' } });
  await app.click('#navTools');
  const card = app.$('[data-tool="fixVanguard"]');
  await app.click(card);
  assert.equal(app.called('tool').length, 0);
  await app.click('#confirmYes');
  assert.deepEqual(lastCall(app, 'tool').args, ['fixVanguard']);
  assert.equal(app.$('#toast').textContent.trim(), 'Vanguard restarted – League is starting.');
  assert.ok(!card.classList.contains('busy'));
}));

// ---------- match history ----------
function game(id, over = {}) {
  const pl = (i) => ({ puuid: i === 0 ? P(1) : 'x' + i + '-0000-0000-0000-000000000000'.slice(0, 33), name: 'N' + i, tag: 'EUW', team: i < 5 ? 100 : 200, champ: i + 1, lvl: 15,
    k: i, d: 2, a: 3, cs: 150, gold: 10000 + i * 100, dmg: 20000, vis: 20, items: [1, 0, 0, 0, 0, 0, 3340], spells: [4, 14], keystone: 8112, sub: 8300,
    win: i < 5, multi: i === 0 ? 5 : 0, pos: ['top', 'jungle', 'mid', 'bot', 'support'][i % 5], x: { taken: 15000, wards: 9 } });
  return { id: String(id), t: Date.now() - id * 3600000, dur: 1800, q: 420, mode: 'CLASSIC', remake: false, v: 3,
    players: Array.from({ length: 10 }, (_, i) => pl(i)), teams: [{ id: 100, towers: 5 }, { id: 200, towers: 2 }], ...over };
}
const mhReplies = (games) => ({
  matches: { index: games.map((g) => [g.id, g.t, g.q, P(1)]), waiting: 0, loadingOlder: false, clientUp: true },
  'matches-get': (ids) => games.filter((g) => ids.includes(g.id)),
  'mh-storage': { bytes: 4096, games: games.length },
});

test('match history: games load once (index, then only missing ones); blue left', () => withApp({ replies: mhReplies([game(1), game(2)]) }, async (app) => {
  await app.openMatches();
  assert.equal(app.$$('.mh-row').length, 2);
  assert.deepEqual(lastCall(app, 'matches-get').args[0].sort(), ['1', '2']);
  const before = app.called('matches-get').length;
  await app.emit('matches-changed');
  await new Promise((r) => setTimeout(r, 1300));
  await app.settle();
  assert.equal(app.called('matches-get').length, before, 'nothing fetched twice');
  const firstName = app.$('.mh-row .mh-c.nm.l');
  assert.equal(firstName.textContent, 'N0', 'blue side (100) on the left');
  assert.match(app.$('#mhStoreText').textContent, /4 KB · 2 games/);
}));

test('match history: who queued together, on each member\'s row between champion and position', () => withApp({ replies: {
  ...mhReplies([game(1)]), parties: { 1: [[0, 2].map(i => game(1).players[i].puuid), [5, 6, 7].map(i => game(1).players[i].puuid)] },
} }, async (app) => {
  await app.openMatches();
  const cells = side => app.$$(`.mh-row .mh-c.pt.${side}`);
  assert.deepEqual(['l', 'r'].map(s => cells(s).length), [5, 5]);
  const heads = side => cells(side).map(c => (c.querySelector('.sc-ppl') || { dataset: {} }).dataset.n || '').sort().join('');
  assert.equal(heads('l'), '22');
  assert.equal(heads('r'), '333');
  const one = app.$('.mh-c.pt.l .mh-pa');
  assert.match(one.title, /^Party: /);
  // champion, party, position
  assert.ok(one.parentElement.previousElementSibling.classList.contains('im'));
  assert.ok(one.parentElement.nextElementSibling.classList.contains('role'));
  assert.deepEqual(app.errors.map(String), []);
}));

test('match history: a click opens the details (not on a name); a name opens the player page, back returns', () => withApp({ replies: mhReplies([game(1)]) }, async (app) => {
  await app.openMatches();
  const name = app.$('.mh-row .mh-c.nm');
  const who = JSON.parse(name.dataset.player);
  assert.ok(who.puuid, 'the name knows its player');
  // the name opens the player page (it does not copy: that is the Overview's name)
  await app.click(name);
  await app.settle();
  assert.ok(app.visible('#viewPlayer'), 'the player page');
  assert.ok(!app.visible('#viewMatches'));
  assert.equal(lastCall(app, 'player-games').args[0], who.puuid);
  assert.match(app.$('#plHead h1').textContent, new RegExp(who.gameName));
  assert.ok(app.$('#plHead [data-plsite="opgg"]'), 'open with is on the page');
  assert.ok(!app.$('#navBack').disabled);
  await app.click('#navBack');
  assert.ok(app.visible('#viewMatches'), 'back: the match history again');
  assert.ok(!app.$('#navFwd').disabled);
  await app.click('#navFwd');
  assert.ok(app.visible('#viewPlayer'), 'forward: the player again');
  await app.click('#navBack');
  assert.equal(app.$('.mh-det'), null, 'name click does not open details');
  await app.click(app.$('.mh-row .mh-kda') || app.$('.mh-row .mh-meta'));
  assert.ok(app.$('.mh-det'), 'details open');
  assert.equal(app.$$('.mh-det .pg-row').length, 10, 'players open at first, as the post-game table');
  const badges = app.$$('.mh-det .pg-row').map((r) => r.querySelector('.pg-pl'));
  assert.equal(badges.filter((b) => b.classList.contains('mvp')).length, 1);
  assert.ok(badges.slice(0, 5).some((b) => b.classList.contains('mvp')), 'MVP is one of the winners, though a loser played best');
  assert.equal(badges.slice(5).filter((b) => b.classList.contains('best-loss')).length, 1, 'the best loser in purple');
  assert.match(badges.find((b) => b.classList.contains('best-loss')).firstChild.textContent, /^#1$/, 'with their own place');
  const lanes = app.$$('.mh-det .pg-lane');
  assert.equal(lanes.length, 10, 'a lane factor for everyone with a position');
  assert.ok(lanes[0].classList.contains('down') && lanes[5].classList.contains('up'), 'top N0 (0 kills) lost his lane to N5');
  assert.ok(app.$('.det-h2h'), 'lane vs lane on the overview');
  assert.deepEqual(app.$$('[data-dtab]').map((b) => b.dataset.dtab), ['over', 'stats'], 'no graphs or win chance without a timeline');
  await app.click('[data-dtab="stats"]');
  assert.ok(app.$('.st-table'), 'the stats table');
  assert.equal(app.$$('.st-table thead img').length, 10, 'a column per player');
  assert.ok(app.$('.mh-det'), 'a tab does not close the game');
  assert.equal(app.$$('.mh-det .pg-row').length, 0, 'the players only on the overview');
  await app.click(app.$('.mh-row .mh-meta'));
  assert.equal(app.$('.mh-det'), null, 'closes again');
}));

test('match history: an opened game has its replay – download with progress, then watch', async () => {
  let state = { state: 'download', progress: 0 };
  const asked = [];
  const replies = { ...mhReplies([game(1)]), replay: (id, action) => { asked.push([id, action]); if (action === 'download') state = { state: 'downloading', progress: 40 }; if (action === 'watch') return { state: 'watch', started: true }; return state; } };
  await withApp({ replies }, async (app) => {
    await app.openMatches();
    await app.click(app.$('.mh-row .mh-meta'));
    await app.settle();
    assert.deepEqual(asked[0], ['1', 'state']);
    assert.match(app.$('.rp-bar').textContent, /Download replay/);
    await app.click('[data-rpact="download"]');
    await app.settle();
    assert.ok(asked.some(([, a]) => a === 'download'));
    assert.match(app.$('.rp-bar').textContent, /Downloading … 40 %/);
    assert.ok(app.$('.mh-det'), 'the game stays open');
    // the download ends: the next check says "watch"
    state = { state: 'watch', progress: 100 };
    await new Promise((r) => setTimeout(r, 1600));
    await app.settle();
    assert.match(app.$('.rp-bar').textContent, /Watch replay/);
    await app.click('[data-rpact="watch"]');
    await app.settle();
    assert.match(app.$('#toast').textContent, /League is starting the replay/);
    assert.deepEqual(app.errors.map(String), []);
  });
});

test('match history: a replay League can\'t play says why', () => withApp({ replies: { ...mhReplies([game(1)]), replay: { state: 'incompatible', progress: 0 } } }, async (app) => {
  await app.openMatches();
  await app.click(app.$('.mh-row .mh-meta'));
  await app.settle();
  assert.match(app.$('.rp-bar').textContent, /older patch/);
  assert.ok(!app.$('[data-rpact]'));
}));

test('positions: Riot\'s wrong guesses are fixed (Smite = jungle, support item = support); the lane factor compares the right players', () => withApp({}, async (app) => {
  const g = game(1);
  const [top, jgl, mid, bot, sup] = g.players.slice(0, 5);
  // Riot said: both top and jungler "top", bot "support" and support "bot"
  jgl.pos = 'top'; jgl.spells = [4, 11];
  bot.pos = 'support'; sup.pos = 'bot'; sup.items = [3867, 0, 0, 0, 0, 0, 3364]; sup.cs = 30;
  const ro = app.w.gameRoles(g);
  assert.equal(ro.get(top), 'top');
  assert.equal(ro.get(jgl), 'jungle');
  assert.equal(ro.get(mid), 'mid');
  assert.equal(ro.get(bot), 'bot');
  assert.equal(ro.get(sup), 'support');
  assert.equal(app.w.pgLane(g, top).opp, g.players[5], 'top against the enemy top, not the jungler');
  assert.ok(app.w.pgLane(g, top).mult >= 0.6 && app.w.pgLane(g, top).mult <= 1.4);
  assert.equal(app.w.gameRoles({ ...g, mode: 'ARAM' }), null, 'no positions in ARAM');
}));

test('title bar: full screen and back – the icon and its tooltip follow', () => withApp({ replies: { win: (what) => (what === 'max' ? { max: true } : null) } }, async (app) => {
  assert.equal(app.$('#max').title, 'Full screen');
  await app.click('#max');
  assert.deepEqual(app.called('win').map(c => c.args[0]), ['max']);
  assert.ok(app.$('#max').classList.contains('on'));
  assert.equal(app.$('#max').title, 'Back to a window');
}));

test('match history: the lists above show 5, "+5" five more, "less" back to 5', () => {
  const games = Array.from({ length: 12 }, (_, k) => { const g = game(k + 1); g.players[0].champ = 100 + k; return g; });
  return withApp({ replies: mhReplies(games) }, async (app) => {
    await app.openMatches();
    const champs = () => app.$$('[data-mhchamp]').length;
    assert.equal(champs(), 5);
    assert.equal(app.$('[data-mhmore="champ"]').textContent, 'Show more (5)');
    await app.click('[data-mhmore="champ"]');
    assert.equal(champs(), 10);
    assert.equal(app.$('[data-mhmore="champ"]').textContent, 'Show more (2)');
    await app.click('[data-mhmore="champ"]');
    assert.equal(champs(), 12);
    assert.equal(app.$('[data-mhmore="champ"]'), null, 'nothing more to show');
    await app.click('[data-mhless="champ"]');
    assert.equal(champs(), 5);
    assert.equal(app.$('[data-mhless="champ"]'), null);
  });
});

test('match details: two freely chosen players compared, with their gold over time', () => withApp({ replies: mhReplies([game(1, { v: 3, gold: Array.from({ length: 20 }, (_, m) => Array.from({ length: 10 }, (_, i) => 500 + m * 400 + i * 10)) })]) }, async (app) => {
  await app.openMatches();
  await app.click(app.$('.mh-row .mh-meta'));
  await app.click('[data-dtab="stats"]');
  const sel = app.$$('[data-cmp]');
  assert.equal(sel.length, 2);
  assert.notEqual(sel[0].value, sel[1].value, 'two different players at first');
  assert.ok(app.$$('.cmp-row').length >= 8, 'many stats');
  assert.ok(app.$('.cmp-chart'), 'gold over time');
  await app.type(sel[1], '9');
  assert.equal(app.$$('[data-cmp]')[1].value, '9', 'kept after the change');
  assert.ok(app.$('.mh-det'), 'still open');
}));

test('match history: multikill chip pins those games; the bin deletes after the red warning', () => withApp({ replies: mhReplies([game(1), game(2, { players: game(2).players.map((p) => ({ ...p, multi: 0 })) })]) }, async (app) => {
  await app.openMatches();
  await app.click('[data-pin="5"]');
  assert.ok(app.$('.mh-sec.pin'));
  await app.click('#mhClear');
  assert.ok(app.visible('#confirmDanger'));
  await app.click('#confirmYes');
  assert.equal(app.called('mh-clear').length, 1);
}));

test('match history: every filter control works without errors', () => withApp({ replies: mhReplies([game(1), game(2), game(30)]) }, async (app) => {
  await app.openMatches();
  for (const v of ['today', '7', '30', '90', 'y2026', 'sp2026-1', 'custom', 'all']) { await app.type('#mhRange', v); assert.equal(app.$('#mhRange').value, v); }
  for (const b of app.$$('[data-mhr]')) await app.click(b);
  for (const b of app.$$('[data-mhq]')) await app.click(b);
  // queues add up; "All" clears them
  await app.click('[data-mhq=""]');
  await app.click('[data-mhq="solo"]');
  await app.click('[data-mhq="classic"]');
  assert.equal(lastCall(app, 'matches').args[0].queue, 'solo,classic');
  await app.click('[data-mhq="solo"]');
  assert.equal(lastCall(app, 'matches').args[0].queue, 'classic');
  await app.click('[data-mhq=""]');
  assert.equal(lastCall(app, 'matches').args[0].queue, null);
  await app.click('#mhAdvBtn');
  for (const id of ['#mhMinK', '#mhMaxD', '#mhMinKda']) await app.type(id, '1');
  for (const v of ['new', 'kda', 'kills', 'deaths', 'dmg', 'cs', 'long', 'short', 'scoreHi', 'scoreLo']) await app.type('#mhSort', v);
  await app.click('#mhReset');
  assert.equal(app.$$('.mh-row').length, 3);
}));

test('match history: Key Numbers – eight records at once, every other one behind "All", a click opens the game', () => withApp({ replies: mhReplies([
  game(1, { players: game(1).players.map((p, i) => (i === 0 ? { ...p, k: 14, x: { ...p.x, alive: 1400, spree: 8 } } : p)) }),
  game(2, { dur: 1250 }), game(3, { dur: 2600 }),
]) }, async (app) => {
  await app.openMatches();
  const chips = () => app.$$('.mh-recs [data-kn]').map(b => b.dataset.kn);
  assert.ok(chips().includes('kills') && chips().includes('alive') && chips().includes('score'));
  assert.ok(!chips().includes('spree'), 'the rest waits behind "All"');
  assert.match(app.$('.mh-recs [data-kn="alive"]').textContent, /Longest time alive\s*23:20/);
  assert.match(app.$('.mh-recs [data-kn="kills"]').title, /most kills/);
  await app.click('[data-mhkn]');
  assert.ok(chips().includes('spree') && chips().includes('shortWin') && chips().includes('long'));
  // drawn like the first eight – never with a class the window uses for something else
  assert.ok(!app.$('.mh-recs [data-kn="spree"]').classList.contains('more'));
  const css = require('fs').readFileSync(require('path').join(__dirname, '..', 'ui', 'style.css'), 'utf8');
  for (const c of app.$('.mh-recs [data-kn="spree"]').classList) if (c !== 'mh-rec') assert.ok(!new RegExp(`(^|[\\s,}])\\.${c}[\\s{:.]`).test(css), `.${c} has styles of its own`);
  assert.match(app.$('.mh-recs [data-kn="short"]').textContent, /20:50/);
  // a record pins its game on top of the list (marked), again: back in its place
  await app.click('.mh-recs [data-kn="long"]');
  assert.match(app.$('.mh-sec.pin').textContent, /Longest game · 1/);
  assert.equal(app.$('.mh-sec.pin + .mh-row').dataset.gid, '3');
  assert.ok(app.$('.mh-recs [data-kn="long"]').classList.contains('on'));
  await app.click('.mh-recs [data-kn="long"]');
  assert.equal(app.$('.mh-sec.pin'), null);
  assert.equal(app.$$('.mh-row')[0].dataset.gid, '1', 'newest first again');
  await app.click('[data-mhkn]');
  assert.ok(!chips().includes('spree'));
  assert.deepEqual(app.errors.map(String), []);
}));

test('match history: the role quest\'s item in a slot of its own, in the row and in the details', () => withApp({ replies: {
  ...mhReplies([game(1, { players: game(1).players.map((p, i) => (i === 0 ? { ...p, rq: 3158 } : p)) })]),
  'mh-assets': { items: { 3158: ['boots.png', 'Ionian Boots of Lucidity'] }, spells: {}, perks: {}, styles: {} },
} }, async (app) => {
  await app.openMatches();
  const rq = app.$('.mh-row .mh-items .mh-it.rq');
  assert.ok(rq, 'the row has the slot');
  assert.equal(rq.title, 'Role quest: Ionian Boots of Lucidity');
  await app.click('.mh-row .mh-meta');
  assert.ok(app.$('.mh-det .pg-items .pg-it.rq'));
  assert.match(app.$('.mh-det .pg-table').style.getPropertyValue('--pg-grid'), / 212px /);
  assert.deepEqual(app.errors.map(String), []);
}));

test('match history: shortest games and the score both ways; a teammate of "Played with" picks the games with them', () => withApp({ replies: mhReplies([
  game(1, { dur: 2400 }), game(2, { dur: 1200 }),
  // game 3: the own player (index 0) far ahead – the best score; teammate N1 is another one here
  game(3, { dur: 1800, players: game(3).players.map((p, i) => (i === 0 ? { ...p, k: 20, d: 0, a: 15, dmg: 60000, gold: 18000 } : i === 1 ? { ...p, puuid: 'other-1' } : p)) }),
]) }, async (app) => {
  await app.openMatches();
  const ids = () => app.$$('.mh-row').map(r => r.dataset.gid);
  await app.type('#mhSort', 'short');
  assert.deepEqual(ids(), ['2', '3', '1']);
  await app.type('#mhSort', 'scoreHi');
  assert.equal(ids()[0], '3');
  await app.type('#mhSort', 'scoreLo');
  assert.equal(ids()[2], '3');
  // N1 (x1-…) played games 1 and 2 with you: a click shows only those, again: all
  const duo = app.$$('.mh-duos [data-mhduo]').find(b => /N1/.test(b.textContent));
  assert.ok(duo, 'the teammates are buttons');
  await app.click(duo);
  assert.deepEqual(ids().sort(), ['1', '2']);
  assert.ok(app.$('.mh-duos [data-mhduo].on'));
  await app.click('.mh-duos [data-mhduo].on');
  assert.equal(ids().length, 3);
  // no role quest item stored: no extra slot
  assert.equal(app.$('.mh-it.rq'), null);
  assert.deepEqual(app.errors.map(String), []);
}));

test('match history: the one "Load" loads everything – also every older game – and waits until a game is over', () => withApp({ replies: { ...mhReplies([game(1)]), 'load-all': { ok: false, why: 'inGame' } } }, async (app) => {
  await app.openMatches();
  assert.ok(!app.$('#mhMore'), 'no separate "load older games" any more');
  await app.click('#dashTabs [data-loadall]');
  assert.equal(app.called('load-all').length, 1);
  assert.match(app.$('#toast').textContent, /Not during a game/);
}));

test('match history: the shared progress while everything loads', () => withApp({}, async (app) => {
  await app.push({ ...app.S.state, loading: { step: 'lists', n: 4, of: 5, done: 2, total: 6, since: 0 } });
  await app.openMatches();
  assert.match(app.$('#dashTabs [data-loadall]').textContent, /Match lists … 4\/5/);
  assert.ok(app.$('#dashTabs [data-loadall]').disabled);
}));

// ---------- adding many accounts ----------
test('bulk add: paste a list, see what was understood, add everything into a category', () => {
  let n = 0;
  const state = sampleState();
  const added = () => { const id = 'new-' + (++n); state.accounts.push({ puuid: id, placeholder: true, gameName: 'x' + n, tagLine: '', note: '' }); return { ok: true, puuid: id }; };
  return withApp({ state, replies: { 'add-saved': added } }, async (app) => {
    await app.click('#addAcc');
    await app.click('#optBulk');
    assert.ok(!app.$('#bulkBox').hidden);
    await app.type('#bulkText', 'one:pw1\ntwo--Two#EUW--pw2\nthree;pw3;;main\nfour\none:dup');
    assert.equal(app.$$('.bk-row').length, 5);
    assert.equal(app.$$('.bk-row.bad').length, 2);
    assert.equal(app.$('#bulkGo').textContent, 'Add 3');
    await app.type('#bulkCat', 'c1');
    await app.click('#bulkGo');
    assert.deepEqual(app.called('add-saved').map(c => c.args[0]), [
      { riotId: '', u: 'one', p: 'pw1' }, { riotId: 'Two#EUW', u: 'two', p: 'pw2' }, { riotId: '', u: 'three', p: 'pw3' }]);
    assert.deepEqual(app.called('note').map(c => c.args), [['new-3', 'main']]);
    const moved = app.called('arrange').pop().args[0].filter(x => x.category === 'c1').map(x => x.puuid);
    assert.ok(['new-1', 'new-2', 'new-3'].every(id => moved.includes(id)));
    assert.ok(app.$('#bulkBox').hidden);
    assert.match(app.$('#toast').textContent, /3 accounts added, 2 lines skipped/);
  });
});

// ---------- layouts and keyboard ----------
test('layouts: tiles, small tiles and a list – the list rows work like tiles', () => withApp({}, async (app) => {
  await app.click('[data-layout="list"]');
  assert.deepEqual(lastCall(app, 'set-setting').args, ['layout', 'list']);
  assert.equal(app.$$('#board .grid.list .tile.row').length, 4);
  assert.match(app.$(`.tile.row[data-id="${P(2)}"]`).textContent, /Gold II/);
  await app.click(app.$(`.tile.row[data-id="${P(2)}"] .c-name`));
  assert.ok(app.$(`.tile.row[data-id="${P(2)}"]`).classList.contains('selected'));
  await app.click('[data-layout="compact"]');
  assert.equal(app.$$('#board .grid.compact .tile').length, 4);
}));

test('keyboard: pages, search, arrow keys, Enter logs in, ? lists the shortcuts', () => withApp({}, async (app) => {
  const press = async (key, o = {}) => { app.d.body.dispatchEvent(new app.w.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...o })); await app.settle(); };
  await press('2', { ctrlKey: true });
  assert.ok(!app.$('#viewDash').hidden);
  await press('f', { ctrlKey: true });
  assert.ok(!app.$('#viewAccounts').hidden);
  assert.equal(app.d.activeElement, app.$('#search'));
  app.$('#search').blur();
  await press('ArrowRight');
  const first = app.$('#board .tile.selected').dataset.id;
  await press('ArrowRight');
  const second = app.$('#board .tile.selected').dataset.id;
  assert.notEqual(first, second);
  await press('Enter');
  await app.click('#confirmYes');
  assert.deepEqual(lastCall(app, 'switch').args, [second]);
  await press('a', { ctrlKey: true });
  assert.equal(app.$$('#board .tile.picked').length, 4);
  await press('?');
  assert.ok(!app.$('#helpBox').hidden);
  assert.match(app.$('#helpBody').textContent, /Ctrl\+Shift\+N/);
}));

// ---------- collection ----------
test('collection: numbers per account, a search finds champions, skins and shards on every account', () => withApp({ replies: {
  'load-all': { ok: true, champs: 162, skins: 87, games: 12 },
  champions: [{ id: 103, name: 'Ahri' }, { id: 22, name: 'Ashe' }, { id: 1, name: 'Annie' }],
  collections: [
    { puuid: P(1), at: 1, champs: [103, 22], skins: [[103001, 'Dynasty Ahri']], shards: [['c', 1, 2, 'Annie'], ['s', 103015, 1, 'Arcade Ahri']],
      counts: { chroma: 3, ward: 5, icon: 1240, emote: 12, finisher: 1, runes: 9 } },
    { puuid: P(2), at: 1, champs: [1], skins: [], shards: [] },
  ] } }, async (app) => {
  await app.click('#navColl');
  assert.ok(!app.$('#viewColl').hidden);
  const row = app.$(`.coll-table tr[data-cacc="${P(1)}"]`);
  const cells = r => [...r.querySelectorAll('td')].slice(1, 9).map(td => td.textContent.replace(/\D/g, '') || '–');
  // champions, skins, chromas, ward skins, icons, emotes, finishers, rune pages – no shards here
  assert.deepEqual(cells(row), ['2', '1', '3', '5', '1240', '12', '1', '9']);
  assert.ok(!/shard/i.test(app.$('.coll-table thead').textContent));
  // read before the counts existed: "–", not 0, and a word on when they come
  assert.deepEqual(cells(app.$(`.coll-table tr[data-cacc="${P(2)}"]`)), ['1', '0', '–', '–', '–', '–', '–', '–']);
  assert.match(app.$('#collBody').textContent, /next reading/);
  // all accounts together
  assert.deepEqual(cells(app.$('.coll-table tfoot tr')), ['3', '1', '3', '5', '1240', '12', '1', '9']);
  // not read yet: its own row with what to do
  assert.match(app.$(`.coll-table tr.unread[data-cacc="${P(3)}"]`).textContent, /Not read yet/);
  // "Load": the signed-in account, everything at once
  await app.click('#collRead');
  assert.equal(app.called('load-all').length, 1);
  assert.match(app.$('#toast').textContent, /162 champions, 87 skins, 12 new games/);
  await app.type('#collSearch', 'ahri');
  assert.equal(app.$$('.coll-acc').length, 1);
  assert.deepEqual(app.$$('.coll-acc .cl-chip').map(x => x.className.split(' ')[1]).sort(), ['champ', 'skin', 'skinShard']);
  await app.type('#collSearch', 'annie');
  assert.equal(app.$$('.coll-acc').length, 2);   // P1 has a shard, P2 owns her
  await app.click('[data-ck="shard"]');
  assert.equal(app.$$('.coll-acc').length, 1);
  assert.match(app.$('.coll-acc').textContent, /×2/);
  await app.type('#collSearch', 'zed');
  assert.match(app.$('#collBody').textContent, /None of your accounts/);
}));

// ---------- safeguards around logging in ----------
test('a locked account asks before logging in, even with the question switched off', () => {
  const st = sampleState();
  st.settings.confirmSwitch = false;
  st.accounts[1].penalties = { at: 1, list: [{ code: 'LEAVER_BUSTER', until: Date.now() + 3600000 }] };
  st.accounts[2].lowPrio = { games: 2, perGame: 300, at: 1 };
  return withApp({ state: st }, async (app) => {
    await app.click(tile(app, 2));
    await app.click(tile(app, 2));
    assert.ok(!app.$('#confirm').hidden);
    assert.match(app.$('#confirm').textContent, /penalty/);
    await app.click('#confirmNo');
    assert.equal(app.called('switch').length, 0);
    await app.click(tile(app, 3));
    await app.click(tile(app, 3));
    assert.match(app.$('#confirm').textContent, /Low priority queue: 2 games/);
    await app.click('#confirmYes');
    assert.deepEqual(lastCall(app, 'switch').args, [P(3)]);
  });
});

test('sign-in waiting for a code or captcha: what to do by hand, and a button to the Riot Client', () => withApp({}, async (app) => {
  await app.push({ ...app.S.state, login: { name: 'Player2', stage: 'check' } });
  assert.ok(!app.$('#loginBox').hidden);
  assert.ok(!app.$('#loginManual').hidden);
  assert.equal(app.$$('#loginSteps li').length, 3);
  await app.click('#loginRc');
  assert.equal(app.called('show-riot-client').length, 1);
  await app.push({ ...app.S.state, login: { name: 'Player2', stage: 'typing' } });
  assert.ok(app.$('#loginManual').hidden);
}));

test('signed in as another account than picked: a red note with both names', () => withApp({}, async (app) => {
  await app.emit('toast', { key: 'login.wrong', vars: { got: 'Other#EUW', want: 'Player2#EUW' }, err: true });
  assert.match(app.$('#toast').textContent, /Signed in as Other#EUW – not Player2#EUW/);
  assert.ok(app.$('#toast').classList.contains('err'));
}));

test('a renamed account: a note, its old Riot ID in the panel and in the search', () => withApp({}, async (app) => {
  await app.emit('toast', { key: 'acc.renamed', vars: { old: 'Player2#EUW', new: 'Neo#1234' } });
  assert.match(app.$('#toast').textContent, /Player2#EUW is now Neo#1234/);
  const st = app.S.state;
  await app.push({ ...st, accounts: st.accounts.map(a => (a.puuid === P(2) ? { ...a, gameName: 'Neo', tagLine: '1234', oldNames: [{ n: 'Player2#EUW', t: Date.now() }] } : a)) });
  await app.type('#search', 'player2');
  assert.deepEqual(app.$$('#board .tile[data-id]').map(x => x.dataset.id), [P(2)]);
  await app.type('#search', '');
  await app.click(`#board .tile[data-id="${P(2)}"]`);
  assert.match(app.$('#detail').textContent, /Formerly: Player2#EUW/);
}));

// ---------- export, diagnostics, what's new, data sources ----------
test('export: a clear choice – without logins, or with logins under their own password', () => withApp({ replies: { 'data-export': { ok: true, n: 3 } } }, async (app) => {
  await app.click('#exportBtn');
  assert.ok(app.visible('#expBox'));
  assert.match(app.$('#expBox').textContent, /Never in the file/);
  await app.click('[data-exp="plain"]');
  assert.deepEqual(lastCall(app, 'data-export').args, [null, null]);
  await app.click('#exportBtn');
  await app.click('[data-exp="logins"]');
  assert.ok(app.visible('#passBox'));
  app.$('#passIn').value = app.$('#passAgain').value = 'longpassword';
  await app.submit('#passForm');
  assert.deepEqual(lastCall(app, 'data-export').args, ['longpassword', null]);
  await app.click('#exportBtn');
  await app.click('[data-exp="cancel"]');
  assert.equal(app.called('data-export').length, 2);
}));

test('export with logins: without Windows Hello the app password confirms it first', () => {
  // the backend asks Windows Hello itself; where it isn't set up, the app password is asked here
  const exp = (pass, app) => (pass && app == null ? { ok: false, noHello: true } : app === 'apppass' ? { ok: true, n: 3 } : { ok: false, denied: true });
  return withApp({ state: sampleState({ hasLock: true }), replies: { 'data-export': exp } }, async (app) => {
    await app.click('#exportBtn');
    await app.click('[data-exp="logins"]');
    app.$('#passIn').value = app.$('#passAgain').value = 'longpassword';
    await app.submit('#passForm');
    assert.ok(app.visible('#passBox'), 'now the app password');
    assert.match(app.$('#passBox').textContent, /app password to export the saved logins/);
    app.$('#passIn').value = 'apppass';
    await app.submit('#passForm');
    assert.deepEqual(lastCall(app, 'data-export').args, ['longpassword', 'apppass']);
  });
});

test('diagnostics, what\'s new and the data sources', () => withApp({ state: sampleState({ version: '1.2.0' }), replies: { diagnostics: { ok: true } } }, async (app) => {
  await app.click('#navTools');
  await app.click('#toolDiag');
  assert.equal(app.called('diagnostics').length, 1);
  assert.match(app.$('#toast').textContent, /Diagnostics saved/);
  await app.click('#notesBtn');
  assert.ok(app.visible('#notesBox'));
  assert.match(app.$('#notesBody').textContent, /Version 1\.2\.0 · installed/);
  assert.deepEqual(lastCall(app, 'set-setting').args, ['seenVersion', '1.2.0']);
  await app.click('#notesClose');
  await app.click('#sourcesBtn');
  assert.match(app.$('#helpBody').textContent, /CommunityDragon/);
}));

// ---------- live page ----------
test('live page: stands at once, even while the client and the champion list still answer', () => withApp({ replies: { live: () => new Promise(() => {}), champions: () => new Promise(() => {}) } }, async (app) => {
  await app.click('#navLive');
  assert.ok(!app.$('#viewLive').hidden);
  assert.match(app.$('#liveBody').textContent, /Loading/);
  assert.ok(app.$('#liveBody .pool-box'), 'the champion pool is there right away');
}));

// ---------- app behaviour ----------
test('app behaviour: "start minimized" only together with "start with Windows"', () => withApp({}, async (app) => {
  const box = k => app.$(`[data-setting="${k}"]`);
  assert.ok(box('startMinimized').disabled, 'needs "Start with Windows"');
  await app.push({ ...app.S.state, settings: { ...app.S.state.settings, autostart: true } });
  assert.ok(!box('startMinimized').disabled);
  box('updateCheck').checked = false;
  box('updateCheck').dispatchEvent(new app.w.Event('change', { bubbles: true }));
  assert.deepEqual(lastCall(app, 'set-setting').args, ['updateCheck', false]);
}));

test('login interrupted by another window: hands-off hint while typing, then a clear message and "Log in again"', () => withApp({}, async (app) => {
  await app.click(tile(app, 2));
  await app.click(tile(app, 2));
  await app.click('#confirmYes');
  await app.push({ ...app.S.state, switching: { id: P(2), n: 1, steps: ['close', 'client', 'signin', 'play', 'launch'], step: 'signin', detail: 'typing' } });
  assert.ok(app.visible('#swHint'));
  await app.push({ ...app.S.state, switching: { id: P(2), n: 1, steps: ['close', 'client', 'signin', 'play', 'launch'], step: 'play', detail: 'update' } });
  assert.match(app.$('#swSteps').textContent, /League is updating/);
  await app.push({ ...app.S.state, switching: null, login: { name: 'Player2', stage: 'failed', msgKey: 'af.lostfocus' } });
  assert.equal(app.$('#loginTitle').textContent, 'Login interrupted');
  assert.match(app.$('#loginText').textContent, /Please don't click anything/);
  assert.ok(app.visible('#loginRetry'));
  await app.click('#loginRetry');
  assert.equal(app.called('dismiss-login').length, 1);
  await app.click('#confirmYes');
  assert.equal(app.called('switch').length, 2);
}));

test('first start: asked once whether to start with Windows – "quietly in the tray" switches both on', () => {
  const st = sampleState();
  st.settings.askedStart = false;
  return withApp({ state: st }, async (app) => {
    await new Promise(r => app.w.setTimeout(r, 500));
    await app.settle();
    assert.ok(app.visible('#startBox'));
    await app.click('[data-first="tray"]');
    assert.ok(!app.visible('#startBox'));
    const set = app.called('set-setting').map(c => c.args);
    assert.deepEqual(set.slice(-3), [['autostart', true], ['startMinimized', true], ['askedStart', true]]);
  });
});

// ---------- overview page ----------
function dashReplies() {
  const now = Date.now(), D = 86400000;   // Player3 also plays Ranked 5v5 (see dashState)
  const r = (tier, division, lp) => ({ tier, division, lp });
  return {
    dashboard: [
      { puuid: P(1), history: [{ t: now - 40 * D, solo: r('GOLD', 'IV', 50) }, { t: now - 20 * D, solo: r('GOLD', 'III', 20) }, { t: now - 2 * D, solo: r('GOLD', 'II', 0) }],
        games: [{ id: 1, t: now - 3 * D, q: 'solo', win: true }, { id: 2, t: now - 2 * D, q: 'solo', win: true }, { id: 3, t: now - D, q: 'solo', win: false }] },
      { puuid: P(2), history: [{ t: now - 25 * D, solo: r('SILVER', 'I', 80) }], games: [{ id: 4, t: now - 5 * D, q: 'solo', win: true }] },
      { puuid: P(3), history: [], games: [] },
    ],
  };
}
function dashState() {
  const st = sampleState();
  st.accounts[2].r5 = { tier: 'SILVER', division: 'II', lp: 40, wins: 3, losses: 2, wl: true };
  return st;
}
test('overview: every account in one LP chart, the period in numbers, a goal per account', () => withApp({ state: dashState(), replies: dashReplies() }, async (app) => {
  await app.click('#navDash');
  await app.click('[data-dt="lp"]');
  assert.ok(!app.$('#viewDash').hidden);
  assert.equal(app.$$('.dash-chip').length, 3);
  assert.equal(app.$$('.dash-chart path.acc').length, 3);
  assert.equal(app.$$('.dash-table tbody tr').length, 3);
  // 30 days: Player1 3 games 2–1, from Gold IV 50 (the last record before the period) to Gold II 10 = +160
  const row = app.$(`tr[data-dacc="${P(1)}"]`);
  assert.match(row.textContent, /2–1/);
  assert.match(row.textContent, /67 %/);
  assert.match(row.textContent, /\+160/);
  assert.match(row.textContent, /Gold IV → Gold II/);
  assert.match(app.$('.dash-stats').textContent, /4/);   // 4 ranked games together
  // like the match history's chips: from "all" a click shows just that account, clicking it again
  // (none left) brings all of them back
  await app.click(`[data-dchip="${P(2)}"]`);
  assert.equal(app.$$('.dash-chart path.acc').length, 1);
  await app.click(`[data-dchip="${P(2)}"]`);
  assert.equal(app.$$('.dash-chart path.acc').length, 3);
  // goal: saved and shown with the LP left
  await app.type(`select[data-goal="${P(1)}"]`, 'PLATINUM:IV');
  assert.deepEqual(app.called('goal').pop().args, [P(1), { tier: 'PLATINUM', division: 'IV' }, 'solo']);
  assert.match(app.$(`tr[data-dacc="${P(1)}"]`).textContent, /190 LP to go/);
  // 7 days: only the last games count
  await app.click('[data-dd="7"]');
  assert.match(app.$(`tr[data-dacc="${P(2)}"]`).textContent, /1–0/);
  // queues freely combined: Solo/Duo + Ranked 5v5 (Player3 has one) – a line per account and queue
  await app.click('[data-dd="30"]');
  await app.click('[data-dq="r5"]');
  assert.ok(app.$('[data-dq="solo"]').classList.contains('on') && app.$('[data-dq="r5"]').classList.contains('on'));
  assert.equal(app.$$('.dash-table tbody tr').length, 4);
  assert.match(app.$('.dash-table').textContent, /Ranked 5v5/);
  assert.ok(app.$('.dash-chart path[stroke-dasharray="2 4"]'), 'Ranked 5v5 drawn dotted');
  // its own goal per queue
  await app.type(`select[data-goal="${P(3)}"][data-gq="r5"]`, 'GOLD:I');
  assert.deepEqual(app.called('goal').pop().args, [P(3), { tier: 'GOLD', division: 'I' }, 'r5']);
  // Solo/Duo off: only Ranked 5v5 left; the last queue can't be switched off
  await app.click('[data-dq="solo"]');
  assert.equal(app.$$('.dash-table tbody tr').length, 1);
  await app.click('[data-dq="r5"]');
  assert.ok(app.$('[data-dq="r5"]').classList.contains('on'));
  // Flex alone: nobody has a Flex rank
  await app.click('[data-dq="flex"]');
  await app.click('[data-dq="r5"]');
  assert.match(app.$('#dashBody').textContent, /No ranked data yet/);
  // a row: only this account
  await app.click('[data-dq="solo"]');
  await app.click('[data-dq="flex"]');
  await app.click(app.$(`tr[data-dacc="${P(1)}"] td`));
  assert.deepEqual(app.w.eval('ovChosen().map(a => a.puuid)'), [P(1)]);
}));

// ---------- everything clickable ----------
test('every button of every page can be clicked without a script error', () => withApp({ replies: mhReplies([game(1)]) }, async (app) => {
  const skip = '#close, #toTray, #min, #updBtn, #supportBtn, #navCoffee, #exportBtn, #importBtn';
  for (const nav of ['#navAccounts', '#navDash', '#navLive', '#navTools', '#navSettings']) {
    await app.click(nav);
    for (const b of app.$$('button:not([hidden])').filter((b) => !b.matches(skip) && !b.closest('[hidden]'))) {
      await app.click(b);
      // close whatever opened
      for (const o of app.$$('.overlay:not([hidden])')) o.hidden = true;
    }
  }
}));

test('match notification: a note when Windows notifications are off (nothing would show)', async () => {
  const st = sampleState();
  st.settings.matchNotify = true;
  await withApp({ state: st, replies: { 'toasts-enabled': false } }, async (app) => {
    await app.click('#navSettings');
    // its page: "Logging in"
    await app.click(`[data-setjump="${app.$('#notifyOff').closest('.set-sec').id.slice(6)}"]`);
    await app.settle();
    assert.ok(app.visible('#notifyOff'));
    assert.match(app.$('#notifyOff').textContent, /Windows notifications are turned off/);
  });
  await withApp({ state: st, replies: { 'toasts-enabled': true } }, async (app) => {
    await app.click('#navSettings');
    await app.click(`[data-setjump="${app.$('#notifyOff').closest('.set-sec').id.slice(6)}"]`);
    await app.settle();
    assert.ok(!app.$('#notifyBox').closest('[hidden]') && !app.visible('#notifyOff'));
  });
});

test('tiles: a red "!" only when something in the loot runs out soon – what and when in its hover text', async () => {
  const now = Date.now(), DAY = 86400000;
  const st = sampleState();
  st.accounts[0].profile = { ...(st.accounts[0].profile || {}), loot: { chests: 2, keys: 0, frags: 1, exp: [['Event tokens', now + 3.5 * DAY, 340], ['Far away', now + 60 * DAY, 1]] } };
  st.accounts[1].profile = { ...(st.accounts[1].profile || {}), loot: { chests: 4, keys: 1, frags: 0, exp: [['Next season', now + 40 * DAY, 1]] } };
  st.accounts[2].profile = { ...(st.accounts[2].profile || {}), loot: { chests: 0, keys: 0, frags: 0, exp: [['Gone', now - DAY, 5]] } };
  const app = await boot({ state: st });
  try {
    const tile = i => app.$(`.tile[data-id="${st.accounts[i].puuid}"]`);
    const w = tile(0).querySelector('.marks .loot-warn');
    assert.ok(w, 'runs out in 3 days');
    assert.match(w.title, /Event tokens ×340 – in 3 days/);
    assert.doesNotMatch(w.title, /Far away/);
    assert.match(w.title, /Also waiting: 2 chests · 1 key fragment$/);
    assert.ok(!tile(1).querySelector('.loot-warn'), 'nothing soon: no mark, though chests wait');
    assert.ok(!tile(2).querySelector('.loot-warn'), 'already over');
    // the option on the tiles
    await app.push({ ...st, settings: { ...st.settings, tile: { loot: false } } });
    assert.ok(!app.$('.loot-warn'));
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});

test('tiles: the Quick-Switch mark says ready, old or not ready – next to the auto-login mark', async () => {
  const now = Date.now();
  const st = sampleState();
  st.accounts[0].quick = 'ready'; st.accounts[0].quickAt = now - 2 * 86400000;
  st.accounts[1].quick = 'ready'; st.accounts[1].quickAt = now - 45 * 86400000;
  st.accounts[2].quick = 'none'; st.accounts[2].hasCred = false;
  const app = await boot({ state: st });
  try {
    const tile = i => app.$(`.tile[data-id="${st.accounts[i].puuid}"]`);
    assert.ok(tile(0).querySelector('.marks .quick.ready + .lock.ready'), 'bolt before the lock');
    assert.match(tile(1).querySelector('.quick').className, /old/);
    assert.match(tile(1).querySelector('.quick').title, /45/);
    const off = tile(2).querySelector('.quick.off');
    assert.ok(off && !tile(2).querySelector('.lock'));
    assert.doesNotMatch(off.title, /saved password is used/, 'no password saved: nothing is used');
    assert.match(tile(3).querySelector('.quick.off').title, /saved password is used/, 'placeholder with a password');
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});

test('match history: the replay in a column of its own – download, then watch and cut a clip; older games leave it empty', () => {
  const states = { 1: { state: 'download' }, 2: { state: 'watch' }, 400: { state: 'incompatible' } };
  const games = [game(1), game(2), game(400)];
  return withApp({ replies: { ...mhReplies(games), replay: (id, act) => (act === 'download' ? { state: 'downloading', progress: 10 } : states[id] || { state: 'incompatible' }), clip: { ok: true } } }, async (app) => {
    await app.openMatches();
    await new Promise((r) => setTimeout(r, 50));
    await app.settle();
    const col = (id) => app.$(`.mh-row[data-gid="${id}"] .mh-rp`);
    assert.equal(app.$$('.mh-row .mh-rp').length, 3, 'every row has the column');
    assert.ok(col(1).querySelector('[data-rpact="download"]'));
    assert.ok(col(2).querySelector('[data-rpact="watch"]') && col(2).querySelector('[data-hlclip="2"]'));
    assert.equal(col(400).innerHTML, '', 'a game of 400 hours ago is not even asked');
    assert.ok(!app.called('replay').some((c) => c.args[0] === '400'));
    // downloading: no row opens, the progress shows
    await app.click(col(1).querySelector('[data-rpact="download"]'));
    assert.ok(!app.$('.mh-row[data-gid="1"]').classList.contains('open'));
    assert.ok(app.called('replay').some((c) => c.args[0] === '1' && c.args[1] === 'download'));
    assert.ok(col(1).querySelector('.mh-rpb.prog'));
  });
});

test("match history: more about when you play, and the account's records – a click pins their games", () => {
  // three wins, then two losses (ids 5, 4 are the oldest)
  const games = [1, 2, 3, 4, 5].map((id) => game(id, id >= 4 ? { players: game(id).players.map((p, i) => ({ ...p, win: i >= 5 })) } : {}));
  return withApp({ replies: mhReplies(games) }, async (app) => {
    await app.openMatches();
    const act = app.$('.mh-act').textContent;
    assert.match(act, /Busiest day/);
    assert.match(act, /Busiest hour \d\d:00–\d\d:00/);
    const chip = (k) => app.$(`[data-mhar="${k}"]`);
    assert.match(chip('winStreak').textContent, /Longest win streak\s*3 wins/);
    assert.match(chip('lossStreak').textContent, /Longest losing streak\s*2 losses/);
    assert.match(chip('session').textContent, /5 games/);
    await app.click(chip('lossStreak'));
    assert.match(app.$('.mh-sec.pin').textContent, /Longest losing streak · 2/);
    assert.ok(chip('lossStreak').classList.contains('on'));
    await app.click(chip('lossStreak'));
    assert.equal(app.$('.mh-sec.pin'), null, 'again: unpinned');
    assert.deepEqual(app.errors.map(String), []);
  });
});

test('champ select: the builds of the own champion in the right column – three rune pages in an editor, the import, boots and items, the item set', () => {
  const champs = [{ id: 1, name: 'Garen' }, { id: 2, name: 'Darius' }];
  const st = sampleState();
  st.settings.lane = 'top';
  const live = { clientUp: true, phase: 'ChampSelect', region: 'EUW', me: 'x',
    champSelect: { myPosition: 'top', myChampion: 1, hiddenNames: true, allies: [], team: [{ championId: 1, position: 'top', me: true }], enemies: [{ championId: 2, position: '' }] } };
  const page = (k, n, w) => [8000, [k, 9111, 9104, 8299, 8444, 8451], 8400, n, w];
  const builds = { n: 40, w: 22, patches: { '16.22': 10, '16.23': 30 }, at: Date.now(), days: 90, hasItems: true, min: 5, statsAuto: false,
    // two Conqueror pages and one Grasp page: the second offered is Grasp
    pages: [page(8010, 20, 12), page(8010, 8, 3), [8400, [8437, 8446, 8429, 8451, 9111, 9104], 8000, 6, 4]],
    // a third keystone only from older games (no whole page)
    ks: [[8010, 8400, 28, 15], [8437, 8000, 12, 7], [8008, 8400, 5, 3]],
    boots: [[3047, 20, 10], [3111, 3, 3]], items: [[3078, 25, 15], [6333, 2, 0]] };
  const ic = (id) => [`https://x/${id}.png`, `N${id}`];
  const perks = {};
  for (const id of [8010, 8008, 9111, 9104, 8299, 8444, 8451, 8437, 8446, 8429, 8473, 8242, 8009, 9101, 8014, 9105, 8017, 8401, 8463, 8453, 5008, 5005, 5007, 5010, 5001, 5011, 5013]) perks[id] = ic(id);
  const shards = [[5008, 5005, 5007], [5008, 5010, 5001], [5011, 5013, 5001]];
  const styles = { 8000: [...ic(8000), [[8008, 8010], [9101, 9111, 8009], [9104, 9105], [8014, 8017, 8299]], shards],
    8400: [...ic(8400), [[8437], [8446, 8463, 8401], [8429, 8444, 8473], [8451, 8453, 8242]], shards] };
  const as = { items: { 3047: ic(3047), 3111: ic(3111), 3078: ic(3078), 6333: ic(6333) }, perks, styles, spells: {}, augments: {} };
  return withApp({ state: st, replies: { champions: champs, live, builds, 'mh-assets': as, 'runes-import': { ok: true, replaced: 'Old page' }, is: { ok: true } } }, async (app) => {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 150));
    await app.settle();
    app.w.eval('renderLive(true)');
    await app.settle();
    assert.ok(app.$('.cs-split .cs-left .live-card'), 'the players on the left');
    assert.ok(app.$('.cs-split .cs-left .helper') && app.$('.cs-split .cs-right .builds'), 'helper under the players, builds on the right');
    assert.deepEqual(app.called('builds')[0].args, [1, 'top']);
    assert.match(app.$('.builds').textContent, /40 stored games on Top, patch 16\.22–16\.23/);
    const opts = app.$$('.bd-opt:not(.add)');
    // the keystone without a whole page (older games, 8008) is left out: its editor would be empty
    assert.equal(opts.length, 2, 'two pages with different keystones');
    assert.deepEqual(opts.map(o => o.querySelector('.bd-key').title), ['N8010', 'N8437']);
    // the first page in the editor: its runes picked, the others grey
    assert.deepEqual(app.$$('.bd-r.on').map(b => +b.dataset.bdr.split('|')[2]).slice(0, 4), [8010, 9111, 9104, 8299]);
    // the Grasp page, one rune of the second tree and one shard changed
    await app.click('[data-bdr="opt|1"]');
    await app.click('[data-bdr="s|3|8299"]');
    await app.click('[data-bdr="h|0|5007"]');
    assert.ok(app.$('[data-bdr="s|3|8299"]').classList.contains('on'));
    assert.ok(!app.$('[data-bdr="s|1|9111"]').classList.contains('on'), 'the older rune of the second tree goes');
    await app.click('[data-bdimport]');
    await app.settle();
    const imp = lastCall(app, 'runes-import').args;
    assert.equal(imp[0], 'Garen Top');
    assert.deepEqual(imp.slice(1), [8400, [8437, 8446, 8429, 8451, 9104, 8299, 5007, 5008, 5011], 8000]);
    assert.match(app.$('#toast').textContent, /in place of "Old page"/);
    // items best win rate first, small samples faded
    const items = app.$$('.bd-items')[1].querySelectorAll('.bd-item');
    assert.match(items[0].title, /^N3078 – /);
    assert.ok(items[1].classList.contains('small'));
    await app.click('[data-bdset]');
    await app.settle();
    // (the enemy on the own lane last: 0 when none is known – only the champion's set)
    assert.deepEqual(lastCall(app, 'is').args, ['statsSet', 1, 'top', 0]);
    const box = app.$('[data-bdauto]');
    box.checked = true;
    box.dispatchEvent(new app.w.Event('change', { bubbles: true }));
    await app.settle();
    assert.deepEqual(lastCall(app, 'is').args, ['statsAuto', true]);
    // the Practice Tool is on Summoner's Rift: builds by the lane; Arena: none
    live.champSelect.mode = 'sr';
    app.w.eval('liveData.champSelect.mode = "sr"; renderLive(true)');
    assert.ok(app.$('.builds'));
    app.w.eval('liveData.champSelect.mode = "other"; renderLive(true)');
    assert.ok(!app.$('.builds'));
    app.w.eval('liveData.champSelect.mode = "aram"; renderLive(true)');
    await app.settle();
    assert.equal(app.called('builds').slice(-1)[0].args[1], 'aram');
    // Riot's official counts: start, item order, skill order; the page's own shards in the editor
    app.w.eval(`liveData.champSelect.mode = "sr"; bld.key = "1|top|" + (helper.enemy || 0); bld.asked = Date.now(); bld.edKey = "";
      bld.data = { source: 'riot', n: 900, w: 470, patches: { '16.23': 900 }, hasItems: true, min: 5,
        pages: [[8000, [8010, 9111, 9104, 8299, 8473, 8242, 5007, 5010, 5013], 8400, 500, 260]], ks: [[8010, 8400, 600, 310]],
        start: [[[1055, 2003], 400, 210], [[1054, 2003], 100, 40]], order: [[[3078, 300, 160], [6333, 100, 50]], [[3053, 200, 100]], [[3071, 90, 50]]],
        skills: [['QEW', 700, 365]], seq: 'QEWQQRQ', boots: [[3047, 300, 150]], items: [[3078, 500, 260]],
        spells: [[[4, 12], 500, 250], [[4, 14], 300, 165], [[4, 6], 60, 33], [[4, 21], 20, 19], [[3, 4], 50, 20], [[4, 7], 46, 22]] }; renderLive(true)`);
    // spells: at most four, the best win rates first among pairs in at least 5 % of the games (20 of 900 is too few)
    assert.deepEqual(app.$$('.bd-spells .bd-start .bd-wr').map(x => x.textContent.match(/\d+/)[0]), ['55', '55', '50', '48']);
    assert.equal(app.$$('.bd-spells .bd-start').length, 4);
    assert.match(app.$('.builds').textContent, /900 ranked games from Riot's servers/);
    // item 1, boots, item 2, item 3 – the end-of-game lists are left out then
    assert.deepEqual(app.$$('.bd-order .bd-step > b').map(b => b.textContent), ['1.', 'Boots', '2.', '3.']);
    assert.equal(app.$$('.bd-order .bd-step')[0].querySelectorAll('.bd-item').length, 2);
    assert.equal(app.$$('.bd-starts:not(.bd-spells) .bd-start').length, 2);
    assert.equal(app.$$('.builds > .bd-items').length, 0);
    // the max order, and apart from it the level 1 point (from the order 1-18)
    assert.deepEqual(app.$$('.bd-skills > kbd').map(k => k.textContent), ['Q', 'E', 'W']);
    assert.equal(app.$('.bd-skills .bd-first kbd').textContent, 'Q');
    assert.match(app.$('.bd-skills').textContent, /Lv 1/);
    // the order 1-18: Q at levels 1, 4, 5 and 7, R at 6
    assert.equal(app.$$('.bd-seq-row')[0].querySelectorAll('i.on').length, 4);
    assert.equal(app.$$('.bd-seq-row')[3].querySelector('i.on').textContent, '6');
    assert.ok(app.$('[data-bdr="h|0|5007"]').classList.contains('on'), 'the shards of the page');
    // ARAM: Mayhem: no rune pages there
    app.w.eval('liveData.champSelect.noRunes = true; renderLive(true)');
    assert.ok(!app.$('.bd-runes') && app.$('.bd-order'), 'items yes, runes no');
    // ...the augment tiers instead (how well each does – letters only): S and A, the rest behind a button
    await app.settle();
    assert.ok(app.called('aug-tiers').length, 'asked for the tiers');
    app.w.eval(`bld.assets = Object.assign({}, bld.assets, { augments: { 7: ['a.png', 'Seven', 'prismatic'],
        8: ['b.png', 'Eight', 'prismatic'], 9: ['c.png', 'Nine', 'gold'], 10: ['d.png', 'Ten', 'gold'] } });
      bldAug.champ = csMine(); bldAug.asked = Date.now();
      bldAug.data = { games: 500, champGames: 40, days: 30, tiers: { prismatic: [[7, 'S'], [8, 'D']], gold: [[9, 'A'], [10, 'C']] } };
      renderLive(true)`);
    assert.deepEqual(app.$$('.bd-aug-r .aug-r').map(b => b.textContent), ['Prismatic', 'Gold']);
    assert.deepEqual(app.$$('.bd-augs img.aug').map(i => i.title), ['Seven – S', 'Nine – A']);
    assert.doesNotMatch(app.$('.bd-augs').textContent, /%/);
    await app.click('[data-bdaugall]');
    await app.settle();
    assert.deepEqual(app.$$('.bd-augs img.aug').map(i => i.title), ['Seven – S', 'Eight – D', 'Nine – A', 'Ten – C']);
    app.w.eval('liveData.champSelect.noRunes = false; renderLive(true)');
    assert.deepEqual(app.errors.map(String), []);
  });
});
