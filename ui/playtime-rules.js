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
