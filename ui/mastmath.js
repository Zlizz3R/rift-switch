// Mastery across accounts, shared by the window and the tests (no DOM): the champion × account
// table, milestones and the play time estimate.
(function (root) {
  const R = typeof module !== 'undefined' && module.exports ? require('./playtime-rules.js') : root.PLAYTIME_RULES;
  const MILESTONES = [100000, 500000, 1000000, 2000000, 5000000, 10000000];
  const ARAM_QUEUES = [450, 2400, 3220, 3270, 720];

  // the highest milestone reached (0 = none)
  const milestone = pts => MILESTONES.filter(m => pts >= m).pop() || 0;

  // list: [{ puuid, at, champs: { id: [points, level] } }] → one row per champion, most points first:
  // { id, total, accs: { puuid: { pts, lvl } }, best: puuid with the most, n: accounts with points }
  // Levels are never added up (a level belongs to one account).
  function masteryTable(list) {
    const rows = new Map();
    for (const m of list || []) {
      for (const [id, v] of Object.entries((m && m.champs) || {})) {
        const pts = Number(v && v[0]) || 0;
        if (pts <= 0) continue;
        const cid = Number(id);
        const r = rows.get(cid) || { id: cid, total: 0, accs: {}, best: null, n: 0 };
        r.accs[m.puuid] = { pts, lvl: Number(v[1]) || 0 };
        r.total += pts;
        r.n++;
        if (!r.best || pts > r.accs[r.best].pts) r.best = m.puuid;
        rows.set(cid, r);
      }
    }
    return [...rows.values()].sort((a, b) => b.total - a.total);
  }

  // remakes and custom games never count
  const counts = g => !g[5] && g[2] > 0;

  // the share of ARAM among an account's stored games on a champion (null: no games on it)
  function aramShare(games, champ) {
    const on = (games || []).filter(x => counts(x) && x[3] === champ);
    if (!on.length) return null;
    return on.filter(x => ARAM_QUEUES.includes(x[2])).length / on.length;
  }
  // the account's own average game length in minutes (Summoner's Rift and ARAM apart), for comparison
  function avgMinutes(games) {
    const ok = (games || []).filter(counts);
    const avg = list => (list.length ? list.reduce((s, x) => s + x[1], 0) / list.length / 60 : null);
    const sr = ok.filter(x => !ARAM_QUEUES.includes(x[2])), aram = ok.filter(x => ARAM_QUEUES.includes(x[2]));
    return { sr: avg(sr), aram: avg(aram), srN: sr.length, aramN: aram.length, n: ok.length };
  }

  // The minutes of one game for an account: its own average on Summoner's Rift / ARAM once it has
  // enough stored games there, else the sourced average. len: avgMinutes() of the account.
  function gameMinutes(len) {
    const own = (v, n) => (v != null && n >= R.minOwnGames ? v : null);
    return { sr: own(len && len.sr, len && len.srN) ?? R.minutes.sr, aram: own(len && len.aram, len && len.aramN) ?? R.minutes.aram };
  }
  // points per game when this share (0..1) of the games was played before the mastery rework of May
  // 2024: ~600 then, ~1,075 after (playtime-rules.js); none given: half and half
  const pointsPerGame = (before = 0.5) => before * R.pointsBefore + (1 - before) * R.pointsAfter;
  // The share of the games before the rework for an account that exists since then ("2010-10-23"), read at
  // `at` – as if it had been played evenly ever since (mastery counts from spring 2015 on). null: unknown.
  function shareBefore(since, at) {
    const from = Math.max(Date.parse(since || ''), Date.parse(R.start)), cut = Date.parse(R.rework);
    if (!(from > 0) || !(at > from)) return null;
    return Math.max(0, Math.min(1, (cut - from) / (at - from)));
  }
  // The years before champion mastery existed (spring 2015) left no points. They are counted with the
  // account's average points per year since: { years, perYear, pts }; null: no such years.
  const YEAR = 365.25 * 86400000;
  function earlyYears(pts, since, at) {
    const born = Date.parse(since || ''), start = Date.parse(R.start);
    if (!(born > 0 && born < start && at > start && pts > 0)) return null;
    const years = (start - born) / YEAR, perYear = pts / ((at - start) / YEAR);
    return { years, perYear, pts: perYear * years };
  }
  // All XP from one level to another.
  function xpBetween(from, to) {
    let s = 0;
    for (let l = from; l < to; l++) s += l < 50 ? R.levelXp[l - 1] : R.levelXpLoop[(l - 50) % 25];
    return s;
  }
  // games on a day with games, from the account's stored games
  function gamesPerDay(games) {
    const ok = (games || []).filter(counts);
    return ok.length >= R.minOwnGames ? ok.length / new Set(ok.map(x => Math.floor(x[0] / 86400000))).size : R.gamesPerDay;
  }
  // The games of an account's whole life from two sources checked against each other: the games behind its
  // mastery points and those behind its level. Each gives games per month for the time it covers (mastery
  // since spring 2015, levels beyond 30 since November 2017); the average of both × the months the account
  // exists. Too far apart (games against bots give XP but no mastery): mastery alone. Without a known age
  // the average of both counts as it is.
  // o: { games: from mastery, level, since, at, mins: length of a game, perDay: gamesPerDay() }
  // → { games, months, perMonth (null without an age), mast, lvl (games per month, or games without an
  //     age; lvl null: says nothing), used: the level counted }
  function lifetime(o) {
    const MONTH = YEAR / 12, born = Date.parse(o.since || ''), dated = born > 0 && born < o.at;
    const cap = Date.parse(R.levels), change = Date.parse(R.xpChange);
    const perDay = o.perDay || R.gamesPerDay, raw = R.xpMinute * o.mins + R.xpBase;
    const xpOld = raw + R.firstWin * (1 - Math.pow(0.5, perDay)) / perDay, xpNew = raw * R.xpFactor;
    const oldAcc = dated && born < cap;
    const xp = xpBetween(oldAcc ? 30 : 1, o.level || 1);
    if (!dated) {
      const lvl = xp > 0 ? xp / ((xpOld + xpNew) / 2) : null, used = apart(o.games, lvl);
      return { games: used ? (o.games + lvl) / 2 : o.games, months: null, perMonth: null, mast: o.games, lvl, used };
    }
    const months = (o.at - born) / MONTH;
    const mast = o.games / ((o.at - Math.max(born, Math.min(Date.parse(R.start), o.at - MONTH))) / MONTH);
    const from = Math.max(born, cap);
    const before = Math.max(0, Math.min(change, o.at) - from) / MONTH, after = Math.max(0, o.at - Math.max(change, from)) / MONTH;
    const lvl = xp > 0 && before + after > 0 ? xp / (before * xpOld + after * xpNew) : null;
    const used = apart(mast, lvl), perMonth = used ? (mast + lvl) / 2 : mast;
    return { games: perMonth * months, months, perMonth, mast, lvl, used };
  }
  const apart = (a, b) => b != null && a > 0 && b > 0 && Math.max(a / b, b / a) <= R.maxApart;
  // Points → games → hours: points ÷ points per game × (minutes per game + 7 for queue, champ select,
  // loading and the post-game screen). One number ("approx."), no range.
  // o: { aram: share 0..1 of ARAM on this champion, min: gameMinutes() of the account, before: share
  //      0..1 of the games played before the rework (none: half and half) }
  function estimate(points, o = {}) {
    const s = o.aram || 0, m = o.min || gameMinutes(null);
    const games = points / pointsPerGame(o.before == null ? 0.5 : o.before);
    const mins = (1 - s) * m.sr + s * m.aram + R.extraMinutes;
    return { games, hours: games * mins / 60, mins, aram: s };
  }
  // two significant digits: 902 → 900, 3,080 → 3,100, 47 → 47
  function roundNice(x) {
    if (!(x > 0)) return 0;
    if (x < 100) return Math.round(x);
    const p = Math.pow(10, Math.floor(Math.log10(x)) - 1);
    return Math.round(x / p) * p;
  }

  const api = { MILESTONES, ARAM_QUEUES, milestone, masteryTable, aramShare, avgMinutes, gameMinutes, estimate, roundNice, pointsPerGame, shareBefore, earlyYears, xpBetween, gamesPerDay, lifetime };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.MastMath = api;
})(typeof window !== 'undefined' ? window : this);
