#!/usr/bin/env python3
"""How wrong are our labels where the truth is known? (LongClock, 2026-12-17)

For the game positions of a record file with at most 5 pieces: the Syzygy WDL value (wins and losses that the
fifty-move rule turns into draws count as draws) against the game's result and against the sign of the search
score. And per game: does the game's result equal the tablebase value of the first such position it reached?
Usage: tbcheck.py RECORDS.bin TABLEBASE_DIR [MAX_RECORDS]"""
import sys, collections
import numpy as np, chess, chess.syzygy

R = 32
path, tbdir = sys.argv[1], sys.argv[2]
limit = int(sys.argv[3]) if len(sys.argv) > 3 else 4_000_000
a = np.fromfile(path, dtype=np.uint8, count=limit * R).reshape(-1, R)
tb = chess.syzygy.open_tablebase(tbdir)
occ = a[:, 0:8].copy().view("<u8")[:, 0]
pieces = np.unpackbits(a[:, 0:8], axis=1).sum(1)
flags = a[:, 27]
ply = a[:, 30:32].copy().view("<u2")[:, 0]
score = a[:, 24:26].copy().view("<i2")[:, 0]
result = a[:, 26]                               # 0, 1, 2 for White
game_pos = (flags & 12) != 12                   # not a side position
PIECE = "PNBRQKpnbrqk"

def board(i):
    b = chess.Board(None)
    bits, k = int(occ[i]), 0
    while bits:
        sq = (bits & -bits).bit_length() - 1
        code = (int(a[i, 8 + k // 2]) >> (4 * (k & 1))) & 15
        b.set_piece_at(sq, chess.Piece.from_symbol(PIECE[code]))
        bits &= bits - 1; k += 1
    b.turn = chess.WHITE if (flags[i] & 1) == 0 else chess.BLACK
    return b

small = np.flatnonzero(game_pos & (pieces <= 5))
print(f"{len(a):,} records, {int(game_pos.sum()):,} game positions, {len(small):,} of them with at most 5 pieces "
      f"({100 * len(small) / max(game_pos.sum(), 1):.1f}%)")
# games: the ply counter falls back when a new game starts (side positions are skipped)
gp = np.flatnonzero(game_pos)
start = np.concatenate(([True], (ply[gp][1:] <= ply[gp][:-1]) | ((flags[gp][1:] & 12) == 8)))  # or at a leaf (leafstart)
game_id = np.cumsum(start) - 1
gid = dict(zip(gp.tolist(), game_id.tolist()))
conf = collections.Counter(); first = {}; bad_score = collections.Counter(); probed = 0
for i in small.tolist():
    b = board(i)
    try:
        w = tb.probe_wdl(b)
    except Exception:
        conf["no table or illegal"] += 1; continue
    probed += 1
    w = 1 if w == 2 else -1 if w == -2 else 0            # for the side to move, fifty-move rule applied
    white = w if b.turn == chess.WHITE else -w            # for White
    truth = white + 1                                     # 0, 1, 2 as the records store it
    conf[(truth, int(result[i]))] += 1
    s = int(score[i])
    kind = "win" if white > 0 else "loss" if white < 0 else "draw"
    bad_score[kind, "total"] += 1
    if white == 0 and abs(s) >= 100: bad_score[kind, "|score| >= 100"] += 1
    if white != 0 and s * white < 100: bad_score[kind, "score under 100 for the winner"] += 1
    if white != 0 and s * white <= 0: bad_score[kind, "score on the wrong side or zero"] += 1
    g = gid[i]
    if g not in first: first[g] = (truth, int(result[i]))
print(f"probed {probed:,}")
names = {0: "Black wins", 1: "draw", 2: "White wins"}
tot = sum(v for k, v in conf.items() if isinstance(k, tuple))
wrong = sum(v for k, v in conf.items() if isinstance(k, tuple) and k[0] != k[1])
print(f"positions whose game result differs from the tablebase: {wrong:,} of {tot:,} ({100 * wrong / max(tot, 1):.2f}%)")
for t in (0, 1, 2):
    row = [conf[(t, r)] for r in (0, 1, 2)]
    print(f"  tablebase {names[t]:10s}: game ended Black wins {row[0]:8,}  draw {row[1]:8,}  White wins {row[2]:8,}")
for k in sorted(bad_score): print("  score:", k, bad_score[k])
n_games = int(game_id.max()) + 1 if len(gp) else 0
gw = sum(1 for t, r in first.values() if t != r)
print(f"games: {n_games:,} in the sample; {len(first):,} reached at most 5 pieces ({100 * len(first) / max(n_games, 1):.1f}%); "
      f"in {gw:,} of those ({100 * gw / max(len(first), 1):.2f}%, {100 * gw / max(n_games, 1):.2f}% of all games) "
      f"the result differs from the tablebase value of the first such position")
