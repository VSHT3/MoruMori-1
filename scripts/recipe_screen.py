#!/usr/bin/env python3
"""Many options of the training recipe tried at once (a two-level screening design).

Nets come in pairs: the second has every option set the other way round, and
the two play each other. With s = +1 where the first net has an option and -1
where the second has it, the match reads  y = sum of s_j x effect_j + luck, so
every match tells something about every option, and what two options do only
together cancels. The columns come from a 16 x 16 Hadamard matrix, dealt anew
for every block of 16 pairs, so what three options do together hits another
option in each block.

    recipe_screen.py design OUT.tsv          the nets, their options and trainer arguments
    recipe_screen.py simulate                the design against one option at a time
    recipe_screen.py fit DESIGN.tsv RESULTS [OTHERS]
                                             effects from finished matches (lane 2's results.txt);
                                             OTHERS names matches between nets of one change each

An effect is what an option is worth with half of the others on, not on top of
today's recipe: the winners together play the base afterwards.
"""
import re
import sys

import numpy as np

# name, trainer arguments when off, when on. Options that share an argument are worked out in arguments().
OPTIONS = {
    "rate": "peak rate of the input rows 2e-3, not 4e-3",
    "head": "rate of the layers after the inputs 0.8e-3, not 1.6e-3",
    "k200": "loss in winning chances at 200 cp a unit, not 400",
    "late": "result weight 0.1 -> 0.4 over the last third",
    "mix": "rows by number of men as the search meets them",
    "side": "rows beside the game taught a game row's aim",
    "thdec": "decay 0.3, not 0.1, on threat and pawn-pair rows",
    "warm": "warm-up over the first 3% of the steps",
    "mem": "second-moment memory 0.9998, not 0.999",
    "qat": "rounding trained in over the last 30%, not 10%",
    "sparse": "penalty on active products twice as large",
    "two": "taught by the mean of two labellers",
    "fall": "the rate falls earlier (cosine to the power 1.5)",
    # From the third block on.
    "beside": "rows beside the game count twice",
    "thrate": "threat and pawn-pair rows at twice the other inputs' rate",
    # Not in any block: asked in pairs of their own.
    "slow": "peak rate of the input rows 1e-3, not 2e-3",
    "long": "one and a half times the steps",
    "less": "penalty on active products half as large (matches at equal nodes)",
    "wide": "1,536 wide, not 768 (matches at equal nodes)",
}
FIRST, THIRD = 13, 15  # so many options were in the first two blocks and in the third
NAMES = list(OPTIONS)
GAME_SD = 165.0  # Elo of one game's result: 4,000 games give +/- 5.1


def arguments(on, chunk):
    """The trainer's arguments for the set of options `on`."""
    rate, head = (1e-3 if "slow" in on else 2e-3 if "rate" in on else 4e-3), (0.8e-3 if "head" in on else 1.6e-3)
    sparsity = 0.01 * (1.9 if "k200" in on else 1) * (2 if "sparse" in on else 0.5 if "less" in on else 1)
    out = [f"--lr {rate:g} --lr-head {head / rate:g} --sparsity {sparsity:g}", f"--qat {0.3 if 'qat' in on else 0.1}"]
    # The mixture drops more than half of what is read, so more is read for a load of the same size.
    out.append(f"--piece-mix mix-nodes1.txt --chunk {int(chunk * 2.2)}" if "mix" in on else f"--chunk {chunk}")
    for name, text in (("k200", "--loss-scale 200"), ("late", "--wdl-end 0.4 --wdl-from 0.66667"), ("side", "--side-aim side-labc.json"),
                       ("thdec", "--decay-threats 0.3"), ("warm", "--warmup 0.03"), ("mem", "--beta2 0.9998"),
                       ("two", "--teacher2 labc-wd01.pt"), ("fall", "--fall 1.5"),
                       ("beside", "--beside-weight 2"), ("thrate", "--lr-threats 2"), ("long", "--steps 108882"),
                       ("wide", "--hidden 1536 --eval-batch 16384")):
        if name in on:
            out.append(text)
    return " ".join(out)


def block(seed, k):
    """16 rows of k columns of +1 and -1: every column balanced, every two orthogonal, rows as near to half as can be."""
    h = np.array([[1]])
    while len(h) < 16:
        h = np.block([[h, h], [h, -h]])
    rng, best = np.random.default_rng(seed), None
    for _ in range(4000):
        x = h[:, 1 + rng.permutation(15)[:k]] * rng.choice([-1, 1], k)
        worst = np.abs(x.sum(1)).max(), (x.sum(1) ** 2).sum()
        if best is None or worst < best[0]:
            best = worst, x[rng.permutation(16)]
    return best[1]


def design(path):
    rows = []
    for card, blocks, chunk in (("v", (1, 3), 32_000_000), ("c", (2,), 32_000_000)):
        x = [r for b in blocks for r in block(b, THIRD if b > 2 else FIRST)]
        for i, r in enumerate(x, 1):
            for side, sign in (("a", 1), ("b", -1)):
                on = [n for n, s in zip(NAMES, r * sign) if s > 0]  # an option that is not in the block is off in both nets
                # A seed of its own for every net: the luck of a seed must not be shared by the two sides.
                seed = 100 * (1 if card == "v" else 3) + 2 * i + (side == "b")
                rows.append((f"{card}{i:02d}{side}", seed, ",".join(on), arguments(on, chunk)))
    with open(path, "w") as f:
        for r in rows:
            print(*r, sep="\t", file=f)
    return rows


def matches(path, results, others=None):
    """Every finished match: name, its two nets, what the first has more of (13 options and one nuisance), Elo, error, from elsewhere."""
    sets = {f[0]: set(f[2].split(",")) for f in (line.rstrip("\n").split("\t") for line in open(path))}
    found = {}
    for part in open(results).read().split("\n== ")[1:]:
        e = re.search(r"^Elo: (-?[\d.]+) \+/- ([\d.]+)", part, re.M)
        if e:
            found[part.split()[0]] = float(e[1]), float(e[2]) / 1.96
    lines = [line.split("#")[0].split() for line in open(others)] if others else []
    out, own = [], {f[0] for f in lines if f}
    for name, (elo, se) in found.items():
        m = re.fullmatch(r"rl-([vc]\d\d)", name)
        if m and name not in own and m[1] + "a" in sets and m[1] + "b" in sets:
            x = [float(n in sets[m[1] + "a"]) - (n in sets[m[1] + "b"]) for n in NAMES] + [0.0]
            out.append((m[1], m[1] + "a", m[1] + "b", x, elo, se, False))
    # Nets of others: match, first net, second net, what the first has more of ("rate:1 first:0.76").
    for f in lines:
        more = {k: float(v) for k, v in (t.split(":") for t in f[3:])}
        if "elo" in more:  # a match that is not in RESULTS: its Elo and 95% margin stand in the line
            found.setdefault(f[0], (more.pop("elo"), more.pop("margin") / 1.96))
        if f and f[0] in found:
            out.append((f[0], f[1], f[2], [more.pop(n, 0.0) for n in NAMES + ["first"]], *found[f[0]], True))
            assert not more, f"unknown options in {others}: {more}"
    return out


def solve(got):
    """Effects, their standard errors and the variance of one net's luck. Until the matches can tell
    all options apart the effects lean on nothing being worth much (8 Elo either way)."""
    x, y, se = (np.array([g[i] for g in got], float) for i in (3, 4, 5))
    nets = sorted({n for g in got for n in g[1:3]})
    z = np.array([[(n == g[1]) - (n == g[2]) for n in nets] for g in got], float)
    # Nets of another form, or with the other options off, may answer a little differently: 3 Elo.
    own = np.diag(se ** 2 + np.array([9.0 if g[6] else 0.0 for g in got]))
    lean, best = 64.0, None
    for luck in np.geomspace(1, 200, 80):
        v = own + luck * z @ z.T + lean * x @ x.T
        # What the matches say of the luck, and before them 5 Elo a net, with the weight of 6 matches.
        fit = -np.linalg.slogdet(v)[1] - y @ np.linalg.solve(v, y) - 6 * (np.log(luck) + 25 / luck)
        if best is None or fit > best[0]:
            best = fit, luck
    luck = best[1]
    w = np.linalg.inv(own + luck * z @ z.T)
    played = np.abs(x[:, :len(NAMES)]).sum(0) > 0
    known = np.linalg.matrix_rank(x[:, :len(NAMES)]) == played.sum() >= FIRST
    cov = np.linalg.inv(x.T @ w @ x + np.eye(x.shape[1]) / np.where(np.r_[played, played.any()] & known, 1e6, lean))
    return cov @ (x.T @ (w @ y)), np.sqrt(np.diag(cov)), luck, known


def fit(path, results, others=None):
    got = matches(path, results, others)
    # Pairs 90 and up: the winners on top of today's recipe against today's recipe. They test the fit, so they are no part of it.
    check = [g for g in got if re.fullmatch(r"[vc]9\d", g[0])]
    got = [g for g in got if g not in check]
    if not got:
        sys.exit("no match has ended")
    for g in got:
        print(f"{g[0]:12s} {g[4]:+6.1f} +/- {1.96 * g[5]:.1f}" + ("" if g[6] or abs(g[4]) <= 40 else "  LOPSIDED"))
    b, s, luck, known = solve(got)
    print(f"{sum(not g[6] for g in got)} pairs, {sum(g[6] for g in got)} matches of others; luck of one net about {np.sqrt(luck):.1f} Elo")
    if not known:
        print("TOO FEW to tell all options apart: a first suspicion, no verdict")
    for i in np.argsort(-b[:len(NAMES)]):
        if any(g[3][i] for g in got):
            print(f"{NAMES[i]:7s} {b[i]:+6.1f} +/- {1.96 * s[i]:.1f}  {OPTIONS[NAMES[i]]}")
    # Pairs that ask the same question are read together.
    for more in sorted({tuple(g[3]) for g in check}):
        same = [g for g in check if tuple(g[3]) == more]
        y, w = np.array([g[4] for g in same]), 1 / (np.array([g[5] for g in same]) ** 2 + 2 * luck)
        what = " ".join(f"{'+' if v > 0 else '-'}{n}" for n, v in zip(NAMES, more) if v)
        print(f"CHECK {what} (not in the fit): " + ", ".join(f"{g[0]} {g[4]:+.1f} +/- {1.96 * g[5]:.1f}" for g in same)
              + f"; together {(w * y).sum() / w.sum():+.1f} +/- {1.96 / np.sqrt(w.sum()):.1f}, the fit says {np.dot(more, b):+.1f}")


def simulate():
    rng, k, runs = np.random.default_rng(1), FIRST, 1000
    x16 = block(1, k)
    x32 = np.vstack([x16, block(3, k)])
    pairs = [(i, j) for i in range(k) for j in range(i)]
    print("couples  nets  games   luck  plan                       95% error  taken over  gain in truth")
    for couple, luck in ((0.0, 6.5), (0.7, 6.5), (1.5, 6.5), (0.7, 5.0), (0.7, 8.0)):
        for nets, games, x in ((32, 16000, x16), (64, 32000, x32)):
            for plan in ("one option at a time", "all at once, against base", "all at once, in pairs"):
                err, taken, gain = [], [], []
                for _ in range(runs):
                    # Most options are worth little, a few 4 or more, one loses a lot; every couple does `couple` more or less together.
                    true = rng.normal(0, 3.5, k)
                    true[rng.integers(k)] = -20
                    two = rng.normal(0, couple, len(pairs))

                    def strength(s):
                        """s: rows of +1 and -1. Elo of these nets, their seeds' luck included."""
                        return s @ true / 2 + sum(t * s[:, i] * s[:, j] for t, (i, j) in zip(two, pairs)) / 2 + rng.normal(0, luck, len(s))

                    if plan == "one option at a time":
                        # The best split of the nets: some seeds of the base, the others dealt to the options.
                        base = max(1, round(nets / (1 + np.sqrt(k))))
                        each = np.full(k, (nets - base) // k)
                        each[rng.permutation(k)[:(nets - base) % k]] += 1
                        zero = strength(-np.ones((base, k))).mean()
                        est, truth = np.zeros(k), np.zeros(k)
                        g = games / (nets - base)
                        for j in range(k):
                            s = -np.ones((max(each[j], 1), k))
                            s[:, j] = 1
                            truth[j] = true[j] - sum(t for t, c in zip(two, pairs) if j in c)
                            if each[j]:
                                est[j] = strength(s).mean() - zero + rng.normal(0, GAME_SD / np.sqrt(g * each[j]))
                        # Judged by what it asks: the option on top of the base.
                        e = est - truth
                    elif plan == "all at once, against base":
                        s = np.vstack([x, -x])
                        g = games / nets
                        # One base for all: its own luck is common to all matches and falls out.
                        y = strength(s) + rng.normal(0, GAME_SD / np.sqrt(g), nets)
                        est, truth = 2 * (s.T @ y) / nets, true
                        e = est - truth
                    else:
                        g = games / len(x)
                        y = strength(x) - strength(-x) + rng.normal(0, GAME_SD / np.sqrt(g), len(x))
                        est, truth = x.T @ y / len(x), true
                        e = est - truth
                    err.append(e)
                    # Every option that stands 1.5 standard errors above nothing is taken over, and the whole set is held against the base.
                    s = np.where(est > 1.5 * np.sqrt(np.mean(np.square(err[-50:]))), 1.0, -1.0)
                    taken.append((s > 0).sum())
                    gain.append(((s + 1) @ true + sum(t * (s[i] * s[j] - 1) for t, (i, j) in zip(two, pairs))) / 2)
                print(f"{couple:7.1f}  {nets:4d} {games:6d}  {luck:4.0f}   {plan:26s} {1.96 * np.sqrt(np.mean(np.square(err))):6.1f}"
                      f"     {np.mean(taken):4.1f}     {np.mean(gain):+5.1f} (worst tenth {np.percentile(gain, 10):+.1f})")


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what == "design":
        for row in design(sys.argv[2]):
            print(*row[:3], sep="\t")
    elif what == "simulate":
        simulate()
    elif what == "fit":
        fit(*sys.argv[2:])
    else:
        sys.exit(__doc__)
