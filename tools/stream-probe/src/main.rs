//! Stream probe – step 1 of peer-to-peer streaming: what does it cost to capture the game and encode it in hardware,
//! before any network is built?
//!
//! Windows Graphics Capture takes only the game window (the same capture OBS offers; the game is only looked at), the
//! GPU's video processor turns each frame into NV12 without it leaving the GPU, and Media Foundation's hardware encoder
//! (AV1, or H.264 as the fallback for older cards) encodes it, tuned for low latency. The encoded bytes go to a file –
//! IVF for AV1, Annex B for H.264 – so the picture can be checked with any player. At the end it reports frames,
//! latency, bit rate and the cost: CPU of this process and the GPU's engines.
//!
//! `--phases S` switches the stream on and off every S seconds (one beep: on, two beeps: off), so the game's own FPS
//! counter (Ctrl+F in League) can be compared with and without it.
//!
//! `serve` (step 2) opens a room instead: the frames go to up to three viewers' browsers over WebRTC, and
//! viewer.html (served on http://127.0.0.1:PORT) is the viewer.
//!
//! Capture, encoder and room are the app's own code (`src-tauri/stream`, the crate `rs-stream`); this program only
//! measures and reports.
//!
//!   stream-probe list
//!   stream-probe run [--monitor] [--wait] [--delay S] [--codec av1|h264] [--mbps 20] [--fps 60] [--secs 60]
//!                    [--size WxH] [--gop N] [--phases S] [--no-gpu] [--out FILE]
//!   stream-probe serve [the same, --secs defaults to 1800] [--http PORT] [--bwe]

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rs_stream::cap::{self, End, Opts, Pipeline, Sink, Target};
use rs_stream::net::{self, HostCfg, Note};
use rs_stream::Shared;
use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::{E_FAIL, FILETIME};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONHAND, MB_OK};

struct Opt {
    monitor: bool,
    wait: bool,
    delay: u64,
    av1: bool,
    mbps: u32,
    fps: u32,
    secs: u64,
    size: Option<(u32, u32)>,
    gop: u32,
    phases: u64,
    gpu: bool,
    out: Option<String>,
    http: u16,
    bwe: bool,
    /// Halfway through, tell the encoder this rate (Mbit/s): does it follow? (bytes per second in the report)
    drop_to: u32,
    /// Like the app: no picture before the viewer said which game it is in (the app's watch.html does).
    need_status: bool,
    /// Pretend the host plays this game (id:team), to try hiding the picture from an opponent.
    game: Option<(u64, u32)>,
}

const USAGE: &str = "stream-probe list | run|serve [--monitor] [--wait] [--delay S] [--codec av1|h264] [--mbps 20] [--fps 60] [--secs 60] [--size WxH] [--gop N] [--phases S] [--no-gpu] [--out FILE] [--http PORT] [--bwe] [--drop-to MBPS] [--need-status] [--game ID:TEAM]";

fn fail(msg: &str) -> Error {
    Error::new(E_FAIL, msg)
}

fn parse() -> std::result::Result<(String, Opt), String> {
    let mut a = std::env::args().skip(1);
    let cmd = a.next().unwrap_or_default();
    let mut o = Opt {
        monitor: false,
        wait: false,
        delay: 45,
        av1: true,
        mbps: 20,
        fps: 60,
        secs: 60,
        size: None,
        gop: 600,
        phases: 0,
        gpu: true,
        out: None,
        http: 8787,
        bwe: false,
        drop_to: 0,
        need_status: false,
        game: None,
    };
    if cmd == "serve" {
        o.secs = 1800;
    }
    let num = |v: Option<String>, name: &str| -> std::result::Result<u64, String> {
        v.and_then(|v| v.parse().ok())
            .ok_or(format!("{name} needs a number"))
    };
    while let Some(k) = a.next() {
        match k.as_str() {
            "--monitor" => o.monitor = true,
            "--wait" => o.wait = true,
            "--no-gpu" => o.gpu = false,
            // str0m's bandwidth estimate paces the sending; it stuck at ~2 Mbit/s even on this PC (2026-12-17), so off
            // until the encoder's rate follows it
            "--bwe" => o.bwe = true,
            "--need-status" => o.need_status = true,
            "--game" => {
                let v = a.next().unwrap_or_default();
                let (g, t) = v.split_once(':').ok_or("--game is ID:TEAM")?;
                o.game = Some((
                    g.parse().map_err(|_| "--game is ID:TEAM")?,
                    t.parse().map_err(|_| "--game is ID:TEAM")?,
                ));
            }
            "--drop-to" => o.drop_to = num(a.next(), &k)? as u32,
            "--delay" => o.delay = num(a.next(), &k)?,
            "--mbps" => o.mbps = num(a.next(), &k)? as u32,
            "--fps" => o.fps = num(a.next(), &k)?.max(1) as u32,
            "--secs" => o.secs = num(a.next(), &k)?,
            "--gop" => o.gop = num(a.next(), &k)? as u32,
            "--phases" => o.phases = num(a.next(), &k)?,
            "--out" => o.out = a.next(),
            "--http" => o.http = num(a.next(), &k)? as u16,
            "--codec" => match a.next().as_deref() {
                Some("av1") => o.av1 = true,
                Some("h264") => o.av1 = false,
                _ => return Err("--codec is av1 or h264".into()),
            },
            "--size" => {
                let v = a.next().unwrap_or_default();
                let (w, h) = v.split_once('x').ok_or("--size is WxH")?;
                let (w, h) = (
                    w.parse::<u32>().map_err(|_| "--size is WxH")?,
                    h.parse::<u32>().map_err(|_| "--size is WxH")?,
                );
                o.size = Some((w & !1, h & !1));
            }
            _ => return Err(format!("unknown option {k}")),
        }
    }
    Ok((cmd, o))
}

fn main() {
    let (cmd, o) = match parse() {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let r = cap::init().and_then(|_| match cmd.as_str() {
        "list" => list(),
        "run" => run(&o, None).map(|(lines, path)| report(&lines, path.as_deref())),
        "serve" => serve(&o),
        _ => {
            println!("{USAGE}");
            Ok(())
        }
    });
    if let Err(e) = r {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn list() -> Result<()> {
    for (label, e) in [
        ("AV1", cap::encoders(true)?),
        ("H.264", cap::encoders(false)?),
        ("H.265", cap::hevc_encoders()?),
    ] {
        if e.is_empty() {
            println!("{label}: no hardware encoder");
        }
        for e in e {
            println!("{label}: {} - {}", e.name, e.gpu());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------
// The file the encoded frames go to

struct Out {
    f: BufWriter<File>,
    ivf: bool,
    frames: u32,
}

impl Out {
    fn new(path: &str, ivf: bool, (w, h): (u32, u32)) -> std::io::Result<Out> {
        let mut f = BufWriter::new(File::create(path)?);
        if ivf {
            f.write_all(b"DKIF")?;
            f.write_all(&0u16.to_le_bytes())?;
            f.write_all(&32u16.to_le_bytes())?;
            f.write_all(b"AV01")?;
            f.write_all(&(w as u16).to_le_bytes())?;
            f.write_all(&(h as u16).to_le_bytes())?;
            f.write_all(&1000u32.to_le_bytes())?; // time base 1/1000: timestamps in ms
            f.write_all(&1u32.to_le_bytes())?;
            f.write_all(&0u32.to_le_bytes())?; // frame count, set at the end
            f.write_all(&0u32.to_le_bytes())?;
        }
        Ok(Out { f, ivf, frames: 0 })
    }

    fn frame(&mut self, parts: &[&[u8]], ms: u64) -> std::io::Result<()> {
        if self.ivf {
            let n: usize = parts.iter().map(|p| p.len()).sum();
            self.f.write_all(&(n as u32).to_le_bytes())?;
            self.f.write_all(&ms.to_le_bytes())?;
        }
        for p in parts {
            self.f.write_all(p)?;
        }
        self.frames += 1;
        Ok(())
    }

    fn finish(mut self) -> std::io::Result<()> {
        if self.ivf {
            self.f.seek(SeekFrom::Start(24))?;
            self.f.write_all(&self.frames.to_le_bytes())?;
        }
        self.f.flush()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// What it costs: GPU engines (performance counters) and this process's CPU

struct Gpu {
    q: PDH_HQUERY,
    c: PDH_HCOUNTER,
    pid: String,
    n: u32,
    encode: f64,
    encode_max: f64,
    own: f64,
    all3d: f64,
    spent: Duration,
}

impl Gpu {
    unsafe fn new() -> Option<Gpu> {
        let mut q = PDH_HQUERY::default();
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 {
            return None;
        }
        let mut c = PDH_HCOUNTER::default();
        if PdhAddEnglishCounterW(q, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut c) != 0 {
            return None;
        }
        PdhCollectQueryData(q);
        let pid = format!("pid_{}_", GetCurrentProcessId());
        Some(Gpu {
            q,
            c,
            pid,
            n: 0,
            encode: 0.0,
            encode_max: 0.0,
            own: 0.0,
            all3d: 0.0,
            spent: Duration::ZERO,
        })
    }

    unsafe fn sample(&mut self) {
        let t = Instant::now();
        if PdhCollectQueryData(self.q) != 0 {
            return;
        }
        let (mut size, mut count) = (0u32, 0u32);
        PdhGetFormattedCounterArrayW(self.c, PDH_FMT_DOUBLE, &mut size, &mut count, None);
        if size == 0 {
            return;
        }
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(self.c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items))
            != 0
        {
            return;
        }
        let (mut enc, mut own, mut all3d) = (0.0, 0.0, 0.0);
        for it in std::slice::from_raw_parts(items, count as usize) {
            let name = it.szName.to_string().unwrap_or_default();
            let v = it.FmtValue.Anonymous.doubleValue;
            if name.contains("engtype_VideoEncode") {
                enc += v;
            }
            if name.contains("engtype_3D") {
                all3d += v;
            }
            if name.contains(&self.pid) {
                own += v;
            }
        }
        self.n += 1;
        self.encode += enc;
        self.encode_max = self.encode_max.max(enc);
        self.own += own;
        self.all3d += all3d;
        self.spent += t.elapsed();
    }
}

fn cpu_100ns() -> i64 {
    let (mut c, mut e, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u);
    }
    let ft = |f: FILETIME| ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64;
    ft(k) + ft(u)
}

/// Now on the clock capture frames are stamped with (QPC, in 100 ns).
fn qpc_100ns() -> i64 {
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    (c as i128 * 10_000_000 / f.max(1) as i128) as i64
}

// ---------------------------------------------------------------------------------------------------------------------
// The game window

/// League's game window, waiting for it with `--wait` (and then `--delay` for the loading screen).
fn game(o: &Opt) -> Result<isize> {
    let mut said = false;
    loop {
        if let Some(h) = cap::game_window() {
            if said && o.delay > 0 {
                println!(
                    "game window found, waiting {} s for the loading screen",
                    o.delay
                );
                std::thread::sleep(Duration::from_secs(o.delay));
            }
            return Ok(h);
        }
        if !o.wait {
            return Err(fail(
                "no game window (start a game, or use --wait or --monitor)",
            ));
        }
        if !said {
            println!("waiting for a game...");
            said = true;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The run

#[derive(Default)]
struct Stats {
    enc_ms: Vec<f64>,
    total_ms: Vec<f64>,
    reordered: u64,
    on_secs: f64,
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// What the probe does with each frame: the file, the room, the measurements, the phases and their beeps.
struct Probe<'a> {
    o: &'a Opt,
    out: Option<Out>,
    host: Option<&'a net::Host>,
    st: Stats,
    gpu: Option<Gpu>,
    inflight: VecDeque<(i64, Instant, i64)>,
    t0: Instant,
    end: Instant,
    on_since: Option<Instant>,
    next_gpu: Instant,
    err: Option<String>,
    shared: &'a Shared,
    dropped: bool,
    /// Bytes encoded in each second of the run.
    per_sec: Vec<u64>,
}

impl Sink for Probe<'_> {
    fn frame(&mut self, data: Vec<u8>, key: bool, ts: i64) {
        let sec = self.t0.elapsed().as_secs() as usize;
        if self.per_sec.len() <= sec {
            self.per_sec.resize(sec + 1, 0);
        }
        self.per_sec[sec] += data.len() as u64;
        if let Some(f) = self.out.as_mut() {
            if let Err(e) = f.frame(&[&data], (ts / 10_000) as u64) {
                self.err = Some(e.to_string());
            }
        }
        if let Some((fed_ts, fed_at, captured)) = self.inflight.pop_front() {
            self.st.reordered += (fed_ts != ts) as u64;
            self.st.enc_ms.push(fed_at.elapsed().as_secs_f64() * 1000.0);
            self.st
                .total_ms
                .push((qpc_100ns() - captured) as f64 / 10_000.0);
        }
        if let Some(h) = self.host {
            h.send(data, key);
        }
    }

    fn fed(&mut self, ts: i64, captured: i64) {
        self.inflight.push_back((ts, Instant::now(), captured));
    }

    fn capturing(&mut self) -> bool {
        let now = Instant::now();
        let on =
            self.o.phases == 0 || ((now - self.t0).as_secs() / self.o.phases).is_multiple_of(2);
        match (on, self.on_since) {
            (true, None) => {
                self.on_since = Some(now);
                if self.o.phases > 0 {
                    let _ = unsafe { MessageBeep(MB_OK) };
                }
            }
            (false, Some(s)) => {
                self.st.on_secs += (now - s).as_secs_f64();
                self.on_since = None;
                let _ = unsafe { MessageBeep(MB_ICONHAND) };
            }
            _ => {}
        }
        on
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if self.o.drop_to > 0 && !self.dropped && now - self.t0 >= (self.end - self.t0) / 2 {
            self.dropped = true;
            self.shared
                .bitrate
                .store(self.o.drop_to * 1_000_000, Ordering::Relaxed);
        }
        if now >= self.next_gpu {
            if let Some(g) = self.gpu.as_mut() {
                unsafe { g.sample() };
            }
            self.next_gpu += Duration::from_secs(1);
        }
    }
}

/// Captures and encodes for `o.secs`; the frames go to the file (`run`, or `serve` with `--out`) and to the room
/// (`serve`). Returns the report's lines and the file.
fn run(o: &Opt, host: Option<&net::Host>) -> Result<(Vec<String>, Option<String>)> {
    let target = if o.monitor {
        Target::Monitor
    } else {
        Target::Window(game(o)?)
    };
    let opts = Opts {
        av1: o.av1,
        mbps: o.mbps,
        fps: o.fps,
        size: o.size,
        max_width: None,
        gop: o.gop,
    };
    let mut p = Pipeline::new(target, &opts)?;
    let (cw, ch) = p.info.src;
    let (ow, oh) = p.info.out;
    let codec = p.info.codec;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = o.out.clone().or_else(|| {
        host.is_none().then(|| {
            format!(
                "stream-probe-{stamp}.{}",
                if o.av1 { "ivf" } else { "h264" }
            )
        })
    });
    let out = match &path {
        Some(p) => Some(Out::new(p, o.av1, (ow, oh)).map_err(|e| fail(&e.to_string()))?),
        None => None,
    };
    println!(
        "{codec} on {} ({}), {} {cw}x{ch} -> {ow}x{oh}, {} Mbit/s, {} fps, {} s -> {}",
        p.info.encoder,
        p.info.gpu,
        p.info.what,
        o.mbps,
        o.fps,
        o.secs,
        path.as_deref().unwrap_or("the room")
    );
    for n in &p.info.notes {
        println!("note: {n}");
    }
    let t0 = Instant::now();
    let own = Shared::default();
    let shared = host.map(|h| h.shared.as_ref()).unwrap_or(&own);
    let mut sink = Probe {
        o,
        out,
        host,
        st: Stats::default(),
        gpu: if o.gpu { unsafe { Gpu::new() } } else { None },
        inflight: VecDeque::new(),
        t0,
        end: t0 + Duration::from_secs(o.secs),
        on_since: None,
        next_gpu: t0 + Duration::from_secs(1),
        err: None,
        shared,
        dropped: false,
        per_sec: Vec::new(),
    };
    // the run ends after --secs: a watchdog sets stop (the room's own flag when serving, so it ends too)
    let end = sink.end;
    let cpu0 = cpu_100ns();
    let ended = std::thread::scope(|s| {
        s.spawn(|| {
            while Instant::now() < end && !shared.stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
            shared.stop.store(true, Ordering::Relaxed);
        });
        p.run(&mut sink, shared)
    })?;
    if ended != End::Stopped {
        println!("capture ended early: {ended:?}");
    }
    if let Some(s) = sink.on_since.take() {
        sink.st.on_secs += s.elapsed().as_secs_f64();
    }
    let secs = t0.elapsed().as_secs_f64();
    let cpu = (cpu_100ns() - cpu0) as f64 / 10_000_000.0;
    if let Some(e) = sink.err.take() {
        return Err(fail(&e));
    }
    if let Some(f) = sink.out.take() {
        f.finish().map_err(|e| fail(&e.to_string()))?;
    }
    let n = &p.counts;
    let mut st = sink.st;
    let on = st.on_secs.max(0.001);
    let mut r = vec![
        format!("{codec} | {} | {}", p.info.encoder, p.info.gpu),
        format!("{} {cw}x{ch} -> {ow}x{oh}, target {} Mbit/s, {} fps, GOP {}", p.info.what, o.mbps, o.fps, o.gop),
        format!(
            "ran {secs:.1} s, streaming {on:.1} s{}",
            if o.phases > 0 { format!(" (phases of {} s, on first)", o.phases) } else { String::new() }
        ),
        format!(
            "frames: {} arrived, {} encoded ({:.1}/s while on), {} older ones skipped, {} key frames",
            n.arrived,
            n.encoded,
            n.encoded as f64 / on,
            n.skipped,
            n.keys
        ),
        format!(
            "bit rate: {:.1} Mbit/s while on, {:.0} KB a frame",
            n.bytes as f64 * 8.0 / on / 1e6,
            n.bytes as f64 / n.encoded.max(1) as f64 / 1024.0
        ),
        format!(
            "encoder: median {:.1} ms, 95 % {:.1} ms, max {:.1} ms (frame in -> bytes out)",
            pct(&mut st.enc_ms, 0.5),
            pct(&mut st.enc_ms, 0.95),
            pct(&mut st.enc_ms, 1.0)
        ),
        format!(
            "on screen -> bytes: median {:.1} ms, 95 % {:.1} ms, max {:.1} ms (Windows stamps a frame with the coming refresh, so below 0 is possible)",
            pct(&mut st.total_ms, 0.5),
            pct(&mut st.total_ms, 0.95),
            pct(&mut st.total_ms, 1.0)
        ),
        format!("CPU of this process: {:.2} % of one core ({cpu:.2} s)", cpu / secs * 100.0),
        if st.reordered > 0 {
            format!("{} frames came out with another time stamp than fed", st.reordered)
        } else {
            "frames came out in the order fed".into()
        },
    ];
    if let Some(g) = sink.gpu.filter(|g| g.n > 0) {
        let k = g.n as f64;
        r.push(format!(
            "GPU: video encoder {:.1} % (max {:.1} %), this process all engines {:.1} %, 3D of all processes {:.1} % (over the whole run; counters took {:.0} ms)",
            g.encode / k,
            g.encode_max,
            g.own / k,
            g.all3d / k,
            g.spent.as_secs_f64() * 1000.0
        ));
    }
    if let Some(h) = p.info.seq_header {
        r.push(format!("AV1 sequence header in the output type: {h} bytes"));
    }
    if host.is_some() {
        r.push(format!(
            "key frames forced for viewers: {}; bit rate changes: {} taken, {} refused",
            n.forced, n.rate_changes, n.rate_refused
        ));
    }
    if o.drop_to > 0 {
        let mbit: Vec<String> = sink
            .per_sec
            .iter()
            .map(|b| format!("{:.1}", *b as f64 * 8.0 / 1e6))
            .collect();
        r.push(format!(
            "Mbit each second (to {} Mbit/s halfway): {}",
            o.drop_to,
            mbit.join(" ")
        ));
    }
    for x in &p.info.notes {
        r.push(format!("note: {x}"));
    }
    Ok((r, path))
}

fn report(lines: &[String], path: Option<&str>) {
    let text = lines.join("\n");
    println!("\n{text}");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let file = path
        .map(|p| format!("{p}.txt"))
        .unwrap_or_else(|| format!("stream-probe-serve-{stamp}.txt"));
    let _ = std::fs::write(file, format!("{text}\n"));
}

/// Step 2: opens a room, serves the viewer page on 127.0.0.1, and streams until `--secs` are over.
fn serve(o: &Opt) -> Result<()> {
    let shared = Arc::new(Shared::default());
    let cfg = HostCfg {
        av1: o.av1,
        mbps: o.mbps,
        bwe: o.bwe,
        need_status: o.need_status,
    };
    if let Some((id, team)) = o.game {
        *shared.game.lock().unwrap() = Some(net::GameTag { id, team });
    }
    let note = Box::new(|n: Note| match n {
        Note::Open => println!("room open on {}", net::SERVER),
        Note::Failed(e) => println!("room: {e}"),
        Note::Joining(id) => println!("viewer {id} joining"),
        Note::Connected(id, t) => println!("viewer {id} connected after {:.1} s", t.as_secs_f64()),
        Note::Left(id, frames, ok) => println!(
            "viewer {id} left after {frames} frames{}",
            if ok {
                ""
            } else {
                " (never connected: no direct way?)"
            }
        ),
        Note::Refused(why) => println!("viewer refused: {why}"),
        Note::Rates(line) => println!("{line}"),
    });
    let host =
        net::Host::start(cfg, shared.clone(), note).map_err(|e| fail(&format!("room: {e}")))?;
    let code = net::show_code(&host.code);
    println!(
        "room {code}, outside address {}",
        if host.reflexive {
            "found"
        } else {
            "unknown (STUN failed)"
        }
    );
    http_viewer(o.http);
    println!("ROOM CODE: {code}");
    println!(
        "viewer on this PC: http://127.0.0.1:{}/#{}",
        o.http, host.code
    );
    shared.live.store(true, Ordering::Relaxed);
    let r = run(o, Some(&host));
    let viewers = shared.viewers.load(Ordering::Relaxed);
    let st = host.finish();
    let (mut lines, path) = r?;
    lines.insert(0, format!("room {code}, {viewers} viewers at the end"));
    lines.extend(st);
    report(&lines, path.as_deref());
    Ok(())
}

/// viewer.html on http://127.0.0.1:port – only this PC (no firewall question while a game runs).
fn http_viewer(port: u16) {
    use std::io::Read;
    let page: Arc<str> = Arc::from(include_str!("../viewer.html"));
    let Ok(l) = std::net::TcpListener::bind(("127.0.0.1", port)) else {
        println!("note: port {port} is taken, open viewer.html as a file instead");
        return;
    };
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                page.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(page.as_bytes());
        }
    });
}
