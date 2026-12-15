# The detection's squares from Rift Switch's recordings (*.rsr.gz, setting "relicRec"): every
# picture of the squares around the spots (the 'P' records, ~3–10 a second – patches.py took only the
# whole maps every 5 s), cut to the net's 32 x 32 (relic_net.rs' sums), labelled by the first stage's
# rules (relic_eye.rs) where they apply: ARAM's relics. The Rift's buff squares (map 11) are kept
# unlabelled for the buff detection. Also the Tab times (the truth: when a relic / buff is back).
#
#   python squares.py out.npz <recording> [<recording> ...]
#
# Writes x (n, 32, 32, 3 uint8), y (n, 3 bool: plus, fog, covered – rules; all False on the Rift),
# t (game time), spot, rec (recording index), map, big (n, 48, 48, 3 uint8: the wider square for
# the generator's backgrounds), tabs (rec, t, slot, secs).
import gzip, json, struct, sys
import numpy as np
from patches import NET, NET_HALF, valid

BIG = 48            # the wider square: 1.5 times the net's, for shifting and scaling backgrounds
BIG_HALF = NET_HALF * BIG / NET


def resample(sq, cx, cy, size, half, n):
    """n x n RGB (0..1) around (cx, cy) – pixel coordinates in the square `sq` – half `half` of the
    map `size`: bilinear, edges clamped (relic_net.rs' sums)."""
    s = sq.shape[0]
    h = half * size
    step = 2 * h / n
    c = (np.arange(n) + 0.5) * step - 0.5
    xs = cx - h + c
    ys = cy - h + c
    x0 = np.floor(xs).astype(int); y0 = np.floor(ys).astype(int)
    fx = (xs - x0)[None, :, None]; fy = (ys - y0)[:, None, None]
    cl = lambda v: np.clip(v, 0, s - 1)
    a = sq[cl(y0)[:, None], cl(x0)[None, :]].astype(np.float32)
    b = sq[cl(y0)[:, None], cl(x0 + 1)[None, :]].astype(np.float32)
    cc = sq[cl(y0 + 1)[:, None], cl(x0)[None, :]].astype(np.float32)
    d = sq[cl(y0 + 1)[:, None], cl(x0 + 1)[None, :]].astype(np.float32)
    top = a + (b - a) * fx
    bot = cc + (d - cc) * fx
    return (top + (bot - top) * fy) / 255.0


def part(sq, half, size):
    """The middle of a recorded square, `half` of the map around the spot: R, G, B as ints."""
    c = sq.shape[0] // 2
    r = int(np.ceil(half * size))
    p = sq[max(0, c - r):c + r + 1, max(0, c - r):c + r + 1].astype(int)
    return p[..., 0], p[..., 1], p[..., 2]


def ground(sq, size):
    r, g, b = part(sq, 0.051, size)
    lum = (299 * r + 587 * g + 114 * b) // 1000
    return int(np.sort(lum.ravel())[(lum.size - 1) // 2])


def rules(sq, size, lit):
    """relic_eye.rs' look on one recorded square (its middle is the spot)."""
    a = (size / 510.0) ** 2
    r, g, b = part(sq, 0.02, size)
    plus = ((g > 150) & (g > r + 25) & (g > b + 50) & (r > 90)).sum() >= max(3, 5 * a)
    r2, g2, b2 = part(sq, 0.045, size)
    ring = (((b2 > r2 + 70) & (b2 > 170)) | ((r2 > b2 + 80) & (r2 > 170) & (g2 < 110))).sum()
    r3, g3, b3 = part(sq, 0.014, size)
    wm = (b3 > 215) & (g3 > 215) & (r3 > 215)
    thick = max(2, 4 * size / 510.0)
    white = wm.sum() if wm.any(1).sum() >= thick and wm.any(0).sum() >= thick else 0
    ping = ((r3 > 200) & (g3 > 170) & (b3 < 110)).sum()
    occ = ring >= max(3, 8 * a) or white >= max(2, 4 * a) or ping >= max(2, 4 * a)
    fog = not occ and ground(sq, size) < lit * 0.66
    return bool(plus), bool(fog), bool(occ)


def records(path):
    """('M', meta) | ('P', t, size, [squares RGB]) | ('F', t, size, map RGB) | ('T', t, slot, secs)"""
    data = gzip.open(path, 'rb').read()
    assert data[:4] == b'RSR1'
    at = 4
    while at < len(data):
        tag = data[at:at + 1]; at += 1
        if tag == b'M':
            n, = struct.unpack_from('<H', data, at)
            yield ('M', json.loads(data[at + 2:at + 2 + n]))
            at += 2 + n
        elif tag == b'T':
            t, slot, secs = struct.unpack_from('<fBf', data, at); at += 9
            yield ('T', float(t), slot, float(secs))
        elif tag == b'P':
            t, size, side, n = struct.unpack_from('<fHHB', data, at); at += 9
            sq = []
            for _ in range(n):
                px = np.frombuffer(data, np.uint8, side * side * 4, at).reshape(side, side, 4)
                at += side * side * 4
                sq.append(px[..., [2, 1, 0]])
            yield ('P', float(t), size, sq)
        elif tag == b'F':
            t, size = struct.unpack_from('<fH', data, at); at += 6
            px = np.frombuffer(data, np.uint8, size * size * 4, at).reshape(size, size, 4)
            at += size * size * 4
            yield ('F', float(t), size, px[..., [2, 1, 0]])
        elif tag == b'C':  # a chat line as read (since 2026-12-11)
            t, n = struct.unpack_from('<fH', data, at); at += 6
            yield ('C', float(t), data[at:at + n].decode('utf-8', 'replace'))
            at += n
        elif tag == b'H':  # the chat's new lines as seen (BGRA)
            t, w, h = struct.unpack_from('<fHH', data, at); at += 8
            px = np.frombuffer(data, np.uint8, w * h * 4, at).reshape(h, w, 4)
            at += w * h * 4
            yield ('H', float(t), px[..., [2, 1, 0]])
        else:
            raise ValueError('bad record at %d' % at)


def main():
    out, paths = sys.argv[1], sys.argv[2:]
    X, B, Y, T, S, R, M, TABS = [], [], [], [], [], [], [], []
    for ri, p in enumerate(paths):
        meta, ok, lit, n = {}, False, [140.0] * 8, 0
        for r in records(p):
            if r[0] == 'M':
                meta = r[1]
            elif r[0] == 'T':
                TABS.append((ri, r[1], r[2], r[3]))
            elif r[0] == 'F':
                # a real map (not a loading screen or the shop over it): the squares count from here
                ok = r[1] >= 15 and valid(r[3])
            elif r[0] == 'P' and ok:
                t, size, sqs = r[1], r[2], r[3]
                aram = meta.get('map') != 11
                for i, sq in enumerate(sqs):
                    c = sq.shape[0] // 2
                    X.append((resample(sq, c, c, size, NET_HALF, NET) * 255).round().astype(np.uint8))
                    B.append((resample(sq, c, c, size, BIG_HALF, BIG) * 255).round().astype(np.uint8))
                    if aram:
                        g = ground(sq, size)
                        lit[i] = min(230.0, g) if g > lit[i] else max(lit[i] * 0.9995, 112.0)
                        Y.append(rules(sq, size, lit[i]))
                    else:
                        Y.append((False, False, False))
                    T.append(t); S.append(i); R.append(ri); M.append(int(meta.get('map', 0)))
                n += 1
        print(p, meta, n, 'pictures', flush=True)
    np.savez_compressed(out, x=np.stack(X), big=np.stack(B), y=np.array(Y, bool), t=np.array(T, np.float32),
                        spot=np.array(S, np.int8), rec=np.array(R, np.int16), map=np.array(M, np.int16),
                        tabs=np.array(TABS, np.float32).reshape(-1, 4), names=np.array(paths))
    y = np.array(Y)
    print('squares', len(X), 'plus', y[:, 0].mean().round(3), 'fog', y[:, 1].mean().round(3), 'occ', y[:, 2].mean().round(3))


if __name__ == '__main__':
    main()
