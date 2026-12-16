# Development notes

[← Back to the README](../README.md)

How the code is built up, the rules, recipes and traps: **[AGENTS.md](../AGENTS.md)** (written for AI assistants, just as
useful for people). Here is the rest: releases, pictures, calibrating, test copies and what to do when the sign-in breaks.

- Thresholds and weights from the stored games: `node tools/tag-thresholds.js`, `node tools/aram-thresholds.js` (traits),
  `node tools/mvp-calibrate.js` (placement and score), `node tools/story-shares.js` (how often each sentence of the
  score window comes)
- Tray and jump-list texts are copied from the window's texts: `npm run strings` after changing one
- Tests: `npm test` (the real window in jsdom with a fake background part + `cargo test`); they run on every push
- Pictures and the promo video: `node tools/screens/demo.js`, then `python tools/screens/capture.py` (headless Edge,
  ffmpeg; `shots` or `film` for one of the two) – `docs/demo.webp` in this README, `docs/demo.mp4`
- How fast the League client hands out match history (for Live's pace): `node tools/lcu-speed.js` while League is
  open – best during a game; only reads, prints no names
- Releases: add the version's notes to `ui/changelog.js` (the app's *What's new* and the release text,
  `node tools/release-notes.js vX.Y.Z`), then `npm run release X.Y.Z` – it runs every check of the release workflow
  first (on main, nothing uncommitted, changelog entry, `cargo fmt --check`, clippy, all tests), sets the version in
  `tauri.conf.json`, `Cargo.toml` and `package.json`, commits and tags, and builds that version here too
  (`npm run dist`, a running Rift Switch's exe renamed first), so `Rift Switch.cmd` starts it; `--push` also pushes
  main and the tag.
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
- **Building while Rift Switch runs:** Windows locks the running `src-tauri\target\release\rift-switch.exe`. It is not
  closed: delete a `rift-switch.old.exe` left from an earlier build, rename the running one to that name, then
  `npm run dist`. `Rift Switch.cmd` starts the new version; the old file can go once it no longer runs.
- **The shop's numbers on a recording:** they are kept out of screen captures, as they lie over the list that is
  read. Run from the build folder with an empty file `shop-seen.on` in the data folder, Rift Switch leaves them on
  screen recordings, to compare their glide with the list's frame by frame.
  It is looked at each time the numbers appear. Only for a recording: the app's own reads then see the numbers too
  (they lie on the icons' edges that are read), so the scroll is a few pixels off – delete the file afterwards.
