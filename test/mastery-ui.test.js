// Click tests for mastery across accounts and the shared "Load" button (the real window, see harness.js).
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, P } = require('./harness');

const tile = (app, i) => app.$(`#board .tile[data-id="${P(i)}"]`);
const lastCall = (app, ch) => app.called(ch).slice(-1)[0];
async function withApp(opts, fn) {
  const app = await boot(opts);
  try {
    await fn(app);
    assert.deepEqual(app.errors.map(String), [], 'no script errors');
  } finally { app.close(); }
}

test('overview → mastery: points over all accounts, split per account, sorting, search, the tab is kept', () => withApp({ replies: {
  champions: [{ id: 420, name: 'Illaoi' }, { id: 6, name: 'Urgot' }],
  masteries: [
    { puuid: P(1), at: 1700000000000, champs: { 420: [1800000, 161], 6: [50000, 9] } },
    { puuid: P(2), at: 1700000000000, champs: { 420: [414330, 40] } },
  ] } }, async (app) => {
  await app.click('#navDash');
  assert.ok(app.visible('#dashPerf'), 'the Overview opens on Performance');
  await app.click('[data-dt="mast"]');
  assert.ok(app.visible('#dashMast'));
  // the biggest champion up top: the sum of both accounts, 2M milestone
  const card = app.$('.mast-card');
  assert.match(card.textContent, /Illaoi/);
  assert.match(card.textContent, /2,214,330/);
  assert.match(card.textContent, /2M/);
  assert.match(card.textContent, /2 accounts/);
  assert.match(card.textContent, /≈ [\d,]+ h/);             // one number, no range
  // on top: all points together and the play time behind them
  const tot = app.$('.mast-totals').textContent;
  assert.match(tot, /Total mastery points\s*[\d,]{7,}/);
  assert.match(tot, /Estimated total play time\s*≈ [\d,]+ h/);
  assert.ok(!/Play time \(approx/.test(tot), 'one play time on top, the estimated total');
  // the table: a column per account, the one never read is marked, the best account highlighted
  assert.match(app.$('.mast-table thead').textContent, /not read yet/);
  const first = app.$('.mast-table tbody tr');
  assert.match(first.textContent, /Illaoi/);
  assert.equal(first.querySelectorAll('td.best').length, 1);
  assert.match(first.querySelector('td.best').textContent, /1,800,000/);
  assert.match(first.querySelector('td.best').textContent, /Level 161/);   // levels per account, never added
  // sort by name, then search
  await app.click('[data-ms="name"]');
  assert.match(app.$('.mast-table tbody tr').textContent, /Illaoi/);
  await app.click('[data-ms="name"]');
  assert.match(app.$('.mast-table tbody tr').textContent, /Urgot/);
  await app.type('#mastSearch', 'urg');
  assert.equal(app.$$('.mast-table tbody tr').length, 1);
  await app.type('#mastSearch', 'zed');
  assert.match(app.$('#mastBody').textContent, /No champion matches/);
  // back to the overview later: it opens on Mastery again
  await app.click('#navAccounts');
  await app.click('#navDash');
  assert.ok(app.visible('#dashMast'));
}));

test('mastery: nothing read yet says what to do', () => withApp({}, async (app) => {
  await app.click('#navDash');
  await app.click('[data-dt="mast"]');
  assert.match(app.$('#mastBody').textContent, /No mastery read yet/);
}));

test('load: one run for every button – progress on all of them, other accounts load at their next login', () => withApp({}, async (app) => {
  // the panel of the signed-in account has Load; another account waits for its login
  await app.click(tile(app, 1));
  const own = app.$(`#detail [data-loadall="${P(1)}"]`);
  assert.ok(own && !own.disabled);
  await app.click(tile(app, 2));
  const other = app.$(`#detail [data-loadall="${P(2)}"]`);
  assert.ok(other.disabled);
  assert.match(other.textContent, /Load at next login/);
  // while a run is going, every button shows the same step and nothing new starts
  await app.push({ ...app.S.state, loading: { step: 'mast', n: 2, of: 4, done: 0, total: 0, since: Date.now() - 5000 } });
  await app.click('#navColl');
  const b = app.$('#collRead');
  assert.ok(b.disabled);
  assert.match(b.textContent, /Mastery … 2\/4/);
  assert.ok(b.querySelector('.lb-bar'), 'a bar after a second');
  await app.click('#navDash');
  assert.match(app.$('#dashTabs [data-loadall]').textContent, /Mastery … 2\/4/);
  assert.equal(app.called('load-all').length, 0);
  // League closed: no Load
  await app.push({ ...app.S.state, loading: null, live: { clientUp: false } });
  assert.ok(app.$('#dashTabs [data-loadall]').disabled);
}));

test('load: a press runs it once and says what came in', () => withApp({ replies: { 'load-all': { ok: true, champs: 162, skins: 87, games: 12 } } }, async (app) => {
  await app.click('#navDash');
  await app.click('#dashTabs [data-loadall]');
  assert.equal(app.called('load-all').length, 1);
  assert.match(app.$('#toast').textContent, /✓ Loaded – 162 champions, 87 skins, 12 new games/);
}));

test('mastery: the play time follows the slider – games before May 2024 (~600 points) and after (~1,075)', () => withApp({ replies: {
  champions: [{ id: 420, name: 'Illaoi' }],
  masteries: [{ puuid: P(1), at: 1700000000000, champs: { 420: [1800000, 161] } }],
} }, async (app) => {
  await app.click('#navDash');
  await app.click('[data-dt="mast"]');
  assert.ok(app.$('#mastBefore'));
  assert.equal(app.$('#mastBeforeV').textContent, '50 %');
  // all before: 1,800,000 ÷ 600 = 3,000 games × (28.5 + 7) min ≈ 1,775 h → "≈ 1,800 h"
  await app.type('#mastBefore', '100');
  const hours = () => Number(app.$('.mast-table tbody td:nth-child(3)').textContent.replace(/[^\d]/g, ''));
  assert.equal(hours(), 1800);
  assert.match(app.$('.mast-table th:nth-child(3)').title, /Points ÷ 600 per game ≈ 3,000 games/);
  assert.match(app.$('.mast-table th:nth-child(3)').title, /100 % of the games before/);
  // all after: far fewer games and hours
  await app.type('#mastBefore', '0');
  assert.ok(hours() < 1100);
  assert.match(app.$('.mast-table th:nth-child(3)').title, /Points ÷ 1,075 per game/);
}));

test('mastery: the slider sets itself by the age of each account, until it is moved', () => withApp({ replies: {
  champions: [{ id: 420, name: 'Illaoi' }],
  masteries: [
    { puuid: P(1), at: Date.parse('2026-12-02'), since: '2010-10-23', champs: { 420: [1000000, 90] } },
    { puuid: P(2), at: Date.parse('2026-12-02'), since: '2025-03-01', champs: { 420: [1000000, 90] } },
  ],
} }, async (app) => {
  await app.click('#navDash');
  await app.click('[data-dt="mast"]');
  const auto = app.$('#mastAuto'), pct = () => Number(app.$('#mastBeforeV').textContent.replace(/[^\d]/g, ''));
  assert.ok(auto.classList.contains('on'));
  assert.match(auto.title, /since 2010 → 78 %/);
  assert.match(auto.title, /since 2025 → 0 %/);
  // both together: between the two, and nearer to the old one (more games for the same points)
  assert.ok(pct() > 39 && pct() < 78, String(pct()));
  assert.equal(app.$('#mastBefore').value, String(pct()));
  const own = pct();
  // the old account's years 2010–2015: an estimated total next to the points and the hours
  // 1,000,000 points in 11.8 years = 85,000 a year × 4.4 years = 370,000
  assert.deepEqual(app.$$('.mast-totals > div > b').slice(0, 2).map(b => b.textContent), ['2,000,000', '≈ 2,400,000']);
  assert.equal(app.$$('.mast-totals > div').length, 3);
  const [inPts, inTime] = app.$$('.mast-totals small');
  assert.equal(inPts.textContent, '+ ≈ 370,000 for before 2015');
  const tip = inPts.parentElement.title;
  assert.match(tip, /≈ 85,000 points per year × 4\.4 years = 370,000$/);
  assert.equal(tip.split('\n').length, 2, 'only the account older than mastery');
  // the whole play time: per month, and how each account's sum comes about
  assert.match(inTime.textContent, /^≈ \d+ games · \d+ h per month$/);
  const [intro, one, two] = inTime.parentElement.title.split('\n\n');
  assert.match(intro, /^Estimated from the mastery points and the account level/);
  assert.match(one, /\(since 2010\)\n• 1M mastery points: about \d+ games per month\n/i);
  assert.match(one, /\n→ \d+ games per month × 193 months = [\d,]+ games \(≈ [\d,]+ h\)$/);
  assert.match(two, /\(since 2025\)/);
  await app.type('#mastBefore', '10');
  assert.equal(pct(), 10);
  assert.ok(!auto.classList.contains('on'));
  await app.click('#mastAuto');
  assert.equal(pct(), own);
  assert.ok(auto.classList.contains('on'));
}));
