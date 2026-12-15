// The score window's story (postgame.js pgscPopHtml): one or two sentences about a player's game,
// made from its course – first the game (the team's gold lead per minute: a comeback, a lead lost,
// even until late, back and forth, ahead all game, over early), then the player (the score curve,
// Mvp.timeline: strong all game, in one phase, grew into the game, faded, ahead of the lane
// opponent, the best of the losers, steady). Other players get only neutral or good sentences
// (Riot's policies: nobody shown up by their performance) – the next one that fits takes the place
// of a bad one. The thresholds (STORY) are set on the stored games (tools/story-shares.js prints
// how often each sentence comes). No DOM; window and tests.
(function (root) {
  const node = typeof module !== 'undefined' && module.exports;
  const St = node ? require('./stats.js') : root.Stats;
  const Mv = node ? require('./mvp.js') : root.Mvp;

  // per mode: the team's gold (comeback / lead lost: at worst this far behind, behind for this
  // share of the game; even: never further apart, until this minute and share of the game; swing:
  // a lead this big changing sides; ahead all game: never further behind, at least this far ahead;
  // quick: over before this minute) and the score curve (mid: the usual level; strong / weak: the
  // best and lowest fifth of each phase – early, mid game, late; rise: grew / faded by this much
  // from the first phase to the last; carried: a win at or below this (Summoner's Rift only: the
  // other modes' scale isn't the window's 0–10 with 5 as the usual); steady: the curve within
  // this range after minute 8; the lane: better from this minute on and by this much at the end;
  // the best loser: ahead of this many winners). ARAM and Arena score every player against the
  // best of the ten – a scale of their own; the first minutes are pulled towards 5 in every mode.
  const STORY = {
    sr: { comeback: 3500, comebackShare: 0.3, even: 2000, lateFrom: 20, lateShare: 0.6, swing: 1500, swings: 2, domBehind: 300, domAhead: 4000,
      quick: 20, mid: 5, strong: [6.1, 6.5, 6.5], weak: [3.9, 3.5, 3.7], rise: 2, carried: 4.2, steady: 1.1, laneBy: 8, laneGap: 1.5, bestLoser: 4 },
    aram: { comeback: 2500, comebackShare: 0.3, even: 1500, lateFrom: 14, lateShare: 0.6, swing: 1200, swings: 2, domBehind: 300, domAhead: 3000,
      quick: 13, mid: 6, strong: [6.3, 6.9, 6.9], weak: [5, 5.1, 5.15], rise: 1.2, carried: null, steady: 0.35, bestLoser: 4 },
    arena: { mid: 4.4, strong: [5.4, 5.7, 5.8], weak: [3.5, 3, 2.9], rise: 1.8, carried: null, steady: 0.7 },
  };
  // a lead (or the lane) from this minute on or earlier: "from the start"
  const START = 3;
  // the big objectives that can decide a late game, by their letter in g.obj
  const DECIDERS = ['E', 'B', 'A'];
  // Summoner's Rift only with every position known (else the score is the other modes' kind)
  const modeOf = g => (St.isArena(g) ? 'arena' : St.ARAM_QUEUES.includes(Number(g.q)) || g.mode === 'ARAM' ? 'aram' : g.mode === 'CLASSIC' && St.roles(g) ? 'sr' : null);

  // the team's arc: { k, v, tone } or null. D: the own team's gold lead per minute
  function gameLine(g, p, T) {
    const M = St.mins(g.gold);
    if (M < 6) return null;
    const D = Array.from({ length: M }, (_, m) => St.teamGoldDiffAt(g, p, m));
    if (D.some(v => v == null)) return null;
    const end = Math.round((g.dur || (M - 1) * 60) / 60);
    const win = !!p.win, sign = win ? 1 : -1;
    // seen from the winner: how far behind it was at worst, how long, from when it led for good
    const W = D.map(v => v * sign);
    const worst = Math.max(0, ...W.slice(2).map(v => -v));
    const behindShare = W.filter(v => v < 0).length / M;
    let turn = M; while (turn > 0 && W[turn - 1] > 0) turn--;
    const gold = n => Math.round(n / 100) * 100;
    if (worst >= T.comeback && behindShare >= T.comebackShare) {
      if (win) return turn < M ? { k: 'st.comeback', v: { gold: gold(worst), m: turn }, tone: 'good' } : { k: 'st.comebackGold', v: { gold: gold(worst) }, tone: 'good' };
      // lost although still ahead in gold at the end: no minute it turned – the rules below
      if (turn < M) return { k: 'st.thrown', v: { gold: gold(worst), m: turn }, tone: 'bad', bad: true };
    }
    if (end < T.quick) return win ? { k: 'st.quick', v: { m: end }, tone: 'good' } : { k: 'st.quickLoss', v: { m: end }, tone: 'bad', bad: true };
    // even until late: the first minute the gold lead was bigger than T.even
    let k = 0; while (k < M && Math.abs(D[k]) <= T.even) k++;
    if (k >= T.lateFrom && k >= T.lateShare * (M - 1)) {
      const at = k >= M ? M - 1 : k;
      const dec = decider(g, win ? p.team : enemyTeam(g, p), (at - 3) * 60);
      if (dec && dec.kind) return { k: 'st.lateObj', v: { m: at, obj: dec.kind, t: dec.t }, tone: '' };
      if (dec && dec.fight) return { k: 'st.lateFight', v: { m: at, t: dec.t, n: dec.n }, tone: '' };
      return { k: k >= M ? 'st.even' : 'st.late', v: { m: at, gold: gold(T.even) }, tone: '' };
    }
    // back and forth: a lead of T.swing changing sides
    let side = 0, swings = 0;
    for (const v of D) { const s = v >= T.swing ? 1 : v <= -T.swing ? -1 : 0; if (s && side && s !== side) swings++; if (s) side = s; }
    if (swings >= T.swings) return { k: 'st.swing', v: { n: swings }, tone: '' };
    // ahead all game: never further behind than T.domBehind, at least T.domAhead ahead
    const best = Math.max(0, ...W);
    if (Math.min(...W.slice(1)) >= -T.domBehind && best >= T.domAhead && turn < M) {
      // ahead (behind) from minute 3 or earlier: from the start
      const from = Math.max(1, turn), k = from <= START ? '0' : '';
      return win ? { k: 'st.dominant' + k, v: { m: from, gold: gold(best) }, tone: 'good' } : { k: 'st.crushed' + k, v: { m: from, gold: gold(best) }, tone: 'bad', bad: true };
    }
    return null;
  }
  const enemyTeam = (g, p) => (g.players.find(o => o.team !== p.team) || {}).team;
  // what decided it from second `from` on for team `team`: a big objective (Elder, Baron, Atakhan)
  // or a fight (4+ kills of that team within 40 seconds)
  function decider(g, team, from) {
    const obj = (Array.isArray(g.obj) ? g.obj : []).filter(o => o[0] >= from && o[2] === team && DECIDERS.includes(o[1]));
    if (obj.length) return { kind: obj[0][1], t: Math.max(1, Math.round(obj[0][0] / 60)) };
    const ts = [];
    St.eachKill(g, (s, by, v) => { if (s >= from && by >= 0 && g.players[by] && g.players[by].team === team && v >= 0) ts.push(s); });
    for (let a = 0; a < ts.length; a++) {
      let b = a; while (b + 1 < ts.length && ts[b + 1] - ts[a] <= 40) b++;
      if (b - a + 1 >= 4) return { fight: true, t: Math.max(1, Math.round(ts[a] / 60)), n: b - a + 1 };
    }
    return null;
  }

  // the player's line from the score curve s (point j = minute j + 1, the last one the end)
  function playerLines(g, i, s, tl, pl, T, mode) {
    const p = g.players[i], out = [];
    const avg = (a, b) => { const part = s.slice(a, Math.min(b, s.length)); return part.length ? part.reduce((x, y) => x + y, 0) / part.length : null; };
    // the phases as on the window's chips: minute 1–14, 15–25, after that – [id, average, index]
    const ph = [['e', avg(0, 14), 0], ['m', avg(14, 25), 1], ['l', avg(25, s.length), 2]].filter(([, v]) => v != null);
    const last = ph[ph.length - 1][1], first = ph[0][1], r = s[s.length - 1];
    const isStrong = ([, v, n]) => v >= T.strong[n], isWeak = ([, v, n]) => v <= T.weak[n];
    // from which minute on the curve stayed above (below) the usual level; null: not to the end
    const stays = up => { let j = s.length; while (j > 0 && (up ? s[j - 1] > T.mid : s[j - 1] < T.mid)) j--; return j < s.length - 1 ? j + 1 : null; };
    // the best of the losers, ahead of most winners (not Arena: its placing is the result)
    if (mode !== 'arena' && !p.win && i === pl.ace) {
      const winners = g.players.map((o, j) => j).filter(j => g.players[j].win);
      const w = winners.filter(j => pl.rating(j) < pl.rating(i)).length;
      if (w >= T.bestLoser) out.push({ k: w === winners.length ? 'st.bestLoserAll' : 'st.bestLoser', v: { w, n: winners.length }, tone: 'good' });
    }
    if (ph.length >= 2 && ph.every(isStrong)) out.push({ k: 'st.strongAll', v: {}, tone: 'good' });
    if (ph.length >= 2 && ph.every(isWeak)) out.push({ k: 'st.weakAll', v: {}, tone: 'bad', bad: true });
    // the lane opponent (Summoner's Rift): better (worse) from early on and clearly at the end
    const o = mode === 'sr' ? St.laneOpponent(g, p) : null;
    const so = o && tl[g.players.indexOf(o)];
    if (so && so.length === s.length && s.length > T.laneBy) {
      const d = s.map((v, j) => v - so[j]);
      for (const up of [true, false]) {
        let j = d.length; while (j > 0 && (up ? d[j - 1] > 0 : d[j - 1] < 0)) j--;
        if (j + 1 <= T.laneBy && (up ? d[d.length - 1] >= T.laneGap : d[d.length - 1] <= -T.laneGap)) {
          const m = Math.max(1, j + 1), k = m <= START ? '0' : '';
          out.push(up ? { k: 'st.lane' + k, v: { m, champ: o.champ }, tone: 'good' } : { k: 'st.laneLost' + k, v: { m, champ: o.champ }, tone: 'bad', bad: true });
        }
      }
    }
    const up = stays(true), down = stays(false);
    if (ph.length >= 2 && last - first >= T.rise && last > T.mid && up) out.push({ k: 'st.grew', v: { m: up }, tone: 'good' });
    if (ph.length >= 2 && first - last >= T.rise && last < T.mid && down) out.push({ k: 'st.faded', v: { m: down }, tone: 'bad', bad: true });
    // strong in one or two phases (not all of them)
    const strong = ph.filter(isStrong).map(([k]) => k);
    if (strong.length && strong.length < ph.length) out.push({ k: 'st.ph.' + strong.join(''), v: {}, tone: 'good' });
    if (T.carried != null && p.win && r <= T.carried) out.push({ k: 'st.carried', v: { r }, tone: 'bad', bad: true });
    const tail = s.slice(7);
    // steady: neutral around the usual level and above – a steady low score is for the own accounts only
    if (s.length >= 12 && Math.max(...tail) - Math.min(...tail) <= T.steady) out.push(r >= T.mid - 0.5 ? { k: 'st.steady', v: { r }, tone: '' } : { k: 'st.steady', v: { r }, tone: 'bad', bad: true });
    return out;
  }

  // the sentences for player i: [{ k, v, tone, who }] (0–2: the game, then the player; who: 'game' |
  // 'player' – the window marks what each one is about). own: one of
  // the own accounts (gets every sentence) – else only neutral and good ones. tl / pl: the game's
  // Mvp.timeline and Mvp.placements when already worked out.
  function of(g, i, { own = false, tl = null, pl = null } = {}) {
    const mode = g && g.players && g.players[i] ? modeOf(g) : null;
    if (!mode || St.isRemake(g)) return [];
    const T = STORY[mode];
    tl = tl || Mv.timeline(g);
    const s = tl && tl[i];
    if (!s || s.length < 4) return [];
    pl = pl || Mv.placements(g);
    const ok = x => x && (own || !x.bad);
    const out = [];
    const game = mode === 'arena' ? null : gameLine(g, g.players[i], T);
    if (ok(game)) out.push({ ...game, who: 'game' });
    const mine = playerLines(g, i, s, tl, pl, T, mode).find(ok);
    if (mine) out.push({ ...mine, who: 'player' });
    return out.map(({ k, v, tone, who }) => ({ k, v, tone, who }));
  }

  const api = { STORY, DECIDERS, modeOf, of };
  if (node) module.exports = api;
  else root.Story = api;
})(typeof window !== 'undefined' ? window : this);
