// Filters, sorting and the little statistics of the match history page. Every figure comes from
// stats.js (one place per formula). Shared by the window and the tests (no DOM).
(function (root) {
  const St = typeof module !== 'undefined' && module.exports ? require('./stats.js') : root.Stats;
  const DAY = 86400000;

  // the player row of the own account that played the game (a game counts once)
  const me = St.me;
  // for sorting and the "KDA at least" filter: 0 deaths = "perfect", ranked above all
  const kda = p => St.kda(p.k, p.d, p.a) + (St.perfect(p) ? 1000 : 0);
  const csMin = (p, g) => St.csMin(g, p);

  // "2026-11-03" -> local midnight of that day (ms), or null
  const dayStart = s => { const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(s || '')); return m ? new Date(+m[1], +m[2] - 1, +m[3]).getTime() : null; };

  // ---------- ranked splits ----------
  // League's client only tells the running split (settings.split: start, end, n, of); the earlier ones
  // of 2026 are known here, every split the app saw is added (splitsAdd). A split lasts until the
  // next one starts. Range id: 'sp2026-3' (the year of its start, its number).
  const day = (y, m, d) => new Date(y, m - 1, d).getTime();
  let SPLITS = [{ y: 2026, n: 1, start: day(2026, 1, 8), end: day(2026, 4, 29) }, { y: 2026, n: 2, start: day(2026, 4, 29), end: day(2026, 7, 29) },
    { y: 2026, n: 3, start: day(2026, 7, 29), end: 0 }];
  // one seen by the client ({start, end, n}): the same split replaces the known one (exact times)
  function splitsAdd(sp) {
    if (!sp || !(sp.start > 0) || !(sp.n > 0)) return false;
    const y = new Date(sp.start).getFullYear();
    const one = { y, n: sp.n, start: sp.start, end: sp.end > sp.start ? sp.end : 0 };
    const old = SPLITS.find(x => x.y === y && x.n === sp.n);
    if (old && old.start === one.start && old.end === one.end) return false;
    SPLITS = [...SPLITS.filter(x => x !== old), one].sort((a, b) => a.start - b.start);
    return true;
  }
  // every known split, newest first, with its end: the next one's start (no gap between two), else
  // its own end, else open
  function splits() {
    const l = [...SPLITS].sort((a, b) => a.start - b.start);
    return l.map((x, i) => ({ ...x, end: l[i + 1] ? l[i + 1].start : x.end || Infinity })).reverse();
  }
  const splitOf = id => { const m = /^sp(\d{4})-(\d+)$/.exec(String(id || '')); return m ? splits().find(x => x.y === +m[1] && x.n === +m[2]) || null : null; };

  // f: { range: 'all'|'today'|'7'|'30'|'90'|'custom', from: 'YYYY-MM-DD', to: 'YYYY-MM-DD', result: ''|'win'|'loss', champ: id, minKills, maxDeaths,
  //      minKda, minMulti, with: teammate puuid, sort: 'new'|'kda'|'kills'|'deaths'|'dmg'|'cs'|'long'|'short'|'scoreHi'|'scoreLo' }
  // the time window of a range filter: [from, to) in ms. Also used by the Overview (perfmath.js).
  // 'y2026': that calendar year (the season, roughly – exact season dates come with past seasons).
  function rangeBounds(f = {}, now = Date.now()) {
    let from = 0, to = Infinity;
    const y = /^y(\d{4})$/.exec(String(f.range || ''));
    const sp = splitOf(f.range);
    if (sp) { from = sp.start; to = sp.end; }
    else if (y) { from = new Date(+y[1], 0, 1).getTime(); to = new Date(+y[1] + 1, 0, 1).getTime(); }
    else if (f.range === 'today') { const d = new Date(now); d.setHours(0, 0, 0, 0); from = d.getTime(); }
    else if (['7', '30', '90'].includes(String(f.range))) from = now - Number(f.range) * DAY;
    else if (f.range === 'custom') {
      // both days included; a missing end = open end; swapped dates are fine
      let a = dayStart(f.from), b = dayStart(f.to);
      if (a != null && b != null && a > b) [a, b] = [b, a];
      if (a != null) from = a;
      if (b != null) to = b + DAY;
    }
    return [from, to];
  }

  function filterGames(games, f = {}, now = Date.now()) {
    const num = v => (v === '' || v == null || !Number.isFinite(Number(v)) ? null : Number(v));
    const [from, to] = rangeBounds(f, now);
    const minK = num(f.minKills), maxD = num(f.maxDeaths), minKda = num(f.minKda), minMulti = num(f.minMulti), champ = num(f.champ);
    const out = games.filter(g => {
      const p = me(g);
      if (!p || g.t < from || g.t >= to) return false;
      if (f.result === 'win' && (!p.win || g.remake)) return false;
      if (f.result === 'loss' && (p.win || g.remake)) return false;
      if (champ && p.champ !== champ) return false;
      if (minK != null && p.k < minK) return false;
      if (maxD != null && p.d > maxD) return false;
      if (minKda != null && kda(p) < minKda) return false;
      if (minMulti && (p.multi || 0) < minMulti) return false;
      // with: a teammate's puuid – only the games with them on the own team
      if (f.with && !g.players.some(o => o !== p && o.puuid === f.with && o.team === p.team)) return false;
      return true;
    });
    const by = {
      kda: (a, b) => kda(me(b)) - kda(me(a)),
      kills: (a, b) => me(b).k - me(a).k,
      deaths: (a, b) => me(b).d - me(a).d,
      dmg: (a, b) => me(b).dmg - me(a).dmg,
      cs: (a, b) => csMin(me(b), b) - csMin(me(a), a),
      long: (a, b) => b.dur - a.dur,
      // remakes and games without a length last
      short: (a, b) => (a.dur > 0 ? a.dur : 1e9) - (b.dur > 0 ? b.dur : 1e9),
      // the score (0–10) of the own player; games without one (list-only, remakes) last either way
      scoreHi: (a, b) => (score(b) ?? -1) - (score(a) ?? -1),
      scoreLo: (a, b) => (score(a) ?? 99) - (score(b) ?? 99),
    }[f.sort];
    return out.sort((a, b) => (by && by(a, b)) || b.t - a.t);
  }
  // the own player's score in a game (ui/mvp.js), worked out once per game object
  const scores = new WeakMap();
  function score(g) {
    if (scores.has(g)) return scores.get(g);
    let v = null;
    const Mv = typeof module !== 'undefined' && module.exports ? require('./mvp.js') : root.Mvp;
    if (Mv && !g.lite && !St.isRemake(g) && g.players && g.players.length > 1) {
      const i = g.players.indexOf(me(g));
      if (i >= 0) v = Mv.placements(g).rating(i);
    }
    scores.set(g, v);
    return v;
  }

  // totals and records of a list of games (remakes left out; each game once, with its first own account)
  // max: how many entries the champion and teammate lists keep (5 if not given)
  function summarize(games, max = 5) {
    const ps = St.byGame(games);
    const ag = St.aggregate(ps);
    if (!ag) return null;
    const n = ag.n;
    const best = (score) => ps.reduce((b, x) => (!b || score(x) > score(b) ? x : b), null);
    return {
      games: n, wins: ag.wins, winrate: Math.round(100 * ag.winrate),
      // KDA over the sums; null = no death at all ("perfect")
      avg: { k: ag.avg.k, d: ag.avg.d, a: ag.avg.a, kda: ag.perfect ? null : ag.kda, csMin: ag.csMin, dmg: ag.dmg },
      records: {
        kills: best(x => x.p.k), deaths: best(x => x.p.d), kda: best(x => kda(x.p)),
        dmg: best(x => x.p.dmg), multi: best(x => (x.p.multi || 0) * 100 + x.p.k),
      },
      pentas: ps.filter(x => x.p.multi >= 5).length,
      // games by their biggest multikill: { 2: doubles, 3: triples, 4: quadras, 5: pentas }
      multis: Object.fromEntries([2, 3, 4, 5].map(m => [m, ps.filter(x => Math.min(5, x.p.multi || 0) === m).length])),
      streak: streakOf(games),
      champs: topChamps(ps, n, max),
      accounts: perAccount(ps, n),
      duos: duos(ps, max),
      // time in these games (seconds), remakes included – they were played too
      time: games.reduce((s, g) => s + (g.dur || 0), 0),
    };
  }
  // the players you were on a team with most often (2+ games), with the win rate together
  function duos(ps, max = 5) {
    const by = new Map();
    for (const { g, p } of ps) {
      for (const o of g.players) {
        if (o.team !== p.team || o.puuid === p.puuid || !o.puuid || !o.name) continue;
        const d = by.get(o.puuid) || { puuid: o.puuid, name: o.name, tag: o.tag || '', games: 0, wins: 0, champs: new Map() };
        d.games++; d.wins += p.win ? 1 : 0;
        d.champs.set(o.champ, (d.champs.get(o.champ) || 0) + 1);
        by.set(o.puuid, d);
      }
    }
    return [...by.values()].filter(d => d.games >= 2)
      .sort((x, y) => y.games - x.games || y.wins - x.wins).slice(0, max)
      .map(d => ({ puuid: d.puuid, name: d.name, tag: d.tag, games: d.games, wins: d.wins, winrate: Math.round((100 * d.wins) / d.games),
        champ: [...d.champs.entries()].sort((x, y) => y[1] - x[1])[0][0] }));
  }
  // games per own account: games, win rate, share of all games, time played – most games first
  function perAccount(ps, n) {
    const by = new Map();
    for (const { g, p } of ps) {
      const id = (g.owners && g.owners[0]) || p.puuid;
      const a = by.get(id) || { puuid: id, games: 0, wins: 0, time: 0 };
      a.games++; a.wins += p.win ? 1 : 0; a.time += g.dur || 0;
      by.set(id, a);
    }
    return [...by.values()].sort((x, y) => y.games - x.games)
      .map(a => ({ ...a, winrate: Math.round((100 * a.wins) / a.games), share: Math.round((100 * a.games) / n) }));
  }
  // the most played champions: games, win rate, share of all games (play rate), KDA – most games first
  function topChamps(ps, n, max = 5) {
    const by = new Map();
    for (const { p } of ps) {
      const c = by.get(p.champ) || { champ: p.champ, games: 0, wins: 0, k: 0, d: 0, a: 0 };
      c.games++; c.wins += p.win ? 1 : 0; c.k += p.k; c.d += p.d; c.a += p.a;
      by.set(p.champ, c);
    }
    return [...by.values()]
      .sort((x, y) => y.games - x.games || y.wins - x.wins)
      .slice(0, max)
      .map(c => ({ ...c, winrate: Math.round((100 * c.wins) / c.games), playrate: Math.round((100 * c.games) / n), kda: c.d ? St.kda(c.k, c.d, c.a) : null }));
  }
  // current win/loss streak, newest first (by time, remakes skipped)
  function streakOf(games) {
    const list = games.filter(g => !St.isRemake(g)).slice().sort((a, b) => b.t - a.t);
    if (!list.length) return null;
    const first = me(list[0]).win;
    let n = 0;
    for (const g of list) { if (me(g).win !== first) break; n++; }
    return { win: first, n };
  }

  // ---------- activity and the account's records ----------
  // When and how much is played, of the games the filters show (g.t: the start, g.dur: seconds):
  // the usual game, days played, the busiest and the quietest weekday (0 = Sunday), the busiest
  // hour – and the records of the account: the longest win and losing streak, the most games in a
  // day, the longest session (less than SESSION_GAP between one game's end and the next start), the
  // best day (most wins over losses) and the longest break. Each record with its games (ids).
  // Remakes count for no record. null with fewer than 2 games.
  const SESSION_GAP = 30 * 60000;
  const dayKey = ts => { const d = new Date(ts); return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime(); };
  function activity(games) {
    const all = games.filter(g => g.dur > 0).sort((a, b) => a.t - b.t);
    if (all.length < 2) return null;
    const secs = all.reduce((s, g) => s + g.dur, 0);
    const wd = new Array(7).fill(0), hours = new Array(24).fill(0);
    for (const g of all) { const d = new Date(g.t); wd[d.getDay()]++; hours[d.getHours()]++; }
    const days = new Set(all.map(g => dayKey(g.t))).size;
    const argmax = a => a.indexOf(Math.max(...a)), argmin = a => a.indexOf(Math.min(...a));
    const out = {
      games: all.length, avgSec: secs / all.length, days, perDay: all.length / days,
      busyDay: argmax(wd), quietDay: argmin(wd), quietN: Math.min(...wd), busyHour: argmax(hours), wd, hours, records: {},
    };
    const list = all.filter(g => !St.isRemake(g));
    const ids = l => l.map(g => String(g.id));
    const rec = out.records;
    // streaks, oldest to newest
    let run = [];
    const best = { true: [], false: [] };
    for (const g of list) {
      const w = !!me(g).win;
      if (run.length && !!me(run[0]).win !== w) run = [];
      run.push(g);
      if (run.length > best[w].length) best[w] = run.slice();
    }
    const streak = l => ({ n: l.length, ids: ids(l), from: l[0].t, to: l[l.length - 1].t });
    if (best.true.length >= 2) rec.winStreak = streak(best.true);
    if (best.false.length >= 2) rec.lossStreak = streak(best.false);
    // days: the most games, the best balance
    const byDay = new Map();
    for (const g of list) { const k = dayKey(g.t); if (!byDay.has(k)) byDay.set(k, []); byDay.get(k).push(g); }
    let most = null, good = null;
    for (const [k, l] of byDay) {
      const w = l.filter(g => me(g).win).length, x = { day: k, n: l.length, w, l: l.length - w, ids: ids(l) };
      if (!most || x.n > most.n) most = x;
      if (x.w - x.l >= 2 && (!good || x.w - x.l > good.w - good.l || (x.w - x.l === good.w - good.l && x.n > good.n))) good = x;
    }
    if (most && most.n >= 2) rec.mostInDay = most;
    if (good) rec.bestDay = good;
    // sessions: games one after another
    let ses = [], top = [];
    const span = l => (l[l.length - 1].t + l[l.length - 1].dur * 1000 - l[0].t) / 1000;
    for (const g of list) {
      const prev = ses[ses.length - 1];
      if (prev && g.t - (prev.t + prev.dur * 1000) > SESSION_GAP) ses = [];
      ses.push(g);
      if (ses.length > top.length || (ses.length === top.length && span(ses) > span(top))) top = ses.slice();
    }
    if (top.length >= 2) rec.session = { n: top.length, sec: span(top), from: top[0].t, ids: ids(top) };
    // the longest break between two games (a day or more)
    let gap = null;
    for (let i = 1; i < list.length; i++) {
      const d = dayKey(list[i].t) - dayKey(list[i - 1].t);
      if (d >= 2 * DAY && (!gap || d > gap.ms)) gap = { ms: d, days: Math.round(d / DAY) - 1, from: list[i - 1].t, to: list[i].t, ids: ids([list[i - 1], list[i]]) };
    }
    if (gap) rec.longestBreak = gap;
    return out;
  }

  const api = { dayStart, rangeBounds, splits, splitsAdd, splitOf, filterGames, summarize, streakOf, activity, kda, me, score };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.MatchFilter = api;
})(typeof window !== 'undefined' ? window : this);
