// LP won or lost per ranked game, for the match history's rows. Riot keeps no LP per game for old
// games, so it comes from the account's LP history (accounts.rs record_history: one entry whenever a
// rank changes, written the moment the client reports it): the first change of that queue after the
// game ended and before the account's next game of that queue is that game's LP. Shown only when it
// is certain to belong to that one game:
// - the LP before is known from after the account's previous game of that queue (else the change
//   could be several games together – played while Rift Switch was closed),
// - no change of that queue while the game ran (that would be the game before's, recorded late),
// - a win gained LP, a loss lost LP, less than 100 (else it was decay, placements or a new season),
// - not a remake (no LP) and not into or out of the placements.
(function (root) {
  const TIERS = ['IRON', 'BRONZE', 'SILVER', 'GOLD', 'PLATINUM', 'EMERALD', 'DIAMOND', 'MASTER', 'GRANDMASTER', 'CHALLENGER'];
  const DIVS = ['IV', 'III', 'II', 'I'];
  // the queue ids of the ranked queues with an LP history (riot.rs summarize_games)
  const LP_QUEUES = { 420: 'solo', 440: 'flex', 710: 'r5', 4310: 'classic' };
  const REMAKE_SEC = 300;

  // LP as one line: Diamond I 100 LP = Master 0 LP (Master and above: LP only)
  function lpScore(r) {
    if (!r || !r.tier) return null;
    const i = TIERS.indexOf(r.tier);
    if (i < 0) return null;
    if (i >= 7) return 2800 + (r.lp || 0);
    const d = DIVS.indexOf(r.division);
    if (d < 0) return null;
    return i * 400 + d * 100 + (r.lp || 0);
  }
  const key = r => (r ? `${r.tier}|${r.division}|${r.lp}` : '-');

  // games: [{ id, t, dur?, q (queue id or 'solo'/'flex'/…), win, remake? }] of ONE account (any
  // order, duplicates fine); history: its LP history (oldest first). -> Map id -> LP (signed)
  function forAccount(games, history) {
    const out = new Map();
    const hist = (history || []).filter(e => e && typeof e.t === 'number').slice().sort((a, b) => a.t - b.t);
    if (!hist.length) return out;
    const byQ = new Map();
    const seen = new Set();
    for (const g of games || []) {
      const q = typeof g.q === 'string' ? g.q : LP_QUEUES[g.q];
      const id = String(g.id);
      if (!q || typeof g.t !== 'number' || seen.has(id)) continue;
      seen.add(id);
      // a remake changes no LP: it neither has an LP of its own nor cuts the chain
      if (g.remake || (g.dur != null && g.dur < REMAKE_SEC)) continue;
      if (!byQ.has(q)) byQ.set(q, []);
      byQ.get(q).push(g);
    }
    for (const [q, list] of byQ) {
      list.sort((a, b) => a.t - b.t);
      list.forEach((g, i) => {
        const prev = list[i - 1], next = list[i + 1];
        // the rank before the game – known only if the previous game's change of this queue was
        // recorded (another queue's entry in between still carries the old value)
        if (!prev) return;
        const at = t => { let x = null; for (const e of hist) { if (e.t <= t) x = e; else break; } return x; };
        const before = at(g.t), atPrev = at(prev.t);
        if (!before || !atPrev || key(before[q]) === key(atPrev[q])) return;
        const b = before[q];
        if (lpScore(b) == null) return;
        const end = g.t + (g.dur || 0) * 1000;
        let after = null;
        for (const e of hist) {
          if (e.t <= g.t) continue;
          if (next && e.t >= next.t) break;
          if (key(e[q]) === key(b)) continue;
          if (e.t < end) return;           // changed during the game: the one before's, late
          after = e; break;
        }
        if (!after) return;
        const a = lpScore(after[q]);
        if (a == null) return;
        const d = a - lpScore(b);
        if (!d || Math.abs(d) >= 100 || (g.win ? d < 0 : d > 0)) return;
        out.set(String(g.id), d);
      });
    }
    return out;
  }

  const api = { LP_QUEUES, lpScore, forAccount };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.LpGain = api;
})(typeof window !== 'undefined' ? window : this);
