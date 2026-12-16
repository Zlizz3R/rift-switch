// Settings › In-game overlay: a card for each overlay (user 2026-12-14: "a preview for every part of the
// overlays") – its own page as the picture (page.html#preview, with the looks picked), its switch, and
// "Customize", which folds its looks (#ovDetail) out under the card's row; the other cards stay (user
// 2026-12-14). A picture stands still and moves only while the mouse is over its card; it is loaded when it
// first comes into view.
// name and long text of the ones with looks to pick
const OV_LOOKS = {
  tab: ['set.tabOverlay', 'set.tabOverlayT'], alerts: ['set.alerts', 'set.alertsT'], cannons: ['set.cannons', 'set.cannonsT'],
  buff: ['set.buffBanner', 'set.buffBannerT'], bench: ['set.bench', 'set.benchT'],
};
const OV_CARDS = [...document.querySelectorAll('.ov-card')];
const ovCard = k => OV_CARDS.find(c => c.dataset.ov === k);
// The looks take a whole line of the grid, after the last card beside theirs. By `order`: moved in the page,
// their pictures (iframes) would load anew.
function placeOv() {
  const at = OV_CARDS.indexOf(ovCard(ovShown));
  if (at < 0) return;
  const grid = $('ovMain').querySelector('.ov-grid'), card = OV_CARDS[at];
  const cols = getComputedStyle(grid).gridTemplateColumns.split(' ').length;
  OV_CARDS.forEach((c, i) => { c.style.order = i; });
  $('ovDetail').style.order = Math.min(OV_CARDS.length, (Math.floor(at / cols) + 1) * cols) - 1;
  // its tip points at the card
  $('ovDetail').style.setProperty('--tip', card.offsetLeft - grid.offsetLeft + card.offsetWidth / 2 + 'px');
}
addEventListener('resize', placeOv);
function showOv(k) {
  const book = $('setBook'), card = k && ovCard(k);
  const top = card && card.getBoundingClientRect().top;
  ovShown = k;
  $('ovDetail').hidden = !k;
  document.querySelectorAll('[data-ovlook]').forEach(b => { b.hidden = b.dataset.ovlook !== k; });
  OV_CARDS.forEach(c => c.classList.toggle('open', c === card));
  document.querySelectorAll('[data-ovset]').forEach(b => b.setAttribute('aria-expanded', b.dataset.ovset === k));
  if (k) {
    for (const [el, key] of [[$('ovName'), OV_LOOKS[k][0]], [$('ovText'), OV_LOOKS[k][1]]]) { el.dataset.i18n = key; el.textContent = t(key); }
  }
  placeOv();
  ovSwitched();
  tabLookPreview();
  buffPreview();
  movingPreview();
  drawCards();
  if (!card) return;
  // the card stays where it was (others' looks above it may have closed); then down as far as the looks
  // need, but never past the card
  book.scrollTop += card.getBoundingClientRect().top - top;
  const view = book.getBoundingClientRect();
  const below = $('ovDetail').getBoundingClientRect().bottom - view.bottom + 12;
  const above = card.getBoundingClientRect().top - view.top - 12;
  book.scrollTop += Math.max(0, Math.min(below, above));
}
// an overlay switched on or off: its card dims
function ovSwitched() {
  OV_CARDS.forEach(c => c.classList.toggle('off', !c.querySelector('[data-setting]').checked));
}
$('ovBack').onclick = () => {
  const k = ovShown;
  showOv(null);
  document.querySelector(`[data-ovset="${k}"]`).focus({ preventScroll: true });
};
document.querySelectorAll('[data-ovset]').forEach(b => {
  b.onclick = e => {
    const k = b.dataset.ovset;
    showOv(ovShown === k ? null : k);
    // (by keyboard: on into the looks)
    if (ovShown && !e.detail) $('ovBack').focus({ preventScroll: true });
  };
  // (the picture too)
  const pic = b.closest('.ov-card').querySelector('.ov-pic');
  pic.classList.add('opens');
  pic.onclick = b.onclick;
});

// What each page's preview() gets: (settings, moving) → its arguments
const OV_PICS = {
  tab: () => [tabLookOf()],
  timers: (st, hot) => [{ objs: true }, hot, !hot],
  alerts: (st, hot) => [(alertArt || {}).art, alertSays(), { form: st.alertLook || 'compact' }, hot],
  cannons: (st, hot) => [cannonLookOf(st), hot, !hot],
  buff: st => [buffArt, false, buffLookOf(st)],
  bench: st => [benchLookOf(st)],
  skill: (st, hot) => [{}, hot],
  trinket: (st, hot) => [{ trinket: true }, hot],
  ults: (st, hot) => [hot],
  shopnums: () => [document.documentElement.lang],
  aug: () => [],
  load: () => [document.documentElement.lang],
};
const CARD_PICS = [...document.querySelectorAll('[data-ovpic]')].map(pic => ({ pic, k: pic.dataset.ovpic, seen: !window.IntersectionObserver, hot: false, drawn: '' }));
function drawCards() {
  const open = $('settingsDrawer').classList.contains('open') && !document.hidden;
  for (const m of CARD_PICS) {
    const on = open && m.seen;
    if (!m.pic.getAttribute('src')) { if (on) m.pic.src = m.pic.dataset.src; continue; }
    if (on && m.k === 'alerts') loadAlertArt();
    if (on && m.k === 'buff') loadBuffArt();
    const args = OV_PICS[m.k](S.settings || {}, on && m.hot);
    const key = JSON.stringify(args);
    if (key === m.drawn) continue;
    try {
      const size = m.pic.contentWindow.preview(...args);
      // the banner says how big its look is
      if (m.k === 'buff' && size) m.pic.style.aspectRatio = `${size[0]} / ${size[1]}`;
      m.drawn = key;
    } catch { /* not loaded yet */ }
  }
}
for (const m of CARD_PICS) {
  m.pic.addEventListener('load', () => { m.drawn = ''; drawCards(); });
  const card = m.pic.closest('.ov-card');
  card.addEventListener('mouseenter', () => { m.hot = true; drawCards(); });
  card.addEventListener('mouseleave', () => { m.hot = false; drawCards(); });
}
if (window.IntersectionObserver) {
  const eye = new IntersectionObserver(list => {
    for (const e of list) CARD_PICS.find(m => m.pic === e.target).seen = e.isIntersecting;
    drawCards();
  });
  CARD_PICS.forEach(m => eye.observe(m.pic));
}
document.addEventListener('visibilitychange', () => drawCards());
