// The Tab overlay (overlay.rs): down the middle of League's scoreboard, the gold difference of each row
// (lane pair, or the two players in a row the player dragged) and, on the board's top edge, each
// team's gold with the difference between them – from the value of the items. Each difference points
// to the column with more gold, in your team's colour when that is yours and theirs when it is theirs
// – on whichever side you play (user 2026-12-11); grey and "=" when even.
// How it looks is picked in Settings › In-game overlay (overlay.rs LOOKS, user 2026-12-11: every
// design, each part on its own, more colours and options): the teams' gold, their difference, a row's,
// each player's item gold at the outer sides, the teams' colours, the frames' metal, size, opacity,
// the numbers and the coins.
// overlay.html#preview is the picture beside those settings (sample numbers, no game).
const box = document.getElementById('box');
const PREVIEW = location.hash === '#preview';
// in game heights (overlay.rs board_spot): the strip starts 0.18 down and is 0.48 tall; the teams' gold
// sits on the board's top edge (0.221), the rows' centres are 0.318 + 0.0696 each (measured on
// screenshots); a row's difference hangs under its items, on the line between the teams (the right
// player's spells and the left one's trinket count stay free) – the diamond sits on the row with its
// number under it
const TOP = 0.18, TALL = 0.48, PLATE = 0.221, ROW0 = 0.318, ROW = 0.0696, BELOW = 0.028;
const at = u => ((u - TOP) / TALL * 100).toFixed(2) + '%';
const DEFAULT = { goldteam: 'items', golddiff: 'items', goldrow: 'items', goldside: 'items', team: 'plate', diff: 'strokes', row: 'pill', colors: 'br', frame: 'gold', size: '100', alpha: '100', num: 'auto', side: 'tag', coin: true };
let look = { ...DEFAULT }, last = null;
// the size picked (1 = 100 %): offsets between parts grow with it
const S = () => (+look.size || 100) / 100;
// built as elements with .style set from here: the app's CSP drops style="" attributes in HTML (Tauri
// hashes the inline <style>, so 'unsafe-inline' no longer counts)
function el(cls, top, text) {
  const x = document.createElement('div');
  x.className = cls;
  if (top) x.style.top = top;
  if (text != null) x.textContent = text;
  return x;
}
// the numbers: a team's gold "57.4k", a difference "1625" ("12.4k" from 10 000); short: "1.6k" from
// 1000 too; exact: every digit ("57 425")
function fmt(n, team) {
  n = Math.abs(Math.round(n));
  const k = (n / 1000).toFixed(1) + 'k';
  if (look.num === 'exact') return n < 10000 ? String(n) : String(n).replace(/\B(?=(\d{3})+$)/g, ' ');
  if (team || (look.num === 'short' && n >= 1000)) return k;
  return n < 10000 ? String(n) : k;
}
// left: how much more the left column has (below 0: the right one); mine: your team's column ('l' or
// 'r') → the side with more ('l', 'r', 'e' even) and its tone ('me', 'foe', 'e')
const sideOf = left => left > 0 ? 'l' : left < 0 ? 'r' : 'e';
const toneOf = (side, mine) => side === 'e' ? 'e' : side === mine ? 'me' : 'foe';
const label = left => sideOf(left) === 'e' ? '=' : fmt(left);
// a small drawn triangle pointing to the side with more, and the number on its far side
function arrowed(left, cls) {
  const side = sideOf(left);
  const x = el(cls);
  const n = el('n', null, label(left));
  if (side === 'e') x.append(n);
  else {
    const t = el('tri ' + side);
    if (side === 'l') x.append(t, n); else x.append(n, t);
  }
  return x;
}

// ---- the differences: each look draws one, centred on the line between the teams at height y
// the gem (augment tiers' style, augcards.html): a dark shape, a bright rim, a polished face
function gem(left, y, mine, big) {
  const side = sideOf(left);
  const g = el(`gem ${big ? 'tot' : 'row'} ${side} ${toneOf(side, mine)}`, at(y));
  g.append(document.createElement('i'), el('t', null, label(left)));
  return [g];
}
// the diamond: metal-rimmed, an arrow in its half towards the side with more, the number under it
function diamond(left, y, mine, big) {
  const side = sideOf(left), tone = toneOf(side, mine);
  const shape = side === 'e' ? '<circle cx="5" cy="5" r="1.6"/>' : side === 'l' ? '<path d="M1 5 4.6 1.9 4.6 8.1Z"/>' : '<path d="M9 5 5.4 1.9 5.4 8.1Z"/>';
  const d = el(`dm ${tone}${big ? ' tot' : ''}`, at(big ? y - 0.022 * S() : y - 0.008 * S()));
  const b = document.createElement('b');
  b.innerHTML = `<svg viewBox="0 0 10 10">${shape}</svg>`;
  d.append(b);
  return [d, el(`nb ${tone}${big ? ' tot' : ''}`, at(big ? y : y + 0.021 * S()), label(left))];
}
// the number alone, with its arrow; a dark pill with a metal hairline
const plain = big => (left, y, mine) => { const x = arrowed(left, `pl ${toneOf(sideOf(left), mine)}${big ? ' big' : ''}`); x.style.top = at(y); return [x]; };
const pill = big => (left, y, mine) => { const x = arrowed(left, `pill ${toneOf(sideOf(left), mine)}${big ? ' big' : ''}`); x.style.top = at(y); return [x]; };
// a row's bar from the line towards the side with more, as long as the lead (2000 gold: the longest),
// the number at its end; in the middle of the gap between two rows' spells and items, a little lower
// than the other looks (on BELOW it lay on the lower summoner spell, user 2026-12-11)
const BAR_DOWN = 0.007;
function rowBar(left, y, mine) {
  const side = sideOf(left), tone = toneOf(side, mine);
  const x = el(`rb ${side} ${tone}`, at(y + BAR_DOWN));
  if (side === 'e') { x.append(el('n', null, '=')); return [x]; }
  const len = Math.max(2, Math.min(1, Math.abs(left) / 2000) * 13);
  const bar = el('bar');
  bar.style.width = len + 'vh';
  const n = el('n', null, label(left));
  n.style[side === 'l' ? 'right' : 'left'] = len + 0.6 + 'vh';
  x.append(bar, n);
  return [x];
}
// a row's chevrons towards the side with more: one below 500 gold, two below 1500, else three
function chevron(left, y, mine) {
  const side = sideOf(left), tone = toneOf(side, mine);
  const x = el(`chev ${side} ${tone}`, at(y));
  const n = el('n', null, label(left));
  if (side === 'e') { x.append(n); return [x]; }
  const a = Math.abs(left), k = a < 500 ? 1 : a < 1500 ? 2 : 3;
  const cv = el('cvs');
  for (let i = 0; i < k; i++) cv.append(el('cv'));
  if (side === 'l') x.append(cv, n); else x.append(n, cv);
  return [x];
}
// the teams: the number between two metal strokes, with its arrow
function strokes(left, y, mine) {
  const x = el('st ' + toneOf(sideOf(left), mine), at(y));
  x.append(el('s'), arrowed(left, 'a'), el('s'));
  return [x];
}
// the teams: a tug of war – each team's share of the bar in its colour (a 4000 gold lead: 90 %)
function war(left, y, mine) {
  const x = el('war', at(y));
  const share = 50 + Math.max(-40, Math.min(40, left / 100));
  const bar = el('w');
  const l = el(mine === 'l' ? 'me' : 'foe'), r = el(mine === 'l' ? 'foe' : 'me');
  l.style.width = share + '%';
  bar.append(l, r);
  x.append(el('n', null, label(left)), bar);
  return [x];
}
// the teams: a round medal of the frames' metal, dark face
function medal(left, y, mine) {
  const x = el('medal ' + toneOf(sideOf(left), mine), at(y));
  const face = el('f');
  face.append(arrowed(left, 'a'));
  x.append(face);
  return [x];
}
// the teams: a dark banner with a metal rim, its point towards the side with more
function banner(left, y, mine) {
  const side = sideOf(left);
  const x = el(`ban ${side} ${toneOf(side, mine)}`, at(y));
  const face = el('f');
  face.append(el('n', null, label(left)));
  x.append(face);
  return [x];
}
const DIFF = { strokes, bar: war, medal, banner, gem: (l, y, m) => gem(l, y, m, true), diamond: (l, y, m) => diamond(l, y, m, true), pill: pill(true), plain: plain(true) };
const ROWS = { pill: pill(false), diamond: (l, y, m) => diamond(l, y, m, false), gem: (l, y, m) => gem(l, y, m, false), bar: rowBar, plain: plain(false), chevron };

// each team's gold ("57.4k", a coin beside it) on the board's top edge: on a bar (metal-rimmed, dark,
// in the teams' colours), on two shields, over a line, on its own – or not at all
function teams(d, mine) {
  if (d.blue == null || d.red == null || look.team === 'hidden') return [];
  const side = (c, n) => {
    const s = el('tg ' + c + (c === mine ? ' me' : ' foe'));
    const v = document.createElement('b');
    v.textContent = fmt(n, true);
    if (look.coin === false) s.append(v);
    else if (c === 'l') s.append(el('coin'), v); else s.append(v, el('coin'));
    return s;
  };
  if (look.team === 'split') {
    return [['l', d.blue], ['r', d.red]].map(([c, n]) => {
      const sh = el(`shield ${c} ${c === mine ? 'me' : 'foe'}`, at(PLATE));
      sh.append(document.createElement('i'), side(c, n));
      return sh;
    });
  }
  const p = el(`plate ${look.team} m${mine}`, at(PLATE));
  if (!['plain', 'line'].includes(look.team)) p.append(document.createElement('i'));
  p.append(side('l', d.blue), side('r', d.red));
  return [p];
}

// each player's item gold at the board's outer side, in the team's colour (user 2026-12-12): a dark tag
// on the board's edge, a pill, a bar as long as the share of the richest player's items, or the number
// alone – the coin next to the board
function sideGold(v, c, y, mine, most) {
  if (v == null || look.side === 'hidden') return [];
  const x = el(`sg ${look.side} ${c} ${c === mine ? 'me' : 'foe'}`, at(y));
  const b = el('in'), parts = [el('n', null, fmt(v, true))];
  if (look.coin !== false) parts[c === 'l' ? 'push' : 'unshift'](el('coin'));
  b.append(...parts);
  x.append(b);
  if (look.side === 'bar') {
    const bar = el('bar');
    bar.style.width = (most > 0 ? Math.max(0.8, v / most * 12) : 0.8).toFixed(2) + 'vh';
    b.append(bar);
  }
  return [x];
}

// "Effective" gold ('level', user 2026-12-12), picked for each place on its own (user 2026-12-14): the teams
// (look.goldteam), their difference (golddiff, user 2026-12-15), head to head (goldrow), each player (goldside). It is the items and what the levels are worth. A level's
// worth is that of the stats it brings (health, armor, magic resist, attack damage, attack speed) at the
// prices of the plain items that sell them (Ruby Crystal, Cloth Armor …) – the way gold efficiency is
// worked out. LEVEL: the middle of all 173 champions on patch 16.24 (most between 520 and 650), the same
// for everyone, so that equal levels never make a difference. Like the stats it grows with the level:
// 415 gold for level 2, 738 for level 18. The points for abilities are not in it.
// Components count COMPONENT of their price (user 2026-12-14): a finished item gives more than the same gold in
// parts (its passive, what its recipe adds), so finishing one shows as the jump in power it is. What a
// component is says live.rs item_kind (boots, starting items and potions count in full).
const LEVEL = 576, COMPONENT = 0.75;
const partLoss = n => Math.round((n || 0) * (1 - COMPONENT));
const levelGold = n => (n > 1 ? Math.round(LEVEL * (n - 1) * (0.7025 + 0.0175 * (n - 1))) : 0);
function effective(d) {
  if (!d.lv) return d;
  const on = place => look[place] === 'level';
  const [blue, red] = d.lv.map(l => l.reduce((a, n) => a + levelGold(n), 0));
  const rows = (d.rows || []).map(r => {
    const [p, q] = r.part || [0, 0];
    const own = r.own + levelGold(r.lv[0]) - partLoss(p), foe = r.foe + levelGold(r.lv[1]) - partLoss(q);
    return { ...(on('goldside') ? { own, foe } : { own: r.own, foe: r.foe }), diff: on('goldrow') ? own - foe : r.diff };
  });
  if (d.blue == null || d.red == null) return { ...d, rows };
  const [p, q] = d.part || [0, 0];
  const eb = d.blue + blue - partLoss(p), er = d.red + red - partLoss(q);
  const team = on('goldteam');
  return { ...d, rows, blue: team ? eb : d.blue, red: team ? er : d.red, gap: on('golddiff') ? eb - er : d.blue - d.red };
}

// The mouse on a difference (overlay.rs sends where it is – the game keeps it): what it is made of, items,
// what is taken off for components, and levels, yours minus theirs, whichever of the two is counted otherwise (user 2026-12-12).
// hover: 0–4 a row, 5 the teams, null none.
let hover = null;
function breakdown(d, i) {
  const sum = l => l.reduce((a, n) => a + levelGold(n), 0), all = l => l.reduce((a, n) => a + n, 0);
  const r = i < 5 ? (d.rows || [])[i] : null;
  let items, level, lv, part = [0, 0];
  if (r && r.lv) {
    items = r.diff;
    level = levelGold(r.lv[0]) - levelGold(r.lv[1]);
    lv = r.lv;
    part = r.part || part;
  } else if (i === 5 && d.lv && d.blue != null && d.red != null) {
    const turn = d.right ? -1 : 1;
    items = turn * (d.blue - d.red);
    level = turn * (sum(d.lv[0]) - sum(d.lv[1]));
    lv = d.lv.map(all);
    part = [...(d.part || part)];
    if (d.right) { lv.reverse(); part.reverse(); }
  } else return [];
  const less = partLoss(part[1]) - partLoss(part[0]);
  const bit = (name, n) => {
    const x = el(n > 0 ? 'me' : n < 0 ? 'foe' : 'e');
    x.textContent = `${name} ${n > 0 ? '+' : n < 0 ? '−' : ''}${Math.abs(Math.round(n))}`.trim();
    return x;
  };
  const y = i === 5 ? PLATE + 0.04 * S() : ROW0 + i * ROW + BELOW - 0.033 * S();
  const tip = el('why', at(y));
  tip.append(bit('Items', items), ...(less ? [el('op', null, '·'), bit('Components', less)] : []), el('op', null, '·'), bit('Level', level),
    el('op', null, `(${lv[0]} : ${lv[1]})`), el('op', null, '='), bit('', items + less + level));
  return [tip];
}
function point(p) {
  const hit = p && document.elementFromPoint(p.x * innerWidth, p.y * innerHeight);
  const on = hit && hit.closest('[data-why]');
  const now = on ? +on.dataset.why : null;
  if (now === hover) return;
  hover = now;
  if (last) render(last);
}

function render(d) {
  last = d;
  const raw = d;
  d = effective(d);
  // the whole look on the box: colours and metal by name, size and opacity as numbers
  box.dataset.colors = look.colors;
  box.dataset.frame = look.frame;
  box.classList.toggle('augs', !!d.augs);
  box.style.setProperty('--s', S());
  box.style.opacity = (+look.alpha || 100) / 100;
  // right: your team is the right column – the differences are yours minus theirs, turned to left minus right
  const mine = d.right ? 'r' : 'l', turn = d.right ? -1 : 1;
  const row = ROWS[look.row] || ROWS.pill, diff = DIFF[look.diff] || DIFF.strokes;
  const rows = (d.rows || []).slice(0, 5).flatMap((r, i) => {
    const mid = ROW0 + i * ROW;
    const parts = row(turn * r.diff, look.row === 'diamond' ? mid : mid + BELOW, mine);
    for (const x of parts) x.dataset.why = i;
    return parts;
  });
  // the two players of each row, the left column's and the right one's
  const items = (d.rows || []).slice(0, 5).map(r => (d.right ? [r.foe, r.own] : [r.own, r.foe]));
  const most = Math.max(0, ...items.flat().map(v => v || 0));
  const sides = items.flatMap(([l, r], i) => [...sideGold(l, 'l', ROW0 + i * ROW, mine, most), ...sideGold(r, 'r', ROW0 + i * ROW, mine, most)]);
  const total = d.gap != null ? d.gap : d.blue != null && d.red != null ? d.blue - d.red : turn * (d.total || 0);
  const sum = diff(total, PLATE, mine);
  for (const x of sum) x.dataset.why = 5;
  box.replaceChildren(...sides, ...rows, ...teams(d, mine), ...sum, ...(hover == null ? [] : breakdown(raw, hover)));
}
const setLook = l => { if (l) look = { ...look, ...l }; };

// the preview's scoreboard: League's own – its frame, the dragons' strip, the rings and the objectives'
// icons are cut from the game's own sheets, everything where the game puts it (measured 2026-12-12 on
// full-size captures of the user's Tab board, in game heights from the middle; user: "even more like a
// real one, the whole board"). On it made-up players with funny names on real champions with real
// spells, runes and old iconic items. CommunityDragon's pictures of a fixed patch, so they stay; one
// that doesn't load leaves a dark place.
const CD = 'https://raw.communitydragon.org/16.24/plugins/rcp-be-lol-game-data/global/default/';
const OLD_ITEM = CD + 'assets/items/icons2d/';
// the items: long gone classics, Heart of Gold and friends (user 2026-12-11: "old iconic items")
const OLD_ITEMS = [
  '3051_renewal_tunic_jade.png', '773096_philosophers_stone.png', '3128_deathfire_grasp.png',
  '3154_wrigglelantern.png', '3034_kenyus_kukri_jade.png', '3126_madreds_bloodrazor.png',
  '771111_spiritoftheelderlizard.png', '771110_spiritoftheancientgolem.png',
  '771112_spiritofthespectralwraith.png', '3512_zzrot_portal.png', 'jade/3160_feral_flare.png',
  '3178_ionicspark.png', '3138_leviathan.png', '3050_rallying_banner.png',
  '773052_emblem_of_valor.png', '2008_tome_of_combat_mastery.png', '773145_hextech_revolver.png',
  'jade/3144_bilgewater_cutlass.png', '773093_avarice_blade.png', '3005_atmas_impaler.png',
  '3023_wraith_collar.png', '3056_ohmwrecker_jade.png', '3060_banner_of_command.png',
  '3063_soul_shroud.png', '3114_malady.project_jade_16_18.png', '139_strygwyrs_reaver.png',
  '2049_ruby_ward.png', '3064_talismanofascension.png', '7110_moonflairspellblade.png',
  '7111_overlordsbloodmail.png', '3385_forge_wooglets_witchcap.png', '3146_hextechgunblade.png',
  '3041_mejais_soulstealer.png', '773035_last_whisper.png', '772049_sightstone.png',
  '771039_frozen_mallet.png', '3147_hauntingguise.png', '3069_shurelyas_firecrest.png',
  '3025_frozen_fist.png', 'jade/773073_stack_of_sunfire_capes.png', '2009_mini_pot.png',
  '773042_muramana_jade.png', '3083_warmog_the_living_armor.png', 'jade/3087_statikk_shiv.png',
  '3065_spirit_visage.png', '034_steel_shield.png', '773068_sunfire_cape.png',
  '773078_trinity_force.png',
];
const SPELL = { flash: 'summoner_flash', ignite: 'summonerignite', tp: 'summoner_teleport_new', smite: 'summoner_smite',
  heal: 'summoner_heal', exhaust: 'summoner_exhaust' };
const RUNE = { conq: 'precision/conqueror/conqueror', pta: 'precision/presstheattack/presstheattack',
  tempo: 'precision/lethaltempo/lethaltempotemp', electro: 'domination/electrocute/electrocute',
  harvest: 'domination/darkharvest/darkharvest', comet: 'sorcery/arcanecomet/arcanecomet',
  aery: 'sorcery/summonaery/summonaery', shock: 'resolve/veteranaftershock/veteranaftershock',
  first: 'inspiration/firststrike/firststrike' };
const TREE = { res: '7204_resolve', dom: '7200_domination', pre: '7201_precision', sor: '7202_sorcery', ins: '7203_whimsy' };
const TRINKET = { ward: '3340_class_t1_wardingtotem', lens: '3364_class_t1_oracleslens', far: '3363_class_t1_farsightalteration' };
// your team, then theirs: [name, champion, level, CS, K/D/A, spells, keystone, second tree, items,
// trinket, "me" or seconds dead]; the kills and deaths add up across the teams
const FAKE = [
  ['Sir Quackalot', 86, 14, 186, '4/2/6', ['flash', 'ignite'], 'conq', 'res', 6, 'ward'],
  ['Gankenstein', 36, 13, 152, '5/3/9', ['smite', 'flash'], 'conq', 'res', 5, 'lens'],
  ['Toastmancer', 63, 15, 214, '9/4/7', ['flash', 'tp'], 'harvest', 'sor', 6, 'ward', 'me'],
  ['Professor Pingspam', 74, 12, 198, '3/5/6', ['flash', 'heal'], 'comet', 'ins', 5, 'far', 21],
  ['Captain Kite', 40, 11, 31, '1/3/17', ['flash', 'exhaust'], 'aery', 'res', 4, 'lens'],
  ['Lord Feedwick', 17, 11, 140, '1/8/3', ['flash', 'ignite'], 'pta', 'dom', 4, 'ward'],
  ['Tiltasaurus', 11, 13, 160, '7/4/2', ['smite', 'flash'], 'tempo', 'dom', 6, 'lens'],
  ['Baron Bait', 105, 14, 175, '6/5/4', ['flash', 'ignite'], 'electro', 'sor', 5, 'ward'],
  ['Lagspike', 81, 12, 205, '3/4/5', ['flash', 'heal'], 'first', 'sor', 5, 'far'],
  ['Wardrobe', 412, 11, 28, '0/1/9', ['flash', 'ignite'], 'shock', 'ins', 4, 'lens'],
];
// where League puts each part, x of its middle (the name and items: their left edge), game heights
const SIDE = {
  l: { btn: -0.5115, sp: -0.476, rn: -0.452, face: -0.4115, cs: -0.338, kda: -0.2757, it: -0.226, count: [-0.4, -0.3067, -0.2127, -0.1345] },
  r: { btn: 0.5116, sp: 0.0213, rn: 0.0455, face: 0.0867, cs: 0.1618, kda: 0.2217, it: 0.2735, count: [0.372, 0.285, 0.2008, 0.099] },
};
const HALF = 0.531, SLOT = 0.0316;
// game heights per vh (the window is TALL game heights high)
const GH = TALL / 100;
// the game's own sheets [url, width, height], and the parts cut from them [x, y, width, height]
const UX = 'https://raw.communitydragon.org/16.24/game/assets/ux/';
const BOARD = [UX + 'scoreboard/scoreboardatlas.png', 2048, 512], DRAKES = [UX + 'srx/dragonuiprototype.png', 512, 512];
const PART = { frame: [6, 23, 1125, 453], own: [1145, 24, 505, 76], dead: [1145, 107, 505, 66], ring: [1461, 403, 60, 61],
  gemL: [1577, 475, 18, 18], gemR: [1605, 475, 18, 18], bag: [1796, 486, 13, 14],
  baron: [1728, 14, 48, 50], herald: [1779, 14, 50, 50], grubs: [1675, 14, 48, 50], tower: [1835, 14, 37, 50],
  cap: [10, 8, 60, 67], bar: [52, 8, 16, 67], soul: [95, 8, 124, 96], hole: [323, 28, 46, 46], link: [242, 28, 66, 46],
  soulIcon: [155, 189, 66, 66], cloud: [18, 262, 41, 41], mountain: [93, 262, 41, 41], infernal: [168, 262, 41, 41], ocean: [243, 262, 41, 41] };
// League draws the frame's sheet at this many game heights a pixel, the header's icons at half of it
const PX = 1.063 / 1125;
// Baron, Herald, grubs and towers of each team; the team behind has objective bounties under them
const OBJ = { l: [0, 1, 2, 5], r: [1, 0, 1, 4], bounty: ['1000', '600', '300', '500'] };
const SLAIN = { l: ['cloud', 'infernal'], r: ['mountain'] };
const BOUNTY = { 2: '700G', 6: '450G' };
// what some of the old items count on them
const STACKS = { '3041_mejais_soulstealer.png': 25, '2009_mini_pot.png': 3, '2049_ruby_ward.png': 2, '773042_muramana_jade.png': 7 };
const glyph = d => `<svg viewBox="0 0 12 12" fill="#b7a67a"><path d="${d}"/></svg>`;
const ICON = {
  // your own row: microphone and sound; everyone else's: report and chat
  mic: glyph('M4.5 1.5h3v5h-3zM2.500 5h1v2.500h5V5h1v3.500h-3V10h2v1h-5v-1h2V8.500h-3z'),
  sound: glyph('M1 4.200h2L6 1.800v8.400L3 7.800H1zM7.200 4h1v4h-1zM9.200 2.800h1v6.400h-1z'),
  bang: glyph('M5 1.500h2v5.800H5zM5 8.600h2v2H5z'),
  chat: glyph('M1.500 2h9v6H6.500L4 10.500V8H1.500z'),
  sword: '<svg viewBox="0 0 20 20" fill="#d6b56c" stroke="#2a1f0c" stroke-width=".8"><path d="M18 1.500 17 7.200 9.200 13.800 6.400 11 13 3z"/><path d="M4.600 9.400 10.800 15.600 9.400 17 7.400 15.600 4.200 18.600 1.600 16 4.600 12.800 3.200 10.800z"/></svg>',
};
function fakeBoard() {
  const b = el('');
  b.id = 'board';
  const v = g => (g / GH).toFixed(3) + 'vh';
  const put = (cls, x, y, text) => {
    const e = el('fk ' + cls, at(y), text);
    e.style.left = `calc(50% + ${v(x)})`;
    b.append(e);
    return e;
  };
  const pic = (e, url) => { e.style.setProperty('--pic', `url("${url}")`); return e; };
  // a part of one of the game's sheets, w × h game heights, centred on x and y
  const art = (name, sheet, x, y, w, h, cls = '') => {
    const [sx, sy, sw, sh] = PART[name];
    const e = put('art ' + cls, x, y);
    e.style.width = v(w);
    e.style.height = v(h);
    e.style.backgroundImage = `url("${sheet[0]}")`;
    e.style.backgroundSize = `${v(sheet[1] * w / sw)} ${v(sheet[2] * h / sh)}`;
    e.style.backgroundPosition = `${v(-sx * w / sw)} ${v(-sy * h / sh)}`;
    return e;
  };
  const box2 = (cls, x, y, w, h) => { const e = put(cls, x, y); e.style.width = v(w); e.style.height = v(h); return e; };

  // the dragons' strip above the board: its ends, the middle stretched, four places a side
  const capW = PART.cap[2] * PX, stripH = 67 * PX, stripY = 0.1628 + stripH / 2, end = 0.2727;
  art('bar', DRAKES, 0, stripY, 2 * (end - capW) + 0.002, stripH);
  art('cap', DRAKES, -end + capW / 2, stripY, capW, stripH);
  art('cap', DRAKES, end - capW / 2, stripY, capW, stripH, 'flip');
  for (const s of ['l', 'r']) {
    const sign = s === 'l' ? -1 : 1;
    for (let k = 0; k < 4; k++) {
      const x = sign * (0.0805 + k * 0.0508);
      // the place nearest the middle without a link, the others linked to it
      if (k === 0) art('hole', DRAKES, x, 0.1905, 46 * PX, 46 * PX);
      else art('link', DRAKES, x - sign * 10 * PX, 0.1905, 66 * PX, 46 * PX, s === 'l' ? 'flip' : '');
      if (SLAIN[s][k]) art(SLAIN[s][k], DRAKES, x, 0.1905, 0.0365, 0.0365);
    }
  }

  // the frame and its tints
  const H = PART.frame[3] * PX, TOP_EDGE = 0.2195, mid = TOP_EDGE + H / 2;
  box2('back', 0, mid, 2 * HALF - 0.008, H - 0.006);
  art('frame', BOARD, 0, mid, 1.063, H);
  box2('glow l', -0.1, mid + 0.031, 0.196, H - 0.076);
  box2('glow r', 0.1, mid + 0.031, 0.196, H - 0.076);
  art('soul', DRAKES, 0, 0.1925, 124 * PX, 96 * PX);
  art('soulIcon', DRAKES, 0, 0.1895, 0.052, 0.052);

  // the header: objectives and kills
  const HEAD = 0.2529;
  for (const s of ['l', 'r']) {
    ['baron', 'herald', 'grubs', 'tower'].forEach((o, k) => {
      const x = SIDE[s].count[k], half = PX * 0.5;
      art(o, BOARD, x, HEAD, PART[o][2] * half, PART[o][3] * half);
      put('count ' + (s === 'l' ? 'me' : 'foe'), x + 0.022, HEAD, String(OBJ[s][k]));
      if (s === 'r') {
        art('bag', BOARD, x - 0.004, HEAD + 0.0185, 0.0105, 0.0113);
        put('obj', x + 0.004, HEAD + 0.0185, OBJ.bounty[k]);
      }
    });
  }
  put('kill me', -0.0285, HEAD - 0.001, '22');
  put('kill foe', 0.0285, HEAD - 0.001, '17');
  put('sword', 0, HEAD - 0.001).innerHTML = ICON.sword;

  const player = (p, s, y, n) => {
    const [name, champ, lv, cs, kda, sp, key, tree, owned, trinket, extra] = p;
    const X = SIDE[s], dead = typeof extra === 'number', me = extra === 'me', low = y + 0.0027;
    const start = s === 'l' ? -HALF + 0.008 : 0.003;
    if (dead || me) art(dead ? 'dead' : 'own', BOARD, start + 0.2, y + 0.0032, 0.4, ROW - 0.002);
    put('btn', X.btn, low - 0.0126).innerHTML = me ? ICON.mic : ICON.bang;
    put('btn', X.btn, low + 0.0126).innerHTML = me ? ICON.sound : ICON.chat;
    sp.forEach((x, k) => pic(put('spell', X.sp, low + (k ? 0.0126 : -0.0126)), CD + 'data/spells/icons2d/' + SPELL[x] + '.png'));
    pic(put('rune', X.rn, low - 0.0126), CD + 'v1/perk-images/styles/' + RUNE[key] + '.png');
    pic(put('rune tree', X.rn, low + 0.0126), CD + 'v1/perk-images/styles/' + TREE[tree] + '.png');
    pic(put('face' + (dead ? ' gone' : ''), X.face, y), CD + 'v1/champion-icons/' + champ + '.png');
    art('ring', BOARD, X.face, y + 0.0032, 60 * 0.00092, 61 * 0.00092);
    art(s === 'l' ? 'gemL' : 'gemR', BOARD, X.face - 0.0172, y + 0.021, 0.0155, 0.0155);
    // the seconds till back, over the greyed face (beside it, not in it: the grey would take its red)
    if (dead) put('respawn', X.face, y, String(extra));
    put('lv', X.face + 0.0187, y + 0.0212, String(lv));
    put('cs', X.cs, y + 0.0035, String(cs));
    put('kda', X.kda, y + 0.0035, kda);
    if (BOUNTY[n]) {
      art('bag', BOARD, X.kda - 0.0235, y - 0.0172, 0.0105, 0.0113);
      put('bounty', X.kda - 0.0155, y - 0.0172, BOUNTY[n]);
    }
    put('name' + (me ? ' me' : dead ? ' gone' : ''), X.it, y - 0.0198, name);
    // the six slots, the ones bought first (7 apart in the list: nobody has one twice), then the trinket
    for (let k = 0; k < 7; k++) {
      const x = X.it + k * SLOT, it = put('item', x, y + 0.0071);
      const file = k === 6 ? TRINKET[trinket] + '.png' : k < owned ? OLD_ITEMS[((n * 6 + k) * 7) % OLD_ITEMS.length] : null;
      if (file) pic(it, OLD_ITEM + file); else it.classList.add('none');
      const many = k === 6 ? (trinket === 'ward' ? n % 2 + 1 : null) : STACKS[file];
      if (many != null) put('stack', x + SLOT - 0.0024, y + 0.0155, String(many));
    }
  };
  for (let i = 0; i < 5; i++) {
    player(FAKE[i], 'l', ROW0 + i * ROW, i);
    player(FAKE[i + 5], 'r', ROW0 + i * ROW, i + 5);
  }
  // both at the game's one scale (overlay.html #stage)
  const stage = el('');
  stage.id = 'stage';
  box.replaceWith(stage);
  stage.append(b, box);
}

if (PREVIEW) {
  // Settings › In-game overlay: a made-up board with sample numbers (each side's players add up)
  const SAMPLE = [[13125, 11500], [10050, 11050], [14300, 14000], [10450, 11500], [9500, 9150]];
  document.body.classList.add('preview');
  fakeBoard();
  box.classList.add('on');
  window.preview = l => { look = { ...DEFAULT, ...l }; render({ blue: 57425, red: 57200, right: false, lv: [FAKE.slice(0, 5), FAKE.slice(5)].map(l => l.map(p => p[2])),
    rows: SAMPLE.map(([own, foe], i) => ({ diff: own - foe, own, foe, lv: [FAKE[i][2], FAKE[i + 5][2]] })) }); };
  window.preview();
  addEventListener('mousemove', e => point({ x: e.clientX / innerWidth, y: e.clientY / innerHeight }));
  document.documentElement.addEventListener('mouseleave', () => point(null));
} else {
  window.__TAURI__.event.listen('overlay', e => {
    const p = e.payload || {};
    setLook(p.look);
    if (p.show && p.d) render(p.d);
    box.classList.toggle('on', !!p.show);
  });
  window.__TAURI__.event.listen('overlay-hover', e => point(e.payload));
  // another look picked in the settings: drawn again at once
  window.__TAURI__.event.listen('overlay-look', e => { setLook(e.payload); if (last) render(last); });
}
