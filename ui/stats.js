// Every key figure, computed in exactly one place – match history, overview, live, tags and the
// profile all use these functions. No DOM; shared by the window and the tests.
//
// Rules:
// - KDA = (K + A) / max(1, D), over sums when it's about several games; "Ø K / D / A" are three means.
// - Missing ≠ 0: a value that can't be known is null and left out of averages, never counted as 0.
// - Weighted: totals over games, never means of win rates.
// - Remakes (game shorter than 5 minutes) count nowhere.
// - One game, two own accounts: counted once for "games" (byGame), every participation counts for
//   performance (byParticipation). Each function says which one it uses.
(function (root) {
  const REMAKE_SEC = 300;
  const ARAM_QUEUES = [450, 2400, 3220, 3270, 720];
  const RANKED_QUEUES = [420, 440];

  // win rate in whole percent (from wins and games); null without games
  const winPct = (w, n) => (n ? Math.round((100 * w) / n) : null);

  // ---------- one game ----------
  // games on another map than Summoner's Rift (ARAM's Howling Abyss, Arena, Swarm): their places mean
  // nothing on the Rift's map – ARAM's one lane would count as mid lane
  // Arena: the queues of its seasons (1700/1710 two-player teams, 1740/1750 since 2026: six teams of
  // three) – and its game mode CHERRY, so a new queue is Arena too
  const ARENA_QUEUES = [1700, 1710, 1740, 1750];
  const isArena = g => ARENA_QUEUES.includes(Number(g.q)) || g.mode === 'CHERRY';
  const OFF_RIFT = [...ARAM_QUEUES, ...ARENA_QUEUES, 1810, 1820, 1830, 1840];
  const OFF_MODES = ['ARAM', 'CHERRY', 'KIWI', 'STRAWBERRY'];
  const offRift = g => OFF_RIFT.includes(Number(g.q)) || OFF_MODES.includes(g.mode);
  const isRemake = g => !!g.remake || (g.dur != null && g.dur < REMAKE_SEC);
  const minutes = g => Math.max(1, (g.dur || 0) / 60);
  const kda = (k, d, a) => (k + a) / Math.max(1, d);
  const perfect = p => p.d === 0;                       // 0 deaths: shown as "Perfect"
  const team = (g, p) => g.players.filter(o => o.team === p.team);
  // kills of the player's team; null when no player has a kill count
  // (a "lite" game from a match list holds only some players: nothing about the team)
  function teamKills(g, p) {
    if (g.lite) return null;
    const t = team(g, p).filter(o => Number.isFinite(o.k));
    return t.length ? t.reduce((s, o) => s + o.k, 0) : null;
  }
  // kill participation 0..1; null when the team had no kill (can't tell)
  function kp(g, p) {
    const tk = teamKills(g, p);
    return tk ? (p.k + p.a) / tk : null;
  }
  const csMin = (g, p) => (p.cs || 0) / minutes(g);
  const dmgMin = (g, p) => (p.dmg || 0) / minutes(g);
  const visMin = (g, p) => (Number.isFinite(p.vis) ? p.vis / minutes(g) : null);
  // share of the team's damage to champions 0..1; null without team damage
  function dmgShare(g, p) {
    if (g.lite) return null;
    const sum = team(g, p).reduce((s, o) => s + (o.dmg || 0), 0);
    return sum ? (p.dmg || 0) / sum : null;
  }
  // every figure of one player in one game
  function perGame(g, p) {
    return { k: p.k, d: p.d, a: p.a, kda: kda(p.k, p.d, p.a), perfect: perfect(p), kp: kp(g, p), csMin: csMin(g, p),
      dmgMin: dmgMin(g, p), visMin: visMin(g, p), dmgShare: dmgShare(g, p), win: !!p.win, mins: minutes(g) };
  }

  // ---------- positions ----------
  const POSITIONS = ['top', 'jungle', 'mid', 'bot', 'support'];
  // support items (World Atlas line and the older ones) – their owner was the support
  const SUPPORT_ITEMS = new Set([3850, 3851, 3853, 3854, 3855, 3857, 3858, 3859, 3860, 3862, 3863, 3864, 3865, 3866, 3867, 3869, 3870, 3871, 3876, 3877]);
  // tier-3 boots: the mid lane quest's reward (299 of 300 Spellslinger's Shoes in 1,200 ranked teams
  // were in the mid slot) – their owner was mid
  const MID_QUEST_BOOTS = new Set([3168, 3170, 3171, 3172, 3173, 3174, 3175, 3176]);
  // queues with positions picked before the game: the client lists each team in that order – top,
  // jungle, mid, bot, support (normal draft, Solo/Duo, Flex, Quickplay, Clash)
  const ORDERED_QUEUES = new Set([400, 420, 440, 490, 700, 710]);
  // The role quest's item ("rq": the match's roleBoundItem) tells the position for certain: every
  // role has quest items of its own (in progress, done, reward – CommunityDragon's item list); a
  // finished bot quest puts the boots there, a finished support quest the Control Ward.
  const RQ_ROLE = new Map([
    ...[1090, 1200, 1220, 1221, 1222].map(i => [i, 'top']),
    ...[1094, 1204, 1205, 1209, 1210, 1211].map(i => [i, 'jungle']),
    ...[1091, 1201, 1206].map(i => [i, 'mid']),
    ...[1092, 1202, 1207].map(i => [i, 'bot']),
    ...[1093, 1203, 1208, 2055].map(i => [i, 'support']),
  ]);
  const BOOTS = new Set([1001, 3005, 3006, 3009, 3010, 3013, 3020, 3047, 3111, 3117, 3158, ...MID_QUEST_BOOTS]);
  // the position a player's role quest item says, or null (none stored, or one not known yet)
  const rqRole = p => (!p || !p.rq ? null : RQ_ROLE.get(p.rq) || (BOOTS.has(p.rq) ? 'bot' : null));
  const roleCache = new WeakMap();
  // the position of every player of a Summoner's Rift game, or null. Riot's old guess from the
  // timeline ("pos" in a stored game) matched only one team in five (the top player often "jungle",
  // the mid player "top"), so each team gets the best of all 120 arrangements: Smite = jungle, a
  // support item = support, tier-3 boots (mid quest) = mid, the team's order in a draft queue, Riot's
  // guess (trusted only from the end-of-game screen: its server-side position), fewest CS = support,
  // Teleport = top, Heal / Barrier = bot, Exhaust = support.
  function roles(g) {
    if (roleCache.has(g)) return roleCache.get(g);
    let out = null;
    if (g.mode === 'CLASSIC' && g.players && g.players.length === 10) {
      out = new Map();
      for (const team of new Set(g.players.map(p => p.team))) {
        const ps = g.players.filter(p => p.team === team);
        if (ps.length !== 5) { out = null; break; }
        const minCs = Math.min(...ps.map(p => p.cs || 0));
        const ordered = ORDERED_QUEUES.has(Number(g.q));
        const posW = g.eog ? 6 : 2;
        const fit = (p, r, i) => {
          const sp = p.spells || [];
          const smite = sp.includes(11), sup = (p.items || []).some(i => SUPPORT_ITEMS.has(i));
          const boots = (p.items || []).some(i => MID_QUEST_BOOTS.has(i));
          // the role quest's item: certain – it outweighs every other sign
          const rq = rqRole(p);
          if (rq) return rq === r ? 100 : -100;
          let s = p.pos === r ? posW : 0;
          if (ordered && POSITIONS[i] === r) s += 6;
          if (r === 'mid') s += boots ? 8 : 0; else if (boots) s -= 4;
          if (r === 'jungle') s += smite ? 12 : -8; else if (smite) s -= 8;
          if (r === 'support') s += (sup ? 10 : 0) + ((p.cs || 0) === minCs ? 3 : 0) + (sp.includes(3) ? 1 : 0); else if (sup) s -= 6;
          if (r === 'top' && sp.includes(12)) s += 1;
          if (r === 'bot' && (sp.includes(7) || sp.includes(21))) s += 1;
          return s;
        };
        const f = ps.map((p, i) => POSITIONS.map(r => fit(p, r, i)));
        let best = null, bestS = -Infinity;
        const walk = (i, used, perm, s) => {
          if (i === 5) { if (s > bestS) { bestS = s; best = perm.slice(); } return; }
          for (let r = 0; r < 5; r++) if (!(used & (1 << r))) { perm.push(r); walk(i + 1, used | (1 << r), perm, s + f[i][r]); perm.pop(); }
        };
        walk(0, 0, [], 0);
        ps.forEach((p, i) => out.set(p, POSITIONS[best[i]]));
      }
    }
    roleCache.set(g, out);
    return out;
  }
  // one player's position, or null (ARAM, Arena, games without all ten players)
  // a lite game: Smite = jungle, a support item = support, tier-3 boots = mid, else Riot's own guess –
  // the rest of the team isn't known
  function liteRole(g, p) {
    if (g.mode !== 'CLASSIC') return null;
    if (rqRole(p)) return rqRole(p);
    const items = p.items || [];
    if ((p.spells || []).includes(11)) return 'jungle';
    if (items.some(i => SUPPORT_ITEMS.has(i))) return 'support';
    if (items.some(i => MID_QUEST_BOOTS.has(i))) return 'mid';
    return p.pos || null;
  }
  const role = (g, p) => { if (g.lite) return liteRole(g, p); const r = roles(g); return (r && r.get(p)) || null; };

  // the lane opponent: the enemy on the same position (null when positions aren't known)
  function laneOpponent(g, p) {
    if (g.lite) return null;
    const r = roles(g), mine = r && r.get(p);
    return mine ? g.players.find(o => o.team !== p.team && r.get(o) === mine) || null : null;
  }
  // the lead of p over the lane opponent at minute m in a series per minute; null if unknown
  function laneDiffAt(g, p, s, m) {
    const o = laneOpponent(g, p);
    if (!o) return null;
    const a = val(s, m, g.players.indexOf(p)), b = val(s, m, g.players.indexOf(o));
    return Number.isFinite(a) && Number.isFinite(b) ? a - b : null;
  }
  // gold lead over the lane opponent at minute m (stored gold per minute); null if unknown
  const goldDiffAt = (g, p, m = 15) => laneDiffAt(g, p, g.gold, m);
  // XP lead over the lane opponent at minute m (game format 6: "xp" per minute); null if unknown
  const xpDiffAt = (g, p, m = 15) => laneDiffAt(g, p, g.xp, m);
  // the own team's gold lead at minute m (all five together); null if unknown
  function teamGoldDiffAt(g, p, m = 15) {
    if (!(m >= 0 && m < mins(g.gold))) return null;
    let d = 0;
    g.players.forEach((o, j) => { const v = val(g.gold, m, j); if (Number.isFinite(v)) d += o.team === p.team ? v : -v; });
    return d;
  }
  // Summoner's Rift in hundreds of units (0–148; blue base bottom left, red top right): where a
  // place is – 'top' | 'mid' | 'bot' (lanes), 'river', 'base', or 'jungle100' / 'jungle200' (the
  // jungle on the blue / red side of the river)
  function zone(x, y) {
    if ((x < 45 && y < 45) || (x > 103 && y > 103)) return 'base';
    if ((x < 22 && y > 45) || (y > 126 && x < 103) || (x < 35 && y > 113)) return 'top';
    if ((y < 22 && x > 45) || (x > 126 && y < 103) || (x > 113 && y < 35)) return 'bot';
    if (Math.abs(x - y) < 12) return 'mid';
    if (Math.abs(x + y - 148) < 10) return 'river';
    return x + y < 148 ? 'jungle100' : 'jungle200';
  }
  // where player i stood at second s (game format 6: "at" per minute, in between interpolated)
  function placeAt(g, i, s) {
    if (!g.at) return null;
    const m = Math.floor(s / 60), a = posAt(g, m, i), b = posAt(g, m + 1, i);
    if (!a) return b || null;
    if (!b) return a;
    const f = s / 60 - m;
    return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
  }

  // ---------- the window's store: games packed small ----------
  // The window keeps every loaded game (the Overview counts them all). As stored, a game's timeline
  // is thousands of tiny arrays – per minute ten places [x, y] ("at") and ten values each of gold,
  // XP, CS and jungle CS ("gold", "xp", "csm", "jcs"), and every kill as [second, killer, victim,
  // [assists], x, y] – most of the window's memory. packGame puts each of them into one typed array;
  // the readers below (posAt, mins / val / col, hasKills / eachKill / countKills) take both forms, so
  // a game straight from the store (or from a test) reads exactly the same. Only whole numbers are
  // packed: anything else stays as it is. Riot IDs repeated in hundreds of games are one string each.
  // Nothing is sent back. Returns the game (changed in place).
  const NO16 = -32768, NO32 = -2147483648;
  const names = new Map();
  const intern = s => { if (typeof s !== 'string') return s; const o = names.get(s); if (o !== undefined) return o; names.set(s, s); return s; };
  const whole = v => Number.isInteger(v) && v > NO32 && v <= 2147483647;
  const small = v => v > NO16 && v <= 32767;
  // per minute ten places [x, y] → { m, n, d: Int16Array (x, y per player and minute) }; null: as it is
  function packPlaces(a, n) {
    if (!Array.isArray(a) || !a.length || !n) return null;
    const d = new Int16Array(a.length * n * 2).fill(NO16);
    for (let m = 0; m < a.length; m++) {
      const f = a[m];
      if (f == null) continue;
      if (!Array.isArray(f)) return null;
      for (let i = 0; i < f.length; i++) {
        const p = f[i];
        if (!p) continue;
        if (i >= n || !whole(p[0]) || !whole(p[1]) || !small(p[0]) || !small(p[1])) return null;
        d[(m * n + i) * 2] = p[0]; d[(m * n + i) * 2 + 1] = p[1];
      }
    }
    return { m: a.length, n, d };
  }
  // per minute one value per player → { m, n, d: Int16Array or Int32Array, no: its "not known" };
  // null: as it is (a minute that isn't a list, a value that isn't a whole number)
  function packSeries(a, n) {
    if (!Array.isArray(a) || !a.length || !n) return null;
    let fits16 = true;
    for (const f of a) {
      if (!Array.isArray(f) || f.length > n) return null;
      for (const v of f) {
        if (v == null) continue;
        if (!whole(v)) return null;
        if (!small(v)) fits16 = false;
      }
    }
    const no = fits16 ? NO16 : NO32;
    const d = new (fits16 ? Int16Array : Int32Array)(a.length * n).fill(no);
    a.forEach((f, m) => f.forEach((v, i) => { if (v != null) d[m * n + i] = v; }));
    return { m: a.length, n, d, no };
  }
  // every kill → { n, d: Int16Array or Int32Array (second, killer, victim, the assists as bits, x, y),
  // no: "no place" }; null: as it is (more players than bits, a figure that isn't a whole number)
  const KW = 6;
  function packKills(a, n) {
    if (!Array.isArray(a) || n > 31) return null;
    const rows = [];
    let fits16 = true;
    for (const k of a) {
      if (!Array.isArray(k) || (k.length !== 4 && k.length !== 6)) return null;
      if (!whole(k[0]) || !whole(k[1]) || !whole(k[2]) || k[1] >= n || k[2] >= n) return null;
      const help = k[3] == null ? [] : k[3];
      if (!Array.isArray(help)) return null;
      let bits = 0;
      for (const h of help) {
        if (!Number.isInteger(h) || h < 0 || h >= n || bits & (1 << h)) return null;
        bits |= 1 << h;
      }
      const place = k.length > 5;
      if (place && (!whole(k[4]) || !whole(k[5]))) return null;
      const row = [k[0], k[1], k[2], bits, place ? k[4] : null, place ? k[5] : null];
      if (row.some(v => v != null && !small(v))) fits16 = false;
      rows.push(row);
    }
    const no = fits16 ? NO16 : NO32;
    const d = new (fits16 ? Int16Array : Int32Array)(rows.length * KW);
    rows.forEach((r, j) => r.forEach((v, c) => { d[j * KW + c] = v == null ? no : v; }));
    return { n: rows.length, d, no };
  }
  function packGame(g) {
    if (!g || g.packed) return g;
    const n = g.players ? g.players.length : 0;
    const at = packPlaces(g.at, n);
    if (at) g.at = at;
    for (const key of ['gold', 'xp', 'csm', 'jcs']) { const s = packSeries(g[key], n); if (s) g[key] = s; }
    const kills = packKills(g.kills, n);
    if (kills) g.kills = kills;
    for (const p of g.players || []) { p.puuid = intern(p.puuid); p.name = intern(p.name); p.tag = intern(p.tag); }
    Object.defineProperty(g, 'packed', { value: true });
    return g;
  }
  // the place [x, y] of player i at minute m (null: not known) – stored or packed form
  function posAt(g, m, i) {
    const a = g && g.at;
    if (!a) return null;
    if (Array.isArray(a)) return (a[m] && a[m][i]) || null;
    if (m < 0 || m >= a.m || i < 0 || i >= a.n) return null;
    const o = (m * a.n + i) * 2;
    return a.d[o] === NO16 ? null : [a.d[o], a.d[o + 1]];
  }
  // a series per minute (g.gold, g.xp, g.csm, g.jcs) – stored or packed form:
  // its number of minutes (0: none) …
  const mins = s => (!s ? 0 : Array.isArray(s) ? s.length : s.m);
  // … player i's value at minute m (null: not known, also past the end) …
  function val(s, m, i) {
    if (!s) return null;
    if (Array.isArray(s)) { const f = s[m]; const v = f ? f[i] : null; return v == null ? null : v; }
    if (m < 0 || m >= s.m || i < 0 || i >= s.n) return null;
    const v = s.d[m * s.n + i];
    return v === s.no ? null : v;
  }
  // … and player i's values over the game, minute 0 … the end (null: not known)
  const col = (s, i) => Array.from({ length: mins(s) }, (_, m) => val(s, m, i));

  // ---------- the kills (game format 4: "kills" [second, killer, victim, [assists]], since 6 + x, y) ----------
  const hasKills = g => !!(g && g.kills && (Array.isArray(g.kills) || g.kills.d));
  // f(second, killer, victim, help, x, y) for every kill in order – killer / victim -1: no champion
  // (a tower); help: the assists as bits (helped(help, i), nHelp(help)); x, y null: no place. f
  // returning true stops; eachKill then returns true.
  function eachKill(g, f) {
    if (!hasKills(g)) return false;
    const a = g.kills;
    if (Array.isArray(a)) {
      for (const k of a) {
        let bits = 0;
        for (const h of k[3] || []) bits |= 1 << h;
        const place = k.length > 5;
        if (f(k[0], k[1], k[2], bits, place ? k[4] : null, place ? k[5] : null) === true) return true;
      }
      return false;
    }
    const d = a.d, no = a.no;
    for (let o = 0; o < d.length; o += KW) {
      const place = d[o + 4] !== no;
      if (f(d[o], d[o + 1], d[o + 2], d[o + 3], place ? d[o + 4] : null, place ? d[o + 5] : null) === true) return true;
    }
    return false;
  }
  // how many kills f says yes to; whether any one does
  function countKills(g, f) { let c = 0; eachKill(g, (...k) => { if (f(...k)) c++; }); return c; }
  const someKill = (g, f) => eachKill(g, (...k) => !!f(...k));
  const helped = (help, i) => i >= 0 && i < 31 && ((help >>> i) & 1) === 1;
  function nHelp(help) { let c = 0; for (let h = help; h; h &= h - 1) c++; return c; }
  // the game's first champion kill: { s, by, victim, help } or null
  function firstKill(g) {
    let r = null;
    eachKill(g, (s, by, victim, help) => { if (victim >= 0) { r = { s, by, victim, help }; return true; } return false; });
    return r;
  }

  // ---------- timeline (game format 4: "csm", "kills", "w1", "drake1") ----------
  const pIdx = (g, p) => g.players.indexOf(p);
  // CS of player i at minute m; null when the game has no such minute
  const csAt = (g, i, m) => val(g.csm, m, i);
  // solo kill: a kill on a champion without any assist, by a champion
  const soloKills = (g, p) => { const i = pIdx(g, p); return countKills(g, (s, by, v, h) => by === i && v >= 0 && !h); };
  // solo death: killed by one enemy champion without assists; gank death: with at least one assist
  const soloDeaths = (g, p) => { const i = pIdx(g, p); return countKills(g, (s, by, v, h) => v === i && by >= 0 && !h); };
  const deathsBefore = (g, p, sec) => { const i = pIdx(g, p); return countKills(g, (s, by, v) => v === i && s < sec); };
  const gankDeathsBefore = (g, p, sec) => { const i = pIdx(g, p); return countKills(g, (s, by, v, h) => v === i && s < sec && h !== 0); };
  // kills and assists before a time; the first own kill
  const takedownsBefore = (g, p, sec) => { const i = pIdx(g, p); return countKills(g, (s, by, v, h) => s < sec && (by === i || helped(h, i))); };
  const killBefore = (g, p, sec) => { const i = pIdx(g, p); return someKill(g, (s, by) => by === i && s < sec); };
  // farm share from minute a to b: own CS ÷ the team's CS in that time; null if not known
  function farmShare(g, p, a, b) {
    const i = pIdx(g, p);
    const mine = csAt(g, i, b) != null && csAt(g, i, a) != null ? csAt(g, i, b) - csAt(g, i, a) : null;
    const team = g.players.reduce((s, o, j) => (o.team === p.team && csAt(g, j, b) != null ? s + csAt(g, j, b) - (csAt(g, j, a) || 0) : s), 0);
    return mine != null && team > 0 ? mine / team : null;
  }
  // a successful gank (jungle): a kill before 14:00 the jungler took part in, on an enemy laner
  function gankedBefore(g, p, sec = 840) {
    const i = pIdx(g, p);
    return someKill(g, (s, by, victim, h) => {
      const v = victim >= 0 ? g.players[victim] : null;
      const r = v && role(g, v);
      return s < sec && (by === i || helped(h, i)) && v && v.team !== p.team && r && r !== 'jungle';
    });
  }

  // ---------- which player rows count ----------
  // the own player of a game: its first own account (a game counts once)
  const me = g => g.players.find(p => p.puuid === (g.owners || [])[0]) || g.players[0];
  // each game once, with its first own account; remakes out
  const byGame = games => games.filter(g => !isRemake(g)).map(g => ({ g, p: me(g) })).filter(x => x.p);
  // every own account's part in every game (two own accounts in one game = two rows); remakes out
  function byParticipation(games, own) {
    const out = [];
    for (const g of games) {
      if (isRemake(g)) continue;
      const mine = own ? new Set(own) : new Set(g.owners || []);
      for (const p of g.players) if (mine.has(p.puuid)) out.push({ g, p });
    }
    return out;
  }
  // games counted once (for "how many games"), however many own accounts played them
  const uniqueGames = rows => new Set(rows.map(x => x.g.id)).size;

  // ---------- many games ----------
  // rows: [{ g, p }] from byGame / byParticipation. Means over the rows; KDA over the sums;
  // a figure some games can't tell (vision, KP) is averaged over the games that can, with its count.
  function aggregate(rows) {
    const n = rows.length;
    if (!n) return null;
    const sum = f => rows.reduce((s, x) => s + f(x), 0);
    const known = f => {
      const v = rows.map(x => f(x.g, x.p)).filter(x => x != null && Number.isFinite(x));
      return { avg: v.length ? v.reduce((s, x) => s + x, 0) / v.length : null, n: v.length };
    };
    const k = sum(x => x.p.k), d = sum(x => x.p.d), a = sum(x => x.p.a), wins = sum(x => (x.p.win ? 1 : 0));
    const kpv = known(kp), vis = known(visMin), share = known(dmgShare);
    return {
      n, games: uniqueGames(rows), wins, losses: n - wins, winrate: wins / n,
      k, d, a, avg: { k: k / n, d: d / n, a: a / n },
      kda: kda(k, d, a), perfect: d === 0,
      csMin: sum(x => csMin(x.g, x.p)) / n,
      dmgMin: sum(x => dmgMin(x.g, x.p)) / n,
      dmg: sum(x => x.p.dmg || 0) / n,
      visMin: vis.avg, visN: vis.n,
      kp: kpv.avg, kpN: kpv.n,
      dmgShare: share.avg, dmgShareN: share.n,
      secs: sum(x => x.g.dur || 0),
      cs: sum(x => x.p.cs || 0) / n,
      accounts: new Set(rows.map(x => x.p.puuid)).size,
    };
  }
  // rows grouped by a key (champion, account, position …): Map key -> aggregate
  function groupBy(rows, key) {
    const m = new Map();
    for (const x of rows) {
      const k = key(x);
      if (!m.has(k)) m.set(k, []);
      m.get(k).push(x);
    }
    return new Map([...m].map(([k, list]) => [k, aggregate(list)]));
  }

  const api = { REMAKE_SEC, ARAM_QUEUES, ARENA_QUEUES, isArena, RANKED_QUEUES, packGame, posAt, mins, val, col,
    eachKill, countKills, someKill, helped, nHelp, firstKill, winPct, isRemake, offRift, minutes, kda, perfect, team, teamKills, kp, csMin, dmgMin,
    visMin, dmgShare, perGame, POSITIONS, roles, role, laneOpponent, goldDiffAt, xpDiffAt, teamGoldDiffAt, zone, placeAt, hasKills, csAt, soloKills, soloDeaths, deathsBefore, gankDeathsBefore, takedownsBefore, killBefore, farmShare, gankedBefore, me, byGame, byParticipation, uniqueGames, aggregate, groupBy };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.Stats = api;
})(typeof window !== 'undefined' ? window : this);
