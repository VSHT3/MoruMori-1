"""Idea C offline: a quiet-move policy read from the accumulator.

score(move) = (E_to[piece, to] + E_from[piece, from]) . (A h + a) + b_to + b_from
where h is the network's hidden layer (both views, side to move first,
clamped to [0, 1]), A is k x 1536 (k small: the cost per node is k * 1536
multiply-adds once, then k per move), squares and pieces relative to the
side to move. k = 0 is a plain piece-square table with no accumulator.

Trained by softmax over the legal quiet moves on either
  - the best-move sidecar of self-play data (`datagen ... moves`), or
  - the search logs' own `C` lines of threads 0-5 (quiet best moves of
    search nodes, the tree's own distribution);
measured on the `C` lines of threads 6-7: top-1 / top-3 hit rate of the
best quiet move among the quiets the picker orders by history (hash move
and killer excluded), by history, by the policy, and by history + alpha *
policy (alpha fitted on the training threads).

Usage: inventor_c.py NET LOG_GLOB DATA.bin [n_side n_log]
"""

import glob
import sys
from pathlib import Path

import chess
import numpy as np
import torch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from inventor_net import Net, features, parse  # noqa: E402

torch.set_num_threads(8)
MAXM = 96
FILES = "abcdefgh"


def sq(s):
    return FILES.index(s[0]) + 8 * (int(s[1]) - 1)


def move_index(board, stm, uci):
    """(piece*64 + to, piece*64 + from), relative to the side to move."""
    f, t = sq(uci[:2]), sq(uci[2:4])
    flip = 56 * stm
    p = board[f] % 6
    return p * 64 + (t ^ flip), p * 64 + (f ^ flip)


def read_logs(pattern, limit_train, limit_test):
    out = {"train": [], "test": []}
    for f in sorted(glob.glob(pattern)):
        t = int(f.rsplit(".", 1)[1])
        part = "train" if t < 6 else "test"
        lim = limit_train // 6 if part == "train" else limit_test // 2
        n = 0
        for line in open(f):
            if not line.startswith("C "):
                continue
            p = line.split()
            fen = " ".join(p[1:7])
            best, tt, killer = p[7], p[12], p[13]
            moves, hist = [], []
            if not line.endswith("\n"):
                continue  # cut off when the run was stopped
            for c in p[15:]:
                m, h = c.split(":")
                if m in (tt, killer):
                    continue
                moves.append(m)
                hist.append(int(h))
            if best not in moves or len(moves) < 2 or len(moves) > MAXM:
                continue
            out[part].append((fen, moves, hist, moves.index(best), int(p[10]), int(p[11])))
            n += 1
            if n >= lim:
                break
    return out


def record_fen(r):
    occ = int.from_bytes(r[0:8].tobytes(), "little")
    board = ["."] * 64
    i = 0
    for s in range(64):
        if occ >> s & 1:
            board[s] = "PNBRQKpnbrqk"[(r[8 + i // 2] >> (4 * (i & 1))) & 15]
            i += 1
    rows = []
    for rank in range(7, -1, -1):
        row, e = "", 0
        for file in range(8):
            c = board[rank * 8 + file]
            if c == ".":
                e += 1
            else:
                row += (str(e) if e else "") + c
                e = 0
        rows.append(row + (str(e) if e else ""))
    return "/".join(rows) + (" b" if r[27] & 1 else " w") + " - - 0 1"


def read_side(path, n, seed=3):
    """Quiet best moves from a datagen file and its .moves sidecar."""
    data = np.memmap(path, dtype=np.uint8, mode="r").reshape(-1, 32)
    mv = np.memmap(path + ".moves", dtype="<u2", mode="r")
    rng = np.random.default_rng(seed)
    idx = np.sort(rng.choice(len(data), size=n * 3, replace=False))
    out = []
    for i in idx:
        r = np.asarray(data[i])
        m = int(mv[i])
        if m >> 12 >= 4 or r[27] & 2:
            continue
        fen = record_fen(r)
        b = chess.Board(fen)
        uci = FILES[m & 7] + str((m & 63) // 8 + 1) + FILES[(m >> 6) & 7] + str((m >> 6 & 63) // 8 + 1)
        if b.is_check():
            continue
        quiets = [x.uci() for x in b.legal_moves if not b.is_capture(x) and x.promotion is None]
        # castling: the engine stores king-to-rook? keep as king two squares, as python-chess does
        if uci not in quiets or len(quiets) < 2 or len(quiets) > MAXM:
            continue
        out.append((fen, quiets, [0] * len(quiets), quiets.index(uci), 0, 0))
        if len(out) >= n:
            break
    return out


def tensors(net, items):
    fens = [it[0] for it in items]
    x, _, _ = features(net, fens)
    n = len(items)
    to = np.zeros((n, MAXM), dtype=np.int64)
    fr = np.zeros((n, MAXM), dtype=np.int64)
    hist = np.zeros((n, MAXM), dtype=np.float32)
    mask = np.zeros((n, MAXM), dtype=bool)
    tgt = np.zeros(n, dtype=np.int64)
    for i, (fen, moves, h, b, _, _) in enumerate(items):
        board, stm = parse(fen)
        for j, m in enumerate(moves):
            to[i, j], fr[i, j] = move_index(board, stm, m)
        hist[i, :len(moves)] = h
        mask[i, :len(moves)] = True
        tgt[i] = b
    return dict(x=torch.tensor(x), to=torch.tensor(to), fr=torch.tensor(fr),
                hist=torch.tensor(hist), mask=torch.tensor(mask), tgt=torch.tensor(tgt))


class Policy(torch.nn.Module):
    def __init__(self, k, n_in):
        super().__init__()
        self.k = k
        if k:
            self.a = torch.nn.Linear(n_in, k)
            self.e_to = torch.nn.Embedding(384, k)
            self.e_fr = torch.nn.Embedding(384, k)
            torch.nn.init.normal_(self.e_to.weight, std=0.1)
            torch.nn.init.normal_(self.e_fr.weight, std=0.1)
        self.b_to = torch.nn.Embedding(384, 1)
        self.b_fr = torch.nn.Embedding(384, 1)
        torch.nn.init.zeros_(self.b_to.weight)
        torch.nn.init.zeros_(self.b_fr.weight)

    def forward(self, x, to, fr):
        s = self.b_to(to)[..., 0] + self.b_fr(fr)[..., 0]
        if self.k:
            z = self.a(x)  # (B, k)
            s = s + ((self.e_to(to) + self.e_fr(fr)) * z[:, None, :]).sum(-1)
        return s


def fit(d, k, steps=2000, bs=2048):
    m = Policy(k, d["x"].shape[1])
    opt = torch.optim.Adam(m.parameters(), lr=3e-3, weight_decay=0)
    g = torch.Generator().manual_seed(k + 1)
    n = len(d["tgt"])
    for step in range(steps):
        i = torch.randint(0, n, (bs,), generator=g)
        s = m(d["x"][i], d["to"][i], d["fr"][i]).masked_fill(~d["mask"][i], -1e9)
        loss = torch.nn.functional.cross_entropy(s, d["tgt"][i])
        opt.zero_grad()
        loss.backward()
        opt.step()
        if step % 500 == 0:
            print(f"      k {k} step {step} loss {loss.item():.4f}", flush=True)
        if step == steps * 3 // 4:
            for gr in opt.param_groups:
                gr["lr"] = 1e-3
    return m


def scores(m, d):
    out = []
    with torch.no_grad():
        for s in range(0, len(d["tgt"]), 16384):
            sl = slice(s, s + 16384)
            out.append(m(d["x"][sl], d["to"][sl], d["fr"][sl]))
    return torch.cat(out)


def hits(score, d):
    """top-1 and top-3 hit rates; ties broken towards the earlier move (the picker's rule)."""
    n = score.shape[0]
    pos = torch.arange(MAXM, dtype=torch.float32)[None, :] * 1e-6
    s = score.double() - pos.double()  # earlier move wins ties
    s = s.masked_fill(~d["mask"], -1e18)
    rank = (s > s[torch.arange(n), d["tgt"]][:, None]).sum(1)
    return (rank < 1).float().mean().item(), (rank < 3).float().mean().item()


K = (0, 8, 32)


def main():
    net = Net(sys.argv[1])
    n_side = int(sys.argv[4]) if len(sys.argv) > 4 else 300000
    n_log = int(sys.argv[5]) if len(sys.argv) > 5 else 300000
    logs = read_logs(sys.argv[2], n_log, n_log // 2)
    print(f"log nodes: train {len(logs['train'])}, test {len(logs['test'])}", flush=True)
    side = read_side(sys.argv[3], n_side)
    print(f"sidecar positions with a quiet best move: {len(side)}", flush=True)
    def cached(name, items):
        path = Path(f"{name}.pt")
        if path.exists():
            return torch.load(path)
        d = tensors(net, items)
        torch.save(d, path)
        return d

    te = cached("t_test", logs["test"])
    tr_log = cached("t_train_log", logs["train"])
    tr_side = cached("t_train_side", side)
    nq = te["mask"].sum(1).float()
    print(f"test nodes: mean quiet moves {nq.mean():.1f}; random top-1 {(1 / nq).mean():.4f}")
    h1, h3 = hits(te["hist"], te)
    print(f"history (the picker's order): top-1 {h1:.4f}, top-3 {h3:.4f}")
    # history is in units up to ~4 * 16384; the policy in logits.
    for src, tr in (("sidecar", tr_side), ("search logs", tr_log)):
        for k in K:
            m = fit(tr, k)
            st = scores(m, te)
            p1, p3 = hits(st, te)
            sl = scores(m, tr_log)
            best = (0, 0.0)
            for alpha in (0, 10, 25, 50, 100, 175, 250, 500, 1000, 2000, 4000, 8000, 16000, 32000):
                h = hits(tr_log["hist"] + alpha * sl, tr_log)[0]
                if h > best[0]:
                    best = (h, alpha)
            c1, c3 = hits(te["hist"] + best[1] * st, te)
            print(f"{src:12s} k {k:2d}: policy top-1 {p1:.4f} top-3 {p3:.4f}; "
                  f"history + {best[1]:5d} * policy top-1 {c1:.4f} top-3 {c3:.4f}", flush=True)
            torch.save(m.state_dict(), f"c_{src.split()[0]}_k{k}.pt")


if __name__ == "__main__":
    main()
