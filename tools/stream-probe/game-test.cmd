@echo off
rem Stream probe in a real game (see README.md). Start it BEFORE the Practice Tool game: it waits for the game
rem window, 45 s for the loading screen, then streams 20 s on / 20 s off for two minutes ("ding": on, error
rem sound: off). Compare League's FPS (Ctrl+F) in both phases. Video and report land next to this file.
cd /d "%~dp0"
if not exist target\release\stream-probe.exe (
  cargo build --release || goto :end
)
target\release\stream-probe.exe run --wait --phases 20 --secs 120 %*
:end
pause
