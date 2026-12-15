// Ranks on the loading screen (loadranks.rs): under each name read on a card a plate with Solo/Duo
// and Flex written out ("Gold IV", "Smaragd II", "Master 120 LP") and their crests. x, y = the name's
// middle, half = its half width (of the window's width), h = its letters' height (of the window's
// height), known = the client answered about the ranks ("…" until then, "–" = unranked). The plate
// covers the card's small title line under the name. Positions go through .style – the CSP drops
// style="".
const all = document.getElementById('all');
const CREST = 'https://raw.communitydragon.org/latest/plugins/rcp-fe-lol-static-assets/global/default/images/ranked-mini-crests/';
const TIERS = ['iron', 'bronze', 'silver', 'gold', 'platinum', 'emerald', 'diamond', 'master', 'grandmaster', 'challenger'];
const APEX = ['master', 'grandmaster', 'challenger'];
// a rank written out in the app's language; "–" unranked
function rankText(r, lang) {
  if (!r || !TIERS.includes(r.tier)) return null;
  const S = window.I18N ? I18N.STRINGS : {};
  const key = 'tier.' + r.tier.toUpperCase();
  const name = ((S[lang] || {})[key]) || ((S.en || {})[key]) || (r.tier[0].toUpperCase() + r.tier.slice(1));
  if (APEX.includes(r.tier)) return name + (r.lp != null ? ' ' + r.lp + ' LP' : '');
  return name + (r.div ? ' ' + r.div : '');
}
function cell(q, cap, r, lang, known) {
  const el = document.createElement('div');
  el.className = 'q ' + q + ' ' + ((r && r.tier) || 'none');
  const text = rankText(r, lang);
  if (text) {
    const img = document.createElement('img');
    img.src = CREST + r.tier + '.svg';
    img.alt = '';
    el.appendChild(img);
  }
  const t = document.createElement('span');
  const s = document.createElement('small');
  s.textContent = cap;
  const b = document.createElement('b');
  b.textContent = text || (known === false ? '…' : '–');
  t.append(s, b);
  el.appendChild(t);
  return el;
}
// loadranks.html#preview: its picture in Settings – two made-up cards
const PREVIEW = location.hash === '#preview';
function show(p) {
  all.textContent = '';
  if (p.show && Array.isArray(p.labels)) {
    const W = all.clientWidth || innerWidth, H = all.clientHeight || innerHeight;
    // one size for all: the names share one font, but each name's box is as high as its letters
    // (g, y, Ä …) or a line read with it – the plates came out of different sizes
    const hs = p.labels.map(l => l.h).sort((a, b) => a - b);
    const px = Math.max(PREVIEW ? 8 : 11, hs[Math.floor(hs.length / 2)] * H);
    for (const l of p.labels) {
      const plate = document.createElement('div');
      plate.className = 'plate';
      plate.append(cell('solo', 'SOLO/DUO', l.solo, p.lang, l.known), cell('flex', 'FLEX', l.flex, p.lang, l.known));
      plate.style.fontSize = (px * 0.85).toFixed(1) + 'px';
      plate.style.left = (l.x * W).toFixed(1) + 'px';
      plate.style.top = (l.y * H + px * 0.75).toFixed(1) + 'px';
      all.appendChild(plate);
    }
  }
  all.classList.toggle('on', !!p.show);
}
if (PREVIEW) {
  const TILE = c => `https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/assets/characters/${c}/skins/base/images/${c}_splash_tile_0.jpg`;
  document.body.classList.add('preview');
  for (const [c, name] of [['ahri', 'Foxfire'], ['garen', 'Spin2Win']]) {
    const card = document.createElement('div');
    card.className = 'card';
    card.style.backgroundImage = `linear-gradient(#0000 45%, #05080dee 74%), url("${TILE(c)}")`;
    const b = card.appendChild(document.createElement('b'));
    b.textContent = name;
    document.body.insertBefore(card, all);
  }
  let shown = null;
  window.preview = lang => {
    shown = { show: true, lang, labels: [{ x: 0.26, y: 0.66, h: 0.072, known: true, solo: { tier: 'emerald', div: 'II' }, flex: { tier: 'gold', div: 'I' } },
      { x: 0.74, y: 0.66, h: 0.072, known: true, solo: { tier: 'diamond', div: 'IV' }, flex: null }] };
    show(shown);
  };
  addEventListener('resize', () => { if (shown) show(shown); });
} else {
  window.__TAURI__.event.listen('loadranks', e => show(e.payload || {}));
}
