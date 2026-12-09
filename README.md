<div align="center">

<img src="src-tauri/icons/128x128.png" width="96" alt="Rift Switch">

# Rift Switch

**The local multi-account companion for League of Legends.**<br>
Pick an account, press **Log in** – League restarts with it. No typing, no logging out by hand.

[![Download](https://img.shields.io/github/v/release/Zlizz3R/rift-switch?label=download&color=c8aa6e&cacheSeconds=3600)](https://github.com/Zlizz3R/rift-switch/releases/latest)
[![Tests](https://github.com/Zlizz3R/rift-switch/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Zlizz3R/rift-switch/actions/workflows/ci.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0ac8b9)
![Size](https://img.shields.io/badge/installer-2%20MB-0ac8b9)
[![License: MIT](https://img.shields.io/badge/license-MIT-8a93a6)](LICENSE)

<img src="docs/demo.webp" width="860" alt="Rift Switch in action: one-click login, every game of every account, auto-accept, random skin, live game analysis, traits, mastery">

<sub>Sharper: <a href="docs/demo.mp4">the same video as MP4</a></sub>

<sub>Every account in the pictures is made up (`tools/screens/demo.js`).</sub>

</div>
## What it does

- **👤 Accounts** – log in with one click; every account's ranks, penalties, loot and decay at a glance.
- **📈 Overview** – performance, traits, mastery, LP history and seasons, for all your accounts or any player.
- **📊 Match history** – every game of every account, kept forever, with a 0–10 score, MVP and replays.
- **⚡ Live** – everyone's rank and traits in lobby, champ select and game, plus builds from official Riot data (AP, AD, tank …).
- **🎮 In-game overlay** – gold difference on Tab, skill hint, inhibitor timers, benchmarks and objective alerts.
- **🧰 Collection** – one search across every account's champions, skins and shards.

**Light** (2 MB installer, ~8 MB in the tray), **private** (nothing leaves your PC, no account, no ads), **11 languages**.

→ **[Every feature in detail](docs/FEATURES.md)**

## Download

**[⬇ Latest release](https://github.com/Zlizz3R/rift-switch/releases/latest)** → `Rift Switch_x.y.z_x64-setup.exe` – updates itself.

Not code-signed, so Windows may say *“Windows protected your PC”*: **More info → Run anyway**.

## Screenshots

| | |
|---|---|
| <img src="docs/screens/accounts.png" alt="Accounts"> | <img src="docs/screens/performance.png" alt="Overview: Performance"> |
| <img src="docs/screens/matches.png" alt="Match history"> | <img src="docs/screens/live-game.png" alt="Live game"> |

## Is it safe?

Logins and sign-ins stay on your PC, encrypted for your Windows user. The app talks only to the Riot and League
clients on your PC (127.0.0.1) – the same local API many community tools use, not officially supported by Riot.
Auto-login and auto-accept only do what you would do by hand. Details: [How it works](docs/FEATURES.md#how-it-works--and-what-it-stores).

Problems? [Troubleshooting](docs/FEATURES.md#troubleshooting) or an [issue](https://github.com/Zlizz3R/rift-switch/issues).

## Build from source

Rust (with the Visual Studio C++ build tools) and Node.js on Windows:

```powershell
git clone https://github.com/Zlizz3R/rift-switch.git
cd rift-switch
npm install
npm run dev      # run it
npm run dist     # installer in src-tauri/target/release/bundle/nsis/
```

[Development notes](docs/DEVELOPMENT.md)

## Support

Rift Switch is free and open source. If it saves you some clicks, you can [buy me a coffee ☕](https://buymeacoffee.com/zlizz3r) – thank you!

## Legal

Rift Switch isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone
officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties
are trademarks or registered trademarks of Riot Games, Inc.

## License

[MIT](LICENSE)
