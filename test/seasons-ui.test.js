// Overview → Seasons in the real window: three sources apart, pasted seasons with a preview.
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, P, sampleState } = require('./harness');

test('seasons: the client\'s seasons, pasted lines with a preview, saved as "entered by you"', async () => {
  const st = sampleState();
  st.accounts[0].solo = { tier: 'GOLD', division: 'II', lp: 40, wins: 10, losses: 8, peak: { tier: 'GOLD', division: 'I' },
    lastSeason: { tier: 'SILVER', division: 'I' }, lastSeasonPeak: { tier: 'GOLD', division: 'IV' } };
  const app = await boot({ state: st });
  try {
    await app.click('#navDash');
    await app.click('[data-dt="seasons"]');
    await app.settle();
    const acc = app.$$('.ss-acc')[0];
    const tiles = [...acc.querySelectorAll('.ss-tile')].map(x => x.textContent.replace(/\s+/g, ' ').trim());
    assert.match(tiles[0], /^S\d{4} · Solo\/Duo · now ?Gold II 40 LP ?peak Gold I$/);
    assert.match(tiles[1], /^S\d{4} · Solo\/Duo · end ?Silver I ?peak Gold IV$/);
    assert.ok(acc.querySelector('.ss-tile.t-gold img.ss-crest'), 'the crest of the tier');
    await app.click(`[data-ssedit="${P(1)}"]`);
    const ta = app.$('#ssText');
    ta.value = '2023 Solo Gold II 54W 50L\nnonsense\nS2024-1 Flex Platin 3 20-18\nS9 \t\nDiamant 4\n\t50';
    ta.dispatchEvent(new app.w.Event('input', { bubbles: true }));
    assert.equal(app.$$('.ss-prev .ss-tr:not(.ss-th)').length, 3);
    assert.match(app.$('.ss-bad').textContent, /line 2/);
    await app.click('#ssSave');
    const call = app.called('seasons-set').pop();
    assert.equal(call.args[0], P(1));
    assert.deepEqual(call.args[1].map(e => [e.season, e.queue, e.tier, e.division, e.lp, e.wins, e.losses]),
      [['2023', 'solo', 'GOLD', 'II', null, 54, 50], ['2024-1', 'flex', 'PLATINUM', 'III', null, 20, 18], ['S9', 'solo', 'DIAMOND', 'IV', 50, null, null]]);
    // the table, newest first, the best season marked; the ladder of Solo/Duo seasons up to now
    const rows = app.$$('.ss-acc')[0].querySelectorAll('.ss-hand .ss-tr:not(.ss-th)');
    assert.deepEqual([...rows].map(r => r.querySelector('.ss-se').textContent), ['S2024 S1Flex', 'S2023', 'S9']);
    assert.match(rows[1].textContent, /54W 50L 52 %/);
    assert.ok(rows[2].classList.contains('best') && rows[2].classList.contains('t-diamond'));
    assert.match(app.$('.ss-best').textContent, /Best: Diamond IV · S9/);
    assert.deepEqual([...app.$$('.ss-axis span')].map(s => s.textContent), ['S9', 'S2023', 'now']);
    assert.equal(app.$('[data-ssedit]').textContent, 'Edit');
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});
