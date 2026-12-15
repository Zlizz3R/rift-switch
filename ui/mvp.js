// MVP and the placement of all ten (postgame.js). Only the performance counts, never the result:
// winners and losers go by the same yardstick, no bonus for a win. Summoner's Rift: every player's
// game is set against what is usual for that champion on that role (a champion hardly seen there:
// for the role) – kills and assists per minute, deaths, gold, damage (per minute and the team's
// share), kill participation, farm (not a support's), vision, share of the damage taken, objectives,
// crowd control, the lane against the opponent and KDA – so a damage support isn't ahead of an
// engage support just for its champion. What a player did per minute counts more than the shares of
// the team: those are as high in a beaten team as in the winning one. The sum becomes "how rare is
// that on this role"; a small offset per role makes every role first equally often. The places 1–10
// and the scores know no result; only the two titles do (user 2026-12-14): the MVP is the best of the
// winners, ace the best of the losers – also when that one has the higher score. The figures behind it are in ui/mvp-rules.js
// (tools/mvp-calibrate.js, from the stored games of OTHER players – the own accounts left out).
// ARAM, Arena or a game without roles: every figure against the best of the ten.
// No DOM; window and tests.
(function (root) {
  const node = typeof module !== 'undefined' && module.exports;
  const St = node ? require('./stats.js') : root.Stats;
  const RULES = node ? (() => { try { return require('./mvp-rules.js'); } catch { return null; } })() : root.MvpRules;
  const FEAT = ['part', 'kp', 'ksh', 'dth', 'gpm', 'dpm', 'dsh', 'cpm', 'vpm', 'tsh', 'obj', 'ccm', 'lane', 'kda'];
  // how much each part counts. A support: deaths, the kills it had a part in, vision, kill
  // participation and crowd control; hardly damage, no farm
  const WEIGHTS = { part: 0.14, kp: 0.08, ksh: 0.07, dth: 0.16, gpm: 0.08, dpm: 0.09, dsh: 0.07, cpm: 0.04, vpm: 0.05, tsh: 0.04, obj: 0.05, ccm: 0.03, lane: 0.06, kda: 0.06 };
  const WEIGHTS_SUPPORT = { part: 0.15, kp: 0.1, ksh: 0, dth: 0.18, gpm: 0.04, dpm: 0.03, dsh: 0, cpm: 0, vpm: 0.14, tsh: 0.02, obj: 0.02, ccm: 0.1, lane: 0.07, kda: 0.08 };
  const weightsOf = role => (role === 'support' ? WEIGHTS_SUPPORT : WEIGHTS);
  const LOWER_BETTER = new Set(['dth']);
  const LANE_W = { gold: 0.3, dmg: 0.25, kda: 0.25, cs: 0.1, vis: 0.1 };
  // the lane as a part of the score: without the damage (that depends on the two champions)
  const LANE_SCORE = { gold: 0.45, kda: 0.3, cs: 0.15, vis: 0.1 };
  const LANE_SCORE_SUPPORT = { gold: 0.45, kda: 0.3, vis: 0.25 };

  // how much better than the lane opponent: per stat my share of the two of us (0.5 = even),
  // weighted; mult: the same as ×0.60 … ×1.40 (shown under the placement – a 60 : 40 lane is ×1.15)
  function lane(g, p, ro = St.roles(g)) {
    if (!ro) return null;
    const o = g.players.find(x => x.team !== p.team && ro.get(x) === ro.get(p));
    if (!o) return null;
    const v = x => ({ gold: x.gold || 0, dmg: x.dmg || 0, kda: St.kda(x.k, x.d, x.a), cs: x.cs || 0, vis: x.vis || 0 });
    const a = v(p), b = v(o);
    const of = w => Object.keys(w).reduce((s, k) => s + w[k] * (a[k] + b[k] > 0 ? a[k] / (a[k] + b[k]) : 0.5), 0);
    const share = of(LANE_W);
    return { opp: o, share, score: of(ro.get(p) === 'support' ? LANE_SCORE_SUPPORT : LANE_SCORE), mult: Math.min(1.4, Math.max(0.6, 1 + (share - 0.5) * 1.5)) };
  }

  // every player's figures; null where the game doesn't say (the end screen has no objectives …).
  // null for the whole game: no roles (not Summoner's Rift, not five a side)
  function features(g, roIn) {
    const ro = roIn || (g && g.players && St.roles(g));
    if (!ro) return null;
    const min = Math.max(1, (g.dur || 0) / 60);
    const known = k => g.players.some(p => p.x && p.x[k] != null);
    const has = { mitig: known('mitig'), obj: known('obj'), cc: known('cc') };
    const xs = (p, k) => (p.x && p.x[k]) || 0;
    const sum = (ps, f) => ps.reduce((s, o) => s + (f(o) || 0), 0);
    const tank = o => xs(o, 'taken') + xs(o, 'mitig');
    const all = sum(g.players, o => o.k);
    return g.players.map(p => {
      const tm = g.players.filter(o => o.team === p.team);
      const tk = sum(tm, o => o.k), td = sum(tm, o => o.dmg), tt = sum(tm, tank), to = sum(tm, o => xs(o, 'obj'));
      const l = lane(g, p, ro);
      return {
        role: ro.get(p), champ: p.champ, win: !!p.win, lane_: l,
        part: (p.k + p.a) / min,
        // set against the kills of the game too: 19 of 22 while the others got 39 is less than 19 of 22
        // in an even game – half the own team's kills, half the average of both teams
        kp: tk ? (p.k + p.a) / ((tk + all / 2) / 2) : null,
        ksh: tk ? p.k / tk : null,
        dth: p.d / min,
        gpm: (p.gold || 0) / min,
        dpm: (p.dmg || 0) / min,
        dsh: td ? (p.dmg || 0) / td : null,
        cpm: (p.cs || 0) / min,
        vpm: (p.vis || 0) / min,
        tsh: has.mitig && tt ? tank(p) / tt : null,
        obj: has.obj && to ? xs(p, 'obj') / to : null,
        ccm: has.cc ? xs(p, 'cc') / min : null,
        lane: l ? l.score : null,
        kda: Math.min(10, St.kda(p.k, p.d, p.a)),
      };
    });
  }
  // the weighted sum of the parts, each in the role's spreads from what is usual (±3 at most).
  // R.norm: per role and part [usual, spread]; R.champ: per role and champion the usual of every
  // part, in the order of FEAT (null or no champion: the role's)
  function raw(x, R) {
    const nm = R.norm[x.role];
    if (!nm) return 0;
    const own = R.champ && R.champ[x.role] && R.champ[x.role][x.champ], w = weightsOf(x.role);
    let s = 0;
    FEAT.forEach((k, i) => {
      if (x[k] == null || !nm[k] || !w[k]) return;
      const m = own && own[i] != null ? own[i] : nm[k][0];
      const z = Math.max(-3, Math.min(3, (x[k] - m) / (nm[k][1] || 1)));
      s += w[k] * (LOWER_BETTER.has(k) ? -z : z);
    });
    return s;
  }
  // the inverse of the normal distribution (P. Acklam's approximation)
  function probit(p) {
    p = Math.min(0.999, Math.max(0.001, p));
    const a = [-39.69683028665376, 220.9460984245205, -275.9285104469687, 138.357751867269, -30.66479806614716, 2.506628277459239];
    const b = [-54.47609879822406, 161.5858368580409, -155.6989798598866, 66.80131188771972, -13.28068155288572];
    const c = [-0.007784894002430293, -0.3223964580411365, -2.400758277161838, -2.549732539343734, 4.374664141464968, 2.938163982698783];
    const d = [0.007784695709041462, 0.3224671290700398, 2.445134137142996, 3.754408661907416];
    const tail = q => (((((c[0] * q + c[1]) * q + c[2]) * q + c[3]) * q + c[4]) * q + c[5]) / ((((d[0] * q + d[1]) * q + d[2]) * q + d[3]) * q + 1);
    if (p < 0.02425) return tail(Math.sqrt(-2 * Math.log(p)));
    if (p > 1 - 0.02425) return -tail(Math.sqrt(-2 * Math.log(1 - p)));
    const q = p - 0.5, r = q * q;
    return ((((((a[0] * r + a[1]) * r + a[2]) * r + a[3]) * r + a[4]) * r + a[5]) * q) / (((((b[0] * r + b[1]) * r + b[2]) * r + b[3]) * r + b[4]) * r + 1);
  }
  // share of the role below v, from its quantiles (q[0] = lowest … q[n] = highest)
  function cdf(q, v) {
    const n = q.length - 1;
    if (v <= q[0]) return 0.25 / n;
    if (v >= q[n]) return 1 - 0.25 / n;
    let i = 0;
    while (i < n - 1 && q[i + 1] < v) i++;
    return (i + (v - q[i]) / (q[i + 1] - q[i] || 1)) / n;
  }
  // the final score of every row: how rare on its role, and the role's offset
  function scoreRows(rows, R = RULES) {
    return rows.map(x => {
      const q = R.quant[x.role];
      if (!q) return 0;
      return probit(cdf(q, raw(x, R))) + ((R.offset || {})[x.role] || 0);
    });
  }
  // ARAM, Arena, a game without roles: every figure relative to the best of the ten
  const FALLBACK = { kp: 0.25, dmg: 0.25, kda: 0.15, gold: 0.1, taken: 0.1, vis: 0.1, cs: 0.05 };
  function fallback(g) {
    const vals = g.players.map(p => ({
      kda: Math.min(10, St.kda(p.k, p.d, p.a)), kp: St.kp(g, p) ?? 0, dmg: p.dmg || 0, gold: p.gold || 0,
      taken: (p.x && p.x.taken) || 0, vis: p.vis || 0, cs: St.csMin(g, p),
    }));
    const max = Object.fromEntries(Object.keys(FALLBACK).map(k => [k, Math.max(1e-9, ...vals.map(v => v[k]))]));
    return vals.map(v => Object.keys(FALLBACK).reduce((s, k) => s + FALLBACK[k] * (v[k] / max[k]), 0));
  }

  // the score on a scale from 0 to 10: 5 = an average game, won or lost; the
  // other modes: the share of the best possible against the best of the ten
  const clamp10 = v => Math.max(0, Math.min(10, v));
  const RATE = { mid: 5, per: 1.8 };

  // { place(i) 1…10, mvp: index of the best winner, ace: of the best loser, lane(i), score(i), rating(i) 0–10 }
  // ro: the roles to use (a game rebuilt for one minute keeps the roles of the whole game)
  function placements(g, ro) {
    const rows = RULES && RULES.quant ? features(g, ro) : null;
    const score = rows ? scoreRows(rows) : fallback(g);
    const lanes = rows ? rows.map(x => x.lane_) : g.players.map(() => null);
    const order = g.players.map((p, i) => i).sort((a, b) => score[b] - score[a]);
    const place = new Map(order.map((i, n) => [i, n + 1]));
    const rating = i => clamp10(rows ? RATE.mid + RATE.per * score[i] : 10 * score[i]);
    return { place: i => place.get(i), mvp: order.find(i => g.players[i].win) ?? order[0], ace: order.find(i => !g.players[i].win), lane: i => lanes[i], score: i => score[i], rating };
  }

  // the game as if it had ended at minute m: kills, deaths and assists from its kills, gold and CS
  // from the timeline, everything else (damage, vision, damage taken …) that share of the end figures
  function atMinute(g, m) {
    const sec = m * 60, frac = Math.min(1, sec / Math.max(60, g.dur || 0));
    const n = g.players.length, K = new Array(n).fill(0), D = new Array(n).fill(0), A = new Array(n).fill(0);
    St.eachKill(g, (s, by, v, help) => {
      if (s > sec) return;
      if (by >= 0 && by < n) K[by]++;
      if (v >= 0 && v < n) D[v]++;
      for (let i = 0; i < n; i++) if (St.helped(help, i)) A[i]++;
    });
    const players = g.players.map((p, i) => {
      const x = {};
      for (const [k, v] of Object.entries(p.x || {})) x[k] = typeof v === 'number' ? v * frac : v;
      const gold = St.val(g.gold, m, i), cs = St.val(g.csm, m, i);
      return { ...p, x, k: K[i], d: D[i], a: A[i],
        gold: gold != null ? gold : (p.gold || 0) * frac, cs: cs != null ? cs : (p.cs || 0) * frac,
        dmg: (p.dmg || 0) * frac, vis: (p.vis || 0) * frac };
    });
    return { ...g, dur: Math.min(sec, g.dur || sec), players };
  }
  // the score minute by minute – per player an array of 0–10 values, minute 1 … the end (the last
  // one is the game's own score); the first minutes are pulled towards 5 (a kill or two say little
  // yet). The yardstick is whole games, and early on everybody has less gold and fewer kills a minute:
  // so every minute is moved until the ten are as good on average as in the whole game. null without
  // a timeline (gold per minute and the kills).
  function timeline(g) {
    const n = g ? St.mins(g.gold) : 0;
    if (n < 4 || !St.hasKills(g) || !g.players) return null;
    const ro0 = St.roles(g);
    const out = g.players.map(() => []);
    const fin = placements(g);
    const avg = pl => g.players.reduce((s, p, i) => s + pl.rating(i), 0) / g.players.length;
    const level = avg(fin);
    for (let m = 1; m < n - 1; m++) {
      const snap = atMinute(g, m);
      const ro = ro0 && new Map(snap.players.map((p, i) => [p, ro0.get(g.players[i])]));
      const pl = placements(snap, ro);
      const c = Math.min(1, (m + 1) / 9), shift = ro0 ? level - avg(pl) : 0;
      for (let i = 0; i < g.players.length; i++) out[i].push(+(5 + (clamp10(pl.rating(i) + shift) - 5) * c).toFixed(1));
    }
    for (let i = 0; i < g.players.length; i++) out[i].push(+fin.rating(i).toFixed(1));
    return out;
  }

  const api = { FEAT, WEIGHTS, WEIGHTS_SUPPORT, RATE, lane, features, raw, probit, cdf, scoreRows, placements, atMinute, timeline };
  if (node) module.exports = api;
  else root.Mvp = api;
})(typeof window !== 'undefined' ? window : this);
