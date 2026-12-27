#!/usr/bin/env python3
"""passes.py FILE...: what foretells that a pass ends at once because the other side stands pat."""
import sys
import numpy as np

names = "depth left lead eval raw swing trend doubt men hung nhung blind noisy number heat_ply heat_two heat_opp heat_tab mean child pat cut nodes".split()
files = [np.loadtxt(f, dtype=np.int32) for f in sys.argv[1:]]
A = np.vstack(files)
game = np.concatenate([np.full(len(f), i) for i, f in enumerate(files)])
c = {n: A[:, i].astype(float) for i, n in enumerate(names)}
qs = c["left"] <= 0
once = c["nodes"] <= 1
print(f"{len(A)} passes sampled; straight to quiescence {100 * qs.mean():.1f}%; share of nodes below passes: those {100 * c['nodes'][qs].sum() / c['nodes'].sum():.1f}%")
for name, m in (("to quiescence", qs), ("deeper", ~qs)):
    print(f"  {name}: cut {100 * c['cut'][m].mean():.1f}%, other side stands pat at once {100 * c['pat'][m].mean():.1f}%, one node and no cut {100 * (once & (c['cut'] == 0))[m].mean():.1f}%, "
          f"known by the table {100 * (c['child'][m] == -32001).mean():.1f}%, nodes a pass {c['nodes'][m].mean():.2f}, when it cuts {c['nodes'][m & (c['cut'] == 1)].mean():.2f}, when not {c['nodes'][m & (c['cut'] == 0)].mean():.2f}")
print("\nby lead of the evaluation over beta: share of passes to quiescence, cut %, stands pat %, nodes")
edges = [-10**6, -40, -20, 0, 20, 40, 60, 80, 100, 130, 160, 200, 300, 10**6]
for lo, hi in zip(edges, edges[1:]):
    m = qs & (c["lead"] >= lo) & (c["lead"] < hi)
    if m.sum() > 50:
        print(f"  {lo:8d}: {100 * m.sum() / qs.sum():5.1f} {100 * c['cut'][m].mean():5.1f} {100 * c['pat'][m].mean():5.1f} {c['nodes'][m].mean():6.2f}")
print("\nby depth: share, cut %, pat %, nodes")
for d in range(3, 12):
    m = qs & (c["depth"] == d)
    if m.sum() > 50:
        print(f"  {d}: {100 * m.sum() / qs.sum():5.1f} {100 * c['cut'][m].mean():5.1f} {100 * c['pat'][m].mean():5.1f} {c['nodes'][m].mean():6.2f}")

known = c["child"] > -31000
heat = np.where(known, c["raw"] + c["child"], 0)
ok = qs & known & (c["lead"] < 900) & (np.abs(c["raw"]) < 3000)


def feats(which):
    X = [np.ones(len(A)), np.minimum(c["men"], 32) / 32]
    if "lead" in which:
        X += [np.clip(c["lead"], -100, 400) / 100, np.minimum(c["lead"], 0) / 100, np.maximum(c["lead"] - 100, 0) / 100, c["depth"] / 10]
    for h in ("heat_ply", "heat_two", "heat_opp", "heat_tab"):
        if h in which:
            has = c[h] != 9999
            X += [has.astype(float), np.where(has, np.clip(c[h], -100, 400), 0) / 100]
    if "mean" in which:
        X += [c["mean"] / 100]
    if "hung" in which:
        X += [np.minimum(c["hung"], 950) / 500, (c["hung"] > 0).astype(float), (c["nhung"] > 1).astype(float)]
    if "rest" in which:
        X += [np.clip(c["swing"], -200, 200) / 100, np.clip(c["trend"], -200, 200) / 100, c["doubt"] / 50, c["blind"], c["noisy"], np.minimum(c["number"], 16) / 16]
    return np.stack(X, 1)


rng = np.random.default_rng(1)
fold = np.array([i % 2 for i in range(len(files))])[game]
print("\nthe worth of being on move (raw + child's raw), foretold: error in cp, out of sample")
print(f"  its own spread {heat[ok].std():.1f}, mean {heat[ok].mean():.1f}")
sets = [["mean"], ["heat_tab"], ["heat_ply", "heat_two"], ["heat_ply", "heat_two", "heat_opp", "heat_tab", "mean"], ["hung"], ["heat_ply", "heat_two", "heat_opp", "heat_tab", "mean", "hung"], ["heat_ply", "heat_two", "heat_opp", "heat_tab", "mean", "hung", "rest"]]
for which in sets:
    X = feats(which)
    p = np.zeros(len(A))
    for k in (0, 1):
        a, b = ok & (fold == k), ok & (fold != k)
        w = np.linalg.lstsq(X[a], heat[a], rcond=None)[0]
        p[b] = X[b] @ w
    print(f"  {'+'.join(which):60s} {np.sqrt(np.mean((heat[ok] - p[ok]) ** 2)):.1f}")


def logistic(X, y, steps=30):
    w = np.zeros(X.shape[1])
    for _ in range(steps):
        q = 1 / (1 + np.exp(-np.clip(X @ w, -30, 30)))
        g, h = X.T @ (y - q), (X * (q * (1 - q) + 1e-9)[:, None]).T @ X + 1e-3 * np.eye(X.shape[1])
        s = np.linalg.solve(h, g)
        w += s
        if np.abs(s).max() < 1e-6:
            break
    return w


print("\nwhether the pass cuts, foretold; of the passes to quiescence left out in the order of the forecast: cuts lost %, their nodes saved %, stand pats spared %")
y = c["cut"]
base = -(y[qs].mean() * np.log(y[qs].mean()) + (1 - y[qs].mean()) * np.log(1 - y[qs].mean()))
for which in (["lead"], ["lead", "hung"], ["lead", "heat_ply", "heat_two", "heat_opp", "heat_tab", "mean"], ["lead", "heat_ply", "heat_two", "heat_opp", "heat_tab", "mean", "hung"], ["lead", "heat_ply", "heat_two", "heat_opp", "heat_tab", "mean", "hung", "rest"]):
    X = feats(which)
    p = np.zeros(len(A))
    for k in (0, 1):
        a, b = qs & (fold == k), qs & (fold != k)
        w = logistic(X[a], y[a])
        p[b] = 1 / (1 + np.exp(-np.clip(X[b] @ w, -30, 30)))
    q = np.clip(p[qs], 1e-6, 1 - 1e-6)
    loss = -np.mean(y[qs] * np.log(q) + (1 - y[qs]) * np.log(1 - q))
    order = np.argsort(p[qs])
    cy, cn, cp = (np.cumsum(v[qs][order]) for v in (y, c["nodes"], c["pat"]))
    out = []
    for share in (0.05, 0.1, 0.2, 0.3, 0.4, 0.5):
        i = int(share * len(order))
        out.append(f"{100 * share:.0f}%: {100 * cy[i] / cy[-1]:.1f} {100 * cn[i] / cn[-1]:.1f} {100 * cp[i] / cp[-1]:.1f} (p {p[qs][order[i]]:.3f})")
    print(f"  {'+'.join(which)}\n     uncertainty taken {100 * (1 - loss / base):.1f}%;  " + ";  ".join(out))
