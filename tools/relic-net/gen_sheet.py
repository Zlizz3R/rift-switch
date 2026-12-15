# A sheet of generated squares with their labels (P plus seen, F fog, C covered), to check the
# generator by eye:  python gen_sheet.py data.npz out.png [count]
import sys
import numpy as np
from PIL import Image, ImageDraw
from gen import Gen

d = np.load(sys.argv[1])
g = Gen(d, np.ones(len(d['x']), bool), seed=3, icons_dir='work/icons')
n = int(sys.argv[3]) if len(sys.argv) > 3 else 50
K, COLS = 4, 10
W = 32 * K + 6
rows = (n + COLS - 1) // COLS
sheet = Image.new('RGB', (COLS * W, rows * (W + 12)), (20, 20, 20))
dr = ImageDraw.Draw(sheet)
for i in range(n):
    x, y = g.sample()
    im = Image.fromarray((x * 255).round().astype(np.uint8)).resize((32 * K, 32 * K), Image.NEAREST)
    cx, cy = (i % COLS) * W + 3, (i // COLS) * (W + 12) + 12
    sheet.paste(im, (cx, cy))
    m = 16 * K
    dr.line([(cx + m - 4, cy + m), (cx + m + 4, cy + m)], fill=(255, 0, 255))
    dr.line([(cx + m, cy + m - 4), (cx + m, cy + m + 4)], fill=(255, 0, 255))
    dr.text((cx, cy - 11), f'{i}:' + ''.join(c if v else '.' for c, v in zip('PFC', y)), fill=(230, 230, 230))
sheet.save(sys.argv[2])
