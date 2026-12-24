"""Bad quiets tried before the first good one, by the rule that orders them: lab/count.py OUT"""
import glob, sys
import numpy as np
rows, game = [], []
for k, f in enumerate(sorted(glob.glob(sys.argv[1] + '.*.bin'))):
    a = np.fromfile(f, np.int16); a = a[:len(a) // 24 * 24].reshape(-1, 24); rows.append(a); game.append(np.full(len(a), k))
r = np.concatenate(rows); game = np.concatenate(game)
key = (r[:, 0].astype(np.uint16).astype(np.int64) | r[:, 1].astype(np.uint16).astype(np.int64) << 16) ^ game.astype(np.int64) << 32
new = np.r_[True, key[1:] != key[:-1]]; node = np.cumsum(new) - 1
keep = (r[:, 7] & 3) == 0  # neither hash move nor killer
r, node, game = r[keep], node[keep], game[keep]
n = node.max() + 1
good = r[:, 19] == 1
has = (np.bincount(node, good, n) > 0) & (np.bincount(node, ~good, n) > 0)
use = has[node]; r, node, good, game = r[use], node[use], good[use], game[use]
_, node = np.unique(node, return_inverse=True); n = node.max() + 1
gnode = np.zeros(n, int); gnode[node] = game
f = r.astype(np.float64)
main, pawn, one, two, four, orig, exact, fact = (f[:, i] for i in range(8, 16))
F, bonus = r[:, 16], 2 * f[:, 17]
base = (111 * main + 76 * pawn + 130 * one + 126 * two + 114 * four) / 128
def misses(s):
    top = np.full(n, -1e18); np.maximum.at(top, node[good], s[good])
    return np.bincount(node, ~good & (s > top[node]), n)
b = misses(base + bonus); G = game.max() + 1
sel = {'all': np.ones(n, bool)}
dep = np.zeros(n, int); dep[node] = r[:, 2]
cut = np.zeros(n, int); cut[node] = r[:, 3]
num = np.zeros(n, int); num[node] = r[:, 4]
flag = np.zeros(n, int); flag[node] = r[:, 5]
def show(name, s, w=None):
    d = misses(s) - b
    if w is not None: d = d[w]; g = gnode[w]
    else: g = gnode
    t = np.bincount(g, d, G); c = np.bincount(g, minlength=G); m = t.sum() / c.sum()
    se = np.sqrt(((t - m * c) ** 2).sum()) / c.sum()
    print(f'{name:44s} {m:+.3f} +/- {1.96 * se:.3f}  ({c.sum()} nodes)'); return m
print(f'{n} nodes, {len(np.unique(game))} files; today: {b.mean():.3f} bad quiets before the first good one, first good in {100 * (b == 0).mean():.1f}%')
spread = base.std(); print('spread of the sum', spread.round(), 'mean', base.mean().round(), '; entry used:', *(f'{k} {100 * (v != 0).mean():.0f}% sd {v.std():.0f}' for k, v in dict(main=main, pawn=pawn, one=one, two=two, four=four, origin=orig, exact=exact, fact=fact).items()))
for name, t in (('origin', orig), ('exact last move', exact), ('facts table', fact), ('one-ply twice (control)', one), ('two-ply twice (control)', two)):
    for w in (32, 64, 128, 192): show(f'+ {name} x {w}', base + bonus + w / 128 * t)
show('+ origin 128, same spread', (base + orig) * spread / (base + orig).std() + bonus)
show('+ origin 64, one 66', base - one * 64 / 128 + orig * 64 / 128 + bonus)
show('- one-ply', base - one * 130 / 128 + bonus)
show('- one-ply + origin', base - one * 130 / 128 + orig + bonus)
show('- pawn', base - pawn * 76 / 128 + bonus)
show('- pawn + origin', base - pawn * 76 / 128 + orig * 76 / 128 + bonus)
for name, w in (('depth 3-4', dep <= 4), ('depth 5-6', (dep > 4) & (dep < 7)), ('depth 7-9', dep > 6), ('cut nodes', cut == 1), ('all nodes', cut == 0)): show(f'+ origin 128, {name}', base + bonus + orig, w)
names = ['uses what it stopped guarding', 'hits the man that moved', 'was hit by it', 'guards what it hit', 'through the square it left', 'uncovered from there', 'goes to a freed square', 'guards what was uncovered']
rank_first = np.full(n, 1e18)
s0 = base + bonus
print('\nfact: share among good quiets, among bad; best single bonus on half the games, judged on the other half')
half = gnode % 2 == 0
for i, name in enumerate(names):
    x = (F >> i) & 1
    if x.sum() < 50: continue
    # Quiets of the same nodes, each node counting once.
    gs = np.bincount(node, good * x, n) / np.bincount(node, good, n); bs = np.bincount(node, ~good * x, n) / np.bincount(node, ~good, n)
    res = [(misses(s0 + v * x)[half].mean(), v) for v in (-8000, -4000, 2000, 4000, 8000, 12000, 16000)]
    v = min(res)[1]
    print(f'{name:32s} {100 * gs.mean():.1f}% {100 * bs.mean():.1f}%', end='  '); show(f'bonus {v}', s0 + v * x, ~half)
if len(sys.argv) > 2:
    x = np.stack([(F >> i) & 1 for i in range(8)]).astype(float)
    W = np.array([0.] * 8)
    grid = [0, 2000, 4000, 6000, 8000, 11000, 14000]
    for rnd in range(2):
        for i in (0, 1, 2, 3, 6):
            v = [misses(s0 + (W * (np.arange(8) != i)) @ x + g * x[i])[half].mean() for g in grid]; W[i] = grid[int(np.argmin(v))]
    print('\nfitted on half', W); show('all five fitted, other half', s0 + W @ x, ~half); show('... the fitting half', s0 + W @ x, half)
    A = np.array([5000, 5000, 8000, 8000, 0, 0, 0, 0.])
    show('5000, 5000, 8000, 8000', s0 + A @ x)
    show('half of that', s0 + A @ x / 2)
    show('one bonus of 6000 for any of the four', s0 + 6000 * (x[:4].max(0)))
    for w in (32, 64): show(f'... and the table x {w}', s0 + A @ x + w / 128 * fact); show(f'... half and the table x {w}', s0 + A @ x / 2 + w / 128 * fact)
    for w in (32, 48): show(f'table x {w}, main less by as much', s0 + w / 128 * (fact - main))
    show('sums x 0.8, bonuses as they are', .8 * base + bonus); show('sums x 0.6', .6 * base + bonus)
    show('sums x 0.8 and 5000...', .8 * base + bonus + A @ x)
    sys.exit()
print('\nwhat is known of the last move: how well today\'s order does behind it')
sp = np.zeros(n, int); sp[node] = r[:, 21]
for name, w in (('quiet', flag == 0), ('capture', flag & 1 == 1), ('it left check', flag & 2 == 2), ('first in its list', num == 1), ('2 to 5', (num > 1) & (num < 6)), ('6 to 15', (num > 5) & (num < 16)), ('16 and later', num > 15), ('spared 3 plies', sp >= 3072)):
    if w.sum() > 100: print(f'{name:20s} {w.sum():7d} nodes, {b[w].mean():.3f} bad first'); show('    + origin 128', s0 + orig, w); show('    one, two x 1.5', s0 + .5 * (one + two), w); show('    main x 1.5', s0 + .5 * main, w)
