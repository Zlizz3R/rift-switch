// Tools → Game settings (gamecfg-view.js): one card – which settings (profiles and accounts, a bin
// for profiles), "Apply to <account>", the box "Apply at every sign-in" – and "More" with single
// accounts, profiles to edit, backups and restoring.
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
  // settings seen of Player1 and Player2 (Player3 never open in League)
  latest: { [P(1)]: 1700000600000, [P(2)]: 1700000100000 },
};
const ddBtn = (app) => app.$('#gsBox [data-gsddbtn="pick"]');
const ddText = (app) => ddBtn(app).textContent.trim().replace(/\s*▾$/, '');
const pick = async (app, id) => {
  await app.click(ddBtn(app));
  await app.click(app.$(`#gsBox [data-gsdd="pick"] [data-gspick="${id}"]`));
};
const always = (app) => app.$('#gsBox [data-gsalways]');
const wait = async (app) => { await new Promise(r => setTimeout(r, 60)); await app.settle(); };

test('game settings: one card – the settings, apply now, at every sign-in; the rest under More', () =>
  withApp({ replies: { gs: gsReply(DATA) } }, async (app) => {
    await app.click('#navTools');
    assert.ok(app.visible('#gsBox .gs-status.ok'), 'League open on an account');
    assert.equal(app.$$('#gsBox .gs-main').length, 1);
    // every account gets Main at sign-in: the card shows Main, the box is ticked
    assert.equal(ddText(app), 'Main');
    assert.ok(always(app).checked);
    assert.equal(app.$('#gsBox [data-gs="apply"]').textContent, 'Apply to Player1');
    assert.match(app.$('#gsBox [data-gs="save"]').textContent, /Save current/);
    assert.match(app.$('#gsBox .gs-safe').textContent, /backed up/);
    // More: shut at first, holds the profiles, single accounts and backups
    assert.ok(app.$('#gsBox details.gs-more') && !app.$('#gsBox details.gs-more[open]'));
    const cards = app.$$('#gsBox .gs-prof');
    assert.equal(cards.length, 2);
    assert.match(cards[0].textContent, /same as now/);
    assert.match(cards[1].textContent, /7 differences/);
    assert.deepEqual([...cards[1].querySelectorAll('.chip.on')].map(c => c.dataset.gspart), ['hotkeys']);
    assert.equal(app.$('#gsBox [data-gsid="p2"] [data-gs="update"]').textContent, "Override with Player1's settings");
    // single accounts: Player3 keeps its own, the others what every account gets
    assert.equal(app.$(`#gsBox select[data-gsauto="${P(3)}"]`).value, 'none');
    assert.equal(app.$(`#gsBox select[data-gsauto="${P(2)}"]`).value, 'p1', 'what every account gets');
    assert.ok(app.$(`#gsBox select[data-gsauto="${P(3)}"] option[value="acc:${P(2)}"]`));
    assert.ok(!app.$(`#gsBox select[data-gsauto="${P(2)}"] option[value="acc:${P(3)}"]`));
    // the signed-in account's backups: the original can't be thrown away
    const bks = app.$$('#gsBox .gs-bk');
    assert.equal(bks.length, 2);
    assert.match(bks[0].textContent, /Before “Keys only”/);
    assert.ok(bks[1].classList.contains('orig') && !bks[1].querySelector('[data-gs="drop"]'));
  }));

test('game settings: the list holds profiles (with a bin) and accounts (never deleted); one never seen can\'t be picked', () =>
  withApp({ replies: { gs: gsReply(DATA) } }, async (app) => {
    await app.click('#navTools');
    await app.click(ddBtn(app));
    const menu = app.$('#gsBox [data-gsdd="pick"] .gs-dd-menu');
    assert.ok(menu, 'open');
    assert.deepEqual([...menu.querySelectorAll('[data-gsbin]')].map(b => b.dataset.gsbin), ['p1', 'p2'], 'a bin for each profile');
    assert.ok(!menu.querySelector('[data-gspick=""]'), 'no "off" in the card – that is the box');
    const acc = id => menu.querySelector(`[data-gspick="acc:${id}"]`);
    assert.ok(acc(P(1)) && acc(P(2)) && acc(P(3)), 'every account');
    assert.ok(!acc(P(1)).querySelector('[data-gsbin]'), 'accounts have no bin');
    assert.ok(acc(P(3)).classList.contains('dis'));
    await app.click(acc(P(3)));
    assert.ok(!app.called('gs').some(c => c.args[0] === 'auto'));
    // outside: it closes
    await app.click('#gsBox .gs-head');
    assert.ok(!app.$('#gsBox .gs-dd-menu'));
    // while every account gets settings at sign-in, a new pick is what they get
    await pick(app, 'acc:' + P(2));
    await wait(app);
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', 'all', 'acc:' + P(2)]);
    // the bin asks first and deletes only the profile
    await app.click(ddBtn(app));
    await app.click('#gsBox [data-gsdd="pick"] [data-gsbin="p2"]');
    assert.ok(!app.$('#confirm').hidden);
    assert.match(app.$('#confirm').textContent, /Keys only/);
    await app.click('#confirmYes');
    assert.deepEqual(lastCall(app, 'gs').args, ['delete', 'p2']);
  }));

test('game settings: by hand without the box – pick and apply, a profile\'s parts, one account apart, restore a backup', () =>
  withApp({ replies: { gs: gsReply({ ...DATA, autoAll: null }) } }, async (app) => {
    await app.click('#navTools');
    assert.ok(!always(app).checked);
    // single accounts only count while the box is on
    assert.ok(app.$(`#gsBox select[data-gsauto="${P(2)}"]`).disabled);
    await pick(app, 'p2');
    assert.equal(ddText(app), 'Keys only');
    assert.ok(!app.called('gs').some(c => c.args[0] === 'auto'), 'a pick alone writes nothing');
    await app.click('#gsBox [data-gs="apply"]');
    assert.deepEqual(lastCall(app, 'gs').args, ['apply', 'p2']);
    await pick(app, 'acc:' + P(2));
    assert.match(ddText(app), /Settings of Player2/);
    await app.click('#gsBox [data-gs="apply"]');
    assert.deepEqual(lastCall(app, 'gs').args, ['apply', 'acc:' + P(2)]);
    // its own settings onto itself make no sense
    await pick(app, 'acc:' + P(1));
    assert.ok(app.$('#gsBox [data-gs="apply"]').disabled);
    await app.click('#gsBox [data-gsid="p2"] [data-gspart="sound"]');
    assert.deepEqual(lastCall(app, 'gs').args, ['parts', 'p2', ['hotkeys', 'sound']]);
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
    assert.ok(app.$('#gsBox [data-gs="apply"]').disabled);
    assert.ok(!app.$('#gsBox .gs-bk'), 'backups only for the signed-in account');
    assert.ok(!app.$('#gsBox .gs-diff'));
  }));

test('game settings: the box turns every sign-in on and off; single accounts keep their own; a list in use isn\'t swapped', async () => {
  const st = { me: P(1), why: null, profiles: [{ id: 'p1', name: 'Main', at: 1, from: P(1), parts: ['interface'], diff: 0 },
    { id: 'p2', name: 'ARAM', at: 1, from: P(1), parts: ['hotkeys'], diff: 0 }], autoAll: 'p1', auto: { [P(3)]: 'none' }, backups: {}, latest: {} };
  let slow = null;
  const reply = (a, who, v) => {
    if (a === 'get') {
      const copy = JSON.parse(JSON.stringify(st));
      if (slow) { const s = slow; slow = null; return new Promise(r => setTimeout(() => r(copy), s)); }
      return copy;
    }
    if (a === 'auto' && who === 'all') { st.autoAll = st.profiles.some(p => p.id === v) ? v : null; for (const k of Object.keys(st.auto)) if (st.auto[k] === v) delete st.auto[k]; }
    else if (a === 'auto') { if (v === (st.autoAll || 'none')) delete st.auto[who]; else st.auto[who] = v; }
    return { ok: true };
  };
  await withApp({ replies: { gs: reply } }, async (app) => {
    await app.click('#navTools');
    const acc = id => app.$(`#gsBox select[data-gsauto="${id}"]`).value;
    // another pick for all: Player3 keeps "off"
    await pick(app, 'p2');
    assert.deepEqual([P(1), P(2), P(3)].map(acc), ['p2', 'p2', 'none'], 'at once, before any answer');
    await wait(app);
    assert.deepEqual([P(1), P(2), P(3)].map(acc), ['p2', 'p2', 'none']);
    // a single account's list in use is not swapped by a late answer
    const sel = () => app.$(`#gsBox select[data-gsauto="${P(2)}"]`);
    const open = sel();
    open.focus();
    slow = 80;
    const late = app.w.loadGs();
    app.w.renderGs();
    assert.equal(sel(), open, 'not swapped while in use');
    await app.type(open, 'p1');
    await late;
    await new Promise(r => setTimeout(r, 150));
    await app.settle();
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', P(2), 'p1']);
    // the box off: nothing at sign-in, the single accounts wait
    await app.click(always(app));
    await wait(app);
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', 'all', '']);
    assert.equal(st.autoAll, null);
    assert.ok(!always(app).checked);
    assert.ok(app.$(`#gsBox select[data-gsauto="${P(2)}"]`).disabled);
    // on again: the settings picked in the card
    await app.click(always(app));
    await wait(app);
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', 'all', 'p2']);
    assert.ok(always(app).checked);
  });
});
