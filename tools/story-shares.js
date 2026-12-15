// node tools/story-shares.js [data folder] – how often each sentence of the score window's story
// (ui/story.js) comes, per mode (Summoner's Rift, ARAM, Arena), for an own account (every
// sentence) and for another player (only neutral and good ones), on the stored games: the own
// store (matches) and the one Live fills (matches-others), each game once, remakes and games
// without a timeline left out. Tune ui/story.js's STORY until every sentence comes in a sensible
// share of the games. Reads only; prints no names.
const fs = require('fs'), path = require('path');
const UI = path.join(__dirname, '..', 'ui') + path.sep;
const St = require(UI + 'stats.js'), Mvp = require(UI + 'mvp.js'), Story = require(UI + 'story.js');
const DATA = process.argv[2] || path.join(process.env.APPDATA || '', 'rift-switch');
const games = new Map();
for (const dir of ['matches-others', 'matches']) {
  const f = path.join(DATA, dir, 'games.jsonl');
  if (!fs.existsSync(f)) continue;
  for (const l of fs.readFileSync(f, 'utf8').split('\n')) {
    if (!l.trim()) continue;
    let g; try { g = JSON.parse(l); } catch { continue; }
    if (g.lite || !g.players || St.isRemake(g)) continue;
    const old = games.get(String(g.id));
    if (!old || (g.v || 0) >= (old.v || 0)) games.set(String(g.id), St.packGame(g));
  }
}
const count = {};
for (const g of games.values()) {
  const mode = Story.modeOf(g);
  const tl = mode && Mvp.timeline(g);
  if (!tl) continue;
  const pl = Mvp.placements(g);
  const c = count[mode] || (count[mode] = { games: 0, rows: 0, own: {}, other: {}, ownGame: {}, otherGame: {} });
  c.games++;
  g.players.forEach((p, i) => {
    c.rows++;
    for (const [who, own] of [['own', true], ['other', false]]) {
      const lines = Story.of(g, i, { own, tl, pl });
      const game = lines.length && lines[0].k && !/^st\.(bestLoser|strongAll|weakAll|lane|laneLost|grew|faded|ph\.|carried|steady)/.test(lines[0].k) ? lines[0].k : '–';
      const player = lines.find(x => /^st\.(bestLoser|strongAll|weakAll|lane|laneLost|grew|faded|ph\.|carried|steady)/.test(x.k));
      c[who + 'Game'][game] = (c[who + 'Game'][game] || 0) + 1;
      const pk = player ? player.k : '–';
      c[who][pk] = (c[who][pk] || 0) + 1;
    }
  });
}
const pct = (n, all) => (100 * n / all).toFixed(1).padStart(5) + ' %';
for (const [mode, c] of Object.entries(count)) {
  console.log(`\n== ${mode}: ${c.games} games, ${c.rows} players`);
  for (const part of ['Game', '']) {
    const keys = [...new Set([...Object.keys(c['own' + part]), ...Object.keys(c['other' + part])])].sort((a, b) => (c['own' + part][b] || 0) - (c['own' + part][a] || 0));
    console.log(part ? '  the game          own      other' : '  the player        own      other');
    for (const k of keys) console.log('  ' + k.padEnd(16), pct(c['own' + part][k] || 0, c.rows), pct(c['other' + part][k] || 0, c.rows));
  }
}
