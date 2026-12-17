# Stream probe: capture and encode, no network

Step 1 of streaming a game from PC to PC: what does it cost to capture the game window and encode it on the GPU?
Only if that is cheap is the rest (room code, connection, the viewer's window) worth building. Not part of the app;
its own crate, on the same `windows` 0.62 the app already pulls in, so the code can move into `src-tauri` as it is.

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
