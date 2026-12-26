#!/usr/bin/env python3
"""tbnet.py RECORDS.bin TABLEBASE_DIR N CPULIST NAME=ENGINE[@EvalFile] ... : how well does each net's evaluation know
the endings whose truth is known? (LongClock, 2026-12-18; measurement only: nothing here reaches training or the engine.)
N game positions with 3 to 5 pieces are drawn from RECORDS.bin (our own self-play), each with its Syzygy WDL value for
the side to move (wins and losses the fifty-move rule turns into draws count as draws). Each engine gives its depth-1
score (the static evaluation after its own quiescence). Printed per net: the error in winning chances against the
truth (1, 0.5, 0) at the net's best scale; how often a won position is scored above a drawn one (AUC), a drawn above
a lost one; the share of drawn positions scored beyond +/-100; the share of won positions scored under +100."""
import sys, math, threading
import numpy as np, chess, chess.engine, chess.syzygy
path, tbdir, n, cpus, specs = sys.argv[1], sys.argv[2], int(sys.argv[3]), [int(c) for c in sys.argv[4].split(",")], sys.argv[5:]
a = np.fromfile(path, dtype=np.uint8).reshape(-1, 32)
pieces = np.unpackbits(a[:, 0:8], axis=1).sum(1)
idx = np.flatnonzero(((a[:, 27] & 12) != 12) & (pieces <= 5) & (pieces >= 3))
rng = np.random.default_rng(1); idx = np.sort(rng.choice(idx, size=min(n, len(idx)), replace=False))
occ = a[:, 0:8].copy().view("<u8")[:, 0]; PIECE = "PNBRQKpnbrqk"
tb = chess.syzygy.open_tablebase(tbdir)
recs = []
for i in idx:
    b = chess.Board(None); bits, k = int(occ[i]), 0
    while bits:
        sq = (bits & -bits).bit_length() - 1
        b.set_piece_at(sq, chess.Piece.from_symbol(PIECE[(int(a[i, 8 + k // 2]) >> (4 * (k & 1))) & 15])); bits &= bits - 1; k += 1
    b.turn = chess.WHITE if (a[i, 27] & 1) == 0 else chess.BLACK
    if not b.is_valid() or b.is_game_over():
        continue
    try:
        w = tb.probe_wdl(b)
    except Exception:
        continue
    recs.append((b.fen(), 1.0 if w == 2 else 0.0 if w == -2 else 0.5))
truth = np.array([t for _, t in recs])
print(f"{len(recs)} positions with 3-5 pieces from {path.split('/')[-1]}: won {np.mean(truth == 1) * 100:.1f}%, drawn {np.mean(truth == .5) * 100:.1f}%, lost {np.mean(truth == 0) * 100:.1f}% (side to move)")
def run(cmd, net, part, out):
    e = chess.engine.SimpleEngine.popen_uci(cmd)
    if net:
        e.configure({"EvalFile": net})
    for j in part:
        info = e.analyse(chess.Board(recs[j][0]), chess.engine.Limit(depth=1))
        out[j] = info["score"].relative.score(mate_score=30000)
    e.quit()
def auc(hi, lo):
    if not len(hi) or not len(lo):
        return float("nan")
    allv = np.concatenate([hi, lo]); r = allv.argsort().argsort().astype(float) + 1
    # ties: average ranks
    _, inv, cnt = np.unique(allv, return_inverse=True, return_counts=True); s = np.zeros(len(cnt)); np.add.at(s, inv, r); r = (s / cnt)[inv]
    return (r[: len(hi)].sum() - len(hi) * (len(hi) + 1) / 2) / (len(hi) * len(lo))
print(f"{'net':22s} wp err %  won>drawn  drawn>lost  drawn beyond 100  won under 100")
for spec in specs:
    name, cmd = spec.split("=", 1); net = None
    if "@" in cmd:
        cmd, net = cmd.split("@", 1)
    out = [0] * len(recs); th = [threading.Thread(target=run, args=(cmd, net, range(c, len(recs), len(cpus)), out)) for c in range(len(cpus))]
    [t.start() for t in th]; [t.join() for t in th]
    s = np.clip(np.array(out, dtype=float), -3000, 3000)
    best = min(np.sqrt(np.mean((1 / (1 + np.exp(-s / k)) - truth) ** 2)) for k in np.geomspace(30, 1500, 80))
    print(f"{name:22s} {best * 100:7.3f}   {auc(s[truth == 1], s[truth == .5]):.4f}     {auc(s[truth == .5], s[truth == 0]):.4f}       {np.mean(np.abs(s[truth == .5]) > 100) * 100:5.1f}%          {np.mean(s[truth == 1] < 100) * 100:5.1f}%", flush=True)
