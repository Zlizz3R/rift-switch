# Rift Switch – guide for AI assistants

Everything a new chat needs to go on working on this project, whichever AI you are. People start with the
[README](README.md).

**Where to look next**

| Question | Place |
|---|---|
| What does feature X do, exactly? | [docs/FEATURES.md](docs/FEATURES.md) – every feature, with its file names |
| Releases, pictures, test copies, "I have to type the e-mail code again" | [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) |
| What changed when? | [ui/changelog.js](ui/changelog.js) (for users), `git log` (the reasons; it starts at 1.4.8 – older commit ids in the docs are in the maintainer's local copy of the history) |
| What is planned? | `docs/plans/Backlog.md` – German, only on the maintainer's PC, not in the repository |
| How does a file work? | the comment at its top: nearly every source file starts with what it does and why |

## What it is

A Windows app for League of Legends players with several accounts: one-click account switching, match history and
statistics over all accounts, live scouting, builds, and overlays in the game. Free, no server of its own; the code is
public under PolyForm Noncommercial 1.0.0 (no commercial use).

- **Background part:** Rust, Tauri 2 (`src-tauri/src/`).
- **Window and overlays:** plain JavaScript, HTML and CSS (`ui/`). No framework, no bundler, no build step.
- **Data:** files in `%APPDATA%\rift-switch`. No database.
- **Sources:** the Riot Client and League Client API on `127.0.0.1`, the game's Live Client Data API (port 2999), the
  screen's pixels; from the internet only pictures, the build statistics and updates (GitHub). While streaming or
  watching (the Stream page) also the PeerJS server and Google's STUN server; the picture goes straight between the PCs.

## Rules that always hold

1. **Account data stays on the PC.** Never print, log, commit or send passwords, tokens, sign-in files, real player
   names or PUUIDs. Tests, pictures and examples use made-up accounts.
2. **The game is only looked at.** No reading or writing of the game's memory, no injection, no input sent to the
   game. Never tamper with Vanguard.
3. **Riot's policies:** no MMR or Elo estimate, no win rates for augments or Arena items (letters S–D are fine).
   The app is registered in Riot's developer portal (personal key, approved): Riot asks there for a detailed product
   description. A feature that uses Riot's data in a new way is checked against the policies first, and the
   description is kept true to it.
4. **Riot's pictures are not committed** – the app downloads them. Pictures for the docs come from the demo.
5. **Never end a Rift Switch the user is running,** and never start a second copy on the same data folder (see
   *Trying things out*).
6. **Push, tag and release only when the maintainer says so.**
7. **Every visible text goes through the translations**, in all 11 languages (see *Recipes*).
8. Nothing may take the focus from a running game: no test windows or browsers while one runs.

## Commands

Windows, Node.js 22 or newer, stable Rust with the Visual Studio C++ build tools, and CMake (libopus for the stream's
sound is built from source; the one in the Visual Studio build tools does, given as `CMAKE` if it isn't on the `PATH`).

```powershell
npm install
npm run dev        # run it (on your real data folder: see "Trying things out")
npm test           # the window tests (jsdom) and cargo test
npm run dist       # release build and installer
npm run strings    # after changing a tray or jump-list text
node tools/screens/demo.js   # the window with made-up accounts → tools/screens/site/ (serve it over http)
```

CI also runs these two in `src-tauri/`, so run them before a commit:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

`src-tauri` is a workspace: the app and the stream crate (`src-tauri/stream`).

## How it fits together

- **One command.** The window calls `call(ch, args)` → `main.rs` `call` → `commands.rs` `dispatch`, one branch for
  every channel. `ui/tauri-api.js` gives each channel a name (`api.setSetting(…)`).
- **State is pushed.** The background part sends events (`state`, `matches-changed`, `scout-changed`, `toast` …); the
  window draws from the last state.
- **Shared state** is `Core` in `main.rs` behind a mutex, reached with `with(|c| …)`. Keep the closure short and never
  hold it over an `.await`.
- **In the tray there is no window at all** – no WebView, only the Rust process.
- **A window a minute without the focus** (mostly behind a game) asks its WebView2 to keep little memory
  (`tray.rs` `focus_changed`); the focus back, as usual.
- **Overlays** are windows of their own (`overlay_window` in `overlay.rs`): transparent, always on top, click-through,
  never focused. `on_phase` starts them with a game. Pages other than the main window may call only what `overlay_may`
  (`main.rs`) lists.
- **Account switching** swaps the Riot Client's *Stay signed in* files (`riot.rs`, `sessions.rs`, `login.rs`), encrypted
  with Windows DPAPI.
- **Build statistics** are made by GitHub Actions (`.github/workflows/stats.yml`, `tools/stats/`) from Riot's official
  API and downloaded as one file. The API key lives only in that job.

### Files: background part (`src-tauri/src/`)

| Area | Files |
|---|---|
| Start, state, the window's calls | `main.rs`, `commands.rs`, `tray.rs` (window, tray, polling), `watcher.rs` (while League is open), `events.rs` (the client's WebSocket) |
| Accounts and logging in | `riot.rs` (everything that touches the clients), `login.rs`, `sessions.rs`, `secrets.rs`, `accounts.rs`, `ops.rs`, `regions.rs` |
| Files and settings | `store.rs`, `settings.rs` (defaults, what a value may be), `backup.rs`, `menu.rs` |
| Games and statistics | `matches.rs` (history store), `parties.rs` (who queued together), `lanes.rs`, `builds.rs`, `augtiers.rs`, `clip.rs` |
| Live | `live.rs`, `scout.rs`, `aram_bench.rs` (League's waits on ARAM's bench), `spells.rs` (summoner spell timers), `tabspells.rs` (the own team's, off the Tab scoreboard), `pnotes.rs` |
| Into the client | `gamecfg.rs` (game settings), `itemsets.rs` |
| Stream (its own page) | `stream.rs` (start, the game between games, the viewer's window); the work in the crate `src-tauri/stream` (`rs-stream`: `cap.rs` capture and GPU encoder, `net.rs` room code, PeerJS and WebRTC with str0m, `rate.rs` bit rate, `sound.rs` League's own sound by process loopback, Opus), shared with `tools/stream-probe` |
| Overlays | `overlay.rs` (Tab gold, shared helpers), `timers.rs` (minimap timers, and the windows of alerts and benchmarks), `waves.rs` (cannon waves by the clock), `cannons.rs` (their symbols, corrected off the minimap), `buffs.rs` (red and blue buff), `alert.rs`, `banner.rs` (Baron and Elder), `bench.rs`, `skillhint.rs`, `loadranks.rs`, `augcards.rs`, `ults.rs` (teammates' ultimates), `shopnums.rs` (numbers on the shop's item set), `art.rs` (the monsters' pictures) |
| Where the CPU goes | `perf.rs`: a stopwatch for each job in a game, on with an empty file `perf.on` in the data folder (`perf.log`) |
| ARAM relics | `relics.rs`, `relic_eye.rs`, `relic_net.rs` (see `tools/relic-net/README.md`) |
| Windows | `screen.rs` (pixels, text recognition), `winsys.rs` (autostart, jump list), `updater.rs` |

`src-tauri/scripts/` types a login into the Riot Client (UI Automation, picture scan as fallback).

### Files: window (`ui/`)

All scripts are plain `<script>` tags in `index.html` sharing one global scope, so **their order matters** and a new
file has to be added there.

| Area | Files |
|---|---|
| Frame, accounts, settings | `renderer.js`, `ovcards.js` (the overlays' cards in Settings), `views.js` (also Live's lobby and champ select), `bulk.js`, `bulkparse.js`, `keys.js`, `changelog.js`, `tauri-api.js` |
| Overview | `summary.js` (head), `dashboard.js`, `ovfilter.js`, `perf.js` + `perfmath.js`, `radar.js` + `radar-view.js`, `map-view.js` + `mapmath.js`, `mastery.js` + `mastmath.js` + `playtime-rules.js`, `seasons-view.js` + `seasonparse.js`, `year-view.js` + `yearmath.js`, `showcase.js`, `player-view.js` |
| Traits (tags) | `tag-rules.js` (every threshold), `tags.js` (engine), `tags-view.js`, `gpi.js` |
| Match history and score | `matches-view.js`, `matchfilter.js`, `postgame.js`, `lpgain.js`, `keynums.js`, `mvp.js` + `mvp-rules.js` (generated), `story.js` |
| Live | `scout-view.js`, `live-more.js`, `live-spells.js`, `insights.js`, `builds-view.js`, `pnotes.js`, `friends.js` |
| Collection, tools | `collection.js`, `gamecfg-view.js`, `itemsets-view.js`, `highlights.js` |
| Shared figures | `stats.js` (**every key figure is computed here and only here**), `rankmath.js` |
| Texts | `i18n.js` (English, German), `lang/*.js` (the other nine, loaded when chosen) |
| Stream page and the viewer's window | `stream-view.js` (the page's two cards), `watch.html`, `watch.js`, `watchmath.js` (crop) – its own WebView2 data folder, with the GPU |
| Overlay pages | `overlay`, `timers`, `alert`, `bench`, `banner`, `skillhint`, `loadranks`, `augcards`, `ults`, `shopnums` – one `.html` and `.js` each |

### The data folder (`%APPDATA%\rift-switch`)

`accounts.json` (accounts and settings) · `sessions/`, `creds/` (encrypted) · `matches/games.jsonl` (own games, one a
line; only an index stays in memory) · `matches-others/` (other players' games) · `riot-builds.json`, `builds.json`,
`lanes.json` (counts) · `backups/` (5 days) · `error.log`, `scout.log`.

## Recipes

**A new text.** Add the key to `en` and `de` in `ui/i18n.js` **and** to all nine files in `ui/lang/`, with the same
placeholders – a test checks it. In HTML: `data-i18n` (text), `data-i18n-title` (tooltip), `data-i18n-ph`
(placeholder). Keep texts short; explanations go into a tooltip or behind a `?`.

**A new setting.**
1. Default in `settings.rs` `defaults()`; a value that isn't a plain switch is checked in `clean_setting`.
2. Control in `ui/index.html` with `data-setting="key"`, texts `set.key` (and `set.keyT` for the small line).
3. Does something have to happen at once? `put_setting` in `commands.rs`.
4. May an overlay page change it? Then also `overlay_may` in `main.rs`.

**A new call from the window.** A branch in `dispatch` (`commands.rs`), a name in `ui/tauri-api.js`, an answer in the
fake background parts of `test/harness.js` and, if the demo needs it, `tools/screens/demo.js`.

**A new overlay.** Rust module with a setting, opened with `overlay_window`, started from `on_phase`; a page in `ui/`;
a card in Settings with its preview (`page.html#preview`, `OV_PICS` in `ovcards.js`). It must follow the game window's size and side, work at 16:9, 16:10 and
ultra-wide, and stay right above the game, under any window over it (`game_shown`, `keep_on_top`).

**After a feature:** one short line in `ui/changelog.js` (English and German, under the next version) and its paragraph
in `docs/FEATURES.md`.

## Trying things out

- **A test copy needs its own data folder:** `$env:RS_DATA='<empty folder>'`, then start
  `src-tauri\target\debug\rift-switch.exe`. It leaves autostart, the jump list and the real data alone. With
  `$env:RS_NO_RIOT='1'` it doesn't talk to the Riot Client or League either.
- **The window without League:** build the demo (above) and open it in a browser. The browser keeps old scripts, so
  reload without the cache.
- **The window in tests:** `test/harness.js` loads the real `index.html` in jsdom with a fake background part and records
  every call.
- **Overlays:** a lot is measured on real screenshots and recordings; many Rust tests marked `#[ignore]` replay such
  recordings from the developer's PC. Say clearly when something was not checked in a real game.
- **Building while the app runs:** Windows locks the running `rift-switch.exe`. Delete an old
  `src-tauri\target\release\rift-switch.old.exe` that no longer runs, rename the running exe to that name, then build.
  Should the linker still say LNK1104 on `target\release\build\rift-switch\…\out\rift_switch.exe`, rename that one
  out of the way too (seen 2026-12-15).

## Traps

- **`style="…"` in HTML strings does nothing:** the content security policy drops it. Set `.style` from JavaScript or
  use a class.
- **WebViews run without a GPU:** no blur, no big shadows or filters, few repaints – they cost CPU during a game.
- **All WebViews need the same start options** (`browser_args` in `tray.rs`), or WebView2 refuses the second window.
  The one exception is the stream's viewer window: it decodes video with the GPU, so it has other options and its own
  data folder (`stream.rs` `open_watch`).
- **Windows' text recognition reads only the installed languages:** names in other scripts come back empty or wrong. Always have
  another way (`loadranks.rs` goes by the champion's name and the free place).
- **Overlays can end up in their own screen reading:** a window over a spot that is read must be taken out of captures
  (`hide_from_capture`), which also takes it out of screenshots and streams.
- **Big JSON files parsed whole eat memory** (35 MB of text became 1.3 GB): keep where each part stands in the file and
  read only the one that is asked for, as `builds.rs` does.
- **`panic = "abort"`:** a panic ends the app. It is written to `error.log` first; don't `unwrap` outside files.
- **Riot changes things without notice** (sign-in format, client endpoints, game events): keep reading the old format
  next to the new one, and treat every field as possibly missing.

## Decisions that stand

Don't propose these again or "fix" them:

- **Licence: PolyForm Noncommercial 1.0.0** since 1.4.8 (2026-12-15; MIT before). The repository's history starts
  there; the maintainer keeps the old one locally.
- **Local only:** no server of its own, no accounts looked up at op.gg or similar sites.
- **League only:** no TFT, no Valorant, no Discord status, no help with smurfing or dodging.
- **ARAM champions are picked and swapped with a click in Live,** but one click does one thing at once: nothing is
  timed or done later by itself (a click during League's 3 s wait on the bench does nothing, 2026-12-14).
- **Scores and places rate performance only** – never win or loss, no champion bonus. New weights come from
  `node tools/mvp-calibrate.js`. Only the titles go by the result: MVP is the best of the winning team, purple the best
  of the losing team (2026-12-14).
- **Minimap timers are bare numbers;** none for the small jungle camps. A relic or plant whose time is over
  shows nothing, never a 0 (2026-12-14).
- **Benchmarks:** the plain look is the default, the fancy one is a switch.
- **Cannon waves show the usual route, not the live place** (`cannons.rs`, 2026-12-15): a symbol walks by the clock,
  smoothly, and goes for good once the minimap shows its wave held up (met the other wave, stopped by a champion or a
  tower, dead) – never corrected, never standing, never back. Putting it where the minimap showed the wave (14.12.)
  made symbols stick and jump. Check changes with `replay_cannons` (`RS_RECS`: the recordings' folder).
- **Objective alerts** look "Compact" by default, always with round ends; the Baron and Elder banner keeps its own shape.
- **Games and win rates on the shop's item set are fine** (`shopnums.rs`, maintainer 2026-12-15): the app is a
  personal one in Riot's portal, and the same numbers stand on public sites. Never for Arena items or augments.
- **Settings** are a page like the others, but their gear stays in the top right corner.
- **Accounts are sorted by level** by default.
- **Not code-signed** for now; the updater checks the installer's SHA-256.

## Working with the maintainer

- The maintainer writes German, often dictated: read for the meaning, answer in German. Code, comments, commit messages
  and these docs are in English.
- **After every change:** run all tests, commit (the subject says what changed for the user, the body why), build with
  `npm run dist`, and end with a short German note *„Zum Ausprobieren: …“* on how to start the new version. The running
  app is never closed for it.
- **Pushing and releasing** only on their word. A release is done when GitHub's *Releases* tab shows it as the latest
  version with its installer: `npm run release X.Y.Z -- --push` checks everything, tags, builds the new version
  locally (so `Rift Switch.cmd` starts it), pushes and waits for that.
- Stay pseudonymous: commits carry the GitHub no-reply address, no real names or private paths in the repository.
- Ideas marked "for later" go into the backlog; they are not built right away.
- Keep this file true: when a rule, a file's job or a decision changes, change it here in the same commit.
