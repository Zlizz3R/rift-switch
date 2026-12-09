# Development notes

[← Back to the README](../README.md)


- `src-tauri/src/` – the background part (Rust, Tauri 2):
  `main.rs` the shared state, the state push and the start; split off it (they use its items as their
  own): `commands.rs` every channel of the one `call` command the window uses, `login.rs` logging in and
  the account actions, `watcher.rs` polling while League is open, `scout.rs` Live and the player page,
  `sessions.rs` the encrypted logins and sign-ins, `backup.rs` export / import, `tray.rs` window, tray,
  jump list and League's events; `gamecfg.rs` game-settings profiles and backups, `itemsets.rs` item sets for every
  account, `clip.rs` highlight clips through League's Replay API, `pnotes.rs` your notes on
  other players; `regions.rs` every server's names (also read from League's `system.yaml`);
  `riot.rs` Riot Client / League Client API, sessions, processes; `events.rs` client events (WebSocket);
  `live.rs` live page data, champion data, matchups; `matches.rs` the match history store (no limit:
  `matches/games.jsonl`, only an index stays in memory); `lanes.rs` the lane table of every stored game;
  `accounts.rs`, `ops.rs`, `settings.rs`, `store.rs`, `secrets.rs`, `menu.rs` – pure logic with tests;
  `updater.rs` GitHub releases; `winsys.rs` autostart and jump list
- `src-tauri/scripts/` – typing a login into the Riot Client (UI Automation, picture scan as fallback), closing the PBE dialog
- `ui/` – the window (`index.html`, `style.css`; `tauri-api.js` is its link to the background part):
  - accounts and frame: `renderer.js`, `views.js` (also Live and the champ select helper), `bulk.js` + `bulkparse.js`,
    `keys.js`, `changelog.js`
  - Overview: `summary.js` (the head of the Overview and the player page, every page's picture),
    `dashboard.js`, `ovfilter.js`, `perf.js` (Performance, the start page) + `perfmath.js`, `radar.js` + `radar-view.js`,
    `deathmath.js` + `deaths-view.js`, `mastery.js` +
    `mastmath.js` + `playtime-rules.js`, `seasons-view.js` + `seasonparse.js`, `insights.js`
  - tags: `tag-rules.js` (every threshold, Summoner's Rift and ARAM), `tags.js` (the engine), `tags-view.js`;
    thresholds from the stored games: `node tools/tag-thresholds.js`, `node tools/aram-thresholds.js`
  - collection: `collection.js`; match history: `matches-view.js`, `matchfilter.js`, `postgame.js`, `lpgain.js` (LP per
    game from the LP history; the end screen's LP is `accounts.rs` `note_lp`); placement and score:
    `mvp.js` + `mvp-rules.js` (`node tools/mvp-calibrate.js`), the score window's sentences: `story.js` (how often each one
    comes: `node tools/story-shares.js`)
  - Live: `scout-view.js` (the ten cards), `live-more.js` (premades, damage mix, helper by phase), `builds-view.js` (builds and rune import), `pnotes.js` (notes on
    players)
  - Tools and settings: `gamecfg-view.js` (game settings), `itemsets-view.js` (item sets), `highlights.js` (automatic replay downloads)
  - shared figures: `stats.js` (every key figure), `rankmath.js`
  - texts: `i18n.js` (English, German) + `lang/*.js` (loaded only when chosen)
- Tray and jump-list texts are copied from the window's texts: `npm run strings` after changing one
- Tests: `npm test` (the real window in jsdom with a fake background part + `cargo test`); they run on every push
- Pictures and the promo video: `node tools/screens/demo.js`, then `python tools/screens/capture.py` (headless Edge,
  ffmpeg; `shots` or `film` for one of the two) – `docs/demo.webp` in this README, `docs/demo.mp4`
- How fast the League client hands out match history (for Live's pace): `node tools/lcu-speed.js` while League is
  open – best during a game; only reads, prints no names
- Releases: add the version's notes to `ui/changelog.js` (the app's *What's new* and the release text,
  `node tools/release-notes.js vX.Y.Z`), then `npm run release X.Y.Z` – it runs every check of the release workflow
  first (on main, nothing uncommitted, changelog entry, `cargo fmt --check`, clippy, all tests), sets the version in
  `tauri.conf.json`, `Cargo.toml` and `package.json`, commits and tags; `--push` also pushes main and the tag.
  GitHub Actions then builds and publishes the installer, installed copies update themselves. A release is done
  only when the Releases tab shows it as the latest version: `--push` waits for that (about 15 minutes) and names
  the failed run otherwise; `npm run release X.Y.Z -- --wait` waits for a tag pushed already
- Test copy on its own data folder: `$env:RS_DATA='<folder>'; .\src-tauri\target\debug\rift-switch.exe`
  (never touches autostart, the jump list or the real data)
- **"I have to type the e-mail code again" / „ich muss den Mailcode eintippen, bitte fixen"** (or the password, at
  every switch): most likely Riot changed how the Riot Client stores its *Stay signed in* login. It happened in
  November 2026 (fixed in commit `4b422e7`): the app looked in the old place, so it saved no new sign-in and put an
  outdated copy back at every login. How to find it:
  1. **Once or always?** One code per account is normal when its saved sign-in ran out, the password was changed or
     the copy is from before a fix. It is this problem when the same account asks again although it signed in with
     *Stay signed in* and the app switched away from it since.
  2. **What the Riot Client did** – `%LOCALAPPDATA%\Riot Games\Riot Client\Logs\Riot Client Logs`, the newest files,
     lines `PSL state changed to …`: `RestoreAuthorization` = signed in with the saved login (good);
     `PendingLoginStrategy` = it found none that works, the password was typed; `PendingMultifactor` = it asked for
     the code.
  3. **Does the app still save?** `%APPDATA%\rift-switch\sessions\*.bin`: the file of the account you left must be as
     new as the last switch. Old dates = the app no longer recognises the sign-in (next step). New dates but still no
     `RestoreAuthorization` = the copy is incomplete (is there a new file outside the `Data` folder?) or Riot refuses it.
  4. **Where the login is now** – the keys of the Riot Client's file, without their values:
     ```powershell
     (Get-Content "$env:LOCALAPPDATA\Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml") -match '^\s*[\w-]+:' -replace ':.*', ':'
     ```
     Known so far: `psl` → `authorization` → `riot-client` with `refresh_token` (the login) and `id_token` (its `sub`
     is the account's puuid); before November 2026 `riot-login` → `persist`.
     **Never print, log or commit the values: whoever has them may get into the account.**
  5. **Fix it** in `src-tauri/src/riot.rs`: `SIGN_IN` (the path), `session_persisted` (is there a login?),
     `session_owner` (whose?) – keep the older formats, add the new one to the test `stay_signed_in` with made-up
     values. Saving and swapping are in `main.rs` (`store_session`, `save_sign_in_here`, `do_switch`), the decisions in
     `ops.rs` (`keep_sign_in`, `sign_in_of`, `settle_ms`).
  6. **Check it**: every account signs in once more with *Stay signed in* (a last code), then switch there and back:
     the log must say `RestoreAuthorization`.
- **After every change** (AI helpers working on this project do all of this on their own):
  1. run **all** tests: `npm test` (the window tests and `cargo test`);
  2. **commit** – right away, without asking;
  3. **build again** with `npm run dist`, so `Rift Switch.cmd` (it starts
     `src-tauri\target\release\rift-switch.exe`) runs the new version. A running Rift Switch locks that
     file – it is **not** closed: first delete a `rift-switch.old.exe` left from an earlier build (if one is
     there and no longer runs), then rename the running `rift-switch.exe` to `rift-switch.old.exe`
     (Windows lets a running program be renamed) and build;
  4. **tell the user how to try it**, every time, in this form (German):
     *„Zum Ausprobieren: Die neue Version ist gebaut. Deine laufende Rift Switch ist noch die alte, ich habe
     sie nicht beendet, sondern ihre EXE nur zu rift-switch.old.exe umbenannt. Beende sie also über ✕ und
     starte Rift Switch.cmd neu. Danach kann src-tauri\target\release\rift-switch.old.exe weg. Dein
     Installer heißt noch 1.3.3; die Notizen für 1.3.4 stehen in ui/changelog.js.“* – with the versions of
     the moment, and without the renaming part when Rift Switch wasn't running.
  **Pushing** only after asking.
