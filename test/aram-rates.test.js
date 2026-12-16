// Live in ARAM champ select (2026-12-10): every champion's win rate from the official counts – the
// champions offered to pick from as cards, the team (a click asks for a trade) and the bench (a click
// swaps, at once or not at all); tier or win rate; Mayhem's own counts; Flash's key learned from the
// client; the strip holds still.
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
  const app = await boot({ state: st, replies: { champions: champs, live, builds: { n: 0 }, 'mh-assets': {}, 'champ-rates': role => ({ rates: role === 'aram' ? rates : {} }), trade: { ok: true }, 'cs-pick': { ok: true }, 'bench-swap': id => (id === 1 ? { ok: true } : { ok: false, wait: 2100 }) } });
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
    assert.ok(app.$('span.aw-ch .aw-wr.few'));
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
    // the strip holds still: a champion taken from the bench leaves its place free, the next one takes it
    const places = () => app.$$('.aw-sec:last-child .aw-row > *').map(x => (/(\d+)\.\w+$/.exec((x.querySelector('img') || { src: '' }).src) || ['', ''])[1]);
    const seen = bench => { app.w.eval(`liveData.champSelect.bench = ${JSON.stringify(bench)}; renderLive(true)`); return places().slice(0, 4); };
    assert.deepEqual(seen([1, 33, 99]), ['1', '33', '99', '']);
    assert.deepEqual(seen([33, 99]), ['', '33', '99', '']);
    assert.deepEqual(seen([33, 99, 86]), ['86', '33', '99', '']);
    // League still keeps it: said so, asked once, nothing swapped later by itself
    const n = app.called('bench-swap').length;
    await app.click('[data-awswap="86"]');
    await app.settle();
    assert.match(app.$('#toast, .toast').textContent, /3/);
    await new Promise(r => setTimeout(r, 60));
    assert.equal(app.called('bench-swap').length, n + 1);
    // the team's places are there from the start, the cards stay away once the own champion is there
    assert.equal(app.$$('.aw-sec:first-child .aw-row > *').length, 3);
    app.w.eval('liveData.champSelect.offer = []; liveData.champSelect.myChampion = 233; renderLive(true); liveData.champSelect.offer = [121, 233]; renderLive(true)');
    assert.equal(app.$$('.aw-card').length, 0);
    // Flash on D in the client: learned for the builds' spells
    app.w.eval('bldSpellLearn(liveData.champSelect)');
    assert.equal(app.w.eval('bldSpellFlip'), true);
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});

// League's own event draws the bench at once (the full read came late, user 2026-12-16), and a champion
// League still keeps there is shaded, the shade standing where its 3 s are
test('ARAM champ select: the bench straight from League, its waits shaded', async () => {
  const champs = [{ id: 1, name: 'Annie', alias: 'Annie' }, { id: 33, name: 'Rammus', alias: 'Rammus' }, { id: 99, name: 'Lux', alias: 'Lux' }];
  const cs = { myPosition: '', myChampion: 99, mode: 'aram', noRunes: false, hiddenNames: true, allies: [], enemies: [], game: 42,
    offer: [], team: [{ championId: 99, me: true }, { championId: 0 }], bench: [1], benchWait: [0], benchOn: true, spells: [4, 14] };
  const live = { clientUp: true, phase: 'ChampSelect', region: 'EUW', me: 'x', champSelect: cs };
  const app = await boot({ state: sampleState(), replies: { champions: champs, live, builds: { n: 0 }, 'mh-assets': {}, 'champ-rates': () => ({ rates: {} }) } });
  try {
    await app.click('#navLive');
    await new Promise(r => setTimeout(r, 150));
    await app.settle();
    assert.equal(app.$$('.aw-ch.wait').length, 0);
    // a teammate rerolled: Rammus onto the bench and Annie onto their place, before any read
    await app.emit('cs-champ', { champ: 99, game: 42, team: [99, 1], bench: [1, 33], wait: [0, 2000] });
    await new Promise(r => setTimeout(r, 10));
    const waiting = app.$$('.aw-ch.wait');
    assert.equal(waiting.length, 1);
    assert.equal(waiting[0].dataset.awswap, '33');
    assert.match(waiting[0].style.animationDelay, /^-\d+ms$/);
    assert.equal(app.$$('.aw-sec:first-child .aw-ch img').length, 2);
    // another champ select's event changes nothing
    await app.emit('cs-champ', { champ: 99, game: 7, team: [99, 33], bench: [], wait: [] });
    assert.equal(app.$$('.aw-sec:last-child .aw-ch img').length, 2);
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});
