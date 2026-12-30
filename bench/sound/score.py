"""How far apart the emulator and the real Playdate are in making sound: score.py EMULATED REAL [REAL ...]. Cycles for each sample that everything together takes; of several runs the median."""
import statistics as st, sys
def read(f): return {p[1]: int(p[2]) * int(p[5]) / 10 for p in (l.split() for l in open(f)) if len(p) == 6 and p[0] == '@' and p[1] not in ('silent', 'channel_empty', 'synth_idle')}
e, *runs = map(read, sys.argv[1:]); real = {k: st.median(r[k] for r in runs if k in r) for k in runs[-1]}; off = {k: e[k] / v - 1 for k, v in real.items()}
for k, o in off.items(): print(f'{k:20}{real[k]:8.0f}{e[k]:8.0f}{100 * o:+6.0f}%')
l = sorted(map(abs, off.values())); print(f'{len(l)} tests, half within {100 * l[len(l) // 2]:.0f}%, nine in ten within {100 * l[len(l) * 9 // 10]:.0f}%, worst {100 * l[-1]:.0f}%')
