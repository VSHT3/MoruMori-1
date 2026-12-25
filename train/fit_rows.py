#!/usr/bin/env python3
"""Rounds all input rows of a network together, so that a position's errors cancel.

    python3 train/fit_rows.py nets/x.pt nets/x.nnue data/a.bin [data/b.bin ...] --out nets/x-fit2.nnue \
        [--judge data/y.bin data/z.bin]

fit_inputs.py does the piece rows alone, in seconds, from how often two pieces
stand together. This one takes the threat and pawn-pair rows too, position by
position: every integer is one of the two beside its trained weight, and rows
take turns choosing the one that makes the squared error of the accumulators
smallest, given all the others. An error counts by how much the number it is
multiplied with is worth there. --pull keeps rows seen in few positions at
their nearest integer (the fit would learn those positions by heart). The input
biases take up what is left on average.

The layers after the rows stay as they are: they trained with their weights
already rounded, and choosing those again wins nothing (EXPERIMENTS.md,
"Rounding every layer together").

No training, no scores, the same format and speed. The CPU does it, about 20
minutes and 1 GB for a network 1,024 wide. The sums come nearer to the floats
than with fit_inputs.py, but the loss is the same within its margin. --judge measures the loss on files
that must not be among those of the fit.
"""
import argparse
import sys
import tempfile
import time
from pathlib import Path
from unittest.mock import MagicMock

import numpy as np
import torch

try:
    import triton  # noqa: F401
except ImportError:
    # threats.py holds the CUDA kernels as well; only its tables are needed.
    for name in ("triton", "triton.language", "triton.language.extra"):
        sys.modules[name] = MagicMock()
    torch.library.triton_op = lambda *a, **k: lambda f: f

import pawn_pairs as PP
import threats as TH
from fit_inputs import FEATURES, NOISY, RECORD

EMPTY, OUTSIDE = 12, 13
FINE_STEPS = 1 << 15
L2 = 32

# Per direction and square the next square, 64 beyond the edge.
STEP = np.full((8, 65), 64, np.int64)
for _d, (_df, _dr) in enumerate(TH.DIRS):
    for _s in range(64):
        _f, _r = (_s & 7) + _df, (_s >> 3) + _dr
        if 0 <= _f < 8 and 0 <= _r < 8:
            STEP[_d, _s] = _r * 8 + _f
LEAPS = TH._leaper_table().astype(np.int64)
# Whether piece code a on b is a threat, whichever the colours.
HITS = np.array([[v < 12 and v % 6 != TH.KING and TH.TARGETS[a % 6] >> (v % 6) & 1 == 1 for v in range(14)]
                 for a in range(12)])
KIND = np.array([TH.kind(a) for a in range(10)])
PAIR_BASE, BEFORE = np.array(TH.PAIR_BASE), np.array(TH.BEFORE)
# How many of a kind's targets from a square lie before another square.
PLACE = np.array([[[bin(TH.PATTERN[k][f] & ((1 << s) - 1)).count("1") for s in range(64)] for f in range(64)]
                  for k in range(len(TH.PATTERN))])


def records(path, n, rng):
    """n random quiet positions of a data file, none twice; fewer if it has no more."""
    data = np.memmap(path, dtype=np.uint8, mode="r")
    data = data[: len(data) // RECORD * RECORD].reshape(-1, RECORD)
    r = np.array(data[np.sort(rng.choice(len(data), min(len(data), 2 * n), replace=False))])
    r = r[(r[:, 27] & NOISY) == 0]
    return r[np.sort(rng.permutation(len(r))[:n])]


def lists(r, king_buckets, ranks):
    """Men and side to move of records, and per colour's view (piece features, starts, threats and pairs, starts)."""
    n = len(r)
    bits = np.unpackbits(r[:, :8], axis=1, bitorder="little")
    row, sq = np.nonzero(bits)
    nibbles = np.stack((r[:, 8:24] & 15, r[:, 8:24] >> 4), 2).reshape(n, 32)
    code = nibbles[row, np.cumsum(bits, 1, dtype=np.int64)[row, sq] - 1].astype(np.int64)
    board = np.full((n, 65), EMPTY, np.int8)
    board[:, 64] = OUTSIDE
    board[row, sq] = code

    found, kind = [], code % 6
    def add(rows, a, frm, to):
        on = board[rows, to]
        k = HITS[a, on]
        found.append((rows[k], a[k], frm[k], on[k], to[k]))
        return on == EMPTY
    for d in range(8):
        m = (kind == TH.QUEEN) | (kind == (TH.ROOK if d < 4 else TH.BISHOP))
        rows, a, frm = row[m], code[m], sq[m]
        to = STEP[d, frm]
        while len(rows):
            on = add(rows, a, frm, to)
            rows, a, frm, to = rows[on], a[on], frm[on], STEP[d, to[on]]
    for codes, columns in (((1, 7), range(8)), ((0,), (8, 9)), ((6,), (10, 11))):
        m = np.isin(code, codes)
        for c in columns:
            add(row[m], code[m], sq[m], LEAPS[sq[m], c])
    rows, a, frm, v, to = (np.concatenate(x).astype(np.int64) for x in zip(*found))

    pairs = []
    if ranks:
        m = (kind == TH.PAWN) & (sq >= 8) & (sq < 56)
        for dr in range(ranks + 1):
            for df in (1,) if dr == 0 else (-1, 0, 1):
                t = sq[m] + 8 * dr + df
                t = np.where(((sq[m] & 7) + df >= 0) & ((sq[m] & 7) + df < 8) & (t < 56), t, 64)
                on = board[row[m], t]
                k = (on == 0) | (on == 6)
                pairs.append((row[m][k], sq[m][k], t[k], code[m][k] // 6, on[k] // 6))
        p_row, p1, p2, c1, c2 = (np.concatenate(x).astype(np.int64) for x in zip(*pairs))
        number = np.array(PP.number_table(ranks))

    starts = lambda x: np.concatenate(([0], np.cumsum(np.bincount(x, minlength=n))))
    views = []
    for persp in (0, 1):
        king = r[:, 28 + persp].astype(np.int64) ^ (persp * 56)
        mirror = np.where(king & 7 >= 4, 7, 0)
        king ^= mirror
        flip = mirror ^ (persp * 56)
        bucket = king_buckets[(king >> 3) * 4 + (king & 7)]
        piece = bucket[row] * FEATURES + ((code // 6) ^ persp) * 384 + kind * 64 + (sq ^ flip[row])
        # threats.index
        va, vv = ((a // 6) ^ persp) * 5 + a % 6, ((v // 6) ^ persp) * 5 + v % 6
        f, s = frm ^ flip[rows], to ^ flip[rows]
        once = (a % 6 != v % 6) | (f < s)
        threat = (PAIR_BASE[va, vv] + BEFORE[KIND[va], f] + PLACE[KIND[va], f, s])[once]
        where = rows[once]
        if ranks:
            # pawn_pairs.index
            x, y, cx, cy = p1 ^ flip[p_row], p2 ^ flip[p_row], c1 ^ persp, c2 ^ persp
            pair = TH.FEATURES + 1 + number[x, y] + np.where(x < y, 2 * cx + cy, 2 * cy + cx)
            threat, where = np.concatenate((threat, pair)), np.concatenate((where, p_row))
        order = np.argsort(where, kind="stable")
        views.append((piece.astype(np.int32), starts(row), threat[order].astype(np.int32), starts(where)))
    return np.bincount(row, minlength=n), (r[:, 27] & 1).astype(bool), views


class Net:
    """The integers of a format 3 file, and where they are in it."""

    def __init__(self, path):
        self.raw = np.fromfile(path, np.uint8)
        word = self.raw[4:64].view("<u4").astype(np.int64)
        if self.raw[:4].tobytes() != b"MGNA" or word[0] != 3 or word[13] & 0xFF != 2 or word[13] & 0x7000:
            raise SystemExit(f"{path} is not a format 3 network with threat rows (without them: fit_inputs.py)")
        self.hidden, self.buckets, self.outputs = int(word[1]), int(word[2]), int(word[3] & 0xFFFF)
        self.l1, self.scale = int(word[3] >> 16) or 16, int(word[12])
        self.king_buckets = self.raw[20:52].astype(np.int64)
        self.k, self.fine = int(word[14]) or self.hidden, bool(word[13] & FINE_STEPS)
        self.ranks = (int(word[13] >> 9 & 7) or PP.ALL_RANKS) if word[13] >> 8 & 1 else 0
        self.at, self.parts = 64, {}
        rows = [self.take("ft_w", "i1", self.buckets * FEATURES, self.hidden), self.take("ft_b", "<i2", self.hidden)]
        self.heads = [dict(l1_w=self.take(f"l1_w{z}", "i1", self.l1, self.hidden), l1_b=self.take(f"l1_b{z}", "<i4", self.l1),
                           l2_w=self.take(f"l2_w{z}", "i1", L2, 2 * self.l1), l2_b=self.take(f"l2_b{z}", "<i4", L2),
                           l3_w=self.take(f"l3_w{z}", "<i2", L2), l3_b=self.take(f"l3_b{z}", "<i4", 1))
                      for z in range(self.outputs)]
        threats = [self.take("th_w", "i1", TH.FEATURES, self.k), torch.zeros(1, self.k)]
        if self.ranks:
            threats.append(self.take("pp_w", "i1", PP.features_count(self.ranks), self.k))
        assert self.at == len(self.raw), "the file has another length than its header says"
        self.rows, self.bias = [rows[0], torch.cat(threats)], rows[1]

    def take(self, name, kind, *shape):
        size = int(np.prod(shape)) * np.dtype(kind).itemsize
        self.parts[name] = (self.at, size, kind)
        self.at += size
        return torch.from_numpy(self.raw[self.at - size: self.at].view(kind).reshape(shape).astype(np.float32))

    def put(self, name, values):
        at, size, kind = self.parts[name]
        values = values.numpy()
        limits = np.iinfo(kind)
        assert (values == np.round(values)).all() and values.min() >= limits.min and values.max() <= limits.max, name
        self.raw[at: at + size] = np.frombuffer(values.astype(kind).tobytes(), np.uint8)

    def write(self, path):
        """The file again with these rows and input biases."""
        self.put("ft_w", self.rows[0])
        self.put("ft_b", self.bias)
        self.put("th_w", self.rows[1][: TH.FEATURES])
        if self.ranks:
            self.put("pp_w", self.rows[1][TH.FEATURES + 1:])
        # What the engine checks when it loads the file: no accumulator can leave 16 bits.
        top = lambda t, n: t.abs().topk(min(n, len(t)), dim=0).values.sum(0)
        reach = self.bias.abs() + top(self.rows[0], 32)
        reach[: self.k] += top(self.rows[1], TH.MAX_ACTIVE)
        assert reach.max() <= 32767, "the rows could overflow an accumulator"
        self.raw.tofile(path)


def trained(path, net):
    """The float weights in the integers' units: rows, input bias, heads, output scale."""
    state = torch.load(path, map_location="cpu", weights_only=True)
    rows = state["ft_w"][: net.buckets * FEATURES].view(net.buckets, FEATURES, net.hidden)
    if "ft_shared" in state:
        rows = rows + state["ft_shared"]
    rows, bias = [rows.reshape(-1, net.hidden) * 255, state["th_w"] * 255], state["ft_b"] * 255
    for mine, its in zip(rows + [bias], net.rows + [net.bias]):
        if mine.shape != its.shape or (its - (mine if mine is bias else mine.clamp(-127, 127))).abs().max() > 0.51:
            raise SystemExit("the rows of the .nnue are not those of the .pt, rounded")
    unit = dict(l1_w=64, l1_b=8128, l2_w=64, l2_b=8128, l3_w=1024, l3_b=127 * 1024)
    heads = [{k: (state[k].view(net.outputs, -1)[z] * u).view(net.heads[0][k].shape) for k, u in unit.items()}
             for z in range(net.outputs)]
    scale = 400 * 1024 * state["factor"].item()
    # A file scaled per piece-count group (scripts/phase_scale.py) has g times the output there.
    sizes = [(i["l3_w"] @ f["l3_w"] / (f["l3_w"] @ f["l3_w"])).item() * net.scale / scale for i, f in zip(net.heads, heads)]
    return rows, bias, heads, [scale * g for g in sizes]


def evaluate(r, net, rows, bias, heads, scales, exact):
    """Centipawns for the side to move, and the group, of records: as the engine counts (exact) or in floats."""
    out, group = np.empty(len(r)), np.empty(len(r), np.int64)
    bag = torch.nn.functional.embedding_bag
    s_in, s_out = (128, 8) if exact and net.fine else (1, 1)
    whole = (lambda x: torch.floor(x + 0.5)) if exact else (lambda x: x)
    for i in range(0, len(r), 8192):
        men, black, views = lists(r[i: i + 8192], net.king_buckets, net.ranks)
        products = []
        for piece, start, threat, t_start in views:
            acc = bag(torch.from_numpy(piece).long(), rows[0], torch.from_numpy(start[:-1]), mode="sum") + bias
            acc[:, : net.k] += bag(torch.from_numpy(threat).long(), rows[1], torch.from_numpy(t_start[:-1]), mode="sum")
            acc.clamp_(0, 255)
            x = acc[:, : net.hidden // 2] * acc[:, net.hidden // 2:]
            products.append(whole(x / 512) if exact else x * (127 / 65025))
        black = torch.from_numpy(black)[:, None]
        x = torch.cat((torch.where(black, products[1], products[0]), torch.where(black, products[0], products[1])), 1)
        z = np.minimum((men - 2) // 4, 7) if net.outputs == 8 else np.zeros(len(men), np.int64)
        for g in np.unique(z):
            m, h = z == g, heads[g]
            y1 = (x[torch.from_numpy(m)] @ h["l1_w"].T + h["l1_b"]).double()
            x2 = torch.cat((whole(y1 * y1 * s_in / 2 ** 19).clamp(max=127 * s_in), whole(y1 * s_in / 64).clamp(0, 127 * s_in)), 1)
            y2 = x2 @ h["l2_w"].double().T + s_in * h["l2_b"].double()
            o2 = whole(y2 * s_out / (64 * s_in)).clamp(0, 127 * s_out)
            total = o2 @ h["l3_w"].double() + s_out * (h["l3_b"].double() + 16 * y1[:, -1])
            total = total * scales[g] / (127 * s_out * 1024 * 1024)
            out[i: i + len(m)][m] = (torch.trunc(total) if exact else total).numpy()
        group[i: i + len(z)] = z
    return out, group


class Views:
    """Both views of records, turned round into files: for each feature the views that have it."""

    def __init__(self, r, net, folder, name):
        self.n, sizes = 2 * len(r), [len(t) for t in net.rows]
        paths, lengths = [Path(folder) / f"{name}{k}" for k in (0, 1)], [[], []]
        counts, files = [np.zeros(m + 1, np.int64) for m in sizes], [open(p, "wb") for p in paths]
        for i in range(0, len(r), 20000):
            for side, view in enumerate(lists(r[i: i + 20000], net.king_buckets, net.ranks)[2]):
                n = len(view[1]) - 1
                for k in (0, 1):
                    feature, start = view[2 * k], view[2 * k + 1]
                    number = np.repeat(np.arange(n, dtype=np.int32), np.diff(start)) + np.int32(2 * i + side * n)
                    np.stack((feature, number)).tofile(files[k])
                    lengths[k].append(len(feature))
                    counts[k][1:] += np.bincount(feature, minlength=sizes[k])
        self.start, self.views = [np.cumsum(c) for c in counts], []
        for k in (0, 1):
            files[k].close()
            source, at = np.memmap(paths[k], np.int32, "r"), 0
            out = np.memmap(f"{paths[k]}.by", np.int32, "w+", shape=(max(1, int(self.start[k][-1])),))
            free = self.start[k][:-1].copy()
            for n in lengths[k]:
                feature, number = source[at: at + n], source[at + n: at + 2 * n]
                at += 2 * n
                order = np.argsort(feature, kind="stable")
                seen, first, count = np.unique(feature[order], return_index=True, return_counts=True)
                out[np.repeat(free[seen] - first, count) + np.arange(n)] = number[order]
                free[seen] += count
            del source
            paths[k].unlink()
            self.views.append(out)

    def of(self, k, feature):
        return self.views[k][self.start[k][feature]: self.start[k][feature + 1]]

    def sums(self, rows, bias, cols):
        """These hidden numbers of every view."""
        acc = torch.zeros(self.n, cols.stop - cols.start) + bias[cols]
        for table, start, views in zip(rows, self.start, self.views):
            if cols.start >= table.shape[1]:
                continue
            # Threat rows may end within these columns.
            table, i = table[:, cols].contiguous(), 0
            part = acc[:, : table.shape[1]]
            while i < len(table):
                j = min(len(table), max(i + 1, int(np.searchsorted(start, start[i] + 400_000, "right")) - 1))
                if start[j] > start[i]:
                    times = torch.from_numpy(np.diff(start[i: j + 1]))
                    part.index_add_(0, torch.from_numpy(np.array(views[start[i]: start[j]])).long(),
                                    torch.repeat_interleave(table[i:j], times, dim=0))
                i = j
        return acc.numpy()


def fit(net, rows, bias, views, unseen, pull, sweeps, wide, seed):
    """Chooses net.rows and net.bias. Prints the squared error of a hidden number before and after."""
    half, began = net.hidden // 2, time.time()
    now, want = [t.numpy() for t in net.rows], [t.numpy() for t in rows]
    seen = [np.flatnonzero(np.diff(s) >= 4) for s in views.start]
    rng, total = np.random.default_rng(seed), np.zeros((2, 3))

    def errors(v, cols):
        """The error of each number, and what it counts: its partner squared, where it is not cut off."""
        exact = v.sums(rows, bias, cols)
        other = (cols.start + half) % net.hidden
        weight = np.clip(v.sums(rows, bias, slice(other, other + cols.stop - cols.start)), 0, 255) / 255
        weight *= weight
        weight *= (exact > -3) & (exact < 258)
        error = v.sums(net.rows, net.bias, cols)
        error -= exact
        return error, weight

    edges = sorted({0, net.k, half, net.hidden})
    for c, stop in [(c, min(c + wide, b)) for a, b in zip(edges, edges[1:]) for c in range(a, b, wide)]:
        cols = slice(c, stop)
        error, weight = errors(views, cols)
        ridge, before = pull * float(weight.mean()), [(e * e * w).sum() / w.sum() for e, w in [(error, weight)]]
        if unseen:
            before.append((lambda e, w: (e * e * w).sum() / w.sum())(*errors(unseen, cols)))
        parts = [(k, f) for k in (0, 1) if c < now[k].shape[1] for f in seen[k]]
        for _ in range(sweeps):
            for i in rng.permutation(len(parts)):
                k, f = parts[i]
                who, w, q = views.of(k, f), want[k][f, cols], now[k][f, cols]
                e, g = error[who], weight[who]
                s = g.sum(0)
                # The error of this row at which its positions' errors vanish on average, pulled to 0.
                best = (s * (q - w) - (g * e).sum(0)) / (s + ridge)
                low = np.floor(w).clip(-127, 127)
                high = (low + 1).clip(-127, 127)
                new = np.where(np.abs(low - w - best) <= np.abs(high - w - best), low, high)
                step = (new - q).astype(np.float32)
                if step.any():
                    error[who] = e + step
                    now[k][f, cols] = new
            shift = -np.round((weight * error).sum(0) / weight.sum(0).clip(1e-9))
            error += shift
            net.bias[cols] += torch.from_numpy(shift.astype(np.float32))
        after = [(error * error * weight).sum() / weight.sum()]
        if unseen:
            after.append((lambda e, w: (e * e * w).sum() / w.sum())(*errors(unseen, cols)))
        total[: len(before)] += [(b, a, 1) for b, a in zip(before, after)]
        say = [f"{b / n:.3f} -> {a / n:.3f}" for b, a, n in total if n]
        print(f"hidden numbers to {cols.stop}: squared error {say[0]}" + (f", on other games {say[1]}" if unseen else "")
              + f", {time.time() - began:.0f} s", flush=True)


def scores(r):
    score = r[:, 24:26].copy().view("<i2")[:, 0].astype(float)
    return np.where(r[:, 27] & 1, -score, score)


def compare(title, evals, score):
    """Squared error in expected score against the search's, each at its best output size, relative to the first."""
    print(f"{title}, {len(score):,} positions:")
    target, base = 1 / (1 + np.exp(-score / 400)), None
    for name, e in evals.items():
        loss = min(((1 / (1 + np.exp(-c * e / 400)) - target) ** 2 for c in np.arange(0.9, 1.4, 0.02)), key=lambda x: x.mean())
        base = loss if base is None else base
        d = (loss - base) / base.mean()
        print(f"  {name:28s} {d.mean():+.2%} +/- {1.96 * d.std() / len(d) ** 0.5:.2%}", flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("weights", type=Path, help="the trained network, .pt")
    ap.add_argument("net", type=Path, help="its .nnue, format 3 with threat rows")
    ap.add_argument("data", type=Path, nargs="+", help="training data of our own self-play (datagen)")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--judge", type=Path, nargs="*", default=[], help="other files of ours, to measure on")
    ap.add_argument("--positions", type=int, default=800_000, help="positions of the fit, from all files together")
    ap.add_argument("--judge-positions", type=int, default=400_000, help="positions from each file of --judge")
    ap.add_argument("--pull", type=float, default=4000, help="how many views the nearest integer counts for")
    ap.add_argument("--sweeps", type=int, default=2)
    ap.add_argument("--wide", type=int, default=16, help="hidden numbers at a time (memory)")
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    if {p.resolve() for p in args.judge} & {p.resolve() for p in args.data}:
        ap.error("a file of --judge is among those of the fit")

    net = Net(args.net)
    rows, bias, heads, scales = trained(args.weights, net)
    rng = np.random.default_rng(args.seed)
    pick = lambda paths, n: np.concatenate([records(p, n, rng) for p in paths])
    floats = lambda r: evaluate(r, net, rows, bias, heads, scales, False)[0]
    integers = lambda r: evaluate(r, net, net.rows, net.bias, net.heads, [net.scale] * net.outputs, True)[0]
    judged = [pick([p], args.judge_positions) for p in args.judge]
    evals = [{"as given": integers(r), "the trained floats": floats(r)} for r in judged]

    r = pick(args.data, args.positions // len(args.data))
    with tempfile.TemporaryDirectory(dir=args.out.parent) as folder:
        views = Views(r, net, folder, "fit")
        unseen = Views(np.concatenate([j[:20_000] for j in judged]), net, folder, "judge") if judged else None
        print(f"{len(r):,} positions, {sum((np.diff(s) > 0).sum() for s in views.start):,} rows seen", flush=True)
        fit(net, rows, bias, views, unseen, args.pull, args.sweeps, args.wide, args.seed)
    net.write(args.out)
    print(f"wrote {args.out}")
    for path, j, e in zip(args.judge, judged, evals):
        e["rows fitted"] = integers(j)
        compare(path.name, e, scores(j))
    if len(judged) > 1:
        compare("all", {k: np.concatenate([e[k] for e in evals]) for k in evals[0]}, np.concatenate([scores(j) for j in judged]))


if __name__ == "__main__":
    main()
