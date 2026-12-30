"""How far the emulator is from the real Playdate, in all: score.py EMULATED REAL [REAL ...]. Several runs of the real one count as their median, and show how much it differs from itself."""
import re, statistics as st, sys
def read(f): return {p[1]: int(p[2]) * 164.5 / int(p[4]) for p in (l.split() for l in open(f)) if len(p) == 5 and p[0] == '@' and 'nothing' not in p[1]}
e, *runs = map(read, sys.argv[1:]); real = {k: st.median(r[k] for r in runs if k in r) for k in runs[-1]}; off = {k: e[k] / v - 1 for k, v in real.items() if k in e and v > 0}
def say(name, l): l = sorted(map(abs, l)); print(f'{name:32}{len(l):5}  half within {100 * l[len(l) // 2]:3.0f}%   three in four within {100 * l[len(l) * 3 // 4]:3.0f}%   nine in ten within {100 * l[len(l) * 9 // 10]:3.0f}%')
say('the real one, from run to run', [r[k] / v - 1 for k, v in real.items() for r in runs if k in r and v > 0])
say('everything', off.values()); say('more than 1000 cycles', [o for k, o in off.items() if real[k] > 1000]); say('the first tests', [o for k, o in off.items() if k[:2] != 'f_'])
g = {}
for k, o in off.items(): g.setdefault(re.match(r'f_[a-z]+|[a-z]+', k)[0], []).append(o)
for k, l in g.items(): say('  ' + k, l)
print('\nPictures as games draw them, which no formula was fitted to:'); [print(f'  {k:16}{real[k] / 164500:7.2f} ms   emulated {e[k] / 164500:7.2f} ms  {100 * o:+4.0f}%') for k, o in off.items() if k[:6] == 'scene_']
