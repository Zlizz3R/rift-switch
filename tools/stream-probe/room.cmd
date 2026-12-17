@echo off
rem Stream probe, step 2 (see README.md): opens a room and shows its code. Start it BEFORE the game; it waits for the
rem game window. A friend opens viewer.html (send them the file) and types the code; on this PC the viewer is
rem http://127.0.0.1:8787. Add --monitor to stream the screen instead of the game.
cd /d "%~dp0"
if not exist target\release\stream-probe.exe (
  cargo build --release || goto :end
)
target\release\stream-probe.exe serve --wait %*
:end
pause
