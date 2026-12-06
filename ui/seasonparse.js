// Earlier ranked seasons typed in or pasted – one per line ("2023 Solo Gold II 54W 50L",
// "S2024-1 Flex Platin 3 20-18", "S9 Diamond 4 50 LP") or straight from op.gg's season table, where
// each season takes three lines (season, tier, LP: "S2024 S3", "Platin 4", "54").
// → { entries: [{ season, queue, tier, division, lp, wins, losses }], bad: [line numbers] }.
// Tier names in English, German, French, Spanish and Portuguese, short forms too. No DOM; window and tests.
(function (root) {
  const TIERS = [
    ['GRANDMASTER', ['grandmaster', 'großmeister', 'grossmeister', 'gm', 'grand maître', 'grand maitre', 'gran maestro', 'grão-mestre', 'grao-mestre']],
    ['CHALLENGER', ['challenger', 'herausforderer', 'chall', 'aspirante', 'desafiante']],
    ['MASTER', ['master', 'meister', 'maître', 'maitre', 'maestro', 'mestre']],
    ['DIAMOND', ['diamond', 'diamant', 'diamante', 'dia']],
    ['EMERALD', ['emerald', 'smaragd', 'émeraude', 'emeraude', 'esmeralda', 'eme']],
    ['PLATINUM', ['platinum', 'platin', 'platine', 'platino', 'platina', 'plat']],
    ['GOLD', ['gold', 'oro', 'ouro']],
    ['SILVER', ['silver', 'silber', 'argent', 'plata', 'prata']],
    ['BRONZE', ['bronze', 'bronce']],
    ['IRON', ['iron', 'eisen', 'fer', 'hierro', 'ferro']],
  ];
  const APEX = ['MASTER', 'GRANDMASTER', 'CHALLENGER'];
  const ROMAN = { 1: 'I', 2: 'II', 3: 'III', 4: 'IV', 5: 'V', i: 'I', ii: 'II', iii: 'III', iv: 'IV', v: 'V' };
  // a word on its own (letters with accents count as letters)
  const word = names => `(?<![\\p{L}])(${names.join('|')})(?![\\p{L}])`;
  const TIER_RE = TIERS.map(([id, names]) => [id, new RegExp(word(names) + '\\s*(iv|iii|ii|i|v|[1-5])?(?![\\p{L}\\d])', 'u')]);
  // the season at the start: 2023, S2023, S2024-1, "S2024 S3", 2024 split 2, S9
  const SEASON_RE = /^(?:s(?:eason|aison)?\s?)?(\d{4})(?:\s?[-./]?\s?(?:split\s?|s)?([1-3])(?!\d))?(?![\d\p{L}])|^(?:s(?:eason|aison)?\s?)?(\d{1,2})(?![\d\p{L}])/u;
  const MAX = 5000;

  const clean = line => String(line).toLowerCase().replace(/[;,|\t]/g, ' ').replace(/\s+/g, ' ').trim();
  function seasonOf(s) {
    const m = SEASON_RE.exec(s);
    if (!m) return null;
    return { season: m[1] ? (m[2] ? `${m[1]}-${m[2]}` : m[1]) : 'S' + Number(m[3]), rest: s.slice(m[0].length) };
  }
  function tierOf(s) {
    for (const [id, re] of TIER_RE) {
      const t = re.exec(s);
      if (t) return { tier: id, division: APEX.includes(id) ? '' : ROMAN[t[2]] || '', rest: s.slice(0, t.index) + ' ' + s.slice(t.index + t[0].length) };
    }
    return null;
  }
  // only a number (LP, op.gg's third line), maybe with "LP"
  const lpOnly = s => /^\d+\s?(lp)?$/.test(s);

  function parseLine(line) {
    const s0 = clean(line);
    if (!s0) return null;
    const se = seasonOf(s0);
    if (!se) return { error: true };
    let s = se.rest;
    const queue = /\bflex\b/.test(s) ? 'flex' : 'solo';
    s = s.replace(/\b(flex|solo\/duo|solo|duo|ranked)\b/g, ' ');
    const ti = tierOf(s);
    if (ti) s = ti.rest;
    // LP: "54 LP", or one bare number; wins and losses: "54W 50L", "54S 50N", "54-50", "54/50", "54 50"
    let lp = null, wins = null, losses = null;
    const l = /(\d+)\s?lp\b/.exec(s);
    if (l) { lp = Number(l[1]); s = s.slice(0, l.index) + ' ' + s.slice(l.index + l[0].length); }
    const w = /(\d+)\s?[wsv]\b/.exec(s), d = /(\d+)\s?[ln]\b/.exec(s);
    const n = s.match(/\d+/g) || [];
    if (w || d) { wins = w ? Number(w[1]) : null; losses = d ? Number(d[1]) : null; }
    else if (n.length >= 2) { wins = Number(n[0]); losses = Number(n[1]); }
    else if (n.length === 1 && lp == null) lp = Number(n[0]);
    if (!ti && wins == null && lp == null) return { error: true };
    if ([lp, wins, losses].some(x => x != null && x > MAX)) return { error: true };
    return { season: se.season, queue, tier: ti ? ti.tier : '', division: ti ? ti.division : '', lp, wins, losses };
  }

  // Lines belong together when a season stands alone and its tier follows, or a tier is followed by
  // nothing but its LP – the way op.gg's table comes out when copied.
  function parseSeasons(text) {
    const recs = [];
    let cur = null;
    String(text || '').split(/\r?\n/).forEach((line, i) => {
      const s = clean(line);
      if (!s) return;
      if (cur) {
        const head = parseLine(cur.text);
        const seasonOnly = head && head.error && seasonOf(clean(cur.text)) && !seasonOf(clean(cur.text)).rest.trim();
        const noNumber = head && !head.error && head.tier && head.lp == null && head.wins == null;
        if ((seasonOnly && !seasonOf(s) && tierOf(s)) || (noNumber && lpOnly(s))) { cur.text += ' ' + (lpOnly(s) && !/lp$/.test(s) ? s + ' lp' : s); return; }
      }
      // a heading before the first season ("Season Tier LP") is no season
      if (!recs.length && !seasonOf(s) && !/\d/.test(s)) return;
      cur = { line: i + 1, text: s };
      recs.push(cur);
    });
    const entries = [], bad = [];
    for (const r of recs) {
      const e = parseLine(r.text);
      if (!e || e.error) bad.push(r.line); else entries.push(e);
    }
    return { entries, bad };
  }

  // the season as op.gg writes it: S2024 S3, S2025, S9
  const label = season => {
    const m = /^(\d{4})(?:-(\d))?$/.exec(season);
    return m ? `S${m[1]}${m[2] ? ' S' + m[2] : ''}` : season;
  };
  // for sorting, newest first: S9 is 2019, S2024 S3 comes after S2024 S2
  const order = season => {
    const m = /^(\d{4})(?:-(\d))?$/.exec(season);
    if (m) return Number(m[1]) + (m[2] ? Number(m[2]) / 10 : 0.05);
    const s = /^S(\d{1,2})$/.exec(season);
    return s ? 2010 + Number(s[1]) + 0.05 : 0;
  };
  // one entry back as a line (for editing) – parsed again it gives the same
  const lineOf = e => [label(e.season), e.queue === 'flex' ? 'Flex' : 'Solo', e.tier ? e.tier.charAt(0) + e.tier.slice(1).toLowerCase() : '', e.division,
    e.lp != null ? e.lp + ' LP' : '', e.wins != null ? e.wins + 'W' : '', e.losses != null ? e.losses + 'L' : ''].filter(Boolean).join(' ');

  const api = { parseSeasons, parseLine, lineOf, label, order };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.SeasonParse = api;
})(typeof window !== 'undefined' ? window : this);
