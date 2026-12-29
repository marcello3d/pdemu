"""What each thing in the speed test cost on the Playdate and in the emulator, in cycles: compare.py REAL EMULATED"""
import sys
def read(f): return {p[1]: int(p[2]) * 164.5 / int(p[4]) for p in (l.split() for l in open(f)) if len(p) == 5 and p[0] == '@'}
a, b = map(read, sys.argv[1:3])
for k in a: print(f'{k:24}{a[k]:9.2f}{b.get(k, 0):9.2f}{"" if abs(a[k] - b.get(k, 0)) < max(.12, .1 * a[k]) else f"   x{b.get(k, 0) / a[k]:.2f}"}')
