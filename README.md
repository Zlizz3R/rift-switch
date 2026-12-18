<div align="center">

<img src="src-tauri/icons/128x128.png" width="96" alt="Rift Switch">

# Rift Switch

**The local multi-account companion for League of Legends.**<br>
Pick an account, press **Log in** – League restarts with it. No typing, no logging out by hand.

[![Download](https://img.shields.io/github/v/release/Zlizz3R/rift-switch?label=download&color=c8aa6e&cacheSeconds=3600)](https://github.com/Zlizz3R/rift-switch/releases/latest)
[![Tests](https://github.com/Zlizz3R/rift-switch/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Zlizz3R/rift-switch/actions/workflows/ci.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0ac8b9)
![Size](https://img.shields.io/badge/installer-3%20MB-0ac8b9)
[![License: PolyForm Noncommercial](https://img.shields.io/badge/license-PolyForm%20Noncommercial-8a93a6)](LICENSE)

<img src="docs/demo.webp" width="860" alt="Rift Switch in action: one-click login, every game of every account, auto-accept, random skin, live game analysis, traits, mastery">

<sub>Sharper: <a href="docs/demo.mp4">the same video as MP4</a></sub>

<sub>Every account in the pictures is made up (`tools/screens/demo.js`).</sub>

</div>

## What it does

- **👤 Accounts** – log in with one click; every account's ranks, penalties, loot and decay at a glance.
- **📈 Overview** – performance, traits, mastery, LP history and seasons, for all your accounts or any player.
- **📊 Match history** – every game of every account, kept forever, with a 0–10 score, MVP, replays and clips of your best games.
- **⚡ Live** – everyone's rank and traits in lobby, champ select and game, the enemies' summoner spell timers, and friend requests with one click.
- **🛠️ Builds** – from official Riot data, by style (AP, AD, tank …) and matchup; runes, spells and items go into League with one click or by themselves.
- **🎮 In-game overlay** – gold, timers, alerts and benchmarks right in the game ([below](#in-the-game)).
- **🧰 Collection** – one search across every account's champions, skins and shards.
- **🔧 Tools** – the same game settings and item sets on every account, fix a Vanguard error without restarting the PC.

**Light** (3 MB installer), **private** (your data stays on your PC, no sign-up, no ads), **11 languages**.

→ **[Every feature in detail](docs/FEATURES.md)**

## In the game

- **Scoreboard (Tab)** – the gold difference of every lane and both teams, what each player's items are worth, and
  *effective gold* with the levels counted in. Dozens of looks, with a live preview.
- **Minimap** – timers for dragon, Baron, Herald, voidgrubs, buffs, inhibitors and nexus turrets, your lane's cannon
  waves, and the health relics in ARAM.
- **Baron and Elder banner** – the time left and everyone who still has the buff.
- **Objective alerts** – a minute before a spawn, with the monster's picture.
- **Benchmarks** – CS, gold, KDA and kill participation next to your lane opponent's.
- **Loading screen** – everyone's Solo/Duo and Flex rank on their card.
- **Small helpers** – which skill to take next, a trinket reminder, augment tiers in ARAM: Mayhem.

Switch off what you don't need in Settings. League has to run in borderless or windowed mode.

## Download

**[⬇ Latest release](https://github.com/Zlizz3R/rift-switch/releases/latest)** → `Rift Switch_x.y.z_x64-setup.exe` – updates itself.

Not code-signed, so Windows may say *“Windows protected your PC”*: **More info → Run anyway**.

## Screenshots

| | |
|---|---|
| <img src="docs/screens/accounts.png" alt="Accounts"> | <img src="docs/screens/performance.png" alt="Overview: Performance"> |
| <img src="docs/screens/matches.png" alt="Match history"> | <img src="docs/screens/live-game.png" alt="Live game"> |

## Is it safe?

Logins and sign-ins stay on your PC, encrypted for your Windows user. The app works through the Riot and League
clients on your PC (127.0.0.1) – the same local API many community tools use, not officially supported by Riot. From
the internet it only downloads pictures, build statistics and updates; no account data is sent. Streaming your game to
friends (the Stream page) goes straight from PC to PC; a free meeting server (PeerJS) only introduces the two. The overlay reads the
game's own local API and what is on your screen, never the game's memory. Auto-login and auto-accept only do what you would do by hand. Details: [How it works](docs/FEATURES.md#how-it-works--and-what-it-stores).

Problems? [Troubleshooting](docs/FEATURES.md#troubleshooting) or an [issue](https://github.com/Zlizz3R/rift-switch/issues).

## Build from source

Rust (with the Visual Studio C++ build tools), CMake and Node.js on Windows:

```powershell
git clone https://github.com/Zlizz3R/rift-switch.git
cd rift-switch
npm install
npm run dev      # run it
npm run dist     # installer in src-tauri/target/release/bundle/nsis/
```

**Working on it – yourself or with an AI:** [AGENTS.md](AGENTS.md) explains the structure, the rules and how to test; Claude
Code, Codex, Cursor and others read it by themselves. More: [development notes](docs/DEVELOPMENT.md).

## Support

Rift Switch is free, and its code is public. If it saves you some clicks, you can [buy me a coffee ☕](https://buymeacoffee.com/zlizz3r) – thank you!

## Legal

Rift Switch isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone
officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties
are trademarks or registered trademarks of Riot Games, Inc.

## License

[PolyForm Noncommercial 1.0.0](LICENSE): you may use, change and share Rift Switch for any noncommercial
purpose – selling it or using it commercially is not allowed.
