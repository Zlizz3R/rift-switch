# Trains the relic detection's tiny net (stage 2) on patches.py's squares plus synthetic ones, and
# writes its weights for src-tauri/src/relic_net.rs. Needs torch and numpy (no Pillow).
#
#   python train.py out.json test_rec_index data.npz [data.npz ...]
#
# The net answers three questions per square: the plus there (also only partly), the spot in the
# fog, something over the spot. The rules (relics.rs) still decide everything else – the net only
# replaces relic_eye.rs' per-picture look.
#
# Synthetic squares (the docs' main source): a real square with a champion-like disc put over it (a
# team ring blue / red / gold around a face cut from another square), the camera frame's white line,
# the fog's darkening; each with its exact label. The plus's own pixels are known from its colour,
# so "partly seen" is exact too.
import json, os, sys
import numpy as np
import torch
import torch.nn as nn

N = 32
rng = np.random.default_rng(7)


class Net(nn.Module):
    def __init__(s, c=(8, 16, 16)):
        super().__init__()
        s.c1 = nn.Conv2d(3, c[0], 3, padding=1)
        s.c2 = nn.Conv2d(c[0], c[1], 3, padding=1)
        s.c3 = nn.Conv2d(c[1], c[2], 3, padding=1)
        s.fc = nn.Linear(c[2], 3)

    def forward(s, x):
        x = torch.max_pool2d(torch.relu(s.c1(x)), 2)
        x = torch.max_pool2d(torch.relu(s.c2(x)), 2)
        x = torch.relu(s.c3(x)).mean((2, 3))
        return s.fc(x)


def plus_mask(p):
    """The plus's pixels in a square (RGB 0..1, N x N): its light green (relic_eye.rs' test)."""
    r, g, b = p[..., 0] * 255, p[..., 1] * 255, p[..., 2] * 255
    return (g > 150) & (g > r + 25) & (g > b + 50) & (r > 90)


YY, XX = np.mgrid[0:N, 0:N]


def synth(x, y, faces):
    """One synthetic square from a real one: (square, label [plus, fog, occ])."""
    p = x.astype(np.float32) / 255.0
    plus, fog, occ = (bool(v) for v in y)
    mask = plus_mask(p)
    k = rng.random()
    if k < 0.45 and not occ:
        # a champion's icon: a disc of radius ~ the icon's (0.035 of the map = half the square)
        rad = rng.uniform(13, 18)
        cx, cy = rng.uniform(-6, N + 6, 2)
        d = np.hypot(XX + 0.5 - cx, YY + 0.5 - cy)
        face = faces[rng.integers(len(faces))].astype(np.float32) / 255.0
        face = np.roll(face, rng.integers(N, size=2), (0, 1))
        ring = [(0.16, 0.55, 0.95), (0.9, 0.2, 0.2), (0.95, 0.85, 0.35), (0.3, 0.8, 0.95)][rng.integers(4)]
        inner = d < rad - 2.2
        rim = (d >= rad - 2.2) & (d < rad)
        p = p.copy()
        p[inner] = face[inner]
        p[rim] = np.array(ring, np.float32) * rng.uniform(0.8, 1.05)
        cover = d < rad
        # over the spot: its middle (the plus's ~ 9 px) under the disc
        occ = bool((cover & (np.hypot(XX + 0.5 - N / 2, YY + 0.5 - N / 2) < 6)).any())
        plus = plus and int((mask & ~cover).sum()) >= 3
    elif k < 0.6 and not occ:
        # the camera frame's white line, 1–2 px, near the middle
        p = p.copy()
        w = rng.integers(1, 3)
        o = rng.integers(N // 2 - 6, N // 2 + 6)
        if rng.random() < 0.5:
            p[o:o + w, :] = 0.97
        else:
            p[:, o:o + w] = 0.97
        occ = abs(o - N / 2) < 5
        plus = plus and int((mask & (p[..., 0] < 0.9)).sum()) >= 3
    elif k < 0.75 and not fog:
        # the fog: the ground darker, the plus a little
        f = rng.uniform(0.35, 0.5)
        q = p * f
        q[mask] = p[mask] * rng.uniform(0.75, 0.9)
        p, fog = q, True
    # light, noise
    p = np.clip(p * rng.uniform(0.92, 1.08) + rng.normal(0, 0.012, p.shape), 0, 1)
    return p, np.array([plus, fog, occ], np.float32)


def batches(X, Y, faces, n):
    idx = rng.integers(len(X), size=n)
    xs, ys = zip(*(synth(X[i], Y[i], faces) for i in idx))
    return (torch.tensor(np.stack(xs).astype(np.float32)).permute(0, 3, 1, 2), torch.tensor(np.stack(ys)))


def accuracy(net, x, y, dev):
    with torch.no_grad():
        p = torch.sigmoid(net(x.to(dev))).cpu().numpy()
    y = y.numpy() if hasattr(y, 'numpy') else y
    return [(np.round(p[:, k]) == y[:, k]).mean() for k in range(3)], p


def main():
    out, test_rec, files = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
    X, Y, R = [], [], []
    base = 0
    for f in files:
        d = np.load(f)
        X.append(d['x']); Y.append(d['y']); R.append(d['rec'] + base)
        base += len(d['names'])
    X, Y, R = np.concatenate(X), np.concatenate(Y), np.concatenate(R)
    train, test = R != test_rec, R == test_rec
    # faces: squares with nothing green (the minimap's own art and icons as textures)
    faces = X[train & ~Y[:, 0]]
    dev = 'cuda' if torch.cuda.is_available() else 'cpu'
    results = {}
    for c in [(4, 8, 8), (8, 16, 16), (12, 24, 24)]:
        torch.manual_seed(1)
        net = Net(c).to(dev)
        opt = torch.optim.Adam(net.parameters(), 3e-3)
        steps = 3000
        sched = torch.optim.lr_scheduler.CosineAnnealingLR(opt, steps)
        for step in range(steps):
            xb, yb = batches(X[train], Y[train], faces, 128)
            loss = nn.functional.binary_cross_entropy_with_logits(net(xb.to(dev)), yb.to(dev))
            opt.zero_grad(); loss.backward(); opt.step(); sched.step()
        net.eval()
        # the held-out recording, plain (labels: the rules) and synthetic (exact labels)
        xt = torch.tensor(X[test].astype(np.float32) / 255).permute(0, 3, 1, 2)
        real, _ = accuracy(net, xt, Y[test].astype(np.float32), dev)
        global rng
        keep = rng
        rng = np.random.default_rng(99)
        xs, ys = batches(X[test], Y[test], X[test & ~Y[:, 0]] if (test & ~Y[:, 0]).any() else faces, 4000)
        rng = keep
        syn, _ = accuracy(net, xs, ys, dev)
        params = sum(p.numel() for p in net.parameters())
        print(c, params, 'params; held-out real (plus fog occ):', np.round(real, 4), 'synthetic:', np.round(syn, 4))
        results[c] = (net.cpu(), real, syn, params)
    # the smallest that is within 0.5 points of the best on the synthetic test
    best = max(np.mean(r[2]) for r in results.values())
    c = min((k for k, r in results.items() if np.mean(r[2]) >= best - 0.005), key=lambda k: results[k][3])
    net = results[c][0]
    sd = {k: v.detach().numpy().astype(float) for k, v in net.state_dict().items()}
    # a check vector for relic_net.rs' test: one square and the net's three probabilities
    probe = X[test][0].astype(np.float32) / 255
    with torch.no_grad():
        pp = torch.sigmoid(net(torch.tensor(probe).permute(2, 0, 1)[None]))[0].numpy()
    w = {
        'v': 1, 'half': 0.035, 'channels': list(c),
        'layers': [{'w': sd[f'{n}.weight'].ravel().round(6).tolist(), 'b': sd[f'{n}.bias'].round(6).tolist()} for n in ('c1', 'c2', 'c3', 'fc')],
        'probe': {'x': (probe * 255).round().astype(int).ravel().tolist(), 'p': pp.round(5).tolist()},
        'trained': {'real': [round(float(v), 4) for v in results[c][1]], 'synthetic': [round(float(v), 4) for v in results[c][2]],
                    'patches': int(train.sum()), 'recordings': [os.path.basename(f) for f in files]},
    }
    json.dump(w, open(out, 'w'))
    print('wrote', out, 'channels', c)


if __name__ == '__main__':
    main()
