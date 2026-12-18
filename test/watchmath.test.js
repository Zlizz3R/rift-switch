// The viewer's crop (watchmath.js): which part of the host's picture fills the window, and the room code.
const test = require('node:test');
const assert = require('node:assert/strict');
const W = require('../ui/watchmath.js');

test('room code: capitals, only the code letters, shown with a dash', () => {
  assert.equal(W.normalise(' krm7-x2qp '), 'KRM7X2QP');
  // O, 0, I, 1 and L are no code letters (no mishearing over voice chat)
  assert.equal(W.normalise('O0I1L-AB'), 'AB');
  assert.equal(W.normalise('ABCDEFGHJK'), 'ABCDEFGH');
  assert.equal(W.showCode('KRM7X2QP'), 'KRM7-X2QP');
  assert.equal(W.showCode('KRM'), 'KRM');
});

test('crop: whole picture, the middle 16:9 or 21:9, free', () => {
  assert.deepEqual(W.cropRect('whole', 5120, 1440), { x: 0, y: 0, w: 5120, h: 1440 });
  // ultra-wide: the middle 2560 of 5120
  assert.deepEqual(W.cropRect('16:9', 5120, 1440), { x: 1280, y: 0, w: 2560, h: 1440 });
  assert.deepEqual(W.cropRect('21:9', 5120, 1440), { x: 880, y: 0, w: 3360, h: 1440 });
  // a 16:9 picture cropped to 21:9 loses top and bottom
  const r = W.cropRect('21:9', 2560, 1440);
  assert.equal(r.w, 2560);
  assert.equal(Math.round(r.h), 1097);
  assert.equal(Math.round(r.y), 171);
  // free without a part yet: the whole picture
  assert.deepEqual(W.cropRect('free', 100, 50, null), { x: 0, y: 0, w: 100, h: 50 });
  assert.deepEqual(W.cropRect('free', 100, 50, { x: 10, y: 5, w: 40, h: 20 }), { x: 10, y: 5, w: 40, h: 20 });
});

test('place: the part fills the window, centred', () => {
  // the middle 16:9 of 5120x1440 in a 1280x720 window: the video is 2560 wide, shifted left by 640
  const p = W.place(W.cropRect('16:9', 5120, 1440), 5120, 1440, 1280, 720);
  assert.deepEqual([p.w, p.h, p.x, p.y], [2560, 720, -640, 0]);
  // the whole ultra-wide picture in a 16:9 window: letterboxed, centred vertically
  const q = W.place(W.cropRect('whole', 5120, 1440), 5120, 1440, 1280, 720);
  assert.deepEqual([q.w, q.h, q.x, q.y], [1280, 360, 0, 180]);
});

test('free: zoom keeps the point under the mouse, the part stays on the picture', () => {
  const vw = 5120, vh = 1440, Wd = 1280, H = 360;
  const r0 = { x: 0, y: 0, w: vw, h: vh };
  const z = W.zoom(r0, 0.5, 640, 180, vw, vh, Wd, H);
  // zoomed in around the middle: half as wide, centred on the picture's middle
  assert.equal(z.w, 2560);
  assert.equal(z.x + z.w / 2, vw / 2);
  // never further in than an eighth, never further out than the whole width
  assert.equal(W.zoom(r0, 0.001, 0, 0, vw, vh, Wd, H).w, vw / 8);
  assert.equal(W.zoom(r0, 50, 0, 0, vw, vh, Wd, H).w, vw);
  // dragged far off: at least half stays on the picture
  const c = W.clamp({ x: 99999, y: -99999, w: 1000, h: 300 }, vw, vh);
  assert.deepEqual([c.x, c.y], [vw - 500, -150]);
});

test('sdp: Opus asked for in stereo, other lines untouched', () => {
  const offer = 'v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111 63\r\na=rtpmap:111 opus/48000/2\r\na=fmtp:111 minptime=10;useinbandfec=1\r\na=rtpmap:63 red/48000/2\r\n';
  const s = W.stereo(offer);
  assert.match(s, /a=fmtp:111 minptime=10;useinbandfec=1;stereo=1;sprop-stereo=1\r\n/);
  assert.match(s, /a=rtpmap:63 red\/48000\/2/);
  // twice changes nothing more; an answer without an fmtp line gets one
  assert.equal(W.stereo(s), s);
  assert.match(W.stereo('a=rtpmap:96 opus/48000/2\r\n'), /a=rtpmap:96 opus\/48000\/2\r\na=fmtp:96 stereo=1;sprop-stereo=1/);
  // no Opus (an older host): as it was
  assert.equal(W.stereo('v=0\r\n'), 'v=0\r\n');
});
