// Key Numbers: the records of the games the match history shows – the best (or the most telling)
// game for every figure, a click opens it. Eight stand right away (DEFAULT), the rest behind "All".
// Never mixed between modes (the caller passes one mode's games). Another player gets no record that
// shows them up (Riot's policies: "neg"). Shared by the window and the tests (no DOM).
(function (root) {
  const node = typeof module !== 'undefined' && module.exports;
  const St = node ? require('./stats.js') : root.Stats;
  const Mv = node ? require('./mvp.js') : root.Mvp;

  const xv = (p, k) => (p.x && p.x[k] != null ? p.x[k] : null);
  const pos = v => (v != null && v > 0 ? v : null);
  // the game was stored with the later figures (time alive and dead …): a missing one is 0 there
  const late = g => g.players.some(o => o.x && o.x.alive != null);
  // the placement's score (0–10), once per game object
  const placed = new WeakMap();
  function score(g, p) {
    if (g.lite || !g.players || g.players.length < 2) return null;
    if (!placed.has(g)) placed.set(g, Mv.placements(g));
    const i = g.players.indexOf(p);
    return i < 0 ? null : placed.get(g).rating(i);
  }
  // the own first champion kill of the game (seconds), null without kills stored
  function firstKill(g, p) {
    const i = g.players.indexOf(p);
    let t = null;
    St.eachKill(g, (s, by, victim) => { if (by === i && victim >= 0) { t = s; return true; } return false; });
    return t;
  }
  // the own first death of the game (seconds); null without kills stored or without a death
  function firstDeath(g, p) {
    const i = g.players.indexOf(p);
    let t = null;
    St.eachKill(g, (s, by, victim) => { if (victim === i) { t = s; return true; } return false; });
    return t;
  }
  // the longest stretch alive: a game without a death is alive all through (Riot's own figure is 0
  // there – and with deaths it is the longest of the stretches, also the one after the last death)
  const alive = (g, p) => (p.d === 0 && g.dur > 0 ? g.dur : pos(xv(p, 'alive')));
  // the team gold furthest behind in a game that was won (a comeback), null otherwise
  function comeback(g, p) {
    if (!p.win) return null;
    let low = 0;
    for (let m = 0; m < St.mins(g.gold); m++) { const d = St.teamGoldDiffAt(g, p, m); if (d != null && d < low) low = d; }
    return pos(-low);
  }
  // the CS lead over the lane opponent at minute 10
  function csLead(g, p) {
    const o = St.laneOpponent(g, p);
    if (!o) return null;
    const a = St.csAt(g, g.players.indexOf(p), 10), b = St.csAt(g, g.players.indexOf(o), 10);
    return a == null || b == null ? null : pos(a - b);
  }
  const ALL = ['sr', 'aram', 'arena'], RIFT = ['sr'], NO_ARENA = ['sr', 'aram'];
  // id, best: 'max' | 'min', fmt (the window formats), modes, neg: not for another player, get(g, p)
  const RECORDS = [
    { id: 'score', best: 'max', fmt: 'score', modes: ALL, get: score },
    { id: 'kills', best: 'max', fmt: 'int', modes: ALL, get: (g, p) => pos(p.k) },
    { id: 'kda', best: 'max', fmt: 'kda', modes: ALL, get: (g, p) => (St.perfect(p) ? 1000 + p.k + p.a : St.kda(p.k, p.d, p.a)) },
    { id: 'dmg', best: 'max', fmt: 'big', modes: ALL, get: (g, p) => pos(p.dmg) },
    { id: 'stomp', best: 'max', fmt: 'gold', modes: RIFT, get: (g, p) => pos(St.goldDiffAt(g, p, 15)) },
    { id: 'csMin', best: 'max', fmt: 'dec1', modes: NO_ARENA, get: (g, p) => (g.dur > 0 ? pos(St.csMin(g, p)) : null) },
    { id: 'vis', best: 'max', fmt: 'int', modes: RIFT, get: (g, p) => pos(p.vis) },
    { id: 'alive', best: 'max', fmt: 'time', modes: ALL, get: alive },
    // behind "All"
    { id: 'deaths', best: 'max', fmt: 'int', modes: ALL, neg: true, get: (g, p) => pos(p.d) },
    { id: 'kp', best: 'max', fmt: 'pct', modes: NO_ARENA, get: (g, p) => pos(St.kp(g, p)) },
    { id: 'spree', best: 'max', fmt: 'int', modes: ALL, get: (g, p) => pos(xv(p, 'spree')) },
    { id: 'firstKill', best: 'min', fmt: 'time', modes: NO_ARENA, get: firstKill },
    { id: 'comeback', best: 'max', fmt: 'gold', modes: NO_ARENA, get: comeback },
    { id: 'csLead', best: 'max', fmt: 'int', modes: RIFT, get: csLead },
    { id: 'xpLead', best: 'max', fmt: 'big', modes: RIFT, get: (g, p) => pos(St.xpDiffAt(g, p, 15)) },
    { id: 'gold', best: 'max', fmt: 'big', modes: ALL, get: (g, p) => pos(p.gold) },
    { id: 'cs', best: 'max', fmt: 'int', modes: NO_ARENA, get: (g, p) => pos(p.cs) },
    { id: 'wards', best: 'max', fmt: 'int', modes: RIFT, get: (g, p) => pos(xv(p, 'wards')) },
    { id: 'pinks', best: 'max', fmt: 'int', modes: RIFT, get: (g, p) => pos(xv(p, 'pinks')) },
    { id: 'wardsKilled', best: 'max', fmt: 'int', modes: RIFT, get: (g, p) => pos(xv(p, 'wardsKilled')) },
    { id: 'turretDmg', best: 'max', fmt: 'big', modes: NO_ARENA, get: (g, p) => pos(xv(p, 'turretDmg')) },
    { id: 'obj', best: 'max', fmt: 'big', modes: RIFT, get: (g, p) => pos(xv(p, 'obj')) },
    { id: 'steals', best: 'max', fmt: 'int', modes: RIFT, get: (g, p) => pos(xv(p, 'steals')) },
    { id: 'taken', best: 'max', fmt: 'big', modes: ALL, get: (g, p) => pos(xv(p, 'taken')) },
    { id: 'mitig', best: 'max', fmt: 'big', modes: ALL, get: (g, p) => pos(xv(p, 'mitig')) },
    { id: 'heal', best: 'max', fmt: 'big', modes: ALL, get: (g, p) => pos(xv(p, 'heal')) },
    { id: 'shield', best: 'max', fmt: 'big', modes: ALL, get: (g, p) => pos(xv(p, 'shield')) },
    { id: 'crit', best: 'max', fmt: 'int', modes: ALL, get: (g, p) => pos(xv(p, 'crit')) },
    { id: 'dead', best: 'min', fmt: 'time', modes: ALL, get: (g, p) => (late(g) ? xv(p, 'dead') || 0 : null) },
    { id: 'firstDeath', best: 'min', fmt: 'time', modes: NO_ARENA, neg: true, get: firstDeath },
    { id: 'leastDmg', best: 'min', fmt: 'big', modes: ALL, neg: true, get: (g, p) => (Number.isFinite(p.dmg) ? p.dmg : null) },
    { id: 'long', best: 'max', fmt: 'time', modes: ALL, get: g => pos(g.dur) },
    { id: 'short', best: 'min', fmt: 'time', modes: ALL, get: g => pos(g.dur) },
    { id: 'shortWin', best: 'min', fmt: 'time', modes: ALL, get: (g, p) => (p.win ? pos(g.dur) : null) },
  ];
  const DEFAULT = 8;
  // the other modes (the client's gameMode) get the records of the mode they are played like –
  // Swiftplay and Classic 5v5 on the Rift, ARAM: Mayhem on the ARAM map; still never mixed with it
  const LIKE = { SWIFTPLAY: 'sr', JADE: 'sr', KIWI: 'aram', KIWI_JADE: 'aram', URF: 'sr', ARURF: 'sr' };
  const baseOf = mode => (ALL.includes(mode) ? mode : LIKE[mode] || 'other');

  // rows: [{ g, p }] of one mode (remakes out); mode: 'sr' | 'aram' | 'arena' or another gameMode
  // (LIKE); others: another player's
  // → [{ id, fmt, v, g, p, def }] – every record with a value, the eight first ones marked def
  function records(rows, mode, { others = false } = {}) {
    const out = [];
    const base = baseOf(mode);
    RECORDS.forEach((r, i) => {
      // a mode of its own nobody knows: the records every mode has
      if (!(base === 'other' ? r.modes === ALL : r.modes.includes(base)) || (others && r.neg)) return;
      let best = null;
      for (const x of rows) {
        let v;
        try { v = r.get(x.g, x.p); } catch { v = null; }
        if (v == null || !Number.isFinite(v)) continue;
        if (!best || (r.best === 'max' ? v > best.v : v < best.v) || (v === best.v && x.g.t > best.g.t)) best = { v, g: x.g, p: x.p };
      }
      if (best) out.push({ id: r.id, fmt: r.fmt, def: i < DEFAULT, ...best });
    });
    return out;
  }

  const api = { RECORDS, DEFAULT, LIKE, records };
  if (node) module.exports = api;
  else root.KeyNums = api;
})(typeof window !== 'undefined' ? window : this);
