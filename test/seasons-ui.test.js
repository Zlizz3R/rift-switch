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
    ta.value = '2023 Solo Gold II 54W 50L\nnonsense\nS2024-1 Flex Platin 3 20-18\nS9 \t\nDiamant 4\n\t50\nS1 998 Elo 1W 1L';
    ta.dispatchEvent(new app.w.Event('input', { bubbles: true }));
    assert.equal(app.$$('.ss-prev .ss-tr:not(.ss-th)').length, 4);
    assert.match(app.$('.ss-bad').textContent, /line 2/);
    await app.click('#ssSave');
    const call = app.called('seasons-set').pop();
    assert.equal(call.args[0], P(1));
    assert.deepEqual(call.args[1].map(e => [e.season, e.queue, e.tier, e.division, e.lp, ...(e.elo != null ? [e.elo] : []), e.wins, e.losses]),
      [['2023', 'solo', 'GOLD', 'II', null, 54, 50], ['2024-1', 'flex', 'PLATINUM', 'III', null, 20, 18], ['S9', 'solo', 'DIAMOND', 'IV', 50, null, null], ['S1', 'solo', '', '', null, 998, 1, 1]]);
    // the table, newest first, the best season marked; the ladder of Solo/Duo seasons up to now
    const rows = app.$$('.ss-acc')[0].querySelectorAll('.ss-hand .ss-tr:not(.ss-th)');
    assert.deepEqual([...rows].map(r => r.querySelector('.ss-se b').textContent), ['S2024 S1', 'S2023', 'S9', 'S1']);
    assert.equal(rows[2].querySelector('.ss-se small').textContent, '2019', 'old seasons with their year');
    // Elo of season 1, and the tier it roughly was
    assert.match(rows[3].textContent, /998 Elo\s*≈ Bronze/);
    assert.ok(rows[3].classList.contains('elo') && rows[3].classList.contains('t-bronze'));
    assert.match(rows[3].querySelector('.ss-se small').textContent, /^2010–11$/);
    // the seasons nobody entered: up to before now, between S2023 and S9, S2 to S8
    const gaps = [...app.$$('.ss-hand .ss-gap span')].map(x => x.textContent);
    assert.equal(gaps[0], `S2024 S1 – S${new Date().getFullYear() - 1}`);
    assert.ok(gaps.includes('S2020 – S2022'), gaps.join(' | '));
    assert.ok(gaps.includes('S2 (2011–12) – S8 (2018)'), gaps.join(' | '));
    assert.match(rows[1].textContent, /54W 50L 52 %/);
    assert.ok(rows[2].classList.contains('best') && rows[2].classList.contains('t-diamond'));
    assert.match(app.$('.ss-best').textContent, /Best: Diamond IV · S9/);
    assert.deepEqual([...app.$$('.ss-axis span')].map(s => s.firstChild.textContent), ['S1', 'S9', 'S2023', 'now']);
    assert.equal(app.$$('.ss-ladder line.gap').length, 3, 'a dashed line over every gap');
    assert.equal(app.$('[data-ssedit]').textContent, 'Edit');
    assert.deepEqual(app.errors.map(String), []);
  } finally { app.close(); }
});
