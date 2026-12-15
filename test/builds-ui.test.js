// Live › Builds, Features 1 and 2 of the handover (2026-12-10): rune pages by keystone with every
// slot's choices ("or", rare ones behind a button, "composed"), the import of a clicked choice, and the
// Overall | Matchup tabs with their games, the red mark below 100 and the note without matchup games.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, sampleState } = require('./harness');

const lastCall = (app, ch) => app.called(ch).slice(-1)[0];

test('champ select builds: one entry per keystone, the choices of each slot, Overall | Matchup', async () => {
  const champs = [{ id: 83, name: 'Yorick' }, { id: 122, name: 'Darius' }];
  const st = sampleState();
  st.settings.lane = 'top';
  const live = { clientUp: true, phase: 'ChampSelect', region: 'EUW', me: 'x',
    champSelect: { myPosition: 'top', myChampion: 83, hiddenNames: true, allies: [], team: [{ championId: 83, position: 'top', me: true }], enemies: [{ championId: 122, position: '' }] } };
  const ic = (id) => [`https://x/${id}.png`, `N${id}`];
  const perks = {};
  for (const id of [8437, 8439, 8465, 8446, 8463, 8401, 8429, 8444, 8473, 8451, 8453, 8242, 8234, 8237, 8232, 8236, 8226, 8210, 8275, 8224, 8233, 8214,
    5008, 5005, 5007, 5010, 5001, 5011, 5013]) perks[id] = ic(id);
  const shards = [[5008, 5005, 5007], [5008, 5010, 5001], [5011, 5013, 5001]];
  const styles = { 8400: [...ic(8400), [[8437, 8439, 8465], [8446, 8463, 8401], [8429, 8444, 8473], [8451, 8453, 8242]], shards],
    8200: [...ic(8200), [[8214], [8224, 8226, 8275], [8210, 8234, 8233], [8237, 8232, 8236]], shards] };
  const as = { items: {}, perks, styles, spells: {}, augments: {} };
  // Grasp in 240 games: row 3 Second Wind 140 / Bone Plating 95 / Conditioning 5 (rare); Aftershock in 60
  const grasp = [8437, 8400, 240, 120, { p: [[[8446, 230, 115], [8463, 10, 5]], [[8444, 140, 74], [8473, 95, 46], [8429, 5, 1]], [[8451, 240, 120]]],
    sub: [[8200, 240, 120]], sec: { 8200: [[8234, 200, 100], [8224, 150, 80], [8237, 90, 40]] }, sh: [[[5005, 240, 120]], [[5008, 240, 120]], [[5011, 240, 120]]] }];
  const after = [8439, 8400, 60, 33, { p: [[[8446, 60, 33]], [[8429, 60, 33]], [[8451, 60, 33]]], sub: [[8200, 60, 33]],
    sec: { 8200: [[8234, 60, 33], [8237, 60, 33]] }, sh: [[[5008, 60, 33]], [[5008, 60, 33]], [[5011, 60, 33]]] }];
  const builds = { source: 'riot', n: 300, w: 153, patches: { '16.24': 300 }, hasItems: true, min: 5, statsAuto: false, rk: [grasp, after],
    pages: [[8400, [8437, 8446, 8444, 8451, 8224, 8234, 5005, 5008, 5011], 8200, 50, 26]], ks: [], items: [], boots: [], spells: [[[4, 12], 300, 153]],
    styles: [['tank', 120, 60], ['ad', 90, 45]], all: [300, 153], vs: 122, overall: [300, 153], muN: 64, muW: 30, muStyles: { '': 64, tank: 64, ad: 0 },
    matchup: { rk: [after], spells: [[[4, 14], 64, 30]], items: [], boots: [], start: [], order: [] } };
  const app = await boot({ state: st, replies: { champions: champs, live, builds, 'mh-assets': as, 'runes-import': { ok: true }, is: { ok: true } } });
  try {
    await app.click('#navLive');
    await new Promise((r) => setTimeout(r, 150));
    await app.settle();
    app.w.eval('helper.enemy = 122; helper.autoEnemy = false; renderLive(true)');
    await new Promise((r) => setTimeout(r, 50));
    await app.settle();
    // the enemy goes to the background with the request
    assert.deepEqual(app.called('builds').slice(-1)[0].args, [83, 'top', 122]);
    app.w.eval('renderLive(true)');
    // Overall first, both tabs with their games; the matchup has fewer than 100: a red mark
    const tabs = app.$$('.bd-mode-t');
    assert.deepEqual(tabs.map(b => b.textContent.replace(/\s+/g, ' ').trim()), ['Overall300 Games', 'Matchup vs. Darius64 Games!']);
    assert.ok(tabs[0].classList.contains('on'));
    // the span of the official counts: the newest patch by its number, 30 or 90 days
    const sel = app.$('[data-bdspan]');
    assert.deepEqual([...sel.options].map(o => o.textContent), ['Patch 16.24', '30 days', '90 days']);
    assert.equal(sel.value, '90');
    const asked = app.called('builds').length;
    sel.value = 'patch';
    sel.dispatchEvent(new app.w.Event('change', { bubbles: true }));
    await new Promise((r) => setTimeout(r, 50));
    await app.settle();
    assert.deepEqual(lastCall(app, 'set-setting').args, ['buildsSpan', 'patch']);
    assert.ok(app.called('builds').length > asked, 'the builds asked again');
    // one entry per keystone, most played first, "X% WR y Games"
    assert.deepEqual(app.$$('.bd-opt .bd-key').map(i => i.title), ['N8437', 'N8439']);
    assert.match(app.$('.bd-opt').textContent, /50% WR 240 Games/);
    // the default page: the most played rune of every slot (played as a whole page here: not marked)
    assert.deepEqual(JSON.parse(JSON.stringify(app.w.eval('bld.ed'))),
      { ps: 8400, sub: 8200, prim: [8437, 8446, 8444, 8451], sec: [{ row: 1, id: 8224 }, { row: 2, id: 8234 }], shards: [5005, 5008, 5011] });
    assert.ok(!app.$('.bd-composed'), 'no "composed" mark any more');
    // row 3: Second Wind picked, Bone Plating a real choice (a ring), Conditioning rare (none);
    // the numbers only in the tooltip, no list under the box
    const alt = () => app.$$('.bd-ed .bd-r.alt').map(b => b.dataset.bdr);
    assert.ok(alt().includes('p|2|8473') && !alt().includes('p|2|8429'), alt().join());
    assert.match(app.$('[data-bdr="p|2|8473"]').title, /48% WR 95 Games/);
    // the icon has no tooltip of its own: it would hide the button's (with the numbers)
    assert.ok(!app.$('[data-bdr="p|2|8473"] img').hasAttribute('title'));
    assert.match(app.$('[data-bdr="p|0|8439"]').title, /^N8439 – 55% WR 60 Games$/);
    assert.ok(!app.$('.bd-alts') && !app.$('.bd-ed .bd-wr'));
    assert.ok(app.$('.bd-legend'));
    // the other keystone has a ring too; a click on it takes its entry
    assert.ok(app.$('[data-bdr="p|0|8439"]').classList.contains('alt'));
    await app.click('[data-bdr="p|0|8439"]');
    assert.equal(app.w.eval('bld.opt'), 1);
    await app.click('[data-bdr="p|0|8437"]');
    assert.equal(app.w.eval('bld.opt'), 0);
    // Bone Plating clicked: the import takes it
    await app.click('[data-bdr="p|2|8473"]');
    await app.click('[data-bdimport]');
    await app.settle();
    assert.deepEqual(lastCall(app, 'runes-import').args.slice(1), [8400, [8437, 8446, 8473, 8451, 8224, 8234, 5005, 5008, 5011], 8200]);
    // a second tree rune from the row of another one replaces that one
    await app.click('[data-bdr="s|1|8226"]');
    assert.deepEqual(JSON.parse(JSON.stringify(app.w.eval('bld.ed.sec'))).map(x => x.id).sort(), [8226, 8234]);
    // "+": the page in the editor kept as an own page – its own tab, on this PC; its changes stay
    await app.click('[data-bdr="madd"]');
    assert.equal(app.$$('.bd-opt.mine').length, 1);
    assert.ok(app.$('.bd-opt.mine').classList.contains('on'));
    const saved = () => Object.values(JSON.parse(app.w.localStorage.getItem('rs.myPages')))[0][0];
    assert.deepEqual(saved().prim, [8437, 8446, 8473, 8451]);
    await app.click('[data-bdr="p|2|8429"]');
    assert.deepEqual(saved().prim, [8437, 8446, 8429, 8451], 'a change on an own page is kept');
    // another keystone on an own page: only the rune changes, the tab stays
    await app.click('[data-bdr="p|0|8439"]');
    assert.ok(app.$('.bd-opt.mine.on'));
    assert.equal(saved().prim[0], 8439);
    // an offered page, then the own one again as it was left
    await app.click('[data-bdr="opt|0"]');
    assert.ok(!app.$('.bd-opt.mine.on'));
    assert.equal(app.w.eval('bld.ed.prim[2]'), 8444, 'the offered page as offered');
    await app.click('[data-bdr="mine|0"]');
    assert.deepEqual(JSON.parse(JSON.stringify(app.w.eval('bld.ed.prim'))), [8439, 8446, 8429, 8451]);
    // ×: gone, back to the offered page
    await app.click('[data-bdr="mdel|0"]');
    assert.equal(app.$$('.bd-opt.mine').length, 0);
    assert.equal(app.w.localStorage.getItem('rs.myPages'), '{}');
    // summoner spells as they go onto the keys (left D, right F; Flash on F); ⇄ only turns the picture
    const shown = () => app.$$('.bd-spells .bd-start')[0].dataset.bdspells;
    assert.equal(shown(), '12,4');
    await app.click('.bd-spells .bd-start');
    await app.settle();
    assert.deepEqual(lastCall(app, 'is').args, ['spells', 12, 4, true]);
    const calls = app.called('is').length;
    await app.click('[data-bdswap]');
    assert.equal(shown(), '4,12');
    assert.equal(app.called('is').length, calls);
    await app.click('[data-bdswap]');
    assert.equal(shown(), '12,4');
    // Matchup: the matchup's keystones and spells, the build without games against Darius greyed out
    await app.click('[data-bdmode="matchup"]');
    assert.deepEqual(app.$$('.bd-opt .bd-key').map(i => i.title), ['N8439']);
    assert.match(app.$('.builds').textContent, /64 ranked games against Darius on Top/);
    assert.match(app.$('.bd-spells').textContent, /47% WR 64 Games/);
    assert.ok(app.$('.bd-style[data-bdstyle="ad"]').classList.contains('none'));
    assert.ok(!app.$('.bd-style[data-bdstyle="tank"]').classList.contains('none'));
    // no game against him: the overall values with a note
    app.w.eval('bld.data = Object.assign({}, bld.data, { muN: 0, matchup: undefined }); renderLive(true)');
    assert.match(app.$('.bd-mu-none').textContent, /No games against Darius yet/);
    assert.deepEqual(app.$$('.bd-opt .bd-key').map(i => i.title), ['N8437', 'N8439']);
    // the tab is kept while the app runs; Overall again
    assert.equal(app.w.eval('bldMode'), 'matchup');
    await app.click('[data-bdmode="overall"]');
    assert.ok(!app.$('.bd-mu-none'));
    // the stored games: a keystone without a whole page is left out while others have one
    const g = app.w.eval('bldGroups({ pages: [[8400, [8437, 8446, 8444, 8451, 8224, 8234], 8200, 5, 3]], ks: [[8437, 8200, 97, 42], [8439, 8200, 51, 25], [8465, 8200, 10, 5]] }, bld.assets)');
    assert.deepEqual(Array.from(g, x => x.k), [8437]);
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});
