"""Idea B offline: learned late-move reductions.

Each `B` line of the engine's log is one late move at which the search
reduced, with its features and, for every depth dd = 1 .. new_depth, the
outcome of a null-window search of that move to depth dd: did it fail high
(beat alpha), and how many nodes it took. new_depth itself is the
unreduced search. For any reduction policy that picks dd < new_depth:

  re-search  when the reduced search fails high (the engine then searches
             again at new_depth, costing both),
  miss       when the reduced search fails low but the full one fails high
             (the move would have raised alpha and was dropped),
  cost       G^dd plus G^new_depth on a re-search, G an effective
             branching factor; or, with G = 0, the measured nodes: the
             searches ran shallow first, so the nodes of depth dd alone are
             mostly hash-table hits, but their sum over 1..dd is the cost of
             reaching depth dd by iterative deepening, cum(dd); a re-search
             then costs cum(new_depth).

The engine's formula (with offsets k added to r) traces one curve of
misses against cost; a model picking r per move to minimise predicted
cost + lambda * predicted misses traces another. Threads 0-5 train, 6-7
test. A miss deep in the tree loses a small subtree, one near the root a
large one, so misses are weighted by G^new_depth as well (miss_w); the
learned policy minimises cost + lambda * P(miss) * G^new_depth.
Usage: inventor_b.py LOG_GLOB [G]
"""

import glob
import sys

import numpy as np
import torch

torch.set_num_threads(8)
MAXD = 14
G = float(sys.argv[2]) if len(sys.argv) > 2 else 2.0


def load(pattern):
    feats, outcome, tid = [], [], []
    for f in sorted(glob.glob(pattern)):
        t = int(f.rsplit(".", 1)[1])
        for line in open(f):
            if not line.startswith("B "):
                continue
            p = line.split()
            nd = int(p[2])
            bar = p.index("|")
            cells = p[25:bar]
            if len(cells) != nd or nd < 2:
                continue
            fh = np.zeros(MAXD + 1, dtype=np.int8)
            nodes = np.zeros(MAXD + 1, dtype=np.int64)
            for c in cells:
                dd, a, n = (int(v) for v in c.split(":"))
                fh[dd], nodes[dd] = a, n
            feats.append([int(v) for v in p[1:19]])
            outcome.append((fh, nodes))
            tid.append(t)
    f = np.array(feats, dtype=np.int64)
    fh = np.stack([o[0] for o in outcome])
    nodes = np.stack([o[1] for o in outcome])
    return f, fh, nodes, np.array(tid)


# columns of the feature array
DEPTH, ND, TRIED, QUIET, HIST, IMP, CUT, PV, TTPV, GCHK, TTNOISY, CUTOFFS, MARGIN, INCHK, R, D, PLY, EXT = range(18)


def costs(nodes):
    """(N, MAXD+1) cost of a search to each depth."""
    if G == 0:
        return np.cumsum(nodes, axis=1).astype(np.float64)
    return np.broadcast_to(G ** np.arange(MAXD + 1, dtype=np.float64), nodes.shape)


def outcomes(nd, fh, nodes, dd):
    """research, miss, cost for each record at search depth dd (array)."""
    i = np.arange(len(nd))
    c = costs(nodes)
    red = dd < nd
    fr = fh[i, dd].astype(bool)
    full = fh[i, nd].astype(bool)
    research = red & fr
    miss = red & ~fr & full
    cost = c[i, dd] + np.where(research, c[i, nd], 0.0) if G else np.where(research, c[i, nd], c[i, dd])
    return research, miss, cost


def inputs(f):
    margin = np.where(f[:, INCHK] == 1, 0, np.clip(f[:, MARGIN], -1000, 1000)) / 200.0
    cols = [
        f[:, DEPTH] / 10.0, f[:, ND] / 10.0, np.log(f[:, TRIED]), f[:, QUIET], f[:, HIST] / 8000.0,
        f[:, IMP], f[:, CUT], f[:, PV], f[:, TTPV], f[:, GCHK], f[:, TTNOISY], f[:, CUTOFFS],
        margin, f[:, INCHK], f[:, EXT], f[:, R] / 4.0, np.log(f[:, DEPTH]) * np.log(f[:, TRIED]),
    ]
    return np.stack(cols, axis=1).astype(np.float32)


class Model(torch.nn.Module):
    """For each candidate depth dd: P(fail high at dd), P(miss at dd)."""

    def __init__(self, n_in, hidden=32):
        super().__init__()
        self.body = torch.nn.Sequential(torch.nn.Linear(n_in, hidden), torch.nn.ReLU(),
                                        torch.nn.Linear(hidden, hidden), torch.nn.ReLU())
        self.fh = torch.nn.Linear(hidden, MAXD + 1)
        self.miss = torch.nn.Linear(hidden, MAXD + 1)
        self.cost = torch.nn.Linear(hidden, MAXD + 1)

    def forward(self, x):
        h = self.body(x)
        return self.fh(h), self.miss(h), self.cost(h)


def train(x, fh, nodes, nd, steps=3000):
    m = Model(x.shape[1])
    opt = torch.optim.Adam(m.parameters(), lr=3e-3)
    X = torch.tensor(x)
    FH = torch.tensor(fh, dtype=torch.float32)
    full = FH[torch.arange(len(FH)), torch.tensor(nd)]
    MISS = full[:, None] * (1 - FH)
    LC = torch.log1p(torch.tensor(costs(nodes), dtype=torch.float32))
    valid = (torch.arange(MAXD + 1)[None, :] >= 1) & (torch.arange(MAXD + 1)[None, :] <= torch.tensor(nd)[:, None])
    g = torch.Generator().manual_seed(1)
    for step in range(steps):
        i = torch.randint(0, len(X), (8192,), generator=g)
        lf, lc, lk = m(X[i])
        v = valid[i].float()
        bce = torch.nn.functional.binary_cross_entropy_with_logits(lf, FH[i], reduction="none")
        bm = torch.nn.functional.binary_cross_entropy_with_logits(lc, MISS[i], reduction="none")
        loss = ((bce + bm + 0.1 * (lk - LC[i]) ** 2) * v).sum() / v.sum()
        opt.zero_grad()
        loss.backward()
        opt.step()
        if step % 1000 == 0:
            print(f"    step {step} loss {loss.item():.4f}", flush=True)
    return m


def policy(m, x, nd, lam):
    """dd per record minimising predicted nodes + lambda * P(miss)."""
    with torch.no_grad():
        lf, lc, lk = m(torch.tensor(x))
        p = torch.sigmoid(lf).numpy()
        pm = torch.sigmoid(lc).numpy()
        c = np.broadcast_to(G ** np.arange(MAXD + 1, dtype=np.float64), p.shape) if G else np.expm1(lk.numpy().astype(np.float64))
    n = len(nd)
    i = np.arange(n)
    cfull = c[i, nd]
    best = nd.copy()
    best_v = cfull.copy()
    for dd in range(1, MAXD):
        ok = dd < nd
        pmiss = pm[:, dd]
        v = (c[:, dd] if G else c[:, dd] * (1 - p[:, dd])) + p[:, dd] * cfull + lam * pmiss * cfull
        take = ok & (v < best_v)
        best[take], best_v[take] = dd, v[take]
    return best


def report(name, nd, fh, nodes, dd):
    research, miss, cost = outcomes(nd, fh, nodes, dd)
    full = fh[np.arange(len(nd)), nd].astype(bool)
    w = costs(nodes)[np.arange(len(nd)), nd]
    return dict(name=name, research=research.mean(), miss=(miss * w).sum() / (full * w).sum(),
                miss_n=miss.sum() / max(full.sum(), 1), cost=cost.mean(), reduced=(dd < nd).mean())


def engine_terms(f):
    """Terms a learned formula may use, all cheap in the engine: the
    reduction table value, and the flags and numbers the formula sees."""
    x = np.log(f[:, DEPTH]) * np.log(np.minimum(f[:, TRIED], 63))
    quiet = f[:, QUIET] == 1
    table = np.where(quiet, (0.80 + x / 2.42).astype(np.int64), (0.28 + x / 3.35).astype(np.int64))
    margin = np.where(f[:, INCHK] == 1, 0, np.clip(f[:, MARGIN], -1000, 1000))
    cols = {
        "table": table, "quiet": f[:, QUIET], "not improving": 1 - f[:, IMP], "cut node": f[:, CUT],
        "pv node": f[:, PV], "tt pv": f[:, TTPV], "gives check": f[:, GCHK], "quiet after tt capture": f[:, TTNOISY],
        "cutoffs > 3": f[:, CUTOFFS], "history/1024": f[:, HIST] / 1024.0,
        "quiet*history/1024": f[:, QUIET] * f[:, HIST] / 1024.0, "margin/64": margin / 64.0, "in check": f[:, INCHK],
        "depth": f[:, DEPTH], "ln(move)": np.log(np.minimum(f[:, TRIED], 63)), "extension": f[:, EXT],
        "margin<0": (margin < 0).astype(np.int64), "margin/64 * quiet": margin / 64.0 * f[:, QUIET],
    }
    return list(cols), np.stack([np.asarray(v, dtype=np.float64) for v in cols.values()], 1)


def distil(f, dd, nd):
    """Least-squares linear formula for the policy's reduction nd - dd."""
    names, t = engine_terms(f)
    t1 = np.hstack([t, np.ones((len(t), 1))])
    w = np.linalg.lstsq(t1, (nd - dd).astype(np.float64), rcond=None)[0]
    return names + ["constant"], w


def apply_linear(f, w):
    _, t = engine_terms(f)
    r = np.floor(np.hstack([t, np.ones((len(t), 1))]) @ w + 0.5).astype(np.int64)
    return np.clip(f[:, ND] - r, 1, f[:, ND])


DELTAS = np.arange(-3, 4)


def cells(f):
    """Table cell of each event: few, coarse, cheap features."""
    nd = np.clip(f[:, ND], 2, 13) - 2                      # 12
    t = f[:, TRIED]
    mb = np.select([t <= 2, t <= 3, t <= 5, t <= 9, t <= 17], [0, 1, 2, 3, 4], 5)  # 6
    node = np.where(f[:, PV] == 1, 0, np.where(f[:, CUT] == 1, 1, 2))           # 3
    h = f[:, HIST]
    hb = np.select([h < -2000, h < 2000], [0, 1], 2)                            # 3
    return ((((nd * 6 + mb) * 3 + node) * 2 + f[:, QUIET]) * 2 + f[:, IMP]) * 3 + hb


N_CELLS = 12 * 6 * 3 * 2 * 2 * 3


def fit_table(f, fh, nodes, lam, min_count=30):
    """Per cell, the offset to the formula's r minimising measured cost + lambda * weighted misses."""
    nd = f[:, ND]
    c = cells(f)
    i = np.arange(len(f))
    cost = costs(nodes)
    w = cost[i, nd]
    score = np.zeros((N_CELLS, len(DELTAS)))
    for j, k in enumerate(DELTAS):
        dd = np.clip(nd - (f[:, R] + k), 1, nd)
        research, miss, cst = outcomes(nd, fh, nodes, dd)
        np.add.at(score[:, j], c, cst + lam * miss * w)
    count = np.bincount(c, minlength=N_CELLS)
    delta = DELTAS[score.argmin(1)]
    delta[count < min_count] = 0
    return delta


def apply_table(f, delta):
    return np.clip(f[:, ND] - (f[:, R] + delta[cells(f)]), 1, f[:, ND])


def main():
    f, fh, nodes, tid = load(sys.argv[1])
    nd = f[:, ND]
    print(f"events {len(f)} (new_depth >= 2); full-depth fail high {fh[np.arange(len(f)), nd].mean():.4f}")
    tr, te = tid < 6, tid >= 6
    x = inputs(f)
    mu, sd = x[tr].mean(0), x[tr].std(0) + 1e-6
    x = (x - mu) / sd
    m = train(x[tr], fh[tr], nodes[tr], nd[tr])
    rows = []
    fe = f[te]
    for k in range(-3, 6):
        r = fe[:, R] + k
        dd = np.clip(fe[:, ND] - r, 1, fe[:, ND])
        rows.append(report(f"formula r{k:+d}", nd[te], fh[te], nodes[te], dd))
    for lam in [2.0 ** e for e in np.arange(0, 18, 1.0)]:
        dd = policy(m, x[te], nd[te], lam)
        rows.append(report(f"learned lambda {lam:g}", nd[te], fh[te], nodes[te], dd))
    print(f"\ncost per move: G = {G}, relative to the formula's")
    print(f"{'policy':24s} {'reduced':>8s} {'re-search':>9s} {'miss_w':>8s} {'miss/fh':>8s} {'nodes':>9s}")
    c0 = [r for r in rows if r["name"] == "formula r+0"][0]["cost"]
    for r in rows:
        r["cost"] /= c0
    for r in rows:
        print(f"{r['name']:24s} {r['reduced']:8.4f} {r['research']:9.4f} {r['miss']:8.4f} {r['miss_n']:8.4f} {r['cost']:9.3f}")
    # equal miss rate: interpolate the learned curve at the formula's own miss rate (k = 0)
    form = [r for r in rows if r["name"].startswith("formula")]
    learn = sorted([r for r in rows if r["name"].startswith("learned")], key=lambda r: r["miss"])
    base = [r for r in form if r["name"] == "formula r+0"][0]
    ms = np.array([r["miss"] for r in learn])
    for key in ("research", "cost"):
        ys = np.array([r[key] for r in learn])
        print(f"at the formula's miss rate {base['miss']:.4f}: formula {key} {base[key]:.4f}, "
              f"learned {np.interp(base['miss'], ms, ys):.4f}")
    # Distil each learned policy into a linear formula of engine terms
    # (fitted on the training threads), then measure that formula exactly.
    print("\nlinear formula distilled from the learned policy (fitted on train, measured on test):")
    lin = []
    for lam in [2.0 ** e for e in np.arange(0, 18, 1.0)]:
        dd_tr = policy(m, x[tr], nd[tr], lam)
        names, w = distil(f[tr], dd_tr, nd[tr])
        dd = apply_linear(f[te], w)
        r = report(f"linear lambda {lam:g}", nd[te], fh[te], nodes[te], dd)
        r["cost"] /= c0
        r["w"] = w
        lin.append(r)
        print(f"{r['name']:24s} {r['reduced']:8.4f} {r['research']:9.4f} {r['miss']:8.4f} {r['miss_n']:8.4f} {r['cost']:9.3f}")
    lin.sort(key=lambda r: r["miss"])
    ms = np.array([r["miss"] for r in lin])
    for key in ("research", "cost"):
        ys = np.array([r[key] for r in lin])
        print(f"at the formula's miss rate {base['miss']:.4f}: formula {key} {base[key]:.4f}, "
              f"linear {np.interp(base['miss'], ms, ys):.4f}")
    near = min(lin, key=lambda r: abs(r["miss"] - base["miss"]))
    print(f"weights of {near['name']} (miss {near['miss']:.4f}, cost {near['cost']:.3f}):")
    for n, v in zip(names, near["w"]):
        print(f"    {n:24s} {v:+.4f}")
    np.save(f"b_linear_g{G}.npy", near["w"])
    # A lookup table of offsets to the formula, fitted per cell on the
    # training threads (no model), measured on the test threads.
    print("\nformula + table offset (cells: depth, move number, node type, quiet, improving, history):")
    tab = []
    for lam in [2.0 ** e for e in np.arange(0, 9, 0.5)]:
        delta = fit_table(f[tr], fh[tr], nodes[tr], lam)
        r = report(f"table lambda {lam:g}", nd[te], fh[te], nodes[te], apply_table(f[te], delta))
        r["cost"] /= c0
        r["delta"] = delta
        np.save(f"b_table_g{G}_lam{lam:.2f}.npy", delta)
        tab.append(r)
        print(f"{r['name']:24s} {r['reduced']:8.4f} {r['research']:9.4f} {r['miss']:8.4f} {r['miss_n']:8.4f} {r['cost']:9.3f}")
    tab.sort(key=lambda r: r["miss"])
    ms = np.array([r["miss"] for r in tab])
    for key in ("research", "cost"):
        ys = np.array([r[key] for r in tab])
        print(f"at the formula's miss rate {base['miss']:.4f}: formula {key} {base[key]:.4f}, "
              f"table {np.interp(base['miss'], ms, ys):.4f}")
    near = min(tab, key=lambda r: abs(r["miss"] - base["miss"]))
    np.save(f"b_table_g{G}.npy", near["delta"])
    print(f"saved {near['name']}: offsets used {np.unique(near['delta'], return_counts=True)}")
    torch.save({"model": m.state_dict(), "mu": mu, "sd": sd}, f"b_model_g{G}.pt")


if __name__ == "__main__":
    main()
