// Tools → Game settings (gamecfg-view.js): the three lines (always by itself, by hand, save as a
// profile), the lists of profiles and accounts with a bin for profiles, single accounts, profiles to
// edit, backups and restoring.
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
const ddBtn = (app, kind) => app.$(`#gsBox [data-gsddbtn="${kind}"]`);
const pick = async (app, kind, id) => {
  await app.click(ddBtn(app, kind));
  await app.click(app.$(`#gsBox [data-gsdd="${kind}"] [data-gspick="${id}"]`));
};

test('game settings: the three lines, profiles with their parts and differences, single accounts, backups', () =>
  withApp({ replies: { gs: gsReply(DATA) } }, async (app) => {
    await app.click('#navTools');
    assert.ok(app.visible('#gsBox .gs-status.ok'), 'League open on an account');
    assert.equal(app.$$('#gsBox .gs-line').length, 3);
    // line 1: every account gets Main; line 2: the first profile to put on by hand
    assert.equal(ddBtn(app, 'auto').textContent.trim().replace(/\s*▾$/, ''), 'Main');
    assert.equal(ddBtn(app, 'manual').textContent.trim().replace(/\s*▾$/, ''), 'Main');
    assert.equal(app.$('#gsBox [data-gs="apply"]').textContent, 'Apply to Player1');
    assert.equal(app.$('#gsBox [data-gs="save"]').textContent, "Save Player1's settings");
    const cards = app.$$('#gsBox .gs-prof');
    assert.equal(cards.length, 2);
    assert.match(cards[0].textContent, /same as now/);
    assert.match(cards[1].textContent, /7 differences/);
    assert.deepEqual([...cards[1].querySelectorAll('.chip.on')].map(c => c.dataset.gspart), ['hotkeys']);
    assert.equal(app.$('#gsBox [data-gsid="p2"] [data-gs="update"]').textContent, "Override with Player1's settings");
    // single accounts: Player3 keeps its own, the others what every account gets
    assert.equal(app.$(`#gsBox select[data-gsauto="${P(3)}"]`).value, 'none');
    assert.equal(app.$(`#gsBox select[data-gsauto="${P(2)}"]`).value, 'p1', 'what every account gets');
    assert.ok(!app.$(`#gsBox select[data-gsauto="${P(2)}"] option[value=""]`), 'no "like all"');
    // an account whose settings were seen is a source there too; one never seen isn't
    assert.ok(app.$(`#gsBox select[data-gsauto="${P(3)}"] option[value="acc:${P(2)}"]`));
    assert.ok(!app.$(`#gsBox select[data-gsauto="${P(2)}"] option[value="acc:${P(3)}"]`));
    assert.ok(app.$('#gsBox details.gs-more[open]'), 'opened: one account is set apart');
    // the signed-in account's backups: the original can't be thrown away
    const bks = app.$$('#gsBox .gs-bk');
    assert.equal(bks.length, 2);
    assert.match(bks[0].textContent, /Before “Keys only”/);
    assert.ok(bks[1].classList.contains('orig') && !bks[1].querySelector('[data-gs="drop"]'));
  }));

test('game settings: the list holds profiles (with a bin) and accounts (never deleted); one never seen can\'t be picked', () =>
  withApp({ replies: { gs: gsReply(DATA) } }, async (app) => {
    await app.click('#navTools');
    await app.click(ddBtn(app, 'auto'));
    const menu = app.$('#gsBox [data-gsdd="auto"] .gs-dd-menu');
    assert.ok(menu, 'open');
    assert.deepEqual([...menu.querySelectorAll('[data-gsbin]')].map(b => b.dataset.gsbin), ['p1', 'p2'], 'a bin for each profile');
    const acc = id => menu.querySelector(`[data-gspick="acc:${id}"]`);
    assert.ok(acc(P(1)) && acc(P(2)) && acc(P(3)), 'every account');
    assert.ok(!acc(P(1)).querySelector('[data-gsbin]'), 'accounts have no bin');
    assert.ok(acc(P(3)).classList.contains('dis'));
    assert.match(acc(P(3)).textContent, /not seen yet/);
    // the one never seen: nothing happens
    await app.click(acc(P(3)));
    assert.ok(!app.called('gs').some(c => c.args[0] === 'auto'));
    // outside: it closes
    await app.click('#gsBox .gs-head');
    assert.ok(!app.$('#gsBox .gs-dd-menu'));
    // an account as the source for every account
    await pick(app, 'auto', 'acc:' + P(2));
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', 'all', 'acc:' + P(2)]);
    // the bin asks first and deletes only the profile
    await app.click(ddBtn(app, 'manual'));
    await app.click('#gsBox [data-gsdd="manual"] [data-gsbin="p2"]');
    assert.ok(!app.$('#confirm').hidden);
    assert.match(app.$('#confirm').textContent, /Keys only/);
    await app.click('#confirmYes');
    assert.deepEqual(lastCall(app, 'gs').args, ['delete', 'p2']);
  }));

test('game settings: put a source on by hand, change a profile\'s parts, one account apart, restore a backup', () =>
  withApp({ replies: { gs: gsReply(DATA) } }, async (app) => {
    await app.click('#navTools');
    await pick(app, 'manual', 'p2');
    assert.equal(ddBtn(app, 'manual').textContent.trim().replace(/\s*▾$/, ''), 'Keys only');
    await app.click('#gsBox [data-gs="apply"]');
    assert.deepEqual(lastCall(app, 'gs').args, ['apply', 'p2']);
    // another account's settings by hand
    await pick(app, 'manual', 'acc:' + P(2));
    assert.match(ddBtn(app, 'manual').textContent, /Settings of Player2/);
    await app.click('#gsBox [data-gs="apply"]');
    assert.deepEqual(lastCall(app, 'gs').args, ['apply', 'acc:' + P(2)]);
    // its own settings onto itself make no sense
    await pick(app, 'manual', 'acc:' + P(1));
    assert.ok(app.$('#gsBox [data-gs="apply"]').disabled);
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
    assert.ok(app.$('#gsBox [data-gs="apply"]').disabled);
    assert.ok(!app.$('#gsBox .gs-bk'), 'backups only for the signed-in account');
    assert.ok(!app.$('#gsBox .gs-diff'));
  }));

test('game settings: "Nothing (off)" for every account sticks; a single account\'s list isn\'t swapped while open, also when a slow answer comes late', async () => {
  const st = { me: P(1), why: null, profiles: [{ id: 'p1', name: 'Main', at: 1, from: P(1), parts: ['interface'], diff: 0 }], autoAll: 'p1', auto: {}, backups: {}, latest: {} };
  let slow = null;
  const reply = (a, who, v) => {
    if (a === 'get') {
      const copy = JSON.parse(JSON.stringify(st));
      if (slow) { const s = slow; slow = null; return new Promise(r => setTimeout(() => r(copy), s)); }
      return copy;
    }
    if (a === 'auto' && who === 'all') { st.autoAll = st.profiles.some(p => p.id === v) ? v : null; st.auto = {}; }
    else if (a === 'auto') { if (v === (st.autoAll || 'none')) delete st.auto[who]; else st.auto[who] = v; }
    return { ok: true };
  };
  await withApp({ replies: { gs: reply } }, async (app) => {
    await app.click('#navTools');
    const sel = () => app.$(`#gsBox select[data-gsauto="${P(2)}"]`);
    assert.equal(sel().value, 'p1');
    // the list is open (focused) when the page is drawn again: it stays the same element
    const open = sel();
    open.focus();
    slow = 80;
    const late = app.w.loadGs();     // an answer that comes late, with Main still in it
    app.w.renderGs();
    assert.equal(sel(), open, 'not swapped while in use');
    await app.type(open, 'none');
    await late;
    await new Promise(r => setTimeout(r, 150));
    await app.settle();
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', P(2), 'none']);
    assert.equal(sel().value, 'none');
    // "Nothing (off)" for every account
    await pick(app, 'auto', '');
    await new Promise(r => setTimeout(r, 60));
    await app.settle();
    assert.deepEqual(lastCall(app, 'gs').args, ['auto', 'all', '']);
    assert.equal(st.autoAll, null);
    assert.equal(ddBtn(app, 'auto').textContent.trim().replace(/\s*▾$/, ''), 'Nothing (off)');
  });
});

test('game settings: the choice for every account goes onto every account – also those set on their own', async () => {
  const st = { me: P(1), why: null, profiles: [{ id: 'p1', name: 'Main', at: 1, from: P(1), parts: ['interface'], diff: 0 },
    { id: 'p2', name: 'ARAM', at: 1, from: P(1), parts: ['hotkeys'], diff: 0 }], autoAll: 'p1', auto: { [P(3)]: 'none' }, backups: {}, latest: {} };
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
    await pick(app, 'auto', 'p2');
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
    await pick(app, 'auto', '');
    await new Promise(r => setTimeout(r, 60));
    await app.settle();
    assert.deepEqual([P(1), P(2), P(3)].map(acc), ['none', 'none', 'none']);
    assert.equal(st.autoAll, null);
  });
});
