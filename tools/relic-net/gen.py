# The generator for the detection's net: squares with exact labels, as many as wanted.
#
# From squares.py's real squares:
#  - backgrounds: squares nothing is over (the rules say "covered" far too often – a frame's line or a
#    ring at the edge – so what they call free is free), with the plus or without, lit or in the fog;
#  - sprites: what lies over the spots in the games – champion icons, pings, the dead's skulls, the
#    camera frame, arrows, path lines –, cut out as the difference to the spot's empty ground (its
#    median in sight), with their exact pixels;
#  - champion icons from Data Dragon (work/icons/*.png, round with a team ring), for champions the
#    recordings never had near a spot.
# A sample: a background, 0–3 sprites / icons / lines put over it anywhere, then a little scaling
# (other minimap sizes), shifting (the spot a pixel off), light and noise. Its label from the pixels:
# the plus seen (≥ 3 of its pixels free), the fog, the spot covered (a plus there would show < 6 of
# its pixels).
import glob, os
import numpy as np
from patches import NET

BIG = 48
OFF = (BIG - NET) // 2
YY, XX = np.mgrid[0:BIG, 0:BIG]
# the plus's place when there is none to see: a cross 10 px high, 3 wide, in the middle (as measured
# on the squares: ~ 10 net pixels)
C = BIG / 2 - 0.5
CROSS = ((np.abs(XX - C) <= 1.6) & (np.abs(YY - C) <= 5)) | ((np.abs(YY - C) <= 1.6) & (np.abs(XX - C) <= 5))
# where a plus can be (it sits up to ~5 px off the spot): no plus seen and this all free = nothing there
NEAR = np.hypot(XX - C, YY - C) <= 7


def plus_mask(p):
    """The plus's light green (relic_eye.rs' test), p uint8 RGB."""
    r, g, b = (p[..., k].astype(int) for k in range(3))
    return (g > 150) & (g > r + 25) & (g > b + 50) & (r > 90)


def lum(p):
    p = p.astype(np.float32)
    return 0.299 * p[..., 0] + 0.587 * p[..., 1] + 0.114 * p[..., 2]


class Gen:
    def __init__(self, d, train_mask, seed=1, icons_dir=None):
        self.rng = np.random.default_rng(seed)
        big, y, spot, mp, rec, tt = d['big'], d['y'], d['spot'], d['map'], d['rec'], d['t']
        aram = (spot < 4) & (mp != 11) & train_mask
        clear = aram & ~y[:, 2]
        self.bg = big[clear]
        self.bg_y = y[clear]
        # what passes over a spot: the square against the same spot free a few seconds before or
        # after (same light, same place) – only what moved differs
        self.sprites = []
        for rc in np.unique(rec[aram]):
            for s in range(4):
                here = aram & (rec == rc) & (spot == s) & ~y[:, 0] & ~y[:, 1]
                free = np.flatnonzero(here & ~y[:, 2])
                occ = np.flatnonzero(here & y[:, 2])
                if len(free) < 10 or len(occ) == 0:
                    continue
                ft = tt[free]
                for i in occ[:: max(1, len(occ) // 1200)]:
                    j = np.searchsorted(ft, tt[i])
                    best = min((k for k in (j - 1, j) if 0 <= k < len(free)), key=lambda k: abs(ft[k] - tt[i]))
                    if abs(ft[best] - tt[i]) > 12:
                        continue
                    sp = self.cut(big[i], big[free[best]].astype(np.float32))
                    if sp is not None:
                        self.sprites.append(sp)
        # champion icons: round, a ring in a team's colour
        self.icons = []
        for f in sorted(glob.glob(os.path.join(icons_dir or '', '*.png')))[:400]:
            from PIL import Image
            self.icons.append(np.asarray(Image.open(f).convert('RGB').resize((64, 64), Image.BILINEAR)))
        print('backgrounds', len(self.bg), 'sprites', len(self.sprites), 'icons', len(self.icons), flush=True)

    @staticmethod
    def cut(sq, ref):
        """What lies over an empty spot: (rgb, mask) where it differs from the ground, or None."""
        # the light differs from game to game and minute to minute: the ground scaled to the square's
        # (most of a square is ground)
        s = sq.astype(np.float32)
        k = np.median(lum(s)) / max(1.0, np.median(lum(ref)))
        diff = np.abs(s - ref * k).max(-1)
        # the fog's edge moves with the champions' sight: ground only lighter or darker (all colours
        # by the same factor) is no sprite
        ratio = (s + 4) / (ref + 4)
        shade = (ratio.max(-1) - ratio.min(-1) < 0.22) & (lum(ref) > 25)
        mask = (diff > 55) & ~shade
        # whole: a pixel counts with two neighbours that count (no lone noise)
        n = sum(np.roll(np.roll(mask, a, 0), b, 1) for a in (-1, 0, 1) for b in (-1, 0, 1))
        mask &= n >= 3
        # closed (no pinholes) – and small things only: skulls, pings, dots, path lines. Icons come
        # whole from Data Dragon (cut out here their faces get holes where they look like ground)
        from scipy.ndimage import binary_closing
        mask = binary_closing(mask, np.ones((3, 3), bool)) & (n >= 1)
        if mask.sum() < 12 or mask.sum() > 260:
            return None
        return sq.copy(), mask

    def icon(self):
        """A champion's icon as the minimap draws it: a round face, a ring blue / red."""
        r = self.rng
        rad = r.uniform(12.5, 16.5)
        face = self.icons[r.integers(len(self.icons))]
        n = int(np.ceil(rad * 2)) + 2
        # the face scaled into the circle (nearest is fine at this size)
        k = np.clip(((np.arange(n) + 0.5) / n * 64).astype(int), 0, 63)
        f = face[k][:, k].astype(np.float32)
        c = (n - 1) / 2
        yy, xx = np.mgrid[0:n, 0:n]
        d = np.hypot(xx - c, yy - c)
        ring = [(60, 160, 235), (230, 60, 50)][r.integers(2)] if r.random() < 0.95 else (240, 200, 70)
        w = r.uniform(1.3, 2.2)
        rgb = f.copy()
        rgb[d >= rad - w] = np.array(ring, np.float32) * r.uniform(0.85, 1.05)
        rgb[d >= rad - 0.4] *= 0.35
        return rgb.clip(0, 255).astype(np.uint8), d < rad

    def sample(self):
        r = self.rng
        i = r.integers(len(self.bg))
        p = self.bg[i].astype(np.float32)
        plus0, fog, _ = (bool(v) for v in self.bg_y[i])
        pm = plus_mask(self.bg[i]) & (np.hypot(XX - C, YY - C) < 9) if plus0 else np.zeros((BIG, BIG), bool)
        # the plus's pixels are in the net's middle square only
        cover = np.zeros((BIG, BIG), bool)
        k = r.random()
        n_things = 0 if k < 0.3 else 1 if k < 0.75 else 2 if k < 0.92 else 3
        for _ in range(n_things):
            kind = r.random()
            if kind < 0.45 and self.sprites:
                rgb, m = self.sprites[r.integers(len(self.sprites))]
                # moved: anywhere, more often near the spot
                dx, dy = (r.normal(0, 7, 2)).round().astype(int)
                rgb = np.roll(rgb, (dy, dx), (0, 1)); m = np.roll(m, (dy, dx), (0, 1))
                if r.random() < 0.5:
                    rgb = rgb[:, ::-1]; m = m[:, ::-1]
                p[m] = rgb[m]
                cover |= m
            elif kind < 0.85 and self.icons:
                rgb, m = self.icon()
                n = m.shape[0]
                x0, y0 = (r.normal(BIG / 2, 9, 2) - n / 2).round().astype(int)
                x0, y0 = int(np.clip(x0, 2 - n, BIG - 2)), int(np.clip(y0, 2 - n, BIG - 2))
                xs, ys = slice(max(0, x0), min(BIG, x0 + n)), slice(max(0, y0), min(BIG, y0 + n))
                sub_m = m[ys.start - y0:ys.stop - y0, xs.start - x0:xs.stop - x0]
                sub = rgb[ys.start - y0:ys.stop - y0, xs.start - x0:xs.stop - x0]
                region = p[ys, xs]
                region[sub_m] = sub[sub_m]
                cover[ys, xs] |= sub_m
            else:
                # the camera frame: a white line 1–2 px (or a corner)
                w = r.integers(1, 3)
                o = int(r.normal(BIG / 2, 8))
                col = np.array([235, 235, 235], np.float32) * r.uniform(0.9, 1.0)
                line = np.zeros((BIG, BIG), bool)
                if r.random() < 0.5:
                    line[max(0, o):max(0, o + w), :] = True
                else:
                    line[:, max(0, o):max(0, o + w)] = True
                p[line] = col
                cover |= line
        plus_seen = int((pm & ~cover).sum()) >= 3
        crop = np.zeros((BIG, BIG), bool); crop[OFF:OFF + NET, OFF:OFF + NET] = True
        # covered: the plus there and hidden, or no plus and most of where one could be under something
        if pm.sum() >= 8:
            covered = not plus_seen
        else:
            covered = (NEAR & cover).sum() > 0.45 * NEAR.sum()
        # something over the spot means sight there: no fog
        fog = fog and not covered
        # the fog over a free background only (something over the spot means sight)
        if n_things == 0 and not fog and r.random() < 0.25:
            f = r.uniform(0.35, 0.55)
            q = p * f
            q[pm] = p[pm] * r.uniform(0.75, 0.9)
            p, fog = q, True
        # another minimap size: smaller, back up (blurs like a small map); shifted up to 1.5 px
        if r.random() < 0.5:
            s = r.uniform(0.5, 0.95)
            p = self.rescale(p, s)
        # the spot is often a few pixels off (the map's place and size estimated): up to 5 px
        sx, sy = r.normal(0, 2.2, 2).clip(-5, 5)
        out = self.crop(p, sx, sy)
        out = out * r.uniform(0.9, 1.1) + r.normal(0, 3, out.shape)
        return (out.clip(0, 255) / 255).astype(np.float32), np.array([plus_seen, fog, covered], np.float32)

    @staticmethod
    def rescale(p, s):
        n = max(8, int(round(BIG * s)))
        k = (np.arange(n) + 0.5) * BIG / n - 0.5
        small = Gen.bilinear(p, k, k)
        back = (np.arange(BIG) + 0.5) * n / BIG - 0.5
        return Gen.bilinear(small, back, back)

    @staticmethod
    def bilinear(p, ys, xs):
        h, w = p.shape[:2]
        x0 = np.floor(xs).astype(int); y0 = np.floor(ys).astype(int)
        fx = (xs - x0)[None, :, None]; fy = (ys - y0)[:, None, None]
        cx = lambda v: np.clip(v, 0, w - 1); cy = lambda v: np.clip(v, 0, h - 1)
        a = p[cy(y0)[:, None], cx(x0)[None, :]]
        b = p[cy(y0)[:, None], cx(x0 + 1)[None, :]]
        c = p[cy(y0 + 1)[:, None], cx(x0)[None, :]]
        d = p[cy(y0 + 1)[:, None], cx(x0 + 1)[None, :]]
        top = a + (b - a) * fx
        bot = c + (d - c) * fx
        return top + (bot - top) * fy

    @staticmethod
    def crop(p, sx, sy):
        k = OFF + np.arange(NET, dtype=np.float32)
        return Gen.bilinear(p, k + sy, k + sx)
