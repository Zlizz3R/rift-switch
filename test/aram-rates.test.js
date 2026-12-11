// Live in ARAM champ select (2026-12-10): every champion's win rate from the official counts – the
// champions offered to pick from as cards, the team (a click asks for a trade) and the bench (a click
// swaps); tier or win rate; Mayhem's own counts; Flash's key learned from the client.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, sampleState } = require('./harness');

const lastCall = (app, ch) => app.called(ch).slice(-1)[0];

test('ARAM champ select: win rates of the offered champions, the team and the bench', async () => {
  const champs = [{ id: 33, name: 'Rammus', alias: 'Rammus' }, { id: 99, name: 'Lux', alias: 'Lux' }, { id: 121, name: "Kha'Zix", alias: 'Khazix' },
    { id: 233, name: 'Briar', alias: 'Briar' }, { id: 86, name: 'Garen', alias: 'Garen' }, { id: 1, name: 'Annie', alias: 'Annie' }];
  const st = sampleState();
  const cs = { myPosition: '', myChampion: 0, mode: 'aram', noRunes: false, hiddenNames: true, allies: [], enemies: [],
    offer: [121, 233], team: [{ championId: 0, me: true }, { championId: 99, trade: 7 }, { championId: 86 }],
    bench: [1], benchOn: true, spells: [4, 14] };
  const live = { clientUp: true, phase: 'ChampSelect', region: 'EUW', me: 'x', champSelect: cs };
  // average 50 %: Kha'Zix 44 % (D), Briar 51 % (B), Lux 54 % (S), Annie 52 % (A), Garen few games
  const rates = { 121: [100, 44], 233: [100, 51], 99: [100, 54], 1: [100, 52], 86: [10, 9], 33: [100, 49] };
  const app = await boot({ state: st, replies: { champions: champs, live, builds: { n: 0 }, 'mh-assets': {}, 'champ-rates': role => ({ rates: role === 'aram' ? rates : {} }), 'bench-swap': { ok: true }, trade: { ok: true }, 'cs-pick': { ok: true } } });
  try {
    await app.click('#navLive');
    await new Promise(r => setTimeout(r, 150));
    await app.settle();
    app.w.eval('renderLive(true)');
    assert.deepEqual(lastCall(app, 'champ-rates').args, ['aram']);
    // the two offered: cards with name and win rate
    const cards = app.$$('.aw-card');
    assert.equal(cards.length, 2);
    assert.match(cards[0].textContent, /Kha'Zix.*44% WR/);
    assert.ok(cards[0].classList.contains('lo') && !cards[1].classList.contains('lo'));
    // the better of the two framed
    assert.ok(cards[1].classList.contains('top') && !cards[0].classList.contains('top'));
    // a click on a card picks it
    await app.click('[data-awpick="233"]');
    await app.settle();
    assert.deepEqual(lastCall(app, 'cs-pick').args, [233]);
    // ARAM: no champ select helper, its random skin on this card
    assert.ok(app.$('.aram-wr #rndSkin'));
    assert.equal(app.$$('.cs-left .live-card').length, 2);
    // tiles: win rates by default; tiers against the average on the switch
    assert.deepEqual(app.$$('.aw-ch .aw-wr').map(b => b.textContent), ['54%', '90%', '52%']);
    await app.click('[data-awtier="1"]');
    const tiers = () => app.$$('.aw-ch .aw-tier').map(b => b.textContent);
    assert.deepEqual(tiers(), ['S', 'A']);
    assert.match(app.$('[data-awtrade="7"]').title, /Lux – 54% WR 100 Games/);
    // Garen: too few games – the win rate, faded; no trade offered: not clickable
    assert.ok(app.$('.aw-ch:disabled .aw-wr.few'));
    // win rates again
    await app.click('[data-awtier="0"]');
    assert.deepEqual(app.$$('.aw-ch .aw-wr').map(b => b.textContent), ['54%', '90%', '52%']);
    // a click on the bench swaps, on a teammate asks for a trade
    await app.click('[data-awswap="1"]');
    await app.settle();
    assert.deepEqual(lastCall(app, 'bench-swap').args, [1]);
    await app.click('[data-awtrade="7"]');
    await app.settle();
    assert.deepEqual(lastCall(app, 'trade').args, [7]);
    // ten bench places
    assert.equal(app.$$('.aw-sec:last-child .aw-row > *').length, 10);
    // Flash on D in the client: learned for the builds' spells
    app.w.eval('bldSpellLearn(liveData.champSelect)');
    assert.equal(app.w.eval('bldSpellFlip'), true);
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});
