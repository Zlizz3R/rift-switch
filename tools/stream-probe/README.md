# Stream probe: capture, encode, and a room code

Step 1 of streaming a game from PC to PC: what does it cost to capture the game window and encode it on the GPU?
Only if that is cheap is the rest (room code, connection, the viewer's window) worth building. Not part of the app,
but it runs the app's own stream code (`src-tauri/stream`, the crate `rs-stream`) and only measures and reports.

The pipeline, all on the GPU until the encoded bytes:

1. **Windows Graphics Capture** of the game window only (`RiotWindowClass`) – the capture OBS offers. Desktop,
   Discord and Rift Switch's own overlays are never in the picture. League has to run borderless.
2. **Video processor**: BGRA → NV12 (BT.709, TV range), scaled if `--size` asks for it.
3. **Media Foundation hardware encoder**, asynchronous, low latency, constant bit rate: AV1, or H.264
   (NVIDIA's stops at 4096 px wide, so `--size 3840x1080` for a 32:9 screen).
4. The bytes go to a file (IVF for AV1, raw Annex B for H.264) to be checked with any player; a report
   (`<file>.txt`): frames, latency, bit rate, CPU of the probe, GPU engines.

```powershell
cargo build --release
.\target\release\stream-probe.exe list                        # the hardware encoders
.\target\release\stream-probe.exe run --monitor --secs 10     # the primary screen, no game needed
```

**In the game:** start `game-test.cmd` *before* the Practice Tool game – never a window over a running game. It
waits for the game window, then 45 s for the loading screen, then streams 20 s on, 20 s off for two minutes (the
"ding" sound: on, the error sound: off). Watch League's FPS (Ctrl+F) in both phases; stand still for a fair
comparison. Extra options go through, e.g. `game-test.cmd --codec h264 --size 3840x1080`.

Options of `run`: `--monitor`, `--wait`, `--delay S` (after waiting for the game, default 45), `--codec av1|h264`,
`--mbps 20`, `--fps 60`, `--secs 60`, `--size WxH`, `--gop N` (frames between key frames, default 600),
`--phases S`, `--no-gpu` (no performance counters), `--out FILE`.

Measured on the primary screen (5120×1440, RTX 5090, a video playing, ~45 frames a second): AV1 at full size
4.5–6 ms a frame in the encoder, the GPU's video encoder ~25 % busy, 2–3 % of one CPU core; H.264 at 3840×1080
3.7 ms, ~16 %. Chat text readable at ~14 Mbit/s.

## Step 2: a room code, the picture straight to the viewer

`serve` (`room.cmd`, or `stream-probe serve --monitor` for the screen) opens a room and prints its code
(`KRM7-X2QP`). The viewer is `viewer.html`: on this PC at http://127.0.0.1:8787 (only this PC can reach it), for a
friend as a file they open in Chrome or Edge. They type the code and watch; up to three viewers.

- **Meeting point:** the PeerJS cloud server (0.peerjs.com), as Node Battles uses it. Both sides keep a WebSocket to
  it; the offer, the answer and the network paths go through it. The id there is a hash of the code. The picture
  never goes through it.
- **Picture:** WebRTC, [str0m](https://docs.rs/str0m) on the host (sans-IO, Windows crypto, one UDP socket for all
  viewers), the browser's own WebRTC on the viewer. The host's paths: its own address and the one Google's STUN
  server sees from outside. No TURN: when no direct way works, the viewer says so.
- **Key frames:** a viewer gets nothing before a key frame; joining and every PLI/FIR force one in the encoder.
- **Crop:** whole picture, middle 16:9 or 21:9, or free (drag, wheel) – only CSS on the viewer's side.
- **Bandwidth:** the encoder's rate follows the viewers' receiver reports (`rate.rs`: down to 70 % on loss or a growing
  round trip, slowly up when clean; 2 Mbit/s at least, `--mbps` at most). `--bwe` lets str0m pace to its own estimate
  instead, which stuck at ~2 Mbit/s even on one PC (2026-12-17). `--drop-to MBPS` tells the encoder a new rate halfway
  and reports the bytes of each second: it follows within a second (20 → 3.6–4 Mbit/s, 2026-12-17).
- **Like the app:** `--need-status` sends nothing before the viewer said which game it is in (the app's `watch.html`
  does; `viewer.html` here doesn't), `--game ID:TEAM` pretends the host plays that game, so a viewer in it on the
  other team sees nothing.

Measured on one PC (the screen, browser in the same PC, 2026-12-17): connected in 0.1–0.2 s, 59–60 frames a second
at 5120×1440 AV1, jitter buffer ~8 ms, no packet lost, no key frame asked for; the probe 4.6 % of one CPU core.

