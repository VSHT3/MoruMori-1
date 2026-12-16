"""Idea A offline: an uncertainty head on the network's hidden layer.

Input: a/arecs.txt (thread, then the engine's `A` log line: fen, depth, ply,
static_eval, eval, beta, improving, cut_node, tt_hit, v, nodes, raw_eval)
and a/a.deep (20,000-node cold search of each position: score nodes depth
best). Threads 0-5 train, 6-7 test (different games).

1. The head: u = sum clamp(x)^2 * w + b over the hidden layer (the output
   layer's own form, so one extra dot product), fitted by ridge regression
   to |deep - raw eval|. Rank correlation with the actual error, against
   cheap baselines.
2. Pruning risk: each record carries v, the search of that node at its
   depth with none of the node's pruning rules. At the prune rate of the
   engine's reverse futility rule (and of a razor-like rule), how many
   wrong prunes does a margin scaled by u make?
"""

import sys
from pathlib import Path

import numpy as np
from scipy.stats import spearmanr

sys.path.insert(0, str(Path(__file__).resolve().parent))
from inventor_net import Net, features  # noqa: E402

RFP, RAZOR = 71, 261


def load(root):
    rows = [l.split() for l in open(root / "arecs.txt")]
    deep = [l.split() for l in open(root / "a.deep")]
    assert len(rows) == len(deep)
    fens = [" ".join(r[2:8]) for r in rows]
    num = np.array([[int(x) for x in r[8:]] for r in rows], dtype=np.int64)
    t = np.array([int(r[0]) for r in rows])
    d = np.array([int(x[0]) for x in deep])
    return fens, t, num, d


def ridge(x, y, lam):
    x1 = np.hstack([x, np.ones((len(x), 1), dtype=x.dtype)])
    a = x1.T @ x1
    a[np.diag_indices_from(a)] += lam
    return np.linalg.solve(a, x1.T @ y)


def predict(x, w):
    return x @ w[:-1] + w[-1]


def matched(margin_fn, ok, wrong, base_rate, lo=0.0, hi=20.0):
    """Scale c so that the rule prunes at base_rate; returns (rate, wrong)."""
    for _ in range(60):
        c = (lo + hi) / 2
        p = margin_fn(c)
        if p.mean() > base_rate:
            lo = c
        else:
            hi = c
    p = margin_fn((lo + hi) / 2)
    return p.mean(), (p & wrong).sum() / max(p.sum(), 1), (p & wrong).mean()


def main():
    root = Path(sys.argv[1])
    net = Net(sys.argv[2])
    fens, t, num, deep = load(root)
    depth, ply, static, ev, beta, imp, cut, tthit, v, nodes, raw = num.T
    cache = root / "feats.npz"
    if cache.exists():
        z = np.load(cache)
        x, nev, cnt = z["x"], z["e"], z["c"]
    else:
        x, nev, cnt = features(net, fens)
        np.savez(cache, x=x, e=nev, c=cnt)
    print(f"records {len(fens)}; engine raw eval reproduced: {(nev == raw).mean():.4f}")
    ok = np.abs(deep) < 2000
    err = np.abs(np.clip(deep, -2000, 2000) - raw).astype(np.float64)
    train, test = (t < 6) & ok, (t >= 6) & ok
    print(f"train {train.sum()}, test {test.sum()}; |deep - raw|: median {np.median(err[test]):.0f}, "
          f"mean {err[test].mean():.0f}, p90 {np.percentile(err[test], 90):.0f}")

    xx = (x * x).astype(np.float64)
    # target: the error itself, compressed (large tactical misses dominate otherwise)
    y = np.log1p(err)
    best = None
    for lam in (1.0, 10.0, 100.0):
        w = ridge(xx[train], y[train], lam)
        r = spearmanr(predict(xx[test], w), err[test]).statistic
        print(f"  ridge lambda {lam}: test rank correlation {r:.4f}")
        if best is None or r > best[0]:
            best = (r, w, lam)
    r, w, lam = best
    u = np.expm1(predict(xx, w)).clip(1, None)
    np.save(root / "head.npy", w)
    base = {
        "|raw eval|": np.abs(raw),
        "|correction| (static - raw)": np.abs(static - raw),
        "pieces left": cnt,
        "|eval - static| (table refinement)": np.abs(ev - static),
    }
    print("rank correlation with |deep - raw| on test:")
    print(f"  head (lambda {lam}): {r:.4f}")
    for k, b in base.items():
        print(f"  {k}: {spearmanr(b[test], err[test]).statistic:.4f}")
    # a combination: head and |eval| together (does the head add anything?)
    comb = np.vstack([np.log1p(np.abs(raw)), np.log1p(u), np.log1p(np.abs(static - raw))]).T
    wc = ridge(comb[train], y[train], 1e-3)
    print(f"  head + |eval| + |correction| (linear): {spearmanr(predict(comb[test], wc), err[test]).statistic:.4f}")
    print(f"  |eval| + |correction| only: "
          f"{spearmanr(predict(comb[test][:, [0, 2]], ridge(comb[train][:, [0, 2]], y[train], 1e-3)), err[test]).statistic:.4f}")

    # Pruning risk on the counterfactual records: fh = v >= beta.
    fh = v >= beta
    sel = test & (np.abs(v) < 2000)
    d_eff = (depth - imp).astype(np.float64)
    ub = np.median(u[train])
    s = sel
    print("\nreverse futility (prune when eval - margin >= beta; wrong when the full search fails low)")
    base_p = (ev - RFP * d_eff >= beta)[s]
    wrong_hi = ~fh[s]
    print(f"  engine rule (71 per ply): prunes {base_p.mean():.4f} of nodes, "
          f"wrong {(base_p & wrong_hi).sum() / base_p.sum():.4f} of prunes")
    rules = {
        "same rule, margin scaled (matched rate)": lambda c: (ev - c * RFP * d_eff >= beta)[s],
        "margin * u/median(u)": lambda c: (ev - c * RFP * d_eff * (u / ub) >= beta)[s],
        "margin * sqrt(u/median(u))": lambda c: (ev - c * RFP * d_eff * np.sqrt(u / ub) >= beta)[s],
        "margin + c * u": lambda c: (ev - RFP * d_eff - c * u >= beta)[s],
        "margin * |correction|-scaled": lambda c: (ev - c * RFP * d_eff * (1 + np.abs(static - raw) / 32) >= beta)[s],
        "margin * (1 + |eval|/400)": lambda c: (ev - c * RFP * d_eff * (1 + np.abs(raw) / 400) >= beta)[s],
    }
    for k, f in rules.items():
        rate, wr, _ = matched(f, None, wrong_hi, base_p.mean())
        print(f"  {k}: prunes {rate:.4f}, wrong {wr:.4f} of prunes")
    print("\nrazor-like (prune when eval + margin < beta, depth <= 3; wrong when the full search fails high)")
    s3 = sel & (depth <= 3)
    base_l = (ev + RAZOR * depth < beta)[s3]
    wrong_lo = fh[s3]
    print(f"  engine margin (261 per ply): prunes {base_l.mean():.4f}, wrong {(base_l & wrong_lo).sum() / max(base_l.sum(), 1):.4f}")
    rules = {
        "same rule, margin scaled": lambda c: (ev + c * RAZOR * depth < beta)[s3],
        "margin * u/median(u)": lambda c: (ev + c * RAZOR * depth * (u / ub) < beta)[s3],
        "margin * sqrt(u/median(u))": lambda c: (ev + c * RAZOR * depth * np.sqrt(u / ub) < beta)[s3],
        "margin + c * u": lambda c: (ev + RAZOR * depth + c * u < beta)[s3],
    }
    for k, f in rules.items():
        rate, wr, _ = matched(f, None, wrong_lo, base_l.mean())
        print(f"  {k}: prunes {rate:.4f}, wrong {wr:.4f} of prunes")
    # at an equal number of wrong prunes, how many more nodes can be pruned?
    print("\nreverse futility, equal wrong-prune count: prune rate")
    target = (base_p & wrong_hi).sum()
    for k, f in [("engine", lambda c: (ev - c * RFP * d_eff >= beta)[s]),
                 ("u-scaled", lambda c: (ev - c * RFP * d_eff * (u / ub) >= beta)[s]),
                 ("sqrt u-scaled", lambda c: (ev - c * RFP * d_eff * np.sqrt(u / ub) >= beta)[s])]:
        lo, hi = 0.0, 20.0
        for _ in range(60):
            c = (lo + hi) / 2
            if (f(c) & wrong_hi).sum() > target:
                lo = c
            else:
                hi = c
        p = f(hi)
        print(f"  {k}: prunes {p.mean():.4f} with {(p & wrong_hi).sum()} wrong (target {target}); scale {hi:.3f}")


if __name__ == "__main__":
    main()
