//! Step 2 of streaming: a room code, and the encoded picture straight to the viewers' browsers.
//!
//! **Meeting point.** The PeerJS cloud server (0.peerjs.com, free, run by the PeerJS project – the one Node Battles
//! uses) only introduces the two sides: each keeps a WebSocket to it under an id, and the offer, the answer and the
//! network paths go through it addressed by id. The picture never does. The id is not the code itself but a hash of
//! it, so the server's list doesn't show codes. (A fallback over the BitTorrent DHT for when the server is down is
//! planned, not built.)
//!
//! **Picture.** The viewer's browser makes a WebRTC offer (receive-only video); this side answers with str0m, sans-IO
//! WebRTC in Rust, over one UDP socket for all viewers. Its candidates: the PC's own address and the one Google's STUN
//! server sees from outside (asked once at the start) – then both sides send at once (hole punching). No TURN: the
//! picture never goes through a stranger's server; when no direct way works, the viewer is told so.
//!
//! **Key frames.** A viewer gets nothing until a key frame; joining, and every PLI/FIR from its decoder, asks the
//! encoder for one (`want_key`), so a GOP of minutes costs a newcomer only a few frames.

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::SdpOffer;
use str0m::format::Codec;
use str0m::media::{Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};

pub const SERVER: &str = "0.peerjs.com";
const KEY: &str = "peerjs";
const VERSION: &str = "1.5.4";
const HEARTBEAT: Duration = Duration::from_secs(5);
const STUN: &str = "stun.l.google.com:19302";
/// No 0/O, 1/I/L: a code read out over voice chat can't be misheard (as in Node Battles).
pub const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
pub const CODE_LEN: usize = 8;
/// Everyone gets the same stream, so the weakest connection decides: three at most (the plan).
pub const MAX_VIEWERS: usize = 3;
/// A viewer whose connection hasn't opened by then is dropped.
const OPEN_WITHIN: Duration = Duration::from_secs(30);

/// One encoded frame: AV1 temporal unit (low-overhead OBUs) or H.264 Annex B; time in 100 ns from the first frame.
pub struct Frame {
    pub data: Arc<[u8]>,
    pub key: bool,
    pub ts: i64,
}

/// What the media loop is told: a frame, a UDP packet, or what the server said.
pub enum Cmd {
    Frame(Frame),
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
}

/// How the encoder and the network talk: frames one way, "a key frame please" and "stop" the other.
pub struct Link {
    pub tx: Sender<Cmd>,
    pub want_key: Arc<AtomicBool>,
    pub stop: Arc<AtomicBool>,
    pub viewers: Arc<AtomicU64>,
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

#[allow(dead_code)] // the app's join box will use it; viewer.html has its own
/// What someone typed, as a code: capitals, only the code's letters (spaces and dashes go).
pub fn normalise(text: &str) -> String {
    text.to_uppercase()
        .bytes()
        .filter(|b| LETTERS.contains(b))
        .map(|b| b as char)
        .take(CODE_LEN)
        .collect()
}

/// The id on the PeerJS server: a hash of the code, so the server's list holds no codes (viewer.html does the same).
pub fn peer_id(code: &str) -> String {
    let h = Sha256::digest(format!("rift-switch stream {code}").as_bytes());
    let hex: String = h.iter().take(12).map(|b| format!("{b:02x}")).collect();
    format!("rs-stream-{hex}")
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

fn signal(id: String, to_media: Sender<Cmd>, outgoing: Receiver<Value>, stop: Arc<AtomicBool>) {
    use tungstenite::stream::MaybeTlsStream;
    use tungstenite::Message;
    let token: String = (0..10)
        .map(|_| LETTERS[rand::random::<usize>() % LETTERS.len()].to_ascii_lowercase() as char)
        .collect();
    let url =
        format!("wss://{SERVER}:443/peerjs?key={KEY}&id={id}&token={token}&version={VERSION}");
    let mut tries = 0;
    while !stop.load(Ordering::Relaxed) {
        let mut ws = match tungstenite::connect(url.as_str()) {
            Ok((ws, _)) => ws,
            Err(e) => {
                tries += 1;
                if tries >= 5 {
                    let _ = to_media.send(Cmd::Failed(format!("can't reach {SERVER}: {e}")));
                    return;
                }
                std::thread::sleep(Duration::from_secs(2 * tries));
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
            if stop.load(Ordering::Relaxed) {
                let _ = ws.close(None);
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
// The media loop

struct Viewer {
    peer: String,
    conn: String,
    rtc: Rtc,
    mid: Option<Mid>,
    next: Instant,
    joined: Instant,
    live: bool,
    got_key: bool,
    dead: bool,
    frames: u64,
    frames_then: u64,
    estimate: Option<Bitrate>,
}

#[derive(Default)]
pub struct NetStats {
    pub viewers: u64,
    pub sent_frames: u64,
    pub key_requests: u64,
    pub lines: Vec<String>,
}

pub struct Host {
    pub code: String,
    pub link: Link,
    done: Option<std::thread::JoinHandle<NetStats>>,
}

impl Host {
    /// Opens the room: a UDP socket, its outside address, the server connection, the media loop.
    pub fn start(av1: bool, mbps: u32, bwe: bool) -> std::io::Result<Host> {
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
        println!(
            "room {} (server id {id}), UDP port {port}, own address {}, from outside {}",
            show_code(&code),
            locals.first().map(|a| a.to_string()).unwrap_or("?".into()),
            srflx
                .map(|a| a.to_string())
                .unwrap_or("unknown (STUN failed)".into())
        );
        let (tx, rx) = mpsc::channel::<Cmd>();
        let (out_tx, out_rx) = mpsc::channel::<Value>();
        let want_key = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let viewers = Arc::new(AtomicU64::new(0));
        {
            let (tx, stop) = (tx.clone(), stop.clone());
            std::thread::spawn(move || signal(id, tx, out_rx, stop));
        }
        {
            let (tx, stop, s) = (tx.clone(), stop.clone(), sock.try_clone()?);
            std::thread::spawn(move || {
                let mut buf = vec![0u8; 2000];
                while !stop.load(Ordering::Relaxed) {
                    match s.recv_from(&mut buf) {
                        Ok((n, from)) => {
                            if tx.send(Cmd::Udp(buf[..n].to_vec(), from)).is_err() {
                                return;
                            }
                        }
                        // Windows reports an ICMP "port unreachable" from an earlier send as an error here
                        Err(_) => std::thread::sleep(Duration::from_millis(1)),
                    }
                }
            });
        }
        let done = {
            let (want_key, stop, viewers) = (want_key.clone(), stop.clone(), viewers.clone());
            std::thread::spawn(move || {
                media(
                    sock, locals, srflx, rx, out_tx, want_key, stop, viewers, av1, mbps, bwe,
                )
            })
        };
        Ok(Host {
            code,
            link: Link {
                tx,
                want_key,
                stop,
                viewers,
            },
            done: Some(done),
        })
    }

    pub fn finish(mut self) -> NetStats {
        self.link.stop.store(true, Ordering::Relaxed);
        let _ = self.link.tx.send(Cmd::Leave(String::new()));
        self.done
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default()
    }
}

#[allow(clippy::too_many_arguments)]
fn media(
    sock: UdpSocket,
    locals: Vec<SocketAddr>,
    srflx: Option<SocketAddr>,
    rx: Receiver<Cmd>,
    to_server: Sender<Value>,
    want_key: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    count: Arc<AtomicU64>,
    av1: bool,
    mbps: u32,
    bwe: bool,
) -> NetStats {
    let mut st = NetStats::default();
    let mut vs: Vec<Viewer> = Vec::new();
    let base = locals.first().copied().unwrap_or_else(|| {
        sock.local_addr()
            .unwrap_or(SocketAddr::from(([0, 0, 0, 0], 0)))
    });
    let codec = if av1 { Codec::Av1 } else { Codec::H264 };
    let t0 = Instant::now();
    let mut next_line = t0 + Duration::from_secs(5);
    let mut encoded = 0u64;

    while !stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        let next = vs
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
        let now = Instant::now();
        match cmd {
            None => {}
            Some(Cmd::Open) => println!("room open on {SERVER}"),
            Some(Cmd::Failed(e)) => {
                println!("room: {e}");
                st.lines.push(format!("server: {e}"));
            }
            Some(Cmd::Frame(f)) => {
                encoded += 1;
                let mt = MediaTime::new((f.ts.max(0) as u64) * 9 / 1000, Frequency::NINETY_KHZ);
                for v in vs.iter_mut().filter(|v| v.live && !v.dead) {
                    let Some(mid) = v.mid else { continue };
                    if !v.got_key && !f.key {
                        want_key.store(true, Ordering::Relaxed);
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
                        st.sent_frames += 1;
                    }
                    drain(v, &sock, &want_key, &mut st);
                }
            }
            Some(Cmd::Udp(data, from)) => {
                let Ok(contents) = data.as_slice().try_into() else {
                    continue;
                };
                let input = Input::Receive(
                    now,
                    Receive {
                        proto: Protocol::Udp,
                        source: from,
                        destination: base,
                        contents,
                    },
                );
                if let Some(v) = vs.iter_mut().find(|v| v.rtc.accepts(&input)) {
                    if v.rtc.handle_input(input).is_err() {
                        v.dead = true;
                    }
                    drain(v, &sock, &want_key, &mut st);
                }
            }
            Some(Cmd::Offer { src, conn, sdp }) => {
                vs.retain(|v| v.conn != conn);
                if vs.len() >= MAX_VIEWERS {
                    let _ = to_server.send(json!({"type": "ANSWER", "dst": src, "payload": {"type": "media", "connectionId": conn, "refused": "full"}}));
                    continue;
                }
                let offer = match SdpOffer::from_sdp_string(&sdp) {
                    Ok(o) => o,
                    Err(e) => {
                        println!("viewer: bad offer ({e})");
                        continue;
                    }
                };
                let cfg = Rtc::builder().clear_codecs();
                let cfg = if av1 {
                    cfg.enable_av1(true)
                } else {
                    cfg.enable_h264(true)
                };
                // with BWE, str0m paces to its estimate and probes up to the wanted rate; without, it sends at once
                let mut rtc = cfg
                    .enable_bwe(bwe.then(|| Bitrate::mbps(mbps as u64)))
                    .build(now);
                if bwe {
                    rtc.bwe().set_bitrate(
                        Bitrate::mbps((mbps / 2).max(1) as u64),
                        Bitrate::mbps(mbps as u64 * 3 / 2),
                    );
                }
                for a in &locals {
                    if let Ok(c) = Candidate::host(*a, "udp") {
                        rtc.add_local_candidate(c);
                    }
                }
                if let (Some(s), Some(b)) = (srflx, locals.first()) {
                    if let Ok(c) = Candidate::server_reflexive(s, *b, "udp") {
                        rtc.add_local_candidate(c);
                    }
                }
                let answer = match rtc.sdp_api().accept_offer(offer) {
                    Ok(a) => a,
                    Err(e) => {
                        println!("viewer: can't answer ({e})");
                        let _ = to_server.send(json!({"type": "ANSWER", "dst": src, "payload": {"type": "media", "connectionId": conn, "refused": "codec"}}));
                        continue;
                    }
                };
                let _ = to_server.send(json!({
                    "type": "ANSWER", "dst": src,
                    "payload": {"type": "media", "connectionId": conn, "sdp": {"type": "answer", "sdp": answer.to_sdp_string()}}
                }));
                println!("viewer {} joining", vs.len() + 1);
                let mut v = Viewer {
                    peer: src,
                    conn,
                    rtc,
                    mid: None,
                    next: now,
                    joined: now,
                    live: false,
                    got_key: false,
                    dead: false,
                    frames: 0,
                    frames_then: 0,
                    estimate: None,
                };
                drain(&mut v, &sock, &want_key, &mut st);
                vs.push(v);
            }
            Some(Cmd::Candidate { conn, cand }) => {
                let cand = cand.trim_start_matches("a=");
                if let (Some(v), Ok(c)) = (
                    vs.iter_mut().find(|v| v.conn == conn),
                    Candidate::from_sdp_string(cand),
                ) {
                    v.rtc.add_remote_candidate(c);
                    drain(v, &sock, &want_key, &mut st);
                }
            }
            Some(Cmd::Leave(peer)) => {
                for v in vs.iter_mut().filter(|v| !peer.is_empty() && v.peer == peer) {
                    v.dead = true;
                }
            }
        }
        // a line every 5 s while someone watches: what went out, and what str0m thinks the way takes
        if Instant::now() >= next_line {
            next_line += Duration::from_secs(5);
            if !vs.is_empty() {
                let each: Vec<String> = vs
                    .iter_mut()
                    .map(|v| {
                        let n = v.frames - v.frames_then;
                        v.frames_then = v.frames;
                        format!(
                            "{:.0} fps{}",
                            n as f64 / 5.0,
                            v.estimate
                                .map(|e| format!(" (way {:.1} Mbit/s)", e.as_f64() / 1e6))
                                .unwrap_or_default()
                        )
                    })
                    .collect();
                println!(
                    "encoded {:.0} fps -> {}",
                    encoded as f64 / 5.0,
                    each.join(", ")
                );
            }
            encoded = 0;
        }
        // timeouts that are due
        let now = Instant::now();
        for v in vs.iter_mut().filter(|v| v.next <= now && !v.dead) {
            if v.rtc.handle_input(Input::Timeout(now)).is_err() {
                v.dead = true;
            }
            drain(v, &sock, &want_key, &mut st);
        }
        for v in vs.iter_mut() {
            if !v.live && now - v.joined > OPEN_WITHIN {
                v.dead = true;
            }
            if !v.rtc.is_alive() {
                v.dead = true;
            }
        }
        let before = vs.len();
        vs.retain(|v| {
            if v.dead {
                println!(
                    "viewer left after {} frames{}",
                    v.frames,
                    if v.live {
                        ""
                    } else {
                        " (never connected: no direct way?)"
                    }
                );
            }
            !v.dead
        });
        if vs.len() != before
            || count.load(Ordering::Relaxed) != vs.iter().filter(|v| v.live).count() as u64
        {
            count.store(
                vs.iter().filter(|v| v.live).count() as u64,
                Ordering::Relaxed,
            );
        }
    }
    for v in vs.iter_mut() {
        v.rtc.disconnect();
        if let Some(e) = v.estimate {
            st.lines.push(format!(
                "viewer: {} frames sent, last bandwidth estimate {:.1} Mbit/s",
                v.frames,
                e.as_f64() / 1e6
            ));
        }
    }
    st.lines.push(format!(
        "{} viewers connected in {:.0} s, {} frames sent in all, {} key frames asked for",
        st.viewers,
        t0.elapsed().as_secs_f64(),
        st.sent_frames,
        st.key_requests
    ));
    st
}

/// Every mutation of an `Rtc` is followed by draining its output to the next timeout (str0m's one rule).
fn drain(v: &mut Viewer, sock: &UdpSocket, want_key: &AtomicBool, st: &mut NetStats) {
    loop {
        match v.rtc.poll_output() {
            Ok(Output::Timeout(t)) => {
                v.next = t;
                return;
            }
            Ok(Output::Transmit(t)) => {
                let _ = sock.send_to(&t.contents, t.destination);
            }
            Ok(Output::Event(e)) => match e {
                Event::MediaAdded(m) if m.kind == MediaKind::Video => v.mid = Some(m.mid),
                Event::Connected => {
                    v.live = true;
                    st.viewers += 1;
                    want_key.store(true, Ordering::Relaxed);
                    println!(
                        "viewer connected after {:.1} s",
                        v.joined.elapsed().as_secs_f64()
                    );
                }
                Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                    println!("viewer: connection interrupted");
                }
                Event::KeyframeRequest(_) => {
                    st.key_requests += 1;
                    want_key.store(true, Ordering::Relaxed);
                }
                Event::EgressBitrateEstimate(
                    BweKind::Twcc { estimate, .. } | BweKind::Remb { estimate, .. },
                ) => v.estimate = Some(estimate),
                _ => {}
            },
            Err(e) => {
                println!("viewer: {e}");
                v.dead = true;
                return;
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
            Some(Cmd::Offer { src, conn, sdp }) => assert_eq!(
                (src.as_str(), conn.as_str(), sdp.as_str()),
                ("abc", "mc_1", "v=0")
            ),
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
