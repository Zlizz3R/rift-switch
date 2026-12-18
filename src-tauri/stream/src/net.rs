//! A room code, and the encoded picture straight to the viewers.
//!
//! **Meeting point.** The PeerJS cloud server (0.peerjs.com, free, run by the PeerJS project – the one Node Battles
//! uses) only introduces the two sides: each keeps a WebSocket to it under an id, and the offer, the answer and the
//! network paths go through it addressed by id. The picture never does. The id is not the code itself but a hash of
//! it, so the server's list doesn't show codes. (A fallback over the BitTorrent DHT for when the server is down is
//! planned, not built.)
//!
//! **Picture.** The viewer's WebView makes a WebRTC offer (receive-only video and a data channel); this side answers
//! with str0m, sans-IO WebRTC in Rust, over one UDP socket for all viewers. Its candidates: the PC's own address and
//! the one Google's STUN server sees from outside (asked once at the start) – then both sides send at once (hole
//! punching). No TURN: the picture never goes through a stranger's server; when no direct way works, the viewer is
//! told so.
//!
//! **Key frames.** A viewer gets nothing until a key frame; joining, and every PLI/FIR from its decoder, asks the
//! encoder for one ([`Shared::want_key`]), so a GOP of ten seconds costs a newcomer only a few frames.
//!
//! **The data channel.** The viewer says every few seconds which game it is in (a hash of the game's id with the
//! room code, and its team); the host sends "live" or "waiting for the next game", "hidden" and "bye". Until the
//! viewer's first word no picture goes out ([`HostCfg::need_status`]), and none while it sits in the host's game on
//! the other team (Riot: no unfair advantage).
//!
//! **Bit rate.** [`crate::rate`] turns each viewer's receiver reports into a rate; the weakest viewer's goes to the
//! encoder ([`Shared::bitrate`]).
//!
//! **Sound.** The viewer also offers to receive audio; the game's sound ([`crate::sound`]) goes there as Opus while
//! [`Shared::sound`] is on, under the same rules as the picture. The data channel tells the viewer whether it is on.

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::SdpOffer;
use str0m::channel::ChannelId;
use str0m::format::Codec;
use str0m::media::{Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};

use crate::rate::{self, Rate};
use crate::Shared;

pub const SERVER: &str = "0.peerjs.com";
const KEY: &str = "peerjs";
const VERSION: &str = "1.5.4";
const HEARTBEAT: Duration = Duration::from_secs(5);
const STUN: &str = "stun.l.google.com:19302";
/// No 0/O, 1/I/L: a code read out over voice chat can't be misheard (as in Node Battles).
pub const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
pub const CODE_LEN: usize = 8;
/// Everyone gets the same stream, so the weakest connection decides: three at most.
pub const MAX_VIEWERS: usize = 3;
/// A viewer whose connection hasn't opened by then is dropped.
const OPEN_WITHIN: Duration = Duration::from_secs(30);

/// One encoded frame: AV1 temporal unit (low-overhead OBUs) or H.264 Annex B.
pub struct Frame {
    pub data: Arc<[u8]>,
    pub key: bool,
}

/// What the media loop is told: a frame, a UDP packet, what the server said, or the host's wish.
pub enum Cmd {
    Frame(Frame),
    /// 20 ms of the game's sound (one Opus packet) and the moment it was finished.
    Audio(Arc<[u8]>, Instant),
    Udp(Vec<u8>, SocketAddr),
    Open,
    Offer {
        src: String,
        conn: String,
        sdp: String,
    },
    Candidate {
        conn: String,
        cand: String,
    },
    Leave(String),
    Failed(String),
    /// The host sends this viewer away.
    Kick(u32),
}

/// What happened, for the host's window (the app) or the console (the probe). Never codes or addresses.
#[derive(Debug, Clone)]
pub enum Note {
    /// The room is open on the server.
    Open,
    /// The server can't be reached or refused the room.
    Failed(String),
    Joining(u32),
    Connected(u32, Duration),
    /// Left: its frames, and whether it ever connected (if not: no direct way).
    Left(u32, u64, bool),
    Refused(&'static str),
    /// A line every 5 s while someone watches (the probe prints it).
    Rates(String),
}

/// The host's own game: League's id for it and the own team (100, 200; 0: unknown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameTag {
    pub id: u64,
    pub team: u32,
}

/// A viewer as the host's window lists it.
#[derive(Debug, Clone, Default)]
pub struct ViewerInfo {
    pub id: u32,
    pub since: Option<Instant>,
    pub live: bool,
    /// Sees nothing: in the host's game on the other team.
    pub hidden: bool,
    pub rtt_ms: Option<u32>,
    pub loss: Option<f32>,
    pub bps: u32,
}

#[derive(Clone)]
pub struct HostCfg {
    pub av1: bool,
    /// The most, in Mbit/s.
    pub mbps: u32,
    /// str0m's bandwidth estimate paces the sending (it stuck at ~2 Mbit/s, so off: see `rate`).
    pub bwe: bool,
    /// No picture before the viewer said which game it is in (the app's viewer does; the probe's page doesn't).
    pub need_status: bool,
}

// ---------------------------------------------------------------------------------------------------------------------
// Room code

pub fn new_code() -> String {
    use rand::Rng;
    let mut r = rand::thread_rng();
    (0..CODE_LEN)
        .map(|_| LETTERS[r.gen_range(0..LETTERS.len())] as char)
        .collect()
}

/// `KRM7X2QP` → `KRM7-X2QP`.
pub fn show_code(code: &str) -> String {
    let (a, b) = code.split_at(code.len() / 2);
    format!("{a}-{b}")
}

/// What someone typed, as a code: capitals, only the code's letters (spaces and dashes go).
pub fn normalise(text: &str) -> String {
    text.to_uppercase()
        .bytes()
        .filter(|b| LETTERS.contains(b))
        .map(|b| b as char)
        .take(CODE_LEN)
        .collect()
}

fn hex(h: &[u8], n: usize) -> String {
    h.iter().take(n).map(|b| format!("{b:02x}")).collect()
}

/// The id on the PeerJS server: a hash of the code, so the server's list holds no codes.
pub fn peer_id(code: &str) -> String {
    let h = Sha256::digest(format!("rift-switch stream {code}").as_bytes());
    format!("rs-stream-{}", hex(&h, 12))
}

/// A game as the viewer names it on the data channel: a hash of the game's id with the room's code, so the
/// messages say nothing about the game to anyone without the code.
pub fn game_hash(code: &str, game: u64) -> String {
    if game == 0 {
        return String::new();
    }
    hex(
        &Sha256::digest(format!("rift-switch game {code} {game}").as_bytes()),
        8,
    )
}

/// Whether a viewer in game `g` (hash) on team `t` must not see the host's picture: it plays in the host's game
/// and not surely on the host's team.
pub fn opponent(code: &str, host: Option<GameTag>, g: &str, t: u32) -> bool {
    match host {
        Some(h) if h.id > 0 && !g.is_empty() && game_hash(code, h.id) == g => {
            h.team == 0 || t != h.team
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Addresses: our own, and how the internet sees us (one STUN binding request)

/// The address of the interface that leads to the internet (connecting UDP sends nothing).
pub fn primary_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip())
}

const MAGIC: u32 = 0x2112_A442;

pub fn stun_request(id: &[u8; 12]) -> Vec<u8> {
    let mut m = vec![0x00, 0x01, 0x00, 0x00];
    m.extend_from_slice(&MAGIC.to_be_bytes());
    m.extend_from_slice(id);
    m
}

/// The XOR-MAPPED-ADDRESS (or MAPPED-ADDRESS) of a binding success response to the request with this id.
pub fn stun_mapped(resp: &[u8], id: &[u8; 12]) -> Option<SocketAddr> {
    if resp.len() < 20
        || resp[0..2] != [0x01, 0x01]
        || resp[4..8] != MAGIC.to_be_bytes()
        || &resp[8..20] != id
    {
        return None;
    }
    let len = u16::from_be_bytes([resp[2], resp[3]]) as usize;
    let body = resp.get(20..20 + len)?;
    let mut i = 0;
    let mut plain = None;
    while i + 4 <= body.len() {
        let kind = u16::from_be_bytes([body[i], body[i + 1]]);
        let n = u16::from_be_bytes([body[i + 2], body[i + 3]]) as usize;
        let v = body.get(i + 4..i + 4 + n)?;
        if (kind == 0x0020 || kind == 0x0001) && n >= 8 && v[1] == 0x01 {
            let mut port = u16::from_be_bytes([v[2], v[3]]);
            let mut ip = [v[4], v[5], v[6], v[7]];
            if kind == 0x0020 {
                port ^= (MAGIC >> 16) as u16;
                for (b, m) in ip.iter_mut().zip(MAGIC.to_be_bytes()) {
                    *b ^= m;
                }
                return Some(SocketAddr::from((ip, port)));
            }
            plain = Some(SocketAddr::from((ip, port)));
        }
        i += 4 + n.div_ceil(4) * 4;
    }
    plain
}

/// Asks Google's STUN server how this socket looks from outside (before the media loop owns the socket).
fn reflexive(sock: &UdpSocket) -> Option<SocketAddr> {
    use std::net::ToSocketAddrs;
    let server = STUN.to_socket_addrs().ok()?.find(|a| a.is_ipv4())?;
    let id: [u8; 12] = rand::random();
    let _ = sock.set_read_timeout(Some(Duration::from_millis(700)));
    let mut buf = [0u8; 600];
    for _ in 0..3 {
        sock.send_to(&stun_request(&id), server).ok()?;
        let until = Instant::now() + Duration::from_millis(700);
        while Instant::now() < until {
            if let Ok((n, from)) = sock.recv_from(&mut buf) {
                if from == server {
                    if let Some(a) = stun_mapped(&buf[..n], &id) {
                        return Some(a);
                    }
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------------------------------
// The server connection (its own thread; a blocking WebSocket read with a short timeout)

fn signal(id: String, to_media: Sender<Cmd>, outgoing: Receiver<Value>, shared: Arc<Shared>) {
    use tungstenite::stream::MaybeTlsStream;
    use tungstenite::Message;
    let token: String = (0..10)
        .map(|_| LETTERS[rand::random::<usize>() % LETTERS.len()].to_ascii_lowercase() as char)
        .collect();
    let url =
        format!("wss://{SERVER}:443/peerjs?key={KEY}&id={id}&token={token}&version={VERSION}");
    let stop = || shared.stop.load(Ordering::Relaxed);
    let mut tries = 0;
    while !stop() {
        let mut ws = match tungstenite::connect(url.as_str()) {
            Ok((ws, _)) => ws,
            Err(e) => {
                tries += 1;
                if tries >= 5 {
                    let _ = to_media.send(Cmd::Failed(format!("can't reach {SERVER}: {e}")));
                    tries = 0;
                }
                for _ in 0..20 * tries.max(1) {
                    if stop() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                continue;
            }
        };
        tries = 0;
        let t = Some(Duration::from_millis(100));
        match ws.get_mut() {
            MaybeTlsStream::Plain(s) => {
                let _ = s.set_read_timeout(t);
            }
            MaybeTlsStream::NativeTls(s) => {
                let _ = s.get_mut().set_read_timeout(t);
            }
            _ => {}
        }
        let mut beat = Instant::now();
        loop {
            if stop() {
                let _ = ws.close(None);
                let _ = ws.flush();
                return;
            }
            match ws.read() {
                Ok(Message::Text(text)) => {
                    if let Ok(m) = serde_json::from_str::<Value>(&text) {
                        if let Some(cmd) = server_message(&m) {
                            if to_media.send(cmd).is_err() {
                                return;
                            }
                        }
                    }
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
            while let Ok(v) = outgoing.try_recv() {
                let _ = ws.send(Message::Text(v.to_string()));
            }
            if beat.elapsed() >= HEARTBEAT {
                beat = Instant::now();
                let _ = ws.send(Message::Text(json!({"type": "HEARTBEAT"}).to_string()));
            }
        }
        // lost: open connections go on, the room comes back under the same id
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// A message from the PeerJS server, as a command for the media loop.
pub fn server_message(m: &Value) -> Option<Cmd> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let payload = &m["payload"];
    match m["type"].as_str()? {
        "OPEN" => Some(Cmd::Open),
        "ID-TAKEN" => Some(Cmd::Failed("the room's id is taken".into())),
        "INVALID-KEY" => Some(Cmd::Failed("the server refused the key".into())),
        "ERROR" => Some(Cmd::Failed(format!("server: {}", s(&payload["msg"])))),
        "LEAVE" | "EXPIRE" => Some(Cmd::Leave(s(&m["src"]))),
        "OFFER" => Some(Cmd::Offer {
            src: s(&m["src"]),
            conn: s(&payload["connectionId"]),
            sdp: s(&payload["sdp"]["sdp"]),
        }),
        "CANDIDATE" => Some(Cmd::Candidate {
            conn: s(&payload["connectionId"]),
            cand: s(&payload["candidate"]["candidate"]),
        }),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The host

pub struct Host {
    pub code: String,
    pub tx: Sender<Cmd>,
    pub shared: Arc<Shared>,
    /// The outside address could be found (else only viewers in the same network can come in).
    pub reflexive: bool,
    done: Option<std::thread::JoinHandle<Vec<String>>>,
}

type NoteFn = Box<dyn Fn(Note) + Send>;

impl Host {
    /// Opens the room: a UDP socket, its outside address, the server connection, the media loop.
    pub fn start(cfg: HostCfg, shared: Arc<Shared>, note: NoteFn) -> std::io::Result<Host> {
        let code = new_code();
        let id = peer_id(&code);
        let sock = UdpSocket::bind("0.0.0.0:0")?;
        let port = sock.local_addr()?.port();
        let mut locals = Vec::new();
        if let Some(ip) = primary_ip() {
            locals.push(SocketAddr::new(ip, port));
        }
        let srflx = reflexive(&sock);
        let _ = sock.set_read_timeout(None);
        let (tx, rx) = mpsc::channel::<Cmd>();
        let (out_tx, out_rx) = mpsc::channel::<Value>();
        shared
            .bitrate
            .store(cfg.mbps * 1_000_000, Ordering::Relaxed);
        {
            let (tx, shared) = (tx.clone(), shared.clone());
            std::thread::spawn(move || signal(id, tx, out_rx, shared));
        }
        {
            let (tx, shared, s) = (tx.clone(), shared.clone(), sock.try_clone()?);
            // the media loop sends nothing more once stopped; a short timeout lets this thread see it
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            std::thread::spawn(move || {
                let mut buf = vec![0u8; 2000];
                while !shared.stop.load(Ordering::Relaxed) {
                    match s.recv_from(&mut buf) {
                        Ok((n, from)) => {
                            if tx.send(Cmd::Udp(buf[..n].to_vec(), from)).is_err() {
                                return;
                            }
                        }
                        // a timeout, or an ICMP "port unreachable" from an earlier send (Windows reports it here)
                        Err(_) => std::thread::sleep(Duration::from_millis(1)),
                    }
                }
            });
        }
        let done = {
            let (shared, code) = (shared.clone(), code.clone());
            std::thread::spawn(move || {
                Media {
                    sock,
                    locals,
                    srflx,
                    to_server: out_tx,
                    shared,
                    cfg,
                    code,
                    note,
                    vs: Vec::new(),
                    next_id: 1,
                    t0: Instant::now(),
                    connected: 0,
                    sent_frames: 0,
                    key_requests: 0,
                    lines: Vec::new(),
                    clock: Default::default(),
                }
                .run(rx)
            })
        };
        Ok(Host {
            code,
            tx,
            shared,
            reflexive: srflx.is_some(),
            done: Some(done),
        })
    }

    /// An encoded frame for the viewers.
    pub fn send(&self, data: Vec<u8>, key: bool) {
        let _ = self.tx.send(Cmd::Frame(Frame {
            data: data.into(),
            key,
        }));
    }

    /// An Opus packet of the game's sound, finished at `at`.
    pub fn send_audio(&self, data: Vec<u8>, at: Instant) {
        let _ = self.tx.send(Cmd::Audio(data.into(), at));
    }

    pub fn kick(&self, id: u32) {
        let _ = self.tx.send(Cmd::Kick(id));
    }

    /// Ends the room: the viewers are told, the threads end. Returns the media loop's summary lines.
    pub fn finish(mut self) -> Vec<String> {
        self.shared.stop.store(true, Ordering::Relaxed);
        let _ = self.tx.send(Cmd::Leave(String::new()));
        self.done
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The media loop

/// One viewer's WebRTC side: the picture's codec, and Opus always, so the host can switch the sound on and off
/// without a new connection.
fn new_rtc(cfg: &HostCfg, now: Instant) -> Rtc {
    let b = Rtc::builder().clear_codecs().enable_opus(true, false);
    let b = if cfg.av1 {
        b.enable_av1(true)
    } else {
        b.enable_h264(true)
    };
    let max = cfg.mbps as u64 * 1_000_000;
    // with BWE, str0m paces to its estimate and probes up to the wanted rate; without, it sends at once
    let mut rtc = b
        .enable_bwe(cfg.bwe.then(|| Bitrate::bps(max)))
        .set_stats_interval(Some(Duration::from_secs(1)))
        .build(now);
    if cfg.bwe {
        rtc.bwe()
            .set_bitrate(Bitrate::bps(max / 2), Bitrate::bps(max * 3 / 2));
    }
    rtc
}

struct Viewer {
    id: u32,
    peer: String,
    conn: String,
    rtc: Rtc,
    mid: Option<Mid>,
    /// The sound's track (a viewer of an older build offers none).
    amid: Option<Mid>,
    chan: Option<ChannelId>,
    next: Instant,
    joined: Instant,
    connected: Option<Instant>,
    got_key: bool,
    /// It said which game it is in (needed with `need_status`).
    told: bool,
    hidden: bool,
    dead: bool,
    /// Sent away: ends once the "bye" is out.
    bye_at: Option<Instant>,
    frames: u64,
    frames_then: u64,
    rate: Rate,
    rtt: Option<Duration>,
    loss: Option<f32>,
    estimate: Option<Bitrate>,
    said_live: Option<bool>,
    said_sound: Option<bool>,
}

impl Viewer {
    fn live(&self) -> bool {
        self.connected.is_some() && !self.dead
    }

    /// Picture and sound may go out to it.
    fn gets(&self) -> bool {
        self.live() && self.told && !self.hidden && self.bye_at.is_none()
    }

    /// A message on the data channel (if open).
    fn say(&mut self, v: Value) {
        if let Some(mut ch) = self.chan.and_then(|c| self.rtc.channel(c)) {
            let _ = ch.write(false, v.to_string().as_bytes());
        }
    }
}

struct Media {
    sock: UdpSocket,
    locals: Vec<SocketAddr>,
    srflx: Option<SocketAddr>,
    to_server: Sender<Value>,
    shared: Arc<Shared>,
    cfg: HostCfg,
    code: String,
    note: NoteFn,
    vs: Vec<Viewer>,
    next_id: u32,
    t0: Instant,
    connected: u64,
    sent_frames: u64,
    key_requests: u64,
    lines: Vec<String>,
    clock: crate::sound::Clock,
}

impl Media {
    fn run(mut self, rx: Receiver<Cmd>) -> Vec<String> {
        let mut next_line = self.t0 + Duration::from_secs(5);
        let mut next_second = self.t0 + Duration::from_secs(1);
        let mut encoded = 0u64;
        while !self.shared.stop.load(Ordering::Relaxed) {
            let now = Instant::now();
            let next = self
                .vs
                .iter()
                .map(|v| v.next)
                .min()
                .unwrap_or(now + Duration::from_millis(100));
            let wait = next
                .saturating_duration_since(now)
                .clamp(Duration::from_millis(1), Duration::from_millis(100));
            let cmd = match rx.recv_timeout(wait) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if let Some(Cmd::Frame(_)) = &cmd {
                encoded += 1;
            }
            if let Some(c) = cmd {
                self.handle(c);
            }
            let now = Instant::now();
            if now >= next_second {
                next_second += Duration::from_secs(1);
                self.each_second(now);
            }
            // a line every 5 s while someone watches: what went out, and at what rate
            if now >= next_line {
                next_line += Duration::from_secs(5);
                if !self.vs.is_empty() {
                    let each: Vec<String> = self
                        .vs
                        .iter_mut()
                        .map(|v| {
                            let n = v.frames - v.frames_then;
                            v.frames_then = v.frames;
                            format!(
                                "{:.0} fps at {:.1} Mbit/s{}{}",
                                n as f64 / 5.0,
                                v.rate.bps as f64 / 1e6,
                                v.loss
                                    .map(|l| format!(", {:.1} % lost", l * 100.0))
                                    .unwrap_or_default(),
                                v.rtt
                                    .map(|r| format!(", {} ms", r.as_millis()))
                                    .unwrap_or_default()
                            )
                        })
                        .collect();
                    (self.note)(Note::Rates(format!(
                        "encoded {:.0} fps -> {}",
                        encoded as f64 / 5.0,
                        each.join("; ")
                    )));
                }
                encoded = 0;
            }
            // timeouts that are due
            let now = Instant::now();
            for i in 0..self.vs.len() {
                if self.vs[i].next <= now && !self.vs[i].dead {
                    if self.vs[i].rtc.handle_input(Input::Timeout(now)).is_err() {
                        self.vs[i].dead = true;
                    }
                    self.drain(i);
                }
            }
            self.sweep(now);
        }
        for i in 0..self.vs.len() {
            self.vs[i].say(json!({"bye": "ended"}));
            self.drain(i);
            self.vs[i].rtc.disconnect();
        }
        for v in &self.vs {
            if let Some(e) = v.estimate {
                self.lines.push(format!(
                    "viewer: {} frames sent, last bandwidth estimate {:.1} Mbit/s",
                    v.frames,
                    e.as_f64() / 1e6
                ));
            }
        }
        self.lines.push(format!(
            "{} viewers connected in {:.0} s, {} frames sent in all, {} key frames asked for",
            self.connected,
            self.t0.elapsed().as_secs_f64(),
            self.sent_frames,
            self.key_requests
        ));
        self.lines
    }

    fn handle(&mut self, cmd: Cmd) {
        let now = Instant::now();
        match cmd {
            Cmd::Open => (self.note)(Note::Open),
            Cmd::Failed(e) => {
                self.lines.push(format!("server: {e}"));
                (self.note)(Note::Failed(e));
            }
            Cmd::Frame(f) => self.frame(f, now),
            Cmd::Audio(data, at) => self.audio(data, at),
            Cmd::Udp(data, from) => {
                let Ok(contents) = data.as_slice().try_into() else {
                    return;
                };
                let base = self.base();
                let input = Input::Receive(
                    now,
                    Receive {
                        proto: Protocol::Udp,
                        source: from,
                        destination: base,
                        contents,
                    },
                );
                if let Some(i) = self.vs.iter().position(|v| v.rtc.accepts(&input)) {
                    if self.vs[i].rtc.handle_input(input).is_err() {
                        self.vs[i].dead = true;
                    }
                    self.drain(i);
                }
            }
            Cmd::Offer { src, conn, sdp } => self.offer(src, conn, sdp, now),
            Cmd::Candidate { conn, cand } => {
                let cand = cand.trim_start_matches("a=");
                if let (Some(i), Ok(c)) = (
                    self.vs.iter().position(|v| v.conn == conn),
                    Candidate::from_sdp_string(cand),
                ) {
                    self.vs[i].rtc.add_remote_candidate(c);
                    self.drain(i);
                }
            }
            Cmd::Leave(peer) => {
                for v in self
                    .vs
                    .iter_mut()
                    .filter(|v| !peer.is_empty() && v.peer == peer)
                {
                    v.dead = true;
                }
            }
            Cmd::Kick(id) => {
                if let Some(i) = self.vs.iter().position(|v| v.id == id) {
                    self.vs[i].say(json!({"bye": "kicked"}));
                    self.vs[i].bye_at = Some(now + Duration::from_millis(300));
                    self.drain(i);
                }
            }
        }
    }

    fn base(&self) -> SocketAddr {
        self.locals.first().copied().unwrap_or_else(|| {
            self.sock
                .local_addr()
                .unwrap_or(SocketAddr::from(([0, 0, 0, 0], 0)))
        })
    }

    fn refuse(&self, src: &str, conn: &str, why: &'static str) {
        let _ = self.to_server.send(json!({"type": "ANSWER", "dst": src, "payload": {"type": "media", "connectionId": conn, "refused": why}}));
        (self.note)(Note::Refused(why));
    }

    fn offer(&mut self, src: String, conn: String, sdp: String, now: Instant) {
        self.vs.retain(|v| v.conn != conn);
        if self.vs.len() >= MAX_VIEWERS {
            return self.refuse(&src, &conn, "full");
        }
        let Ok(offer) = SdpOffer::from_sdp_string(&sdp) else {
            return self.refuse(&src, &conn, "offer");
        };
        let max = self.cfg.mbps * 1_000_000;
        let mut rtc = new_rtc(&self.cfg, now);
        for a in &self.locals {
            if let Ok(c) = Candidate::host(*a, "udp") {
                rtc.add_local_candidate(c);
            }
        }
        if let (Some(s), Some(b)) = (self.srflx, self.locals.first()) {
            if let Ok(c) = Candidate::server_reflexive(s, *b, "udp") {
                rtc.add_local_candidate(c);
            }
        }
        let Ok(answer) = rtc.sdp_api().accept_offer(offer) else {
            return self.refuse(&src, &conn, "codec");
        };
        let _ = self.to_server.send(json!({
            "type": "ANSWER", "dst": src,
            "payload": {"type": "media", "connectionId": conn, "sdp": {"type": "answer", "sdp": answer.to_sdp_string()}}
        }));
        let id = self.next_id;
        self.next_id += 1;
        (self.note)(Note::Joining(id));
        self.vs.push(Viewer {
            id,
            peer: src,
            conn,
            rtc,
            mid: None,
            amid: None,
            chan: None,
            next: now,
            joined: now,
            connected: None,
            got_key: false,
            told: !self.cfg.need_status,
            hidden: false,
            dead: false,
            bye_at: None,
            frames: 0,
            frames_then: 0,
            rate: Rate::new(max),
            rtt: None,
            loss: None,
            estimate: None,
            said_live: None,
            said_sound: None,
        });
        let i = self.vs.len() - 1;
        self.drain(i);
    }

    fn frame(&mut self, f: Frame, now: Instant) {
        // the time since the room opened: steady across games (each game's encoder starts its stamps at 0)
        let mt = MediaTime::new(
            (now - self.t0).as_micros() as u64 * 9 / 100,
            Frequency::NINETY_KHZ,
        );
        let codec = if self.cfg.av1 {
            Codec::Av1
        } else {
            Codec::H264
        };
        for i in 0..self.vs.len() {
            let v = &mut self.vs[i];
            if !v.gets() {
                continue;
            }
            let Some(mid) = v.mid else { continue };
            if !v.got_key && !f.key {
                self.shared.want_key.store(true, Ordering::Relaxed);
                continue;
            }
            let Some(w) = v.rtc.writer(mid) else { continue };
            let Some(pt) = w
                .payload_params()
                .find(|p| p.spec().codec == codec)
                .map(|p| p.pt())
            else {
                continue;
            };
            if w.write(pt, now, mt, f.data.clone()).is_ok() {
                v.got_key |= f.key;
                v.frames += 1;
                self.sent_frames += 1;
            }
            self.drain(i);
        }
    }

    /// An Opus packet: to every viewer the picture goes to, stamped by [`crate::sound::Clock`].
    fn audio(&mut self, data: Arc<[u8]>, at: Instant) {
        if !self.shared.sound.load(Ordering::Relaxed) {
            return;
        }
        let ts = self.clock.next(at.saturating_duration_since(self.t0));
        let mt = MediaTime::new(ts, Frequency::FORTY_EIGHT_KHZ);
        for i in 0..self.vs.len() {
            let v = &mut self.vs[i];
            if !v.gets() {
                continue;
            }
            let Some(mid) = v.amid else { continue };
            let Some(w) = v.rtc.writer(mid) else { continue };
            let Some(pt) = w
                .payload_params()
                .find(|p| p.spec().codec == Codec::Opus)
                .map(|p| p.pt())
            else {
                continue;
            };
            let _ = w.write(pt, at, mt, data.clone());
            self.drain(i);
        }
    }

    /// Once a second: who may see the picture, "live" or "waiting", sound on or off, the encoder's rate, the
    /// host's list.
    fn each_second(&mut self, now: Instant) {
        let live = self.shared.live.load(Ordering::Relaxed);
        let sound = self.shared.sound.load(Ordering::Relaxed);
        for i in 0..self.vs.len() {
            let v = &mut self.vs[i];
            if v.chan.is_some() && v.said_live != Some(live) {
                v.say(json!({ "live": live }));
                v.said_live = Some(live);
                self.drain(i);
            }
            let v = &mut self.vs[i];
            if v.chan.is_some() && v.said_sound != Some(sound) {
                v.say(json!({ "sound": sound }));
                v.said_sound = Some(sound);
                self.drain(i);
            }
        }
        let max = self.cfg.mbps * 1_000_000;
        let rate = rate::combined(
            self.vs
                .iter()
                .filter(|v| v.live() && v.told && !v.hidden)
                .map(|v| &v.rate),
            max,
        );
        self.shared.bitrate.store(rate, Ordering::Relaxed);
        let list = self
            .vs
            .iter()
            .filter(|v| !v.dead)
            .map(|v| ViewerInfo {
                id: v.id,
                since: v.connected,
                live: v.live(),
                hidden: v.hidden,
                rtt_ms: v.rtt.map(|r| r.as_millis() as u32),
                loss: v.loss,
                bps: v.rate.bps,
            })
            .collect();
        if let Ok(mut l) = self.shared.list.lock() {
            *l = list;
        }
        let _ = now;
    }

    /// The viewer said which game it is in.
    fn status(&mut self, i: usize, data: &[u8]) {
        let Ok(m) = serde_json::from_slice::<Value>(data) else {
            return;
        };
        let g = m["g"].as_str().unwrap_or_default();
        let t = m["t"].as_u64().unwrap_or(0) as u32;
        let host = self.shared.game.lock().ok().and_then(|g| *g);
        let hide = opponent(&self.code, host, g, t);
        let v = &mut self.vs[i];
        v.told = true;
        if hide != v.hidden {
            v.hidden = hide;
            v.say(json!({ "hidden": hide }));
            if !hide {
                // back: it needs a key frame to show anything
                v.got_key = false;
            }
        }
    }

    fn sweep(&mut self, now: Instant) {
        for v in self.vs.iter_mut() {
            if v.connected.is_none() && now - v.joined > OPEN_WITHIN {
                v.dead = true;
            }
            if !v.rtc.is_alive() || v.bye_at.is_some_and(|t| now >= t) {
                v.dead = true;
            }
        }
        let note = &self.note;
        self.vs.retain_mut(|v| {
            if v.dead {
                v.rtc.disconnect();
                note(Note::Left(v.id, v.frames, v.connected.is_some()));
            }
            !v.dead
        });
        let n = self.vs.iter().filter(|v| v.live()).count() as u64;
        self.shared.viewers.store(n, Ordering::Relaxed);
    }

    /// Every mutation of an `Rtc` is followed by draining its output to the next timeout (str0m's one rule).
    fn drain(&mut self, i: usize) {
        loop {
            let out = self.vs[i].rtc.poll_output();
            let v = &mut self.vs[i];
            match out {
                Ok(Output::Timeout(t)) => {
                    v.next = t;
                    return;
                }
                Ok(Output::Transmit(t)) => {
                    let _ = self.sock.send_to(&t.contents, t.destination);
                }
                Ok(Output::Event(e)) => match e {
                    Event::MediaAdded(m) if m.kind == MediaKind::Video => v.mid = Some(m.mid),
                    Event::MediaAdded(m) if m.kind == MediaKind::Audio => v.amid = Some(m.mid),
                    Event::Connected => {
                        v.connected = Some(Instant::now());
                        self.connected += 1;
                        self.shared.want_key.store(true, Ordering::Relaxed);
                        (self.note)(Note::Connected(v.id, v.joined.elapsed()));
                    }
                    Event::ChannelOpen(c, _) => {
                        v.chan = Some(c);
                        v.said_live = None;
                        v.said_sound = None;
                    }
                    Event::ChannelData(d) => {
                        if !d.binary {
                            self.status(i, &d.data);
                        }
                    }
                    Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {}
                    Event::KeyframeRequest(_) => {
                        self.key_requests += 1;
                        self.shared.want_key.store(true, Ordering::Relaxed);
                    }
                    Event::MediaEgressStats(s) => {
                        v.rtt = s.rtt.or(v.rtt);
                        v.loss = s.loss.or(v.loss);
                        if s.loss.is_some() || s.rtt.is_some() {
                            v.rate.feed(Instant::now(), s.loss, s.rtt);
                        }
                    }
                    Event::EgressBitrateEstimate(
                        BweKind::Twcc { estimate, .. } | BweKind::Remb { estimate, .. },
                    ) => v.estimate = Some(estimate),
                    _ => {}
                },
                Err(_) => {
                    v.dead = true;
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let c = new_code();
        assert_eq!(c.len(), CODE_LEN);
        assert!(c.bytes().all(|b| LETTERS.contains(&b)));
        assert_eq!(
            normalise(&format!(" {}  ", show_code(&c).to_lowercase())),
            c
        );
        assert_eq!(normalise("krm7-x2qp"), "KRM7X2QP");
        // O, 0, I, 1 and L are not code letters: they go
        assert_eq!(normalise("O0I1L-AB"), "AB");
        assert_eq!(peer_id("KRM7X2QP"), peer_id(&normalise("krm7 x2qp")));
        assert!(peer_id("KRM7X2QP").starts_with("rs-stream-"));
        assert_eq!(peer_id("KRM7X2QP").len(), "rs-stream-".len() + 24);
    }

    #[test]
    fn opponents_see_nothing() {
        let code = "KRM7X2QP";
        let host = Some(GameTag { id: 77, team: 100 });
        let g = game_hash(code, 77);
        assert_eq!(g.len(), 16);
        // another code gives another hash: the messages say nothing without the code
        assert_ne!(game_hash("AAAAAAAA", 77), g);
        assert!(opponent(code, host, &g, 200));
        assert!(!opponent(code, host, &g, 100));
        // in the game, team unknown on either side: hidden, to be safe
        assert!(opponent(code, host, &g, 0));
        assert!(opponent(code, Some(GameTag { id: 77, team: 0 }), &g, 100));
        // another game, no game, host not in a game
        assert!(!opponent(code, host, &game_hash(code, 78), 200));
        assert!(!opponent(code, host, "", 200));
        assert!(!opponent(code, None, &g, 200));
        assert_eq!(game_hash(code, 0), "");
    }

    /// The viewer's offer as WebView2 (Chromium 2026-12) makes it, trimmed to a few codecs, with watch.js' stereo.
    const OFFER: &[&str] = &[
        "v=0", "o=- 3254253968745345622 2 IN IP4 127.0.0.1", "s=-", "t=0 0", "a=group:BUNDLE 0 1 2",
        "a=extmap-allow-mixed", "a=msid-semantic: WMS",
        "m=video 9 UDP/TLS/RTP/SAVPF 102 103 45 46", "c=IN IP4 0.0.0.0", "a=rtcp:9 IN IP4 0.0.0.0",
        "a=ice-ufrag:z/zB", "a=ice-pwd:LRgQrh54mnGIoRhMatQQrf/I", "a=ice-options:trickle",
        "a=fingerprint:sha-256 86:70:A8:AA:6A:7C:63:0D:82:70:81:E8:15:08:B4:61:A9:AA:EF:C3:9B:8A:47:54:6A:4F:A4:1E:78:B4:A6:0A",
        "a=setup:actpass", "a=mid:0", "a=extmap:9 urn:ietf:params:rtp-hdrext:sdes:mid", "a=recvonly", "a=rtcp-mux",
        "a=rtcp-rsize", "a=rtpmap:102 H264/90000", "a=rtcp-fb:102 nack", "a=rtcp-fb:102 nack pli",
        "a=fmtp:102 level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f",
        "a=rtpmap:103 rtx/90000", "a=fmtp:103 apt=102", "a=rtpmap:45 AV1/90000", "a=rtcp-fb:45 nack",
        "a=rtcp-fb:45 nack pli", "a=fmtp:45 level-idx=5;profile=0;tier=0", "a=rtpmap:46 rtx/90000", "a=fmtp:46 apt=45",
        "m=audio 9 UDP/TLS/RTP/SAVPF 111 63 0", "c=IN IP4 0.0.0.0", "a=rtcp:9 IN IP4 0.0.0.0",
        "a=ice-ufrag:z/zB", "a=ice-pwd:LRgQrh54mnGIoRhMatQQrf/I", "a=ice-options:trickle",
        "a=fingerprint:sha-256 86:70:A8:AA:6A:7C:63:0D:82:70:81:E8:15:08:B4:61:A9:AA:EF:C3:9B:8A:47:54:6A:4F:A4:1E:78:B4:A6:0A",
        "a=setup:actpass", "a=mid:1", "a=extmap:9 urn:ietf:params:rtp-hdrext:sdes:mid", "a=recvonly", "a=rtcp-mux",
        "a=rtcp-rsize", "a=rtpmap:111 opus/48000/2", "a=rtcp-fb:111 transport-cc",
        "a=fmtp:111 minptime=10;useinbandfec=1;stereo=1;sprop-stereo=1", "a=rtpmap:63 red/48000/2",
        "a=fmtp:63 111/111", "a=rtpmap:0 PCMU/8000",
        "m=application 9 UDP/DTLS/SCTP webrtc-datachannel", "c=IN IP4 0.0.0.0", "a=ice-ufrag:z/zB",
        "a=ice-pwd:LRgQrh54mnGIoRhMatQQrf/I", "a=ice-options:trickle",
        "a=fingerprint:sha-256 86:70:A8:AA:6A:7C:63:0D:82:70:81:E8:15:08:B4:61:A9:AA:EF:C3:9B:8A:47:54:6A:4F:A4:1E:78:B4:A6:0A",
        "a=setup:actpass", "a=mid:2", "a=sctp-port:5000", "a=max-message-size:262144",
    ];

    #[test]
    fn answer_has_picture_and_sound() {
        let sdp = OFFER.join("\r\n") + "\r\n";
        for av1 in [true, false] {
            let cfg = HostCfg {
                av1,
                mbps: 20,
                bwe: false,
                need_status: true,
            };
            let mut rtc = new_rtc(&cfg, Instant::now());
            let offer = SdpOffer::from_sdp_string(&sdp).expect("offer");
            let answer = rtc
                .sdp_api()
                .accept_offer(offer)
                .expect("answer")
                .to_sdp_string();
            // video in the picked codec, audio with Opus, both on (port 9, not 0), and the data channel
            assert!(
                answer.contains(if av1 { "AV1/90000" } else { "H264/90000" }),
                "{answer}"
            );
            assert!(answer.contains("m=audio 9 "), "{answer}");
            assert!(answer.contains("opus/48000/2"), "{answer}");
            assert!(!answer.contains("PCMU"));
            assert!(answer.contains("webrtc-datachannel"));
        }
    }

    #[test]
    fn stun_answer() {
        let id = [7u8; 12];
        let req = stun_request(&id);
        assert_eq!(req.len(), 20);
        // a success response with XOR-MAPPED-ADDRESS 203.0.113.5:40000
        let mut r = vec![0x01, 0x01, 0x00, 12];
        r.extend_from_slice(&MAGIC.to_be_bytes());
        r.extend_from_slice(&id);
        let port = 40000u16 ^ (MAGIC >> 16) as u16;
        let ip = [203u8, 0, 113, 5];
        let m = MAGIC.to_be_bytes();
        r.extend_from_slice(&[0x00, 0x20, 0x00, 0x08, 0x00, 0x01]);
        r.extend_from_slice(&port.to_be_bytes());
        r.extend((0..4).map(|i| ip[i] ^ m[i]));
        assert_eq!(
            stun_mapped(&r, &id),
            Some("203.0.113.5:40000".parse().unwrap())
        );
        assert_eq!(stun_mapped(&r, &[8u8; 12]), None);
    }

    #[test]
    fn server_messages() {
        let m = json!({"type": "OFFER", "src": "abc", "payload": {"connectionId": "mc_1", "sdp": {"type": "offer", "sdp": "v=0"}}});
        match server_message(&m) {
            Some(Cmd::Offer { src, conn, sdp }) => {
                assert_eq!(
                    (src.as_str(), conn.as_str(), sdp.as_str()),
                    ("abc", "mc_1", "v=0")
                )
            }
            _ => panic!("not an offer"),
        }
        let m = json!({"type": "CANDIDATE", "src": "abc", "payload": {"connectionId": "mc_1", "candidate": {"candidate": "candidate:1 1 udp 1 1.2.3.4 5 typ host"}}});
        assert!(matches!(server_message(&m), Some(Cmd::Candidate { .. })));
        assert!(matches!(
            server_message(&json!({"type": "OPEN"})),
            Some(Cmd::Open)
        ));
        assert!(
            matches!(server_message(&json!({"type": "LEAVE", "src": "abc"})), Some(Cmd::Leave(p)) if p == "abc")
        );
        assert!(server_message(&json!({"type": "HEARTBEAT"})).is_none());
    }
}
