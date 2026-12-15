# The relic detection's second stage (docs "Anforderung ARAM-Relikt-Timer", Ausbaustufe 2): cuts the
# squares around the four relic spots out of recorded minimaps, scaled to 32 x 32 exactly as
# src-tauri/src/relic_net.rs does, labelled by the first stage's rules (relic_eye.rs) – the
# automatic labels. Needs numpy and Pillow (not torch).
#
#   python patches.py out.npz <recording> [<recording> ...]
#
# A recording is
#   *.frames   the old test format: u32 game second, u32 size, size² BGRA (2026-12-08)
#   *.rsr.gz   Rift Switch's own recording (setting "relicRec"; relic_eye.rs Rec) – its whole maps
#   a folder of PNGs named <game time>.png: the game's bottom-right corner, `side` = 0.42 of the
#              height, minimap scale 3 on a 1440 px high game (tools/relic-net/README.md)
import gzip, os, struct, sys
import numpy as np

SPOTS = [(0.376, 0.694), (0.459, 0.600), (0.588, 0.471), (0.694, 0.388)]
NET = 32           # the net's input side
NET_HALF = 0.035   # half the square's side, a share of the map (relic_net.rs NET_HALF)


def sample(rgb, spot):
    """The 32 x 32 RGB square around a spot, bilinear, edges clamped – the same sums as relic_net.rs."""
    s = rgb.shape[0]
    h = NET_HALF * s
    step = 2 * h / NET
    c = (np.arange(NET) + 0.5) * step - 0.5
    xs = spot[0] * s - h + c
    ys = spot[1] * s - h + c
    x0 = np.floor(xs).astype(int); y0 = np.floor(ys).astype(int)
    fx = (xs - x0)[None, :, None]; fy = (ys - y0)[:, None, None]
    cl = lambda v: np.clip(v, 0, s - 1)
    a = rgb[cl(y0)[:, None], cl(x0)[None, :]].astype(np.float32)
    b = rgb[cl(y0)[:, None], cl(x0 + 1)[None, :]].astype(np.float32)
    cc = rgb[cl(y0 + 1)[:, None], cl(x0)[None, :]].astype(np.float32)
    d = rgb[cl(y0 + 1)[:, None], cl(x0 + 1)[None, :]].astype(np.float32)
    top = a + (b - a) * fx
    bot = cc + (d - cc) * fx
    return (top + (bot - top) * fy) / 255.0


# ---- the first stage's rules (relic_eye.rs), on an RGB map ----
def square(rgb, spot, half):
    s = rgb.shape[0]
    r = int(np.ceil(half * s))
    cx, cy = int(spot[0] * s), int(spot[1] * s)
    p = rgb[max(0, cy - r):min(s, cy + r + 1), max(0, cx - r):min(s, cx + r + 1)].astype(int)
    return p[..., 0], p[..., 1], p[..., 2]


def valid(rgb):
    r, b = rgb[..., 0].astype(int), rgb[..., 2].astype(int)
    n = (((b > r + 60) & (b > 120)) | ((r > b + 60) & (r > 120))).sum()
    return n >= rgb.shape[0] ** 2 * 0.002


def ground(rgb, spot):
    r, g, b = square(rgb, spot, 0.051)
    lum = (299 * r + 587 * g + 114 * b) // 1000
    return int(np.sort(lum.ravel())[(lum.size - 1) // 2])


def rules(rgb, spot, lit):
    a = (rgb.shape[0] / 510.0) ** 2
    r, g, b = square(rgb, spot, 0.02)
    plus = ((g > 150) & (g > r + 25) & (g > b + 50) & (r > 90)).sum() >= max(3, 5 * a)
    r2, g2, b2 = square(rgb, spot, 0.045)
    ring = (((b2 > r2 + 70) & (b2 > 170)) | ((r2 > b2 + 80) & (r2 > 170) & (g2 < 110))).sum()
    r3, g3, b3 = square(rgb, spot, 0.014)
    wm = (b3 > 215) & (g3 > 215) & (r3 > 215)
    thick = max(2, 4 * rgb.shape[0] / 510.0)
    # white with height and width (a label), never a line (the camera frame)
    white = wm.sum() if wm.any(1).sum() >= thick and wm.any(0).sum() >= thick else 0
    ping = ((r3 > 200) & (g3 > 170) & (b3 < 110)).sum()
    occ = ring >= max(3, 8 * a) or white >= max(2, 4 * a) or ping >= max(2, 4 * a)
    # something over the spot is never the fog (an icon there means sight; its faces darken the ground)
    fog = not occ and ground(rgb, spot) < lit * 0.66
    return bool(plus), bool(fog), bool(occ)


# ---- recordings → (game time, RGB map) ----
def frames_file(path):
    data = open(path, 'rb').read()
    at = 0
    while at + 8 <= len(data):
        t, size = struct.unpack_from('<II', data, at)
        px = np.frombuffer(data, np.uint8, size * size * 4, at + 8).reshape(size, size, 4)
        at += 8 + size * size * 4
        yield float(t), px[..., [2, 1, 0]]


def rsr_file(path):
    data = gzip.open(path, 'rb').read()
    assert data[:4] == b'RSR1'
    at = 4
    while at < len(data):
        tag = data[at:at + 1]; at += 1
        if tag == b'M':
            n, = struct.unpack_from('<H', data, at); at += 2 + n
        elif tag == b'T':
            at += 9
        elif tag == b'P':
            t, size, side, n = struct.unpack_from('<fHHB', data, at); at += 9 + n * side * side * 4
        elif tag == b'F':
            t, size = struct.unpack_from('<fH', data, at); at += 6
            px = np.frombuffer(data, np.uint8, size * size * 4, at).reshape(size, size, 4)
            at += size * size * 4
            yield float(t), px[..., [2, 1, 0]]
        elif tag == b'C':  # a chat line (since 2026-12-11)
            n, = struct.unpack_from('<H', data, at + 4); at += 6 + n
        elif tag == b'H':  # the chat's new lines as seen
            w, h = struct.unpack_from('<HH', data, at + 4); at += 8 + w * h * 4
        else:
            raise ValueError('bad record at %d' % at)


def png_folder(path, scale=3.0, height=1440):
    from PIL import Image
    f = 0.5 + scale / 6
    size = 0.3542 * f * height
    for name in sorted(os.listdir(path)):
        if not name.endswith('.png'):
            continue
        im = np.asarray(Image.open(os.path.join(path, name)).convert('RGB'))
        side = im.shape[0]
        x0 = side - 0.0147 * f * height - size
        y0 = side - 0.0181 * f * height - size
        s = int(round(size))
        x0, y0 = int(round(x0)), int(round(y0))
        yield float(name[:-4]), im[y0:y0 + s, x0:x0 + s]


def read(path):
    if os.path.isdir(path):
        return png_folder(path)
    if path.endswith('.rsr.gz'):
        return rsr_file(path)
    return frames_file(path)


def main():
    out, paths = sys.argv[1], sys.argv[2:]
    X, Y, T, S, R = [], [], [], [], []
    for ri, p in enumerate(paths):
        lit = [140.0] * 4
        n = 0
        for t, rgb in read(p):
            if t < 15 or not valid(rgb):
                continue
            for i, spot in enumerate(SPOTS):
                g = ground(rgb, spot)
                lit[i] = min(230.0, g) if g > lit[i] else max(lit[i] * 0.9995, 112.0)
                X.append(sample(rgb, spot))
                Y.append(rules(rgb, spot, lit[i]))
                T.append(t); S.append(i); R.append(ri)
            n += 1
        print(p, n, 'maps')
    X = (np.stack(X) * 255).round().astype(np.uint8)
    np.savez_compressed(out, x=X, y=np.array(Y, bool), t=np.array(T, np.float32), spot=np.array(S, np.int8),
                        rec=np.array(R, np.int8), names=np.array(paths))
    y = np.array(Y)
    print('patches', len(X), 'plus', y[:, 0].mean().round(3), 'fog', y[:, 1].mean().round(3), 'occ', y[:, 2].mean().round(3))


if __name__ == '__main__':
    main()
