#!/usr/bin/env python3
"""How good is a cheap label? Offline answers about training data, in minutes.

A sample of recorded games is searched again (`MoruMori-1 relabel`) with a
large budget for a reference score and with the cheap budgets under study.
Every kind of training target the trainer can make from a cheap label (its
own score, look-ahead over the game, the game result mixed in) is then
compared with the reference in the trainer's own space, sigmoid(score / k),
against the nodes the label cost. That measures label noise per CPU second.
It does not see the variety of positions a cheaper budget buys (more games,
more openings), nor what a result or a side position teaches beyond its
score: those still need a match.

    # 1. a sample of whole games, contiguous slices spread over a file
    python train/labellab.py sample --data data/day/x.bin --out lab/sample.bin --records 190000 --slices 38
    # 2. labels (the network that made the file; slow cores only on a busy machine)
    for n in 20000 156 312 625 1250 2500; do
        MoruMori-1 relabel lab/sample.bin lab/n$n.bin nodes $n threads 8
    done
    # optional: the reference's own noise, the same budget searched cold
    MoruMori-1 relabel lab/sample.bin lab/ref2.bin nodes 20000 threads 8 count 10000 cold
    # 3. the tables
    python train/labellab.py report --sample lab/sample.bin --ref lab/n20000.bin \\
        --labels 156=lab/n156.bin 312=lab/n312.bin ... [--ref2 lab/ref2.bin]
    # 4. optional: put a data file's labels on the reference's scale (see Lab)
    python train/labellab.py calibrate --sample ... --ref ... --labels ... --game 312 --side 156 \
        --data data/x.bin --out data/x-cal.bin

Errors are mean squared differences in units of 1e-4 (the trainer's
held-out loss is of the same kind, about 33e-4 for today's networks).
"""

import argparse
import math
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from train import (EXPLORED_FLAG, NOISY_FLAG, RECORD, SCALE, SCAN,  # noqa: E402
                   beside_game, leaf_start, look_ahead, plies, read_records)

K = SCALE           # the trainer's --sigmoid-scale default
MAX_SCORE = 4000    # the trainer's --max-score default
DECAYS = (0.75, 0.85, 0.9, 0.95)
WDLS = (0.1, 0.25)
U = 1e4             # errors are printed in units of 1e-4


def scores(data):
    return data[:, 24:26].copy().view("<i2")[:, 0].astype(np.int32)


def game_starts(data):
    """Where games start, by the trainer's rule (src/relabel.rs uses the same)."""
    ply, side = plies(data), beside_game(data)
    start = np.zeros(len(data), dtype=bool)
    start[0] = True
    start[1:] = ~side[1:] & (side[:-1] | (ply[1:] <= ply[:-1])) | leaf_start(data)[1:]
    return np.flatnonzero(start)


def cmd_sample(args):
    rows = Path(args.data).stat().st_size // RECORD
    per = args.records // args.slices
    out, taken = [], 0
    for s in range(args.slices):
        first = rows * s // args.slices
        # As they stand, castling rights and all: `relabel` reads those in the sample.
        window = read_records(args.data, first, min(first + per * 2 + 4000, rows))
        starts = game_starts(window)
        a = starts[1] if len(starts) > 1 else 0          # the first whole game
        ends = starts[starts >= a + per]
        if len(ends) == 0:
            continue
        out.append(window[a: ends[0]])
        taken += ends[0] - a
    sample = np.concatenate(out)
    sample.tofile(args.out)
    side = beside_game(sample)
    print(f"{len(sample):,} records ({(~side).sum():,} game positions, {side.sum():,} beside), "
          f"{len(game_starts(sample)):,} games, {len(out)} slices of {args.data} ({rows:,} records)")


def side_file(path, n):
    s = np.fromfile(str(path) + ".side", dtype=np.uint8).reshape(-1, 8)
    assert len(s) == n, f"{path}.side has {len(s)} rows, expected {n}"
    nodes = s[:, 0:4].copy().view("<u4")[:, 0].astype(np.float64)
    ev = s[:, 4:6].copy().view("<i2")[:, 0].astype(np.int32)
    return nodes, ev, s[:, 6].astype(np.int32), s[:, 7] != 0


def sig(x):
    return 1 / (1 + np.exp(-np.asarray(x, dtype=np.float64) / K))


def load_records(path, sample, count=None):
    data = np.fromfile(path, dtype=np.uint8).reshape(-1, RECORD)
    n = len(sample) if count is None else count
    assert len(data) == n, f"{path}: {len(data)} records, expected {n}"
    rest = np.ones(RECORD, dtype=bool)
    rest[24:26] = False
    assert (data[:, rest] == sample[:n, rest]).all(), f"{path}: not a relabel of the sample"
    return scores(data)


CAL_BINS = 40


def fit_calibration(p_ref, t):
    """phi(p) = E[t | reference = p] on quantile bins of the reference, made
    increasing, with the ends pinned: (t points, reference points)."""
    q = np.quantile(p_ref, np.linspace(0, 1, CAL_BINS + 1))
    idx = np.clip(np.searchsorted(q, p_ref, side="right") - 1, 0, CAL_BINS - 1)
    cnt = np.maximum(np.bincount(idx, minlength=CAL_BINS), 1)
    px = np.bincount(idx, p_ref, CAL_BINS) / cnt
    ty = np.maximum.accumulate(np.bincount(idx, t, CAL_BINS) / cnt)
    return np.r_[0.0, ty, 1.0], np.r_[0.0, px, 1.0]


def calibrate(stm_score, curve):
    """A cheap label (side to move, cp) put on the reference's scale: phi^-1."""
    ty, px = curve
    p = np.clip(np.interp(sig(stm_score), ty, px), 1e-4, 1 - 1e-4)
    return np.clip(np.rint(K * np.log(p / (1 - p))), -32000, 32000).astype(np.int32)


class Lab:
    """The sample, its reference, its cheap labels, and the measures."""

    def __init__(self, args):
        d = self.sample = np.fromfile(args.sample, dtype=np.uint8).reshape(-1, RECORD)
        self.n = len(d)
        self.ply = plies(d)
        flags = d[:, 27]
        self.stm_sign = np.where((flags & 1) == 0, 1, -1)
        self.explored = (flags & EXPLORED_FLAG) != 0
        self.side, self.leaf = beside_game(d), leaf_start(d)
        self.quiet = (flags & NOISY_FLAG) == 0
        self.pieces = np.unpackbits(d[:, 0:8], axis=1).sum(1)
        res = d[:, 26].astype(np.float64) / 2
        self.result = np.where(self.stm_sign > 0, res, 1 - res)        # side to move
        self.ref = load_records(args.ref, d)
        self.ref_nodes, ev, _, _ = side_file(args.ref, self.n)
        self.eval = ev * self.stm_sign                                  # side to move
        self.labels, self.nodes = {}, {}
        for item in args.labels:
            name, path = item.split("=", 1)
            self.labels[name] = load_records(path, d)
            self.nodes[name] = side_file(path, self.n)[0]
        self.budgets = sorted(self.labels, key=int)
        self.ref2 = None
        if args.ref2:
            k = len(np.fromfile(args.ref2, dtype=np.uint8)) // RECORD
            self.ref2 = load_records(args.ref2, d, k)
        big = np.abs(self.ref) > MAX_SCORE
        for s in self.labels.values():
            big |= np.abs(s) > MAX_SCORE
        # The positions the trainer would train on: no capture pending, no
        # extreme score (under any of the labels, so all are compared on one set).
        self.mask = self.quiet & ~big
        self.p_ref = sig(self.ref * self.stm_sign)
        # Cells inside which a network could learn a systematic error:
        # reference value x material x game or side position.
        pbin = np.minimum((self.p_ref * 20).astype(int), 19)
        mbin = np.digitize(self.pieces, [10, 18, 26])
        self.cell = (pbin * 4 + mbin) * 2 + self.side
        st = self.stats(sig(self.eval))
        self.F = st["sys"] + st["noise"]   # the network's own error, order-relevant part
        # Every label also put on the reference's scale ("depth-calibrated"),
        # out of sample: the curve for one half of the slices is fitted on
        # the other half, separately for game and side positions.
        fold = (np.arange(self.n) // 5000) % 2
        for name in self.budgets:
            stm = self.labels[name] * self.stm_sign
            out = np.empty(self.n, dtype=np.int32)
            for kind in (False, True):
                for k in (0, 1):
                    fit = self.mask & (self.side == kind) & (fold != k)
                    curve = fit_calibration(self.p_ref[fit], sig(stm[fit]))
                    use = (self.side == kind) & (fold == k)
                    out[use] = calibrate(stm[use], curve)
            self.labels["c" + name] = out * self.stm_sign
            self.nodes["c" + name] = self.nodes[name]

    def target(self, label, decay=0.0, wdl=0.0):
        """The trainer's target for each record (winning chance, side to move)."""
        if decay:
            label = look_ahead(label.astype("<i2"), self.ply, self.explored, decay, K,
                               beside=self.side, leaf=self.leaf).astype(np.int32)
        p = sig(label * self.stm_sign)
        w = wdl * (~self.explored)
        return (1 - w) * p + w * self.result

    def stats(self, t, m=None):
        """Squared error against the reference (mse) and its parts.

        cal:   the mean error at each value of the reference (20 bins). A target
               that is a monotone function of the reference orders positions
               as the reference does, and the search only uses the order, so
               this part is reported but not counted against a label.
        sys:   the mean error of each cell (reference value x material x game
               or side position) beyond its bin's: a bias that differs between
               kinds of positions, which a network learns and which changes
               the order.
        noise: the rest, which averages out over many positions.
        Both means are corrected for the sampling noise they carry."""
        m = self.mask if m is None else m
        e, c = t[m] - self.p_ref[m], self.cell[m]
        n = max(len(e), 1)
        mse = float(np.mean(e * e))

        def moments(group, size):
            cnt = np.bincount(group, minlength=size).astype(np.float64)
            s1 = np.bincount(group, weights=e, minlength=size)
            s2 = np.bincount(group, weights=e * e, minlength=size)
            mean = s1 / np.maximum(cnt, 1)
            var = np.where(cnt >= 2, (s2 - cnt * mean ** 2) / np.maximum(cnt - 1, 1), 0.0)
            return cnt, mean, var

        bc, bm, bv = moments(c // 8, 20)
        cc, cm, cv = moments(c, 160)
        cal = float(np.sum(bc * bm ** 2 - bv) / n)
        parent = np.arange(160) // 8
        excess = cc * (cm - bm[parent]) ** 2 - cv * (1 - cc / np.maximum(bc[parent], 1))
        sys_ = float(np.sum(excess) / n)
        return {"mse": mse, "bias": float(e.mean()), "cal": cal, "sys": sys_, "noise": mse - cal - sys_}


class Setting:
    """One way of making training data: a label per record, what it cost,
    the trainer's target options, which records are made (`made`, the rest
    never existed) and which of those are kept for training (`keep`, the rest
    were paid for and thrown away)."""

    def __init__(self, lab, name, label, nodes, decay=0.9, wdl=0.1, made=None, keep=None):
        self.name = name
        made = lab.mask if made is None else lab.mask & made
        m = made if keep is None else made & keep
        st = lab.stats(lab.target(label, decay, wdl), m)
        self.mse, self.cal, self.sys, self.noise = st["mse"], st["cal"], st["sys"], st["noise"]
        self.cost = float(nodes[made].sum() / max(m.sum(), 1))

    def value_a(self, F):
        """Model A: positions per node over (label error + F), the label's
        error counted without the order-preserving part."""
        return 1 / (self.cost * (self.sys + self.noise + F))

    def error_b(self, F, B, wcal=0):
        """Model B: the network keeps the learned bias whole (sys, and cal
        if wcal is 1); noise and F shrink with the number of positions,
        B / cost."""
        return self.sys + wcal * self.cal + self.cost * (self.noise + F) / B


def table(head, rows):
    print("| " + " | ".join(head) + " |")
    print("|" + "---|" * len(head))
    for r in rows:
        print("| " + " | ".join(str(x) for x in r) + " |")
    print()


def f(x, d=1):
    return f"{x:.{d}f}"


def interval(x, y, F, wcal):
    """Values of B for which model B says x is better than y."""
    a = (x.sys + wcal * x.cal) - (y.sys + wcal * y.cal)
    b = y.cost * (y.noise + F) - x.cost * (x.noise + F)
    # x better iff a * B < b
    if a > 0:
        return (0.0, b / a) if b > 0 else None
    if a < 0:
        return (b / a, math.inf) if b < 0 else (0.0, math.inf)
    return (0.0, math.inf) if b > 0 else None


def cmd_report(args):
    lab = Lab(args)
    m, B_ = lab.mask, lab.budgets
    game = ~lab.side
    L, N = lab.labels, lab.nodes
    print(f"# labellab: {lab.n:,} records, {m.sum():,} compared ({(m & game).sum():,} game, "
          f"{(m & lab.side).sum():,} beside), reference {lab.ref_nodes[m].mean():.0f} nodes per record\n")
    F = lab.F
    print(f"- Network's static evaluation against the reference: {F * U:.1f} (sys + noise; F below)")
    if lab.ref2 is not None:
        k = len(lab.ref2)
        both = m[:k]
        e = sig(lab.ref2 * lab.stm_sign[:k])[both] - lab.p_ref[:k][both]
        print(f"- Reference against a second one made cold ({both.sum():,} records): {np.mean(e * e) * U:.1f}; "
              "the reference's own noise is at most this and sits in every error below")
    gm = m & game & ~lab.explored
    st = lab.stats(lab.result, gm)
    print(f"- Game result against the reference (game positions): {st['mse'] * U:.1f}, systematic {st['sys'] * U:.1f}")
    print(f"- Stored label (the production 625 search, with the real game history) against the relabel at 625: "
          f"{np.mean((sig(L['625'] * lab.stm_sign) - sig(scores(lab.sample) * lab.stm_sign))[m] ** 2) * U:.1f}\n")

    # 1. Every budget, every target.
    print("## Error against the reference (1e-4), all compared positions\n")
    print("mse = cal + sys + noise (see Lab.stats). 'cal': the mean error as a function of the reference's value "
          "alone, which keeps the order of positions and is not held against a label. 'sys': the bias that "
          "differs between kinds of positions (cells of reference value x material x game/side) beyond that, "
          "which a network learns. 'noise' is the rest, which averages out over many positions. 'bias' is the mean error in "
          "percentage points of winning chance. 'vs result' is the squared error against the game result on "
          "game positions. Labels named c<budget> are depth-calibrated: each cheap label mapped through the "
          "inverse of its budget's curve E[label | reference] (fitted on the other half of the sample), so that "
          "on average it says what the reference would.\n")
    variants = [("raw", 0.0, 0.0)] + [(f"la {d}", d, 0.0) for d in DECAYS] + \
               [(f"raw + wdl {w}", 0.0, w) for w in WDLS] + [(f"la 0.9 + wdl {w}", 0.9, w) for w in WDLS]
    rows = []
    for name in B_ + ["c" + b for b in B_] + ["stored"]:
        label = L[name] if name != "stored" else scores(lab.sample)
        cost = N[name if name != "stored" else "625"][m].mean()
        for vname, d, w in (variants if name[0] != "c" else variants[:1] + variants[3:4] + variants[5:6]):
            t = lab.target(label, d, w)
            s = lab.stats(t)
            rows.append([name, vname, f(cost, 0), f(s["mse"] * U), f(s["bias"] * 100, 2), f(s["cal"] * U, 2), f(s["sys"] * U, 2),
                         f(s["noise"] * U), f(np.mean((t[gm] - lab.result[gm]) ** 2) * U, 0)])
    table(["label", "target", "nodes", "mse", "bias (%)", "cal", "sys", "noise", "vs result"], rows)

    def S(name, g, s=None, decay=0.9, wdl=0.1, made=None, keep=None):
        s = s or g
        return Setting(lab, name, np.where(lab.side, L[s], L[g]), np.where(lab.side, N[s], N[g]), decay, wdl,
                       made, keep)

    # 2. Value models and the known results.
    print("## Value per CPU second\n")
    print("Model A (the simple one): a position is worth 1 / (label error + F), F the network's own error, "
          "and positions come at 1 / nodes: value = 1 / (nodes x (sys + noise + F)). Relative to 2500, game "
          "positions only (no side positions made), raw targets, no result mixed in.\n")
    floors = [0.0, 0.25, 0.5, 1.0, 2.0]
    rows = []
    gsets = {(b, v): S(f"{b} {v}", b, decay=d, wdl=0.0, made=game) for b in B_ for v, d in
             (("raw", 0.0), ("la 0.9", 0.9), ("la 0.95", 0.95))}
    base = gsets[("2500", "raw")] if "2500" in B_ else gsets[(B_[-1], "raw")]
    for (b, v), x in gsets.items():
        rows.append([b, v, f(x.cost, 0), f((x.sys + x.noise) * U)] + [f(x.value_a(fl * F) / base.value_a(fl * F), 2) for fl in floors])
    table(["budget", "target", "nodes", "sys + noise"] + [f"F = {fl:g} x net" for fl in floors], rows)

    print("Model B: the trained network's error = learned bias + (noise + F) x nodes / B. The learned bias "
          "stays whatever the amount of data: sys in model B0, sys + cal in B1 (if the search does care about "
          "the scale of the scores, not only their order). The rest shrinks with the number of positions, B / nodes. "
          "B (an effective node budget) is unknown; each known result says for which B the model agrees "
          "with it. Settings as in the match that measured it, trainer recipe (wdl 0.1).\n")
    known = []
    if all(b in B_ for b in ("625", "2500")):
        known.append(("625 beat 2500 by ~160 (no side positions, la 0.9, 256 wide, 68 min)",
                      S("625", "625", made=game), S("2500", "2500", made=game)))
    if all(b in B_ for b in ("625", "1250", "2500")):
        known.append(("1250+side 625 beat 2500+side 1250 by ~38 (la 0.9, 512 wide, one night)",
                      S("1250/625", "1250", "625"), S("2500/1250", "2500", "1250")))
    if all(b in B_ for b in ("156", "312", "625")):
        known.append(("312+side 156 beat 625+side 312 by 30 +/- 16 (la 0.9, 512 wide, 60 min)",
                      S("312/156", "312", "156"), S("625/312", "625", "312")))
    n_budget = len(known)
    if "2500" in B_:
        known.append(("la 0.9 beat raw by ~15-22 (2500-5000 nodes, no side positions)",
                      S("2500 la .9", "2500", made=game), S("2500 raw", "2500", decay=0.0, made=game)))
        known.append(("la 0.95 lost to la 0.9 (same data)",
                      S("2500 la .9", "2500", made=game), S("2500 la .95", "2500", decay=0.95, made=game)))
    models = {}
    for wcal, mname in ((0, "B0: cal not counted"), (1, "B1: cal counted")):
        rows, lo, hi, lo_b, hi_b = [], 0.0, math.inf, 0.0, math.inf
        for i, (text, x, y) in enumerate(known):
            iv = interval(x, y, F, wcal)
            a_ok = [x.value_a(fl * F) > y.value_a(fl * F) for fl in floors]
            rows.append([text, f((x.sys + wcal * x.cal) * U, 2) + " / " + f((y.sys + wcal * y.cal) * U, 2),
                         f(x.noise * U) + " / " + f(y.noise * U), f(x.cost, 0) + " / " + f(y.cost, 0),
                         "".join("y" if ok else "n" for ok in a_ok),
                         "never" if iv is None else f"{iv[0]:.3g} .. {iv[1]:.3g}"])
            iv = iv or (math.inf, 0.0)
            lo, hi = max(lo, iv[0]), min(hi, iv[1])
            if i < n_budget:
                lo_b, hi_b = max(lo_b, iv[0]), min(hi_b, iv[1])
        print(f"Model {mname}:\n")
        table(["known result (winner / loser)", "learned bias", "noise", "nodes",
               "model A agrees (F = 0 .. 2 x net)", "model B agrees for B in"], rows)
        if lo < hi:
            print(f"Every known result agrees with model {mname[:2]} for B in {lo:.3g} .. {hi:.3g}.\n")
            models[mname] = (wcal, lo, hi, "all known results")
        elif lo_b < hi_b:
            print(f"No B fits every known result; the three about budgets agree for B in {lo_b:.3g} .. {hi_b:.3g}.\n")
            models[mname] = (wcal, lo_b, hi_b, "the budget results only")
        else:
            print("No B fits even the budget results.\n")

    # 3. Predictions: mixes, adaptive budgets, filters.
    cands = []
    for g in B_:
        for s in B_:
            if int(s) <= int(g):
                for d in (0.0, 0.75, 0.85, 0.9, 0.95):
                    cands.append(S(f"game {g}, side {s}, la {d}", g, s, decay=d))
                for d in (0.0, 0.75):
                    cands.append(S(f"game {g}, side {s}, depth-calibrated, la {d}", "c" + g, "c" + s, decay=d))
    for lo_b in [b for b in ("156", "312") if b in B_]:
        g = np.abs(L[lo_b] * lab.stm_sign - lab.eval)
        for hi_b in [b for b in ("625", "1250", "2500") if b in B_]:
            for T in (50, 100, 200):
                up = g > T
                for d in (0.0, 0.9):
                    cands.append(Setting(lab, f"adaptive {lo_b} -> {hi_b} if gap > {T} ({up[m].mean() * 100:.0f}%), la {d}",
                                         np.where(up, L[hi_b], L[lo_b]), N[lo_b] + up * N[hi_b], d, 0.1))
    for b in [b for b in ("156", "312", "625") if b in B_]:
        g = np.abs(L[b] * lab.stm_sign - lab.eval)
        for T in (100, 200, 400):
            for d in (0.0, 0.9):
                cands.append(S(f"game {b}, side {b}, la {d}, drop gap > {T}", b, decay=d, keep=g <= T))
    prod = S("production: game 312, side 156, la 0.9", "312", "156")
    for mname, (wcal, lo, hi, basis) in models.items():
        # The ranges found are 0 .. hi (noise-bound) or lo .. inf; three points inside.
        Bs = [hi / 100, hi / 10, hi / 1.2] if lo == 0 else [lo * 1.2, lo * 10, lo * 100] if hi == math.inf \
            else [lo * 1.2, math.sqrt(lo * hi), hi / 1.2]
        print(f"## Predictions, model {mname} (B from {basis}; error relative to production = game 312, side 156, "
              "la 0.9, wdl 0.1; below 1 is better; best 30)\n")
        rows = []
        for x in cands:
            rows.append([x.name, f(x.cost, 0), f(x.cal * U, 2), f(x.sys * U, 2), f(x.noise * U)] +
                        [f(x.error_b(F, b, wcal) / prod.error_b(F, b, wcal), 3) for b in Bs] +
                        [f(x.value_a(F) / prod.value_a(F), 2)])
        rows.sort(key=lambda r: float(r[6]))
        table(["setting", "nodes", "cal", "sys", "noise"] + [f"B = {b:.3g}" for b in Bs] + ["model A, F = net"],
              rows[:30])

    # 4. Where the noise is.
    print("## Where the error is (raw labels, mse 1e-4; share of compared positions)\n")
    groups = [
        ("pieces", lab.pieces, [(2, 9), (10, 17), (18, 25), (26, 32)]),
        ("|ref| cp", np.abs(lab.ref), [(0, 50), (51, 150), (151, 400), (401, 1000), (1001, 4000)]),
        ("ply", lab.ply, [(0, 30), (31, 60), (61, 100), (101, 160), (161, 10000)]),
    ]
    raw = {b: lab.target(L[b]) for b in B_}
    la9 = lab.target(L["312"], 0.9) if "312" in L else None
    for gname, val, bins in groups:
        rows = []
        for lo_, hi_ in bins:
            sel = m & (val >= lo_) & (val <= hi_)
            if sel.sum() < 2:
                continue
            row = [f"{lo_}-{hi_} ({sel.mean() / m.mean() * 100:.0f}%)"]
            row += [f(lab.stats(raw[b], sel)["mse"] * U) for b in B_]
            row += [f(lab.stats(la9, sel)["mse"] * U) if la9 is not None else "",
                    f(lab.stats(sig(lab.eval), sel)["mse"] * U)]
            rows.append(row)
        table([gname] + B_ + ["312 la 0.9", "static eval"], rows)
    rows = []
    for nm, sel in (("game", m & game), ("beside", m & lab.side)):
        row = [f"{nm} ({sel.mean() / m.mean() * 100:.0f}%)"]
        row += [f(lab.stats(raw[b], sel)["mse"] * U) + f" / {N[b][sel].mean():.0f}" for b in B_]
        row += [f(lab.stats(la9, sel)["mse"] * U) if la9 is not None else "",
                f(lab.stats(sig(lab.eval), sel)["mse"] * U)]
        rows.append(row)
    print("Game and side positions (mse / nodes per record):\n")
    table(["kind"] + B_ + ["312 la 0.9", "static eval"], rows)

    print("## The gap |cheap label - static evaluation| (cp), known when the label is made\n")
    print("Cells: mse of each budget's raw label on the positions in the row's gap range.\n")
    for name in [b for b in ("156", "312", "625") if b in B_]:
        g = np.abs(L[name] * lab.stm_sign - lab.eval)
        rows = []
        for lo_, hi_ in [(0, 25), (26, 75), (76, 150), (151, 300), (301, 100000)]:
            sel = m & (g >= lo_) & (g <= hi_)
            if sel.sum() < 2:
                continue
            rows.append([f"{lo_}-{hi_} ({sel.mean() / m.mean() * 100:.0f}%)"] +
                        [f(lab.stats(raw[b], sel)["mse"] * U) for b in B_] +
                        [f(lab.stats(sig(lab.eval), sel)["mse"] * U)])
        print(f"Gap of the {name} label:\n")
        table(["gap"] + B_ + ["static eval"], rows)


def cmd_calibrate(args):
    """Fit the depth calibration on the sample and write a calibrated copy of a data file."""
    args.ref2 = None
    lab = Lab(args)
    curves = {}
    for kind, budget in ((False, args.game), (True, args.side)):
        stm = lab.labels[budget] * lab.stm_sign
        fit = lab.mask & (lab.side == kind)
        curves[kind] = fit_calibration(lab.p_ref[fit], sig(stm[fit]))
    print("cheap label (cp, side to move) -> depth-calibrated:")
    pts = np.array([-1600, -800, -400, -200, -100, -50, 0, 50, 100, 200, 400, 800, 1600])
    table(["label"] + [str(x) for x in pts],
          [[f"game ({args.game})"] + list(calibrate(pts, curves[False])),
           [f"side ({args.side})"] + list(calibrate(pts, curves[True]))])
    if not args.data:
        return
    rows = Path(args.data).stat().st_size // RECORD
    with open(args.out, "wb") as out:
        for first in range(0, rows, SCAN):
            d = read_records(args.data, first, min(first + SCAN, rows)).copy()
            sign = np.where((d[:, 27] & 1) == 0, 1, -1)
            side = beside_game(d)
            stm = scores(d) * sign
            new = np.where(side, calibrate(stm, curves[True]), calibrate(stm, curves[False])) * sign
            d[:, 24:26] = new.astype("<i2").view(np.uint8).reshape(-1, 2)
            out.write(d.tobytes())
    print(f"wrote {args.out}: {rows:,} records of {args.data} with depth-calibrated scores")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("sample", help="whole games in contiguous slices spread over a file")
    s.add_argument("--data", required=True)
    s.add_argument("--out", required=True)
    s.add_argument("--records", type=int, default=190_000)
    s.add_argument("--slices", type=int, default=38)
    r = sub.add_parser("report", help="the tables")
    r.add_argument("--sample", required=True)
    r.add_argument("--ref", required=True, help="the sample relabelled with the large budget")
    r.add_argument("--ref2", help="a second reference over the first records, for the reference's own noise")
    r.add_argument("--labels", nargs="+", required=True, metavar="BUDGET=FILE",
                   help="cheap relabels, named by their budget (156=lab/n156.bin ...)")
    c = sub.add_parser("calibrate", help="fit the depth calibration, optionally write a calibrated copy of a file")
    c.add_argument("--sample", required=True)
    c.add_argument("--ref", required=True)
    c.add_argument("--labels", nargs="+", required=True, metavar="BUDGET=FILE")
    c.add_argument("--game", required=True, help="budget the file's game positions were searched with")
    c.add_argument("--side", required=True, help="budget of its side positions")
    c.add_argument("--data", help="record file to calibrate")
    c.add_argument("--out", help="where the calibrated copy goes")
    args = ap.parse_args()
    {"sample": cmd_sample, "report": cmd_report, "calibrate": cmd_calibrate}[args.cmd](args)


if __name__ == "__main__":
    main()
