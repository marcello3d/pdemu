"""The fine measurements beside the emulator's, by kind: fine.py REAL EMULATED [KIND ...]. Each: size,size,size:real cycles/how many times that the emulator takes."""
import re, sys
def read(f): return {p[1]: int(p[2]) * 164.5 / int(p[4]) for p in (l.split() for l in open(f)) if len(p) == 5 and p[0] == '@'}
a, b = map(read, sys.argv[1:3]); g = {}
for k in a:
    m = re.match(r'f_([a-z]+)_(\d+)_(\d+)_(\d+)$', k)
    if m and k in b: g.setdefault(m[1], []).append((int(m[2]), int(m[3]), int(m[4]), a[k], b[k]))
for k, v in g.items():
    if not sys.argv[3:] or k in sys.argv[3:]: print(k, f'(mean {100 * sum(abs(e / r - 1) for *_, r, e in v) / len(v):.0f}% off)'); print('  '.join(f'{x},{y},{z}:{r:.0f}/{e / r:.2f}' for x, y, z, r, e in v))
