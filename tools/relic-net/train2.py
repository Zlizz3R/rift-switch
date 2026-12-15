# Trains the detection's net on gen.py's squares (endless, exact labels) and tests it on squares
# labelled by hand (labels.json: { "<index in the data>": "P" | "C" | "PC"? … } – P the plus seen,
# C the spot covered, "" neither) and on a held-out recording against the rules. Writes the weights
# for src-tauri/src/relic_net.rs (same format as train.py).
#
#   python train2.py out.json data.npz [--test-rec 2] [--labels labels.json] [--steps 30000]
#                    [--channels 16,32,32] [--workers 20]
#
# The squares are made on the CPU's cores (worker processes), the net learns on the GPU if there is one.
import argparse, json, os, sys, time
import numpy as np
import torch
import torch.nn as nn
from train import Net

sys.path.insert(0, os.path.dirname(__file__))


class Stream(torch.utils.data.IterableDataset):
    def __init__(self, path, test_rec, batch, icons):
        self.path, self.test_rec, self.batch, self.icons = path, test_rec, batch, icons

    def __iter__(self):
        from gen import Gen
        info = torch.utils.data.get_worker_info()
        seed = 1000 + (info.id if info else 0) + int(time.time()) % 1000
        d = np.load(self.path)
        g = Gen(d, d['rec'] != self.test_rec, seed=seed, icons_dir=self.icons)
        while True:
            xs, ys = zip(*(g.sample() for _ in range(self.batch)))
            x = torch.from_numpy(np.stack(xs)).permute(0, 3, 1, 2).contiguous()
            yield x, torch.from_numpy(np.stack(ys))


def predict(net, x, dev):
    out = []
    with torch.no_grad():
        for i in range(0, len(x), 4096):
            xb = torch.from_numpy(x[i:i + 4096].astype(np.float32) / 255).permute(0, 3, 1, 2).to(dev)
            out.append(torch.sigmoid(net(xb)).cpu().numpy())
    return np.concatenate(out) if out else np.zeros((0, 3))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('out'); ap.add_argument('data')
    ap.add_argument('--test-rec', type=int, default=-1)
    ap.add_argument('--labels', default='')
    ap.add_argument('--steps', type=int, default=30000)
    ap.add_argument('--batch', type=int, default=512)
    ap.add_argument('--channels', default='16,32,32')
    ap.add_argument('--workers', type=int, default=20)
    ap.add_argument('--icons', default='work/icons')
    a = ap.parse_args()
    c = tuple(int(v) for v in a.channels.split(','))
    dev = 'cuda' if torch.cuda.is_available() else 'cpu'
    torch.manual_seed(1)
    net = Net(c).to(dev)
    opt = torch.optim.AdamW(net.parameters(), 3e-3, weight_decay=1e-4)
    sched = torch.optim.lr_scheduler.OneCycleLR(opt, 3e-3, total_steps=a.steps, pct_start=0.05)
    per = 64
    dl = torch.utils.data.DataLoader(Stream(a.data, a.test_rec, per, a.icons), batch_size=a.batch // per,
                                     num_workers=a.workers, persistent_workers=True, prefetch_factor=4)
    d = np.load(a.data)
    labels = json.load(open(a.labels)) if a.labels and os.path.exists(a.labels) else {}
    hand_i = np.array([int(k) for k in labels], int)
    hand_y = np.array([[('P' in v), ('C' in v)] for v in labels.values()], bool).reshape(-1, 2)
    t0 = time.time()
    run = 0.0
    it = iter(dl)
    for step in range(a.steps):
        xb, yb = next(it)
        xb = xb.reshape(-1, 3, 32, 32).to(dev, non_blocking=True)
        yb = yb.reshape(-1, 3).to(dev, non_blocking=True)
        loss = nn.functional.binary_cross_entropy_with_logits(net(xb), yb)
        opt.zero_grad(); loss.backward(); opt.step(); sched.step()
        run = 0.98 * run + 0.02 * loss.item()
        if step % 1000 == 0 or step == a.steps - 1:
            msg = f'step {step} loss {run:.4f} {time.time() - t0:.0f}s'
            if len(hand_i):
                net.eval()
                p = predict(net, d['x'][hand_i], dev) > 0.5
                net.train()
                msg += f' | hand: plus {np.mean(p[:, 0] == hand_y[:, 0]):.3f} covered {np.mean(p[:, 2] == hand_y[:, 1]):.3f}'
            print(msg, flush=True)
    net.eval()
    report = {}
    if len(hand_i):
        p = predict(net, d['x'][hand_i], dev) > 0.5
        r = d['y'][hand_i]
        report['hand'] = {
            'n': int(len(hand_i)),
            'net': [float(np.mean(p[:, 0] == hand_y[:, 0])), float(np.mean(p[:, 2] == hand_y[:, 1]))],
            'rules': [float(np.mean(r[:, 0] == hand_y[:, 0])), float(np.mean(r[:, 2] == hand_y[:, 1]))],
            # the costly mistake: a plus there called "nothing" (a timer started that is wrong)
            'net_missed_plus': int(((~p[:, 0]) & (~p[:, 2]) & hand_y[:, 0]).sum()),
            'rules_missed_plus': int(((~r[:, 0]) & (~r[:, 2]) & hand_y[:, 0]).sum()),
        }
        print('hand-labelled (plus, covered): net', np.round(report['hand']['net'], 4), 'rules', np.round(report['hand']['rules'], 4),
              '| plus called empty: net', report['hand']['net_missed_plus'], 'rules', report['hand']['rules_missed_plus'])
    if a.test_rec >= 0:
        sel = (d['rec'] == a.test_rec) & (d['spot'] < 4) & (d['map'] != 11)
        p = predict(net, d['x'][sel], dev) > 0.5
        r = d['y'][sel]
        free = ~r[:, 2]
        report['heldout_vs_rules'] = {
            'plus_where_free': float(np.mean(p[free, 0] == r[free, 0])),
            'fog_where_free': float(np.mean(p[free, 1] == r[free, 1])),
            'covered_share_net': float(p[:, 2].mean()), 'covered_share_rules': float(r[:, 2].mean()),
        }
        print('held-out recording against the rules:', report['heldout_vs_rules'])
    sd = {k: v.detach().cpu().numpy().astype(float) for k, v in net.state_dict().items()}
    probe = d['x'][0].astype(np.float32) / 255
    with torch.no_grad():
        pp = torch.sigmoid(net(torch.tensor(probe).permute(2, 0, 1)[None].to(dev)))[0].cpu().numpy()
    w = {
        'v': 1, 'half': 0.035, 'channels': list(c),
        'layers': [{'w': sd[f'{n}.weight'].ravel().round(6).tolist(), 'b': sd[f'{n}.bias'].round(6).tolist()} for n in ('c1', 'c2', 'c3', 'fc')],
        'probe': {'x': (probe * 255).round().astype(int).ravel().tolist(), 'p': pp.round(5).tolist()},
        'trained': {'gen': 'gen.py', 'steps': a.steps, 'batch': a.batch, 'report': report, 'data': os.path.basename(a.data)},
    }
    json.dump(w, open(a.out, 'w'))
    print('wrote', a.out, 'channels', c)


if __name__ == '__main__':
    main()
