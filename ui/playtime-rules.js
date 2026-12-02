// The numbers behind the play time estimate (mastery points -> games -> hours), each with its source.
// One plain number, no range: points ÷ points per game × (minutes per game + 7 around it). Sources checked
// 24.11.2026; points per game before / after the rework checked on 30.11.2026.
(function (root) {
  const PLAYTIME_RULES = {
    // Points per game on average (a win gives much more, a loss much less) – Riot publishes no numbers:
    // before the mastery rework of May 2024 (patch 14.10) ~600 (Jack J Gaming 2023, 1M games: loss
    // ~100–300, win ~900–1,100; the user's own games: ~150 / ~1,050), after it ~1,075 (the user's own
    // games: loss ~800, win ~1,300 – no source names figures). The points can't be split by date: the
    // share of games played before the rework comes from the account's age (as if played evenly since
    // then), or from the slider in Mastery; 50 % for an account whose age isn't known.
    pointsBefore: 600,
    pointsAfter: 1075,
    start: '2015-03-01',  // champion mastery came out in spring 2015, nobody has points from before
    rework: '2024-05-15', // patch 14.10
    pointsSrc: 'Jack J Gaming 2023 (before: win ~900–1,100, loss ~100–300); the user\'s own games (before ~600, after ~1,050–1,100)',
    // The second source: the XP behind the account's level. XP from one level to the next – 1 to 49, then
    // the 25 from level 50 on, again and again (wiki.leagueoflegends.com, Experience (summoner); checked
    // on 02.12.2026 against the client: level 58 → 3,072, level 391 → 3,360).
    levelXp: [144, 144, 192, 240, 336, 432, 528, 624, 720, 816, 912, 984, 1056, 1128, 1344, 1440, 1536, 1680, 1824, 1968, 2112, 2208,
      2304, 2304, 2496, 2496, 2592, 2688, 2688, 2688, 2688, 2688, 2784, 2784, 2784, 2880, 2880, 2880, 3072, 3072, 3168, 3168, 3264,
      3264, 3360, 3360, 3456, 3456, 3456],
    levelXpLoop: [2592, 2688, 2688, 2688, 2688, 2880, 2880, 2880, 3072, 3072, 3072, 3264, 3264, 3264, 3360, 3360, 3360, 3456, 3456,
      3456, 3456, 3552, 3552, 3648, 3648],
    levels: '2017-11-08', // patch 7.22: levels beyond 30; until then everyone stopped at 30
    // XP of a game: 6 a minute + 6 (mean of win 0.11/s + 6.6 and loss 0.09/s + 5.4, same wiki page). Until
    // January 2025 400 more for the first win of a day, since then 40 % more on every game instead
    // (173 stored games of an account that went from level 30 to 46: 43,200 XP by this, 47,400 in fact).
    xpMinute: 6, xpBase: 6, firstWin: 400, xpChange: '2025-01-23', xpFactor: 1.4,
    gamesPerDay: 3.5,     // on a day with games, for an account with too few stored games of its own
    maxApart: 2,          // mastery and level further apart than this: only mastery counts
    // average game length in minutes when an account has too few stored games of its own
    minutes: {
      sr: 28.5,     // tier averages ~26–31 min (e.g. Gold 30:06, Challenger 25:52) – bo3.gg
      aram: 20,     // about 20 min on Howling Abyss – gameriv.com
    },
    minutesSrc: 'bo3.gg, gameriv.com',
    // on top of every game: queue, champ select, loading screen and the post-game screen
    extraMinutes: 7,
    // from this many stored games on a map, the account's own average length is used instead
    minOwnGames: 10,
  };
  if (typeof module !== 'undefined' && module.exports) module.exports = PLAYTIME_RULES;
  else root.PLAYTIME_RULES = PLAYTIME_RULES;
})(typeof window !== 'undefined' ? window : this);
