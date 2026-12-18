// The viewer's crop (watch.html): which part of the host's picture fills the window. Only the viewer's side –
// the host sends the whole picture to everyone. Also the SDP's Opus in stereo. Pure functions, tested in
// test/watchmath.test.js.
(function () {
  const LETTERS = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
  const CODE_LEN = 8;

  /** What was typed, as a room code: capitals, only the code's letters (net.rs `normalise` does the same). */
  function normalise(text) {
    return String(text || '').toUpperCase().split('').filter(c => LETTERS.includes(c)).join('').slice(0, CODE_LEN);
  }
  const showCode = c => (c.length === CODE_LEN ? c.slice(0, 4) + '-' + c.slice(4) : c);

  /** The part of a vw × vh picture to show: whole, the middle at an aspect ("16:9", "21:9"), or `free` as it is. */
  function cropRect(crop, vw, vh, free) {
    if (crop === 'free' && free) return free;
    if (crop === 'whole' || crop === 'free') return { x: 0, y: 0, w: vw, h: vh };
    const [a, b] = String(crop).split(':').map(Number);
    if (!a || !b) return { x: 0, y: 0, w: vw, h: vh };
    const w = Math.min(vw, vh * a / b);
    const h = Math.min(vh, w * b / a);
    return { x: (vw - w) / 2, y: (vh - h) / 2, w, h };
  }

  /** Where the video goes in a W × H window so the part `r` fills it (as large as fits, centred). */
  function place(r, vw, vh, W, H) {
    const s = Math.min(W / r.w, H / r.h);
    return { w: vw * s, h: vh * s, x: W / 2 - (r.x + r.w / 2) * s, y: H / 2 - (r.y + r.h / 2) * s, s };
  }

  /** The free part moved so it stays at least half on the picture. */
  function clamp(r, vw, vh) {
    return { ...r, x: Math.max(-r.w / 2, Math.min(vw - r.w / 2, r.x)), y: Math.max(-r.h / 2, Math.min(vh - r.h / 2, r.y)) };
  }

  /** Zoom the free part by `f` (>1: out) around the window point (mx, my); the point under the mouse stays. */
  function zoom(r, f, mx, my, vw, vh, W, H) {
    const w = Math.min(vw, Math.max(vw / 8, r.w * f));
    const h = Math.min(vh, w * H / W);
    const s = Math.min(W / r.w, H / r.h), s2 = Math.min(W / w, H / h);
    const px = r.x + r.w / 2 + (mx - W / 2) / s, py = r.y + r.h / 2 + (my - H / 2) / s;
    return clamp({ x: px - w / 2 - (mx - W / 2) / s2, y: py - h / 2 - (my - H / 2) / s2, w, h }, vw, vh);
  }

  /** The SDP with Opus asked for in stereo (`stereo=1;sprop-stereo=1` on its fmtp line): Chromium otherwise
   *  plays the game's sound in mono. */
  function stereo(sdp) {
    const m = /a=rtpmap:(\d+) opus\/48000\/2/i.exec(sdp || '');
    if (!m) return sdp;
    const re = new RegExp(`(a=fmtp:${m[1]} )([^\\r\\n]*)`);
    if (!re.test(sdp)) return sdp.replace(m[0], `${m[0]}\r\na=fmtp:${m[1]} stereo=1;sprop-stereo=1`);
    return sdp.replace(re, (all, head, params) => {
      const p = params.split(';').filter(x => x && !/^(sprop-)?stereo=/.test(x.trim()));
      return head + [...p, 'stereo=1', 'sprop-stereo=1'].join(';');
    });
  }

  const api = { LETTERS, CODE_LEN, normalise, showCode, cropRect, place, clamp, zoom, stereo };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else window.WatchMath = api;
})();
