# A sheet of squares to look at (and label by hand): a grid, each square 4x bigger with its number.
#
#   python montage.py data.npz out.png <first> <count> [filter]   filter: occ | plus | clean | all | ids=a,b,c
#   python montage.py data.npz out.png ids:<file with one index per line>
import sys
import numpy as np
from PIL import Image, ImageDraw

d = np.load(sys.argv[1])
x, y = d['x'], d['y']
out = sys.argv[2]
if sys.argv[3].startswith('ids:'):
    idx = [int(v) for v in open(sys.argv[3][4:]).read().split()]
else:
    first, count = int(sys.argv[3]), int(sys.argv[4])
    f = sys.argv[5] if len(sys.argv) > 5 else 'all'
    keep = d['spot'] < 4
    if f == 'occ':
        keep &= y[:, 2]
    elif f == 'plus':
        keep &= y[:, 0]
    elif f == 'clean':
        keep &= ~y[:, 2]
    pool = np.flatnonzero(keep)
    rng = np.random.default_rng(5)
    rng.shuffle(pool)
    idx = pool[first:first + count]
K, COLS = 4, 10
rows = (len(idx) + COLS - 1) // COLS
W = 32 * K + 6
sheet = Image.new('RGB', (COLS * W, rows * (W + 12)), (20, 20, 20))
dr = ImageDraw.Draw(sheet)
for n, i in enumerate(idx):
    im = Image.fromarray(x[i]).resize((32 * K, 32 * K), Image.NEAREST)
    cx, cy = (n % COLS) * W + 3, (n // COLS) * (W + 12) + 12
    sheet.paste(im, (cx, cy))
    # the spot's middle: a small cross
    m = 16 * K
    dr.line([(cx + m - 4, cy + m), (cx + m + 4, cy + m)], fill=(255, 0, 255))
    dr.line([(cx + m, cy + m - 4), (cx + m, cy + m + 4)], fill=(255, 0, 255))
    lab = ''.join(c if v else '.' for c, v in zip('PFC', y[i]))
    dr.text((cx, cy - 11), f'{n}:{lab}', fill=(230, 230, 230))
sheet.save(out)
open(out + '.ids', 'w').write('\n'.join(str(int(i)) for i in idx))
print(out, len(idx))
