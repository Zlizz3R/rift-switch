// The viewer's window: meets the host on the PeerJS server, receives its picture over WebRTC, crops it.
// The background part (stream.rs) gives the host's id on the server (a hash of the code) and which game this PC
// plays; that goes to the host on the data channel every few seconds, so an opponent from the host's game sees
// nothing. The host answers on the same channel: live / waiting for the next game, hidden, sound on or off, bye.
// The game's sound is a second track on the same video element; its switch and volume stay on this PC.
'use strict';
const SERVER = 'wss://0.peerjs.com:443/peerjs';
const M = window.WatchMath;
const $ = id => document.getElementById(id);
const video = $('v'), stage = $('stage');
const call = (ch, ...args) => window.__TAURI__.core.invoke('call', { ch, args }).catch(() => null);

let lang = 'en';
const T = (k, v) => (window.I18N ? I18N.t(lang, k, v) : k);

function random(n) {
  const a = 'abcdefghijklmnopqrstuvwxyz0123456789';
  return [...crypto.getRandomValues(new Uint8Array(n))].map(b => a[b % a.length]).join('');
}

// ----- what the window says -----
// state: a key of the bar ("looking", "watching" …); msg: a key shown over the picture (null: the picture)
let view = { state: 'wt.looking', msg: 'wt.looking', err: false, retry: false };

function draw() {
  $('state').textContent = view.state ? T(view.state) : '';
  $('msg').hidden = !view.msg;
  $('msg').classList.toggle('err', !!view.err);
  $('msgText').textContent = view.msg ? T(view.msg) : '';
  $('retry').hidden = !view.retry;
  $('retry').textContent = T('wt.retry');
  video.classList.toggle('off', !!view.msg);
  document.querySelector('[data-crop="whole"]').textContent = T('wt.whole');
  document.querySelector('[data-crop="free"]').textContent = T('wt.free');
  document.querySelector('[data-crop="free"]').title = T('wt.freeT');
  drawSound();
  wake();
}
function show(state, msg, err) {
  view = { state, msg, err: !!err, retry: !!err };
  draw();
}
document.addEventListener('rs-lang', draw);

// ----- the connection -----
let ws = null, pc = null, dc = null, beat = 0, tell = 0, code = '', me = null, connId = '', gen = 0;
let hostLive = true, hidden = false, ended = false, hostSound = true;

function stop() {
  clearInterval(beat);
  clearInterval(tell);
  for (const x of [dc, pc, ws]) { try { if (x) x.close(); } catch { /* gone */ } }
  dc = pc = ws = null;
}

/** The picture's state from what the host said last. */
function picture() {
  if (ended) return;
  if (hidden) show('wt.watching', 'wt.hidden');
  else if (!hostLive) show('wt.watching', 'wt.waiting');
  else show('wt.watching', video.videoWidth ? null : 'wt.connecting');
}

async function status() {
  const m = await call('stream-me', code);
  if (m && m.ok) me = m;
  if (dc && dc.readyState === 'open' && me) dc.send(JSON.stringify({ g: me.g || '', t: me.t || 0 }));
}

async function watch() {
  const c = M.normalise(location.hash.slice(1));
  if (c.length !== M.CODE_LEN) return show('', 'wt.badCode', true);
  stop();
  const my = ++gen;
  code = c;
  ended = false; hidden = false; hostLive = true; hostSound = true;
  $('code').textContent = M.showCode(code);
  show('wt.looking', 'wt.looking');
  me = await call('stream-me', code);
  if (my !== gen) return;
  if (!me || !me.ok) return show('', 'wt.badCode', true);
  if (me.lang && me.lang !== lang) { lang = me.lang; draw(); }
  connId = 'mc_' + random(12);
  ws = new WebSocket(`${SERVER}?key=peerjs&id=rs-watch-${random(16)}&token=${random(10)}&version=1.5.4`);
  const send = m => { if (ws && ws.readyState === 1) ws.send(JSON.stringify(m)); };
  ws.onerror = () => { if (my === gen && !pc) show('', 'wt.server', true); };
  ws.onmessage = async ev => {
    if (my !== gen) return;
    let m; try { m = JSON.parse(ev.data); } catch { return; }
    const p = m.payload || {};
    if (m.type === 'OPEN') {
      beat = setInterval(() => send({ type: 'HEARTBEAT' }), 5000);
      pc = new RTCPeerConnection({ iceServers: [{ urls: 'stun:stun.l.google.com:19302' }] });
      pc.addTransceiver('video', { direction: 'recvonly' });
      pc.addTransceiver('audio', { direction: 'recvonly' });
      dc = pc.createDataChannel('rs');
      dc.onopen = () => { status(); tell = setInterval(status, 5000); };
      dc.onmessage = e => {
        let h; try { h = JSON.parse(e.data); } catch { return; }
        if ('live' in h) hostLive = !!h.live;
        if ('hidden' in h) hidden = !!h.hidden;
        if ('sound' in h) { hostSound = !!h.sound; drawSound(); }
        if (h.bye) { ended = true; stop(); return show('', h.bye === 'kicked' ? 'wt.kicked' : 'wt.ended', true); }
        picture();
      };
      pc.onicecandidate = e => {
        if (e.candidate) send({ type: 'CANDIDATE', dst: me.peer, payload: { type: 'media', connectionId: connId,
          candidate: { candidate: e.candidate.candidate, sdpMid: e.candidate.sdpMid, sdpMLineIndex: e.candidate.sdpMLineIndex } } });
      };
      // picture and sound on the one video element (the browser keeps them in step)
      const media = new MediaStream();
      pc.ontrack = e => {
        // as little waiting as the network allows: a stream to watch, not a film (the sound keeps its own buffer)
        if (e.track.kind === 'video') try { e.receiver.jitterBufferTarget = 0; } catch { /* older */ }
        media.addTrack(e.track);
        if (video.srcObject !== media) video.srcObject = media;
        sound();
      };
      pc.onconnectionstatechange = () => {
        if (my !== gen || ended) return;
        const s = pc && pc.connectionState;
        if (s === 'connected') picture();
        else if (s === 'failed') { stop(); show('', 'wt.noWay', true); }
        else if (s === 'disconnected') show('wt.lost', 'wt.lost');
      };
      const offer = await pc.createOffer();
      offer.sdp = M.stereo(offer.sdp);
      await pc.setLocalDescription(offer);
      send({ type: 'OFFER', dst: me.peer, payload: { type: 'media', connectionId: connId, sdp: { type: 'offer', sdp: offer.sdp } } });
    } else if (m.type === 'ANSWER' && p.connectionId === connId) {
      if (p.refused) { stop(); return show('', p.refused === 'full' ? 'wt.full' : 'wt.codec', true); }
      show('wt.connecting', 'wt.connecting');
      await pc.setRemoteDescription({ type: 'answer', sdp: M.stereo(p.sdp.sdp) });
    } else if (m.type === 'EXPIRE' || (m.type === 'ERROR' && /could not connect/i.test(p.msg || ''))) {
      stop(); show('', 'wt.noRoom', true);
    } else if (m.type === 'LEAVE' && me && m.src === me.peer && !video.videoWidth) {
      stop(); show('', 'wt.ended', true);
    } else if (m.type === 'ID-TAKEN' || m.type === 'INVALID-KEY') {
      stop(); show('', 'wt.server', true);
    }
  };
}

video.addEventListener('resize', () => { layout(); if (!ended) picture(); });
$('retry').onclick = watch;
addEventListener('hashchange', watch);

// ----- crop: only CSS, the host sends the whole picture -----
let crop = localStorage.getItem('rs-watch-crop') || 'whole', free = null;

function layout() {
  const vw = video.videoWidth, vh = video.videoHeight;
  if (!vw || !vh) return;
  if (crop === 'free' && !free) free = { x: 0, y: 0, w: vw, h: vh };
  const p = M.place(M.cropRect(crop, vw, vh, free), vw, vh, stage.clientWidth, stage.clientHeight);
  video.style.width = p.w + 'px';
  video.style.height = p.h + 'px';
  video.style.transform = `translate(${p.x}px, ${p.y}px)`;
}
function setCrop(c) {
  crop = ['whole', '16:9', '21:9', 'free'].includes(c) ? c : 'whole';
  localStorage.setItem('rs-watch-crop', crop);
  document.querySelectorAll('[data-crop]').forEach(x => x.classList.toggle('on', x.dataset.crop === crop));
  stage.classList.toggle('free', crop === 'free');
  layout();
}
document.querySelectorAll('[data-crop]').forEach(b => b.onclick = () => setCrop(b.dataset.crop));
addEventListener('resize', layout);

// free: drag to move, wheel to zoom (around the mouse)
let drag = null;
stage.addEventListener('pointerdown', e => {
  if (crop !== 'free' || !free) return;
  drag = { x: e.clientX, y: e.clientY, fx: free.x, fy: free.y };
  stage.classList.add('drag');
  stage.setPointerCapture(e.pointerId);
});
stage.addEventListener('pointermove', e => {
  if (!drag) return;
  const vw = video.videoWidth, vh = video.videoHeight;
  const s = Math.min(stage.clientWidth / free.w, stage.clientHeight / free.h);
  free = M.clamp({ ...free, x: drag.fx - (e.clientX - drag.x) / s, y: drag.fy - (e.clientY - drag.y) / s }, vw, vh);
  layout();
});
stage.addEventListener('pointerup', () => { drag = null; stage.classList.remove('drag'); });
stage.addEventListener('wheel', e => {
  if (crop !== 'free' || !free) return;
  e.preventDefault();
  free = M.zoom(free, Math.exp(e.deltaY * 0.0015), e.clientX, e.clientY, video.videoWidth, video.videoHeight, stage.clientWidth, stage.clientHeight);
  layout();
}, { passive: false });
// a double click: the window full screen and back
stage.addEventListener('dblclick', () => {
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  else document.documentElement.requestFullscreen().catch(() => {});
});

// ----- the game's sound: a switch and a volume, kept on this PC -----
let muted = localStorage.getItem('rs-watch-muted') === '1';
let volume = Math.max(0, Math.min(100, +(localStorage.getItem('rs-watch-vol') ?? 80) || 0));
const ICON_ON = '<svg viewBox="0 0 24 24"><path d="M4 9h4l5-4v14l-5-4H4z"/><path d="M16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11"/></svg>';
const ICON_OFF = '<svg viewBox="0 0 24 24"><path d="M4 9h4l5-4v14l-5-4H4z"/><path d="M16 9l5 6M21 9l-5 6"/></svg>';

function drawSound() {
  const on = !muted && hostSound;
  $('snd').innerHTML = on ? ICON_ON : ICON_OFF;
  $('snd').classList.toggle('dim', !hostSound);
  $('snd').title = !hostSound ? T('wt.hostMuted') : T(muted ? 'wt.unmute' : 'wt.mute');
  $('vol').value = volume;
  $('vol').disabled = !hostSound;
}

/** The video element follows the switch and the volume. A browser that won't play sound without a click keeps it
 *  muted (the switch's click then counts as one). */
function sound() {
  video.volume = volume / 100;
  video.muted = muted;
  if (!muted && video.srcObject && video.paused) video.play().catch(() => { video.muted = true; video.play().catch(() => {}); });
}

$('snd').onclick = () => {
  muted = !muted;
  localStorage.setItem('rs-watch-muted', muted ? '1' : '0');
  sound();
  drawSound();
};
$('vol').oninput = () => {
  volume = +$('vol').value;
  localStorage.setItem('rs-watch-vol', String(volume));
  if (muted && volume > 0) { muted = false; localStorage.setItem('rs-watch-muted', '0'); }
  sound();
  drawSound();
};

// ----- the bar hides while the picture is watched -----
let idle = 0;
function wake() {
  $('bar').classList.remove('hide');
  clearTimeout(idle);
  idle = setTimeout(() => { if (!view.msg) $('bar').classList.add('hide'); }, 2500);
}
addEventListener('pointermove', wake);

// ----- numbers: frames, rate, round trip -----
let last = null;
setInterval(async () => {
  if (!pc) { $('stats').textContent = ''; return; }
  const r = await pc.getStats().catch(() => null);
  if (!r) return;
  let inb = null, pair = null;
  r.forEach(s => {
    if (s.type === 'inbound-rtp' && s.kind === 'video') inb = s;
    if (s.type === 'candidate-pair' && s.nominated && s.state === 'succeeded') pair = s;
  });
  if (!inb) return;
  const mbps = last ? (inb.bytesReceived - last.bytesReceived) * 8 / ((inb.timestamp - last.timestamp) / 1000) / 1e6 : 0;
  last = inb;
  const rtt = pair && pair.currentRoundTripTime != null ? Math.round(pair.currentRoundTripTime * 1000) : null;
  $('stats').textContent = `${inb.frameWidth || 0}×${inb.frameHeight || 0} · ${Math.round(inb.framesPerSecond || 0)} fps · ${mbps.toFixed(1)} Mbit/s`
    + (rtt != null ? ` · ${rtt} ms` : '');
}, 1000);

setCrop(crop);
draw();
watch();
