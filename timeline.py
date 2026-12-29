import sys
ev = []
for l in open(sys.argv[1]):
    if l.startswith('TRACE'):
        _, a, b, rest = l.rstrip('\n').split(' ', 3)
        ev.append((float(a), float(b), rest[:190]))
t0 = min(e[0] for e in ev if e[0] > 0)
for a, b, r in sorted(ev):
    print('%7.0f %7.0f %6.0f  %s' % (a - t0, b - t0, b - a, r))
