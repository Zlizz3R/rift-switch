# Rift Switch – every feature

[← Back to the README](../README.md)

## The pages

### 👤 Accounts

<img src="screens/accounts.png" alt="Accounts page with tiles and the detail panel">

- **Log in** with a double click, the button in the panel, the tray menu or the Windows jump list. The app checks
  where the Riot Client is first: already signed in → it just presses *Play*; login screen open → it signs in
  without a restart; Riot closed, but this account is still the one it would sign in with → its sign-in stays
  untouched and League just starts; otherwise it leaves your lobby, closes League, swaps the session and presses
  *Play* for you.
- **Every tile** shows Riot ID, icon, level, server and ranks (Solo/Duo, Flex, Ranked 5v5, Classic 5v5) with win
  rate – which of these you see is up to you (the slider button).
- **The panel** on the right: ranks, last played, decay warning, Blue Essence, RP, champions, skins, honor and mastery
  score, LP chart, the last game, *Overview* (this account alone in the Overview), *Login* (edit the saved login,
  copy its name or password), *Open with* (op.gg, Porofessor, League of Graphs, Mobalytics, u.gg), note, move and
  remove.
- **Two marks top right** – a check: *Auto-login ready* (a password is saved and typed for you); a bolt:
  *Quick-Switch* – green when a saved "Stay signed in" sign-in swaps in and signs in by itself, amber when it was
  last renewed over 30 days ago (Riot may ask for the password again), faint and dashed when there is none yet.
  Now and then a red **!** joins them: something in the account's loot runs out within 30 days (its hover text says
  what, and which chests and keys wait there).
- **The split** – next to the title: which split of the season it is and the days left (from the League client).
- **Penalties on the tile** – leaver locks and dodge timers with the time left; a low priority queue with the games
  left and the wait per game.
- **Ranked readiness** – what a fresh account still needs (level 30, 20 champions, 10 normal games) plus Riot's own
  restrictions.
- **A new Riot ID** (renamed outside the app) – the tile takes it over and says so once; the old name stays in
  the panel and the search still finds it.
- **Categories**, search, sorting, drag & drop, and **several at once**: Ctrl+click, Shift+click or draw a box – then
  note, category, *Open with* or remove for all of them.

<details>
<summary><b>Three layouts</b> – tiles, small tiles or a list</summary>

<img src="screens/list.png" alt="Accounts as a list">

The list shows what the tile options switch on; clicking, the menu, dragging and picking work just like on tiles.
</details>

<details>
<summary><b>Logging in, step by step</b></summary>

<img src="screens/login-steps.png" alt="Login steps screen">

Saving the sign-in, Riot Client, entering the login, *Play*, League starting – you can hide it or cancel.

- An account with a **penalty** (leaver lock, low priority, dodge timer) always asks first.
- After the login the app checks that the **account you picked** is the one that signed in.
- **Code or captcha?** You get clear steps and an *Open Riot Client* button – the app notices the sign-in and goes on
  by itself.
</details>

<details>
<summary><b>Adding many accounts at once</b></summary>

<img src="screens/bulk-add.png" alt="Adding many accounts from a pasted list">

Paste a list – one account per line: `user:password`, `user--Name#TAG--password` (LeagueAccounts format),
`user;password;Name#TAG;note` (also tab or `|`), a Riot ID alone, or blocks of `Username: …` / `Password: …` /
`Riot ID: …` lines. You see what was understood (and what wasn't) before anything is saved, and you can put them all
into one category.
</details>

### 📈 Overview

<img src="screens/performance.png" alt="Overview: Performance – the key figures with the traits, champions and roles">

- **One page for your accounts and for anyone else**: a head with the splash art of the champion played most,
  the avatar(s), Solo/Duo and Flex with their crest, *Open with* (op.gg's multi-search for several accounts), the
  account chips – and the **player search** (Ctrl+K). The same tabs for everyone, in a bar right under the pages:
  **Performance**, **Traits**, **Mastery**, **Match history**, **LP history**, **Seasons** and **Year** – another player's
  page has all of them but the LP history and the Year, plus the games with you.
- **Showcase** – your favourite skins, icons, ward skins and emotes from all your accounts in the Overview's head,
  over the splash art: any mix, your order, small, medium or large (*★ Showcase* next to the search); skins can be
  picked by rarity, Legacy and the year you got them. Only you see it.
- **Performance** – the start page: one strip with the key figures (games with wins and losses, win rate, KDA, CS,
  damage, kill participation, vision), each with its trend – the last 10 games against the 10 before – and your
  traits right next to them (*Traits →* opens them all). Then the champions, the roles, the play style and the map.
  The queues start on *All ranked* (Solo/Duo, Flex, Ranked 5v5, Clash); an ARAM player starts on ARAM (the share of
  the team instead of roles and play style, and ARAM's own map).

<img src="screens/overview.png" alt="LP history of all accounts in one chart">

- **LP history** – every account in one chart, on coloured tier bands. Hover: every account's rank on that day.
- **Any combination of queues** – Solo/Duo, Flex, Ranked 5v5, Classic 5v5: one colour per account, one line style
  per queue.
- **7 / 30 / 90 days or everything** – ranked games, wins and losses, LP won or lost and the best climb, for all
  accounts together and for each one.
- **A goal per account and queue** (e.g. Diamond II) with a progress bar and the LP still to go.
- **Placements**: an account in them says so ("Placements 2/5") instead of "Unranked".
- **Key figures** across all accounts (games, win rate, LP, best climb, most played champion, busiest account) and each
  account's **season peak** and last season's rank, straight from the client.

<details>
<summary><b>Performance, champions, play style, map, traits, mastery, seasons</b></summary>

- **Performance** – one page with one filter (account, queue, season or ranked split, last 7 / 30 / 90 days or your own dates, role –
  and **only the newest games**: last 10, 20, 50, 100, 200 or a number of your own): the strip with the key figures
  and the traits on top – **the traits follow the filter too** – then four cards: Champions on the left, the map, the
  play style and the roles beside them:
- **Champions** – the op.gg-style list: KDA, CS, win rate and games per champion. **A click on a champion** shows only
  its games on every other card – figures, traits, map, roles, play style (again, or ✕: every champion); its ↗ opens
  those games in the match history.
- **Roles** – each position's share of your games, how many, and its win rate.

<img src="screens/play-style.png" alt="Play style: a radar against the lane opponent">

- **Play style** – a radar of you against your lane opponent in the same games (farm, damage, gold, kill
  participation, vision, survival, lane phase, objectives – dragons to inhibitors); 100 % = as good as him; from one
  game on. No total score.
  **Another player** (Live, the player page) gets a *play profile* instead: eight areas – fighting, farming, gold
  generation, vision, survival, objectives (every objective, towers and inhibitors included), roaming, consistency – each weighed against what is usual for the role, the
  shape only: no figures and never against one opponent (Riot's policies: no player shown up by their performance).
  Your own accounts can switch to it too (*Exact* | *Play profile*) – to see yourself the way others do.
- **Mastery** – every champion's points over all accounts, milestones up to 10 million, and the play time behind
  them (points ÷ points per game × game length + 7 minutes around each game; ~600 points a game before Riot's
  rework of May 2024, ~1,075 since; Riot publishes no numbers). How many of the games were before
  comes from each account's age – its oldest champion, skin or icon, as if played evenly since – or from you, with the
  slider. The estimated total play time checks mastery against the XP behind the account level: both give games per
  month, their average counts for every month the account exists, the years before mastery came out (2015)
  included (if one says more than double the other, only mastery counts).
  The mastery traits name every champion past a milestone (5 and 10 million included).

<img src="screens/tags.png" alt="Tags: strengths and things to work on">

- **Traits** – "Great farmer", "Lane tyrant", "Dies to ganks" …: your strengths and things to work on from your ranked
  games, per role – or *All roles* at once, each tag with its role and that role's share of your games – each with
  the numbers behind it. "Too little data" is never shown as "not met".
  **ARAM** has 32 traits of its own (damage dealer, team fighter, frontliner, healing machine, CC machine, multikill
  and quadra hunter, team carry, finisher, enabler, poke master, tower crusher, gold machine, iron skin, spell slinger
  or weapon master, never gives up, late or early game …) and **Arena** 31 (podium regular, crown collector,
  finalist, carry of the team, kill leader, always in on it, Arena specialist, damage dealer, survivor, wingman,
  frontliner, healing machine, gold machine, iron skin, true damage dealer, champion collector …), each measured
  against the games of the other players in that mode – also on Live's cards in an ARAM or Arena game.
  Other players (Live, the player page) only get what speaks for them – the things to work on are for your own accounts;
  an enemy on Live may carry "Smurf?" (a low level with ranked games).
- **Map** – Summoner's Rift, ARAM's map (its one lane from base to base: own base, own towers, the middle, enemy
  towers, enemy base) or Arena (*All arenas* on top of each other, or one of its seven; a switch when the games are
  on more than one map) – where you kill, die
  and help: **Kills, Deaths and Assists**, each on or off (the same filter: account, queue, season, role), for a game
  phase – before 10 minutes, 10–20, after 20 – or any minutes you pick on the minute chart under the map (kills and
  assists up, deaths down). Seen from the blue side, with the spots that stand out ("Before 10 min: 45 % of the
  deaths: top river") and every zone with each kind's number and bar.
- **Seasons** – what the client tells about the last season (tiles with the crest), your stored games per year, and
  earlier seasons you paste in yourself – op.gg's season table just as it is copied, or one season per line, Elo for
  seasons 1 and 2 (shown with the tier it roughly was) – as a table with each old season's year, the seasons in
  between that nobody entered, and a line of crests up to now. Three sources, never added up.
- **Year** – one calendar year of the chosen accounts as a card (after Riot's *Year in LoL*): games with wins and
  losses, win rate and play time over the splash art of your most played champion, the six champions played most
  (games, win rate, kills, KDA, hours), the five roles with games and win rate, and the totals – kills, assists,
  damage, gold, CS, pentakills. Next to it **every mode as a bar**, by games, hours, kills or damage. Only the stored
  games count (the card says how many), no Practice Tool (`yearmath.js`, `year-view.js`).
</details>

### 🧰 Collection

<img src="screens/collection.png" alt="Collection: search across all accounts">

Owned champions, skins and loot shards of every account – and **one search across all of them**: which account has
Ahri, a K/DA skin or an Ashe shard? Without a search: champions, skins, chromas, ward skins, icons, emotes, finishers,
rune pages and Blue Essence per account, and all accounts together. The second tab, **By rarity**: skins, chromas,
ward skins and icons by rarity – and **Legacy** (no longer sold) in a column of its own, since a skin can be Legacy
and Mythic at once. "Rare" skins are the ones never sold in the shop (Victorious, the Arcane skins …). (Read while
you are logged in to that account.)

### 📊 Match history

<img src="screens/matches.png" alt="Match history with a game opened">

A tab of the Overview – its accounts are the Overview's chips.

- **Every game of every account** in one list, kept by Rift Switch itself – no limit, also with League closed. Each
  row shows your **placement** in that game (MVP or #n) and your **score** (0–10) next to the items and augments.
  One **Load** button (on every page) fetches everything at once: collection, mastery, ranks and the 200 newest
  games of every account – the most the League client hands out. Rift Switch keeps them all, so the history grows
  with every Load – and it **loads by itself** when an account signs in (Settings → Logging in; once per account in
  30 minutes, never while queueing, in champion select or a game). Your own games also keep the client's raw data (gzip, up to 2 × 100 MB); other players'
  games (from Live) stay 90 days – a year in their short form from the match list – and at most 5 GB (Settings → Data: 500 MB to 5 GB).
- **LP per ranked game**, left of the champion: what League's end screen said (Rift Switch notes it the moment the
  client reports it); for older games worked out from the ranks it recorded before and after – and left empty where
  that isn't certain (Rift Switch wasn't running between two games, say).
- **Filters**: account, any combination of queues (Swiftplay is one of its own), time (also a season or a ranked split) or your own dates, wins/losses,
  champion, sorting (also the shortest games and your score, highest or lowest), and more (kills, deaths, KDA,
  multikills). The summary above the list counts what the filters show: win rate, KDA, CS/min,
  damage, time played, the usual game length, days played, the busiest and the quietest weekday, the busiest hour,
  streaks; **Account records** (longest win and losing streak, most games in a day, longest session, best day,
  longest break – a click puts their games on top) – and **Key Numbers**:
  34 records (highest score, hardest lane stomp, longest time alive, biggest comeback, earliest kill …), eight at
  once and the rest behind *All records*, each a click away from its game.
- **Most played**: your top five champions, games and **play time per account**, and the teammates you played with
  most – each with its win rate; a click on a champion or a teammate shows only those games. The **role quest's item**
  (the ADC's boots, the top's Teleport …) has a slot of its own and settles the position of a game for certain. **Clash** and **Custom** games have their own filters.
- **Click a name** (here, on Live or after a game): the **player page** – the same page as your own Overview for any
  player, from their 200 newest games (first every game's details, then the timelines): *Performance* (key figures,
  traits, champions, roles, play profile, map – by queue and role), *Traits*, *Mastery* (their points and the play
  time behind them), *Match history* (the games with you on top, the same queue bar, champions and premades to click) and *Seasons* – with *Open with* (op.gg …). League
  seemed closed? *Try again* asks at once. **Back / forward** arrows in the title
  bar (also Alt+← / Alt+→ and the mouse's side buttons) go through the pages like a browser. The **search** in the
  Overview's head (Ctrl+K) finds anyone: suggestions from everyone in your games, any other Riot ID looked up through
  the client (without a tag: your server's, like EUW). League closed? The page says so instead of waiting.
- **Open a game**: every player's stats, items, runes and ranks (and in Arena and ARAM: Mayhem every player's
  augments, right of the gold; Arena's six teams by their placing) – the table's figures are yours to choose
  (*Columns*: damage, taken, gold, per minute, mitigated, healing, objectives, towers, crowd control, wards; up to
  five) – the **placement** of all ten with MVP (always the best of the winners; the best of the losers in purple, also when that one is #1) and a **score**
  from 0 to 10 (5 = an average game; hover it for that player's curve and a sentence or two about the game – a comeback, a
  lead lost, even until a late Baron, ahead of the lane opponent, the best of the losers …; other players get only neutral or
  good ones – and that game's traits, strengths only, each explained on hover): only the performance counts, not the result – every player against what is usual for that champion on
  that role, tuned on thousands of stored games so that every role is MVP equally often – the **score over the game**, minute by minute,
  for any two players (the game as if it had ended then) – **who queued together**, the party's heads beside each member's champion: your own lobby
  noted during the game, others worked out from the games they shared around then (`parties.rs`) – team gold over time (hover for the lead at each
  minute), any two players side by side – and its **replay**: download it and watch it in League (games of the
  current patch on the server League runs on).

### ⚡ Live

<img src="screens/live.png" alt="Live page in champion select">

- **Lobby, champion select and in game** – everyone's Solo/Duo and Flex rank, and a **Multi op.gg** button for the
  enemy team.
- **Clash** – your next opponents with their ranks as soon as the bracket is out.
- **Penalties & waiting times** right on the row of whoever has them in the lobby – your own accounts and the other
  players the client names – and of the account you are on in champion select or a game.

<img src="screens/live-game.png" alt="Live: the ten players of a game as cards">

- **The ten players of your game** from the loading screen on: two rows, lane opponents face to face, rank, win rate
  on this champion, main role, mastery and traits in three tiers (*Key*: what you can act on, *More*, *All* – the rest
  of a card behind "+n") – from each player's newest games (all ten players' details for the newest 50 ranked ones).
  The League client hands out **one match list at a time** (200 games take ~12 s, every other request waits), so Live
  reads them one by one – the enemies first, 200 games in champion select, 50 once the game loads (~4 s each) – and
  asks again for a list that didn't come; then 12 games on their way at all times, the players in turn, **first every
  game's details, then the timelines**, with a progress bar; also while the window is in the tray. A game only counts
  as failed when the client says no. Every round goes into `scout.log`. A player the game hides (**streamer mode**)
  gets a card with the champion and a note – never looked up. **Premades** (your own lobby, and others who played
  together before) get a coloured frame, players you met before a tag ("Yesterday: enemy (Kennen)"), and each team's
  **damage mix** (AD / AP / True) shows what to build against.
- **One page for the running game** – blue side always on top, red side below (a team none of whose players is in the
  running game is left out: League kept the last game's enemies in a custom game played alone); colours go by team (yours blue, the
  enemies red), not by side. Between the rows a band shows each team's **average rank** (Solo/Duo and Flex – the mean
  of the ranks that are visible, never an MMR) and damage mix, parted by a gold line from corner to corner of the middle cards; rows, band and cards fill the window. On every card (both teams) the
  **summoner spells**, big, in a strip of their own on the card's edge towards the band (lane opponents' spells face each other): click one when it's used and its cooldown runs on the icon (Ionian Boots counted; the first ping
  in the team chat starts it too, switchable by *Chat pings*; a ping in a cooldown's last 30 s starts it anew – the spell
  was used again). A left click never takes a running cooldown away; the right click does, or starts a ready one.
  A line a teammate types, "Nami Flash 14:32, Lee Sin Flash 15:10" (game time each is back), sets those times (when
  they lie ahead and within the spell's cooldown). *Copy for chat* (1.4.9) is gone: League's game chat takes nothing
  pasted. Your own team's are read off the scoreboard while you hold
  Tab: League draws each ally's running cooldown on it as a clock, and its hand tells the time left (`tabspells.rs`; needs
  the Tab overlay switched on; not for Smite). A top laner without Teleport gets a third spell with the top quest: its own
  Teleport, 6:30. Under the rows: your build (start items, order, boots,
  items – no runes in a game) and the skill order, and the matchup links at the top (`live-spells.js`, `scout-view.js`).
- **After the game**: the overview of both teams stands the moment the end screen opens – while you still honor –
  from the client's end-of-game numbers: K/D/A, CS, items, damage, taken, gold, placement, MVP and score. When the match history
  has the game it takes over (with what changed in your tags, ▲ / ▼); lane against lane, the gold lead and the replay
  are one click away in the match history.
- **Add friend** – a button at other players (the Live cards, the lobby, a game's table with the mouse on the row, the
  player page): one click sends the friend request in League. Not at your own accounts, friends and players whose name
  League hides; someone who has asked you is accepted. Nothing is sent without a click (`friends.js`, `riot.rs`).
- **Your own notes on other players** – free text and a good / bad mark, written with the pencil on a card or row
  or on the player page; shown wherever you meet that player again. Only on this PC (`player-notes.json`), never in
  streamer mode.
- A **blue dot** on *Live* while a game is on (champion select or in game), whatever page you are on.

<details>
<summary><b>Champ select helper</b></summary>

<img src="screens/helper.png" alt="Champ select helper: best picks against the enemy laner">

Keep a pool of your champions – typed in, or *Add from match history*: every champion you played 3+ times on the lane in
the last 180 days. The lane is the one Riot assigned you, else your main role from the match history until you pick one. Both teams
are shown lane by lane: yours as assigned, the enemies guessed from a **lane table of every stored game** – your own
and every other player's game Live and the player pages read (also the short ones from match lists), each player
once, by month for half a year (this and last month count fully). It grows with every game you play with the app
open. In champion select the enemy picks appear as pictures – Riot hides their positions, so the app marks the
likely laner (all five placed together). Your pool is ranked against him by the **matchups in the stored games** (every
game with all ten players: who met whom on this lane, and who won) **and in Riot's official statistics** (the same counts as
the Matchup tab of the builds), added up, with the number of games from each (the tooltip) – plus your own record
against him and your win rate on each champion. Nothing is fetched from websites; *Lolalytics ↗* (your champion – or any pick of your pool –
against him, the last 30 days, the enemy on your lane) and *counterstats.net ↗* open those sites in your browser if you
want a second opinion. On a wide window the helper sits right of the players.

**Builds** (the card under the helper): first from Riot's official API – ranked games (Emerald and up) counted
around the clock on GitHub (one run after the other), with the starts, every item in buying order (item 1, boots, item 2 … up to 8 choices each), the skill order and whole rune pages with
shards; where a champion has fewer than 20 games there, from your champion on your lane in every stored game of the last 90 days –
champion values, not the matchup; ARAM has its own numbers, Arena none (Riot allows no win rates of Arena items). Where nobody is given a position (the Practice Tool, blind pick) the builds are the champion's most played position's, and the card names it. The three most played keystones, each with its most played whole rune page, in an editor like League's
own page (click a rune or shard to change it); *Import ingame* puts the page into League as "RS: …" (only on your
click). Boots and items come from the inventory at the end of each game, best win rate
first – League's client hands out no purchase order, so there is no starter or first item. *Create as item set* puts
them onto the signed-in account; with the box ticked that happens by itself when you lock in a champion (champion select is
asked every second; a pick locked in its last second – the Practice Tool starts at once – is looked up as the game
starts and its sets are written while the game loads – the one write during a game). Two sets go
on: the champion's and, once the enemy on your lane is known (Riot shows it, or the lane table guesses it from the enemy
picks), the matchup's – from the official counts of that matchup, also when there are only a few games. Items only one
champion can have (Kalista's spear, Gangplank's upgrades) are never in them. In Swiftplay the items it sells under
numbers of its own (Thornmail 323075 and 25 more on patch 16.24) are written with those numbers.
- **Build styles** – where a champion is played in more than one way on a position (AP, AD, Lethality, Bruiser,
  Tank, Hybrid – read from each game's finished items), tabs above the runes, most played first with their win
  rate. The pick is kept per champion; runes, items, skills, spells and the automatic item set follow it.
- **Summoner spells** – click a pair to put it on (a spell you have keeps its key); ⇄ swaps D and F.
- **Skill order** – the level 1 skill before the max order (many start with another skill than they max).
</details>

### 🔧 Tools & settings

- **Tools** – refresh ranks, close all Riot processes, restart League, fix a Vanguard error (restarts Vanguard
  and League, no PC restart), clear the Riot Client cache (sign-ins stay),
  open the logs or the app's data folder, **save a diagnostics file** for a bug report (names, ids and your user
  folder are taken out), open **League's patch notes** (Riot's list, newest first, in the app's language where Riot
  has it). **Reload League's window** (also *Stuck? Reload* in Live's lobby and champ select) rebuilds
  League's window from the client's state – for a lobby out of step, a missing accept button or "Something went
  wrong" in champ select; lobby, queue and champ select go on.
- **In-game import** (Settings) – runes, summoner spells and the build as an item set by themselves in champ select;
  new item sets into the shared pool at sign-in (both item set switches are on by default); every account's game settings from one main account.
- **Game settings for every account** (Tools) – mouse speed, minimap, interface, sound and hotkeys of one
  account saved as a profile and put on any other. Three lines: always apply at sign-in (a profile or another
  account's latest settings; per account *off* for shared accounts, or another one), apply by hand, save the current
  ones as a profile (the bin in the list deletes a profile; accounts always stay). Changes you make in League are kept
  by themselves after every game. A profile carries the parts you pick. Before anything is written the account's own settings are kept – its first backup, the
  original, always stays – and every backup comes back with one click (`game-settings.json`).
- **Item sets for every account** (Tools, the card next to the game settings) – the item sets of the account League
  is open on go into a shared list (all or one by one), and every account gets them at once and when it signs in.
  An account's own sets stay; single accounts can be left out; each account's own list before the first change is
  kept and comes back with one click. A set taken out of the list goes off the accounts that got it from here
  (`item-sets.json`).
- **Stream your game** (Stream, a page of its own next to Tools: one card to stream, one to watch) – the game live to up to three friends, straight from your PC: *Start
  stream* opens a room and copies its code (`KRM7-X2QP`); a friend types it under *Watch a friend* and gets a window of
  its own. Only the game window is captured (Windows Graphics Capture, as OBS offers it – overlays, Discord and the desktop
  are never in it), turned into AV1 by the graphics card's own encoder (H.264 at most 3840 wide on older cards).
  **Game sound** goes with it as a second track: only League's own process (Windows' process loopback, Windows 10 2004
  or newer – Discord, music and the microphone stay out), Opus at 128 kbit/s stereo. A switch on the stream card turns
  it off and on, also while streaming (setting `streamSound`, on by default); the viewer has a speaker button and a
  volume of its own, and sees when the host has the sound off. The room stays open between games ("waiting for the next game"); its code holds until the stream ends. The viewer's
  window crops on its own side – whole, the middle 16:9 or 21:9, or free (drag, wheel, double click for full screen).
  The bit rate follows the weakest viewer's connection (loss and round trip, 2–20 Mbit/s). Someone in the streamer's game
  on the other team sees nothing (both Rift Switches compare a hash of the game's id with the code, and the team).
  The host card lists the viewers (time, round trip) with *Remove*. Off until *Start stream*: no server, no port, no
  encoder. Code: `src-tauri/stream` (capture, encoder, room, `sound.rs`), `stream.rs`, `stream-view.js`, `watch.html`; measured with
  `tools/stream-probe`.
- **Overlay cards** (Settings › In-game overlay) – one card for each overlay: its own page as a picture, with the looks you
  picked, one short sentence and its switch. The picture moves only while the mouse is over the card; an overlay that is off
  is dimmed. "Customize" folds the looks of the ones that have some out under the card's row, with a big preview; the other cards stay (`ovcards.js`, each page's `#preview`).
- **Gold overlay** (Settings, on) – in a game, hold Tab: in the middle of the scoreboard (one number per row, between the champions) it shows the
  gold difference of every lane pair and of the teams (blue: your side has more, red: theirs), from the value of the
  items – League gives out no enemy gold. Or as *effective gold*, picked for the teams, their difference, head-to-head and each player on their own: the levels count too, each at what its stats cost in
  the shop (415 gold for level 2 up to 738 for level 18, the middle of all champions; ability points left out), and components count three quarters of their price, so that
  a finished item shows as a jump in power (boots, starting items and potions count in full). Read from the game's own Live Client Data API on your PC; clicks go
  through the box and it never takes the focus. With the mouse on a difference it says what it is made of:
  "Items +300 · Components −75 · Level +677 (15 : 14) = +902". League must be in borderless or windowed mode (`overlay.rs`,
  `overlay.html`).
- **Skill hint** (Settings, on) – in a game, when a skill point is free, an arrow and a gold frame mark the
  skill to take next (the order 1–18 of the official games; League in borderless or windowed mode). It goes while
  augment cards are up (ARAM: Mayhem, with the augment letters on) and while the shop is open, on any tab (the game
  looked at before a hint shows and twice a second while it does: `shopnums.rs` `shop_open_now`).
- **Minimap timers** (Settings, on) – on Summoner's Rift, on their spots on the minimap: fallen inhibitors (5:00)
  and nexus turrets (3:00); dragon, baron, voidgrubs and herald until the game shows its own (the baron's runs to
  the spawn while the herald is up, the herald's while voidgrubs are); red and blue buffs, seen on the minimap when the camp's icon goes in sight
  (one slain in the fog: off the Tab strip once Tab is held). After the second drake a slain buff shows how long its
  wisp still lies there – the seconds under it – until it is taken, then the camp's respawn (`buffs.rs`).
  **Swiftplay** has its own times (Baron at 12:00, Elder from 15:00 and 6:00 after each kill, two dragons at most, no
  voidgrubs and no herald, buffs back after 4:30).
  From the game's own events; follows League's minimap size and side. Needs League in borderless or windowed mode.
- **Objective alerts** (Settings, on; also without the minimap timers) – top right a minute before a spawn, in the Baron
  banner's style: what comes ("Baron spawning"), the time, the monster's picture and colour (each of the six dragons,
  Voidgrubs, Herald, Baron, Elder) and a bar running down; its × closes it, dragging it moves it (the place is kept). It has round ends in every look: the
  Baron banner's four shapes (compact with the picture behind the words, the default; standard, mirrored, the frame
  running down) or a dark pill with the monster's round picture. The look, its size and its place are picked in Settings; at a picked place it keeps off the benchmarks, wherever those stand. Which dragon comes is known from the map from the third on,
  before that from the icon in the Tab strip once Tab was held; until then it says "Dragon" (`alert.rs`, `alert.html`,
  the pictures `art.rs`).
- **Cannon waves** (Settings, on) – the cannon minions of your lane (all lanes for a jungler) glide along the minimap,
  yours blue, theirs red. They walk the wave's usual route by the game's clock, smoothly, and go as soon as
  the minimap (read about once a second) shows the wave held up: it met the other wave, a champion or a tower stopped
  it, or it is dead. A symbol is never moved to where the minions are and never comes back; the enemies' walk on in the
  fog until they meet yours. Can the minimap not be read, they go by the clock to the middle. How long in a game is picked in Settings: until 10, 15 (default) or 20
  minutes, your own time, the first inhibitor's fall or the whole game; a wave already on its way walks on. Next to a small moving minimap also the timer (off by default): until the next ones are in the middle (outside the minimap, so it
  never hides a champion: top and mid beside it at the height where the waves meet, bottom in the gap under it), until they spawn
  (on your nexus) or both, until 25:15 – from then on every wave has one. The walking icons have their own switch
  The Practice Tool's clock turned forward clears the lanes in the game: the waves of before go, the next ones walk by
  the clock again (`cannons.rs`, `waves.rs`, `timers.js`).
- **Baron and Elder banner** (Settings, on) – after a Baron or Elder kill: the time left, everyone who still has the
  buff (who dies drops out) and a bar running down, framed in the colour of the team that has it. Big in four
  shapes (full, compact, mirrored, the frame running down) or small in five (ring or bar, with or without the time); on
  request the gold the team gained since the kill (item values) and who lost the buff, greyed out; what shows without Tab and while Tab is held, the place, size, opacity
  and background are picked in Settings with a live preview. The places: the corners and sides of the screen, and around
  the HUD – left or right of it, above your champion's picture, above its middle. In the game its button makes it small,
  dragging moves it – the place then says "Own spot" (`banner.rs`, `banner.html`).
- **Reset everything to default** (Settings, under the categories) – every setting back to its default, after a warning;
  accounts, games, notes, language and the own highlight rules stay (`settings.rs to_reset`).
- **Benchmarks in game** (Settings, on) – a slim column top right under the ping: CS and gold a minute, KDA and
  kill participation, yours next to your lane opponent's (values from minute 2), each with a bar of yours against theirs (the
  tick in its middle is level). **Compare with** (Customize, and an entry in the gear's menu that goes on with each
  click): the lane opponent (`v`; in ARAM the enemy team's average, `Ø`), the champion's average (`Ø`, the median)
  or its top 25 % (`▲`) – both from the stored games of the same mode, champion and position (own and every player's
  the app read, 120 days, at least 20; kill participation only from games with the whole team). Too few games: the
  lane opponent stands in; the Practice Tool always uses the champion's (`bench.rs pick`). The gear below switches each part;
  hovering an entry lights up what it switches.
- **Trinket reminder** (Settings, on; also without the skill hint) – a frame on your trinket for each new charge and every minute while it is full (the count
  read off the slot – the game's API doesn't tell charges).
- **Teammates' ultimates** (Settings, on) – the seconds left stand on the dial League draws over each
  teammate's portrait above the minimap (green: up; black with a blue wedge growing clockwise: on cooldown).
  The first number comes at once from the teammate's champion: the ultimate's cooldown for the rank their level
  gives, less their items' haste (the portraits stand in the player list's order); how fast the wedge grows
  takes over as it gets sure (runes and the dragons' soul aren't known), and two measured cooldowns far off
  their teammates' turn the champions' numbers off for that game. While one is on cooldown the dials are read
  four times a second. The dials are found, not at a fixed place: a green disc, or a dark one in a
  gold rim (on cooldown), in a row above the minimap or a column at the screen's edge on its side. Own team only:
  the enemies' ultimates are never shown (`ults.rs`, `ults.html`; replay: `ult_recording`).
- **Item set numbers** (Settings, on) – in the shop's tab "Item Sets", Rift Switch's sets get the games
  over each item and the win rate under its price, with "Games" and "Win rate" beside the first row: the
  counts the set was made of (`itemsets.rs` `numbers`, kept in `shop-numbers.json`, so a new start of the
  app in a game still has them). The shop is found wherever it is dragged and however big Shop Scale makes it
  (its golden frame, the tab's glowing underline). They show only on a set whose title the shop shows (read with
  Windows' text recognition, again every 2 s): never on the player's own sets. Which set and block a row is follows from the rows'
  numbers of icons and the scrollbar, and is then held: the mouse over an item, a tooltip over the list
  change nothing. The numbers of the whole set lie in a window over the list like a page and move with it.
  A notch of the mouse wheel over the list (a low-level mouse hook, only while they show) moves the page as
  League moves its list – the same distance (120 screen pixels a notch, whatever the shop's size), down the
  same glide, up at once – and a whole read checks where
  it stopped; while the left button is held on the list or its scrollbar (the scrollbar dragged) the
  icons' first column and the scrollbar are looked at every few milliseconds; otherwise only the tabs'
  underline (still open?) every 0.15 s and the whole list once a second. The shop dragged by its top takes the numbers along with
  the mouse once its tabs' row is seen to move with it (as the scoreboard's gold strip); while that isn't clear yet nothing
  is looked at where the shop was. The item's own window (the mouse resting on an item) is found by its near-black colour
  every 0.12 s while the mouse is over the shop: no numbers on it, and the list isn't read meanwhile. A notch is League's
  120 px, never learned; a whole read moves the numbers only when they are 3 px off or more, and their glide runs a frame
  ahead (the page reaches the screen a frame later than the game). A shop gone from its place (resized, or closed) is
  looked for three times in the next 1.2 s, and so is one not known after the shop's key (League's `input.ini`, P by
  default) or a click on the HUD's bottom middle – without either the whole game only every 10 s (a right click on the
  shopkeeper). The shop's key or Esc while the numbers show takes them away at once, and the shop is looked at again
  right after (the key typed in the chat: they come back); another set, or the shop drawn wrongly, shows nothing (`shopnums.rs`, `shopnums.html`;
  replay: `replay_shop`).
- **ARAM: Mayhem augment tiers** – in champ select and on the cards in game, S to D for your champion by
  how well each augment does (the stored Mayhem games). Letters only: Riot's policy doesn't allow win rates
  for augments.
- **ARAM champ select** (Live) – every champion's win rate (or tier) on the offered cards, the team and the bench; a
  click picks, asks for a trade or swaps from the bench. The team and the bench come straight from League's champ
  select event, before the page's full read; a bench champion League still keeps (3 s after it came, or after the
  own swap) is shaded as in League, the shade running out (`aram_bench.rs`, `builds-view.js` `aramRatesHtml`).
- **Highlights** (Settings) – the replays of your best games are downloaded by themselves: after each game of your
  accounts your rules are checked – ready-made ones (Penta Kill, Quadra Kill or more, score 9 or more, MVP) and your
  own from conditions (kills, deaths, assists, KDA, damage, score, multikill, MVP, won, ranked only). The League client
  fetches the replay a few minutes after the game, while it is still on the current patch; the last downloads are
  listed with *Watch* and *Cut clip*: League plays the replay and films your longest kill chain (8 s before the first
  kill to 4 s after the last) through its Replay API into its Highlights folder, named like
  `Rift Switch – Penta Kill – Jinx – 2026-12-06.webm`; the replay window closes by itself. Not during a game. It
  needs `EnableReplayApi=1` in League's `Config\game.cfg`, which is set the first time (a read-only file stays so).
  The match history has the same in a column of its own at the right of every row (games of the last 15 days):
  download, watch, cut a clip.
- **Keyboard** – Ctrl+F search, Ctrl+1…6 pages (Ctrl+5: the match history), Ctrl+N add (Ctrl+Shift+N many), arrow keys + Enter to log in,
  E note, P the account's Overview, Del remove, Ctrl+A pick all – `?` shows them all.
- **Auto-accept** and **full screen** in the title bar, **streamer mode** – in the app (hide names, ranks … – you choose) and **in the
  game** – League's own three levels, for every account you log in with: hide the other players' names, and what
  others see of you (everything, "Hide my name", "Hide my everything"; `/lol-summoner-profiles/v1/pco/privacy`), dark (the default) / light / system,
  interface size, app lock with a password (and Windows Hello to show a saved password).
- **Export / import** – without logins (a safe backup), or with logins encrypted by a password of their own
  (scrypt + AES-256). Riot Client sign-ins, the app password and the match history are never in the file.
- **What's new** after every update, **tray app** (⬇ keeps it in the tray, ✕ quits), start with Windows.

---

## How it works – and what it stores

- **An account is a snapshot** of the Riot Client's *Stay signed in* session
  (`%LOCALAPPDATA%\Riot Games\Riot Client\Data`). Logging in restores that snapshot – unless the folder already
  holds that account's sign-in (its `id_token` names the account): then it is left alone. The Riot Client renews
  the sign-in all the time, so the newest one is saved for its account right before another takes its place.
  Both clients are asked to quit first and only ended if they don't (up to 8 s): the Riot Client logs out of the chat
  while quitting – ended right away, the old account stays online for its friends for a while.
- **A password is optional** – for when a session has expired. It is typed into the Riot Client window
  (`src-tauri/scripts/autofill.ps1`, *Stay signed in* ticked); the app never talks to Riot's servers itself. It only
  types when it recognised the login form, only while the Riot Client is the front window, and it checks that every
  click lands on the Riot Client.
- Everything is stored in `%APPDATA%\rift-switch`, with a daily backup of your accounts for the last 5 days (`backups\`). Sessions and passwords are **encrypted with Windows DPAPI** – only
  your Windows user on your PC can read them. The lane table of the champ select helper (`lanes.json`, a few KB) and
  the builds (`builds.json`) are counted from the stored games on your PC.
- **Outside connections** (the same list is in the app: Settings → About → *Data sources*) – no account data is sent
  anywhere:
  - **CommunityDragon** – icons, rank emblems, champion, skin and item pictures.
  - **GitHub** – every 6 hours: is there a newer version? The installer is checked (size, SHA-256) and only runs when
    you say so (a popup asks, never in champ select or a game). Every hour the build statistics for champ select (`builds.json.gz` on the prerelease
    *stats-data*): counts of ranked games from Riot's official API (match-v5 with timelines), made by the job
    `.github/workflows/stats.yml` (`tools/stats/collect.js`) with the project's API key, which never leaves that job.
    Nothing is sent.
  - **PeerJS** (0.peerjs.com) and **Google's STUN server** – only while you stream or watch (the Stream page). The
    PeerJS server introduces the two PCs under a hash of the room code; Google's STUN server tells the streaming PC its
    address from outside. The picture then goes straight from PC to PC over WebRTC (encrypted), never through a server.
    The other PC sees your IP address, as with any direct connection.
  - op.gg and the other sites only when you open a profile there yourself.
- **On your PC only**: the Riot Client and League Client API (`127.0.0.1`) – the same local interface the client uses
  itself.

> ⚠️ The local client API is used by many community tools but is not officially supported by Riot.
> Automatic login and auto-accept only do what you would do by hand – use them at your own discretion.

## Troubleshooting

| Problem | What to do |
|---|---|
| *Riot Client not found* | Install the Riot Client (or start it once by hand), then try again. |
| The login screen or sign-in wasn't ready in time | Open the Riot Client once by hand – it may be updating – then log in again. |
| League doesn't start after logging in | Make sure *Start League automatically* is on (Settings → Logging in). The app presses *Play* as soon as the Riot Client accepts it. |
| "Log in once by hand" | The account has no saved sign-in yet (or it expired and no password is saved): log in once in the Riot Client with *Stay signed in*. |
| A code or captcha while signing in | Click *Open Riot Client* in the box, enter the code or solve the captcha – the app notices the sign-in and goes on. |
| A code at **every** switch, for the same account | Update Rift Switch: Riot may have changed how the Riot Client stores its sign-in. Still there with the newest version → [issue](https://github.com/Zlizz3R/rift-switch/issues). (Developers: [development notes](DEVELOPMENT.md), "I have to type the e-mail code again".) |
| Signed in as another account than picked | The saved login of that account belongs to another Riot ID: open *Login* on the tile and fix it. |
| Ranks, collection or match history stay empty | They come from the League client: open League on that account once. Accounts of another server are filled in when League runs on that server. |
| The Riot Client window is blank or broken | Tools → *Clear Riot Client cache* (sign-ins stay), then restart League. |
| Anything else | Tools → *Save diagnostics* and attach the file to an [issue](https://github.com/Zlizz3R/rift-switch/issues). |

## Build from source

See the [README](../README.md#build-from-source) and the [development notes](DEVELOPMENT.md).
