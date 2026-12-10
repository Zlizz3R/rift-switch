# Relic detection, stage 2: the tiny net

The ARAM relic timer (src-tauri/src/relics.rs) reads the minimap. Stage 1 (relic_eye.rs) decides per
picture with fixed colour rules: the plus there, the fog, something over the spot. Stage 2 is a tiny
net (three 3×3 convolutions, ~ 1–8 thousand weights) that answers the same three questions and also
sees a plus that is only partly visible. The rules after it stay the same.

1. **Record.** Rift Switch, Settings → "Record the ARAM minimap": the squares around the relics,
   ~ 3–10 a second, every 5 s the whole minimap, plus every time read off Tab, into
   `%APPDATA%\rift-switch\relic-rec\*.rsr.gz` (~ 70 MB a game). Older material: the `.frames` test
   recordings and folders of PNGs (the game's bottom-right corner, 0.42 of its height).
2. **Cut squares** (numpy + Pillow):
   `python patches.py data.npz <recording> [...]` – 32×32 squares, labelled by the rules.
3. **Train** (torch + numpy): `python train.py net.json <held-out recording index> data.npz [...]`
   – trains three sizes on real and synthetic squares (an icon's disc with a team ring, the camera
   frame's line, the fog's darkening; exact labels), tests on the held-out recording and on
   synthetic squares, keeps the smallest within 0.5 points of the best.
4. **Try.** Copy `net.json` to `%APPDATA%\rift-switch\relic-net.json` (a test copy: its RS_DATA
   folder). Rift Switch then uses the net for the relics; without the file the rules decide.

`net-first.json`: the first net (2026-12-10), trained on the two recordings of 2026-12-08 (one solo
game on Butcher's Bridge). Held out: plus 100 %, fog 95.5 %, covered 77 % against the rules' labels –
not good enough to replace them (goal: 99.5 %). It is the Rust test's reference (relic_net.rs).

Still missing for a net that beats the rules: games with other champions' icons (Data Dragon's
square icons for the generator), pings, Koeshin's Crossing and the Howling Abyss, and a few hundred
covered squares labelled by hand.
